//! Answers (spec A, A3b): what the margin pass answered of the questions he wrote on the tablet,
//! with Understood and Still unclear, the counterpart of the phone's Answers widget. His words
//! (24 Dec): "some sort of answers widget could be cool, with a button if I still do not
//! understand it ... and an understood button ... And then being able to do the same in the tui
//! as well hopefully."
//!
//! The server owns the answers (`locus/heuris/margin.py`): the open ones are read with one ssh
//! call (`locus reading answers --json`), and each decision leaves on a worker thread and is held
//! as pending until the server answers (spec T's rule), so the list never waits on ssh. A
//! decided answer leaves the list at once; a refusal puts it back and says why. Each decision is
//! an action in the shared log (T1): `key`, `sent`, the server's `answer`, and `seen` once the
//! next read agrees (an understood answer gone from the open list, a reopened one back in it),
//! or `back` if a decided one reappears.
//!
//! Without a worker (tests, `--dump`) a job runs in place through `live::server_locus`, which the
//! tests stand in for with `SERVER_FAKE`, the same arrangement as `crate::review`.

use locus_contract::actions::ActionLog;
use serde::Deserialize;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};

/// One source an answer quotes, as the verifier kept it (the quote is in the passage).
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Source {
    #[serde(rename = "ref", default)]
    pub ptr: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub kind: String,
    #[serde(default)]
    pub quote: String,
}

/// One answer as `locus reading answers --json` prints it. Unknown fields are ignored.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Answer {
    pub id: u64,
    pub question: String,
    #[serde(default)]
    pub line: Option<String>,
    #[serde(default)]
    pub doc: Option<String>,
    /// 1-based, as printed.
    #[serde(default)]
    pub page: Option<u32>,
    #[serde(default)]
    pub state: String,
    #[serde(default)]
    pub answer: Option<String>,
    #[serde(default)]
    pub sources: Vec<Source>,
    /// How many times he asked for a deeper one.
    #[serde(default)]
    pub depth: u32,
    #[serde(default)]
    pub his_note: Option<String>,
}

impl Answer {
    /// "Advanced Portfolio Management, p. 120".
    pub fn place(&self) -> String {
        let doc = self
            .doc
            .clone()
            .filter(|d| !d.trim().is_empty())
            .unwrap_or_else(|| "a document".into());
        match self.page {
            Some(p) => format!("{doc}, p. {p}"),
            None => doc,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Deserialize)]
pub struct Counts {
    #[serde(default)]
    pub open: u32,
    #[serde(default)]
    pub understood: u32,
    #[serde(default)]
    pub unclear: u32,
    #[serde(default)]
    pub parked: u32,
    #[serde(default)]
    pub pending: u32,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
pub struct Export {
    #[serde(default)]
    pub counts: Counts,
    #[serde(default)]
    pub answers: Vec<Answer>,
}

/// How many open answers one read brings.
pub const LIMIT: u32 = 40;

pub fn fetch() -> Result<Export, String> {
    let said = crate::live::server_locus(&Job::Fetch.args())?;
    serde_json::from_str(&said).map_err(|e| format!("unreadable answers: {e}"))
}

/// What he decided about an answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    Understood,
    /// Still unclear: a deeper answer on the next run, and the next learning session sees it.
    Unclear,
    /// `u`: back to open (undoing either of the others).
    Reopen,
}

impl Verdict {
    pub fn word(self) -> &'static str {
        match self {
            Verdict::Understood => "understood",
            Verdict::Unclear => "unclear",
            Verdict::Reopen => "reopen",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Job {
    Mark {
        id: u64,
        verdict: Verdict,
        note: String,
        /// Its action in the log.
        action: String,
    },
    Fetch,
}

impl Job {
    pub fn args(&self) -> Vec<String> {
        let mut a: Vec<String> = vec!["reading".into()];
        match self {
            Job::Mark { id, verdict, note, .. } => {
                a.extend(["answer".into(), id.to_string(), verdict.word().into()]);
                if !note.trim().is_empty() {
                    a.extend(["--note".into(), note.trim().to_string()]);
                }
            }
            Job::Fetch => a.extend([
                "answers".into(),
                "--json".into(),
                "--state".into(),
                "open".into(),
                "--limit".into(),
                LIMIT.to_string(),
            ]),
        }
        a
    }
}

#[derive(Debug, Clone)]
pub enum Outcome {
    Did(Job, Result<String, String>),
    Fetched(Result<Export, String>),
}

fn run_job(job: &Job) -> Outcome {
    match job {
        Job::Fetch => Outcome::Fetched(fetch()),
        j => Outcome::Did(j.clone(), crate::live::server_locus(&j.args())),
    }
}

pub struct Worker {
    tx: Sender<Job>,
    rx: Receiver<Outcome>,
}

/// How often the worker reads the answers with nothing else to do: the pass runs hourly.
pub const FETCH_EVERY: Duration = Duration::from_secs(600);

impl Worker {
    pub fn start() -> Worker {
        let (tx, jobs) = channel::<Job>();
        let (out, rx) = channel::<Outcome>();
        std::thread::spawn(move || {
            // Read at the start, after each run of decisions (so `seen` follows), when asked,
            // and every FETCH_EVERY when idle; decisions in the order he made them.
            loop {
                if out.send(run_job(&Job::Fetch)).is_err() {
                    return;
                }
                match jobs.recv_timeout(FETCH_EVERY) {
                    Ok(Job::Fetch) | Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
                    Ok(j) => {
                        if out.send(run_job(&j)).is_err() {
                            return;
                        }
                        while let Ok(next) = jobs.try_recv() {
                            if next != Job::Fetch && out.send(run_job(&next)).is_err() {
                                return;
                            }
                        }
                    }
                    Err(_) => return,
                }
            }
        });
        Worker { tx, rx }
    }
}

/// A decision the server accepted and the next read has not yet agreed with.
#[derive(Debug, Clone)]
struct Unseen {
    id: u64,
    verdict: Verdict,
    action: String,
    at: Instant,
}

#[derive(Default)]
pub struct Answers {
    pub export: Option<Export>,
    pub error: Option<String>,
    /// The open answers shown, newest first, without the ones decided this session.
    pub list: Vec<Answer>,
    pub sel: usize,
    /// Lines the answer is scrolled by (␣).
    pub scroll: u16,
    /// How far the answer last drawn could scroll, so ␣ past the end goes back to the top.
    pub over: std::cell::Cell<u16>,
    /// The note being typed for Still unclear.
    pub input: Option<String>,
    pub pending: Vec<Job>,
    /// Decided this session, newest last, for `u`.
    pub done: Vec<(Answer, Verdict)>,
    unseen: Vec<Unseen>,
    keyed: Vec<(String, Instant)>,
    worker: Option<Worker>,
    log: ActionLog,
}

impl Answers {
    pub fn with_export(export: Option<Export>) -> Answers {
        let mut a = Answers::default();
        if let Some(e) = export {
            a.lay(e);
        }
        a
    }

    pub fn start_worker(&mut self) {
        self.log = ActionLog::open("locus");
        self.worker = Some(Worker::start());
    }

    /// Where the decisions are logged (the window's log is opened by `start_worker`).
    pub fn log_to(&mut self, log: ActionLog) {
        self.log = log;
    }

    pub fn current(&self) -> Option<&Answer> {
        self.list.get(self.sel)
    }

    /// What Home shows: the open answers, once the server has said.
    pub fn waiting(&self) -> Option<usize> {
        self.export.as_ref().map(|_| self.list.len())
    }

    pub fn move_by(&mut self, d: isize) {
        if self.list.is_empty() {
            return;
        }
        let n = self.list.len() as isize;
        self.sel = (self.sel as isize + d).clamp(0, n - 1) as usize;
        self.scroll = 0;
    }

    /// A read from the server: the list is what it says, less what is on its way.
    fn lay(&mut self, e: Export) {
        let keep = self.current().map(|a| a.id);
        let busy: Vec<u64> = self
            .pending
            .iter()
            .filter_map(|j| match j {
                Job::Mark { id, verdict, .. } if *verdict != Verdict::Reopen => Some(*id),
                _ => None,
            })
            .collect();
        let open: Vec<u64> = e.answers.iter().map(|a| a.id).collect();
        // T1: a decision the read now agrees with is seen; a decided one listed again is back.
        let mut still = Vec::new();
        for u in std::mem::take(&mut self.unseen) {
            let listed = open.contains(&u.id);
            let ms = u.at.elapsed().as_millis() as u64;
            match (u.verdict, listed) {
                (Verdict::Reopen, true) | (Verdict::Understood | Verdict::Unclear, false) => {
                    self.log.moment(&u.action, "seen", None, None, Some(ms));
                }
                (Verdict::Reopen, false) => still.push(u),
                (_, true) => {
                    self.log
                        .moment(&u.action, "back", None, Some("listed open again"), Some(ms));
                }
            }
        }
        self.unseen = still;
        self.list = e.answers.iter().filter(|a| !busy.contains(&a.id)).cloned().collect();
        self.sel = keep
            .and_then(|id| self.list.iter().position(|a| a.id == id))
            .unwrap_or(self.sel)
            .min(self.list.len().saturating_sub(1));
        self.export = Some(e);
        self.error = None;
    }

    fn send(&mut self, job: Job) -> Option<String> {
        if let Job::Mark { action, .. } = &job {
            self.log.moment(action, "sent", None, None, None);
        }
        if let Some(w) = &self.worker {
            if w.tx.send(job.clone()).is_ok() {
                if job != Job::Fetch {
                    self.pending.push(job);
                }
                return None;
            }
            return Some("the answers worker stopped: restart the window".into());
        }
        if job != Job::Fetch {
            self.pending.push(job.clone());
        }
        let out = run_job(&job);
        self.apply(out)
    }

    pub fn refresh(&mut self) -> Option<String> {
        self.send(Job::Fetch).or(Some("asking the server again".into()))
    }

    pub fn pump(&mut self) -> (bool, Option<String>) {
        let mut got = Vec::new();
        if let Some(w) = &self.worker {
            while let Ok(o) = w.rx.try_recv() {
                got.push(o);
            }
        }
        let changed = !got.is_empty();
        let mut note = None;
        for o in got {
            if let Some(n) = self.apply(o) {
                note = Some(n);
            }
        }
        (changed, note)
    }

    pub fn apply(&mut self, o: Outcome) -> Option<String> {
        match o {
            Outcome::Fetched(Ok(e)) => {
                self.lay(e);
                None
            }
            Outcome::Fetched(Err(e)) => {
                self.error = Some(e);
                None
            }
            Outcome::Did(job, res) => {
                if let Some(i) = self.pending.iter().position(|p| *p == job) {
                    self.pending.remove(i);
                }
                let Job::Mark {
                    id, verdict, action, ..
                } = &job
                else {
                    return None;
                };
                let at = self
                    .keyed
                    .iter()
                    .position(|(a, _)| a == action)
                    .map(|i| self.keyed.remove(i).1);
                let ms = at.map(|t| t.elapsed().as_millis() as u64);
                match res {
                    Ok(_) => {
                        self.log.moment(action, "answer", Some("applied"), None, ms);
                        self.unseen.push(Unseen {
                            id: *id,
                            verdict: *verdict,
                            action: action.clone(),
                            at: at.unwrap_or_else(Instant::now),
                        });
                        None
                    }
                    Err(why) => {
                        self.log.moment(action, "answer", Some("refused"), Some(&why), ms);
                        // Back where it was, and out of `u`'s reach: nothing changed.
                        if let Some(i) = self.done.iter().rposition(|(a, _)| a.id == *id) {
                            let (a, _) = self.done.remove(i);
                            if *verdict != Verdict::Reopen && !self.list.iter().any(|x| x.id == a.id) {
                                let at = self.sel.min(self.list.len());
                                self.list.insert(at, a);
                                self.sel = at;
                            }
                        }
                        Some(format!("answer {id}: {why}"))
                    }
                }
            }
        }
    }

    fn mark(&mut self, verdict: Verdict, note: String) -> Option<String> {
        if self.list.is_empty() {
            return Some("no answer in front".into());
        }
        let a = self.list.remove(self.sel);
        self.sel = self.sel.min(self.list.len().saturating_sub(1));
        self.scroll = 0;
        let action = self
            .log
            .start(&format!("answer:{}", verdict.word()), &[format!("answer:{}", a.id)]);
        self.keyed.push((action.clone(), Instant::now()));
        let id = a.id;
        self.done.push((a, verdict));
        let n = self.send(Job::Mark {
            id,
            verdict,
            note,
            action,
        });
        n.or(Some(match verdict {
            Verdict::Understood => "understood · u undoes".into(),
            _ => "still unclear: a deeper answer comes on the next run · u undoes".into(),
        }))
    }

    pub fn understood(&mut self) -> Option<String> {
        self.mark(Verdict::Understood, String::new())
    }

    pub fn unclear(&mut self, note: String) -> Option<String> {
        self.mark(Verdict::Unclear, note)
    }

    /// `u`: the last decision taken back, the answer in front again.
    pub fn undo(&mut self) -> Option<String> {
        let Some((a, _)) = self.done.pop() else {
            return Some("nothing to undo in this session".into());
        };
        let id = a.id;
        let action = self.log.start("answer:reopen", &[format!("answer:{id}")]);
        self.keyed.push((action.clone(), Instant::now()));
        self.list.retain(|x| x.id != id);
        let at = self.sel.min(self.list.len());
        self.list.insert(at, a);
        self.sel = at;
        self.scroll = 0;
        self.send(Job::Mark {
            id,
            verdict: Verdict::Reopen,
            note: String::new(),
            action,
        })
        .or(Some(format!("answer {id} open again")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn job_args_are_what_the_cli_takes() {
        let m = |verdict, note: &str| Job::Mark {
            id: 8,
            verdict,
            note: note.into(),
            action: "a".into(),
        };
        assert_eq!(
            m(Verdict::Understood, "").args(),
            ["reading", "answer", "8", "understood"]
        );
        assert_eq!(
            m(Verdict::Unclear, " why squared? ").args(),
            ["reading", "answer", "8", "unclear", "--note", "why squared?"]
        );
        assert_eq!(m(Verdict::Reopen, "").args(), ["reading", "answer", "8", "reopen"]);
        assert_eq!(
            Job::Fetch.args(),
            ["reading", "answers", "--json", "--state", "open", "--limit", "40"]
        );
    }

    #[test]
    fn the_export_reads_as_the_server_prints_it() {
        let e: Export = serde_json::from_str(
            r#"{"counts": {"open": 1, "pending": 3}, "answers": [{"id": 2, "question": "q",
            "line": null, "doc": "D", "page": 4, "state": "open", "answer": "a",
            "sources": [{"ref": "src:1#s2", "title": "T", "kind": "source", "quote": "x"}],
            "depth": 0, "asked_at": "t", "answered_at": "t", "reason": null, "his_note": null}]}"#,
        )
        .unwrap_or_default();
        assert_eq!(e.counts.pending, 3);
        assert_eq!(e.answers[0].sources[0].ptr, "src:1#s2");
        assert_eq!(e.answers[0].place(), "D, p. 4");
    }
}
