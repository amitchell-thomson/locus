//! Review (spec R, R3): the cards he made, one at a time, graded like Anki's, with what the
//! server's statistics say beside them.
//!
//! The server owns the schedule (`locus/heuris/review.py`); this side holds a session. The queue
//! is read once (`locus review --json`, one ssh call) and cards are shown from it locally; each
//! grade leaves on a worker thread and is held as pending until the server answers (spec T's
//! rule, R-D7), so there is no ssh wait between cards. A card failed (1) goes back into the
//! session `relearn_gap` cards later, as the server put it back into today's queue. A refusal
//! ("already graded", on the phone meanwhile) says why in the footer and drops the card.
//!
//! The worker serialises everything that touches the server (grades, undo, the fetch), so an
//! undo can never overtake the grade it undoes; after it has emptied its queue it reads the
//! export again, which is how the statistics and Home's count follow a grade.
//!
//! Without a worker (tests, `--dump`) a job runs in place, through `live::server_locus`, which
//! the tests stand in for with `SERVER_FAKE`.

use serde::Deserialize;
use std::collections::VecDeque;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};

/// One card as `locus review --json` prints it. Unknown fields are ignored: the server may grow
/// the export without breaking an older window.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Card {
    pub id: u64,
    pub goal: String,
    pub track: String,
    #[serde(default)]
    pub topic_title: Option<String>,
    pub prompt: String,
    pub answer: String,
    #[serde(default)]
    pub moment: String,
    #[serde(default)]
    pub quote: Option<String>,
    #[serde(default)]
    pub interval: f64,
    #[serde(default = "ease0")]
    pub ease: f64,
    #[serde(default)]
    pub reps: u32,
    #[serde(default)]
    pub lapses: u32,
    #[serde(default)]
    pub changed: String,
    #[serde(default)]
    pub is_new: bool,
    /// The days each grade would give, as the server's scheduler (FSRS, R-D7) works them out:
    /// `{"1": 0, "2": hard, "3": good}`. Missing from an older server's queue.
    #[serde(default)]
    pub next: std::collections::BTreeMap<String, f64>,
}

impl Card {
    /// The interval grade `g` gives: the server's, else the SM-2 estimate below.
    pub fn next_days(&self, g: u8) -> f64 {
        self.next
            .get(&g.to_string())
            .copied()
            .unwrap_or_else(|| next_interval(self.interval, self.ease, self.reps, g))
    }
}

fn ease0() -> f64 {
    2.5
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
pub struct Today {
    #[serde(default)]
    pub date: String,
    #[serde(default)]
    pub done: u32,
    #[serde(default)]
    pub again: u32,
    #[serde(default)]
    pub new_seen: u32,
    #[serde(default)]
    pub minutes: f64,
    #[serde(default)]
    pub due_left: u32,
    #[serde(default)]
    pub new_left: u32,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
pub struct Stage {
    pub goal: String,
    pub track: String,
    #[serde(default)]
    pub new: u32,
    #[serde(default)]
    pub learning: u32,
    #[serde(default)]
    pub young: u32,
    #[serde(default)]
    pub mature: u32,
    #[serde(default)]
    pub suspended: u32,
    #[serde(default)]
    pub flagged: u32,
}

impl Stage {
    pub fn total(&self) -> u32 {
        self.new + self.learning + self.young + self.mature
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Deserialize)]
pub struct Retention {
    pub passed: u32,
    pub of: u32,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
pub struct Stats {
    #[serde(default)]
    pub today: Today,
    #[serde(default)]
    pub streak: u32,
    #[serde(default)]
    pub best_streak: u32,
    #[serde(default)]
    pub total_reviews: u32,
    /// Reviews per day, oldest first, today last.
    #[serde(default)]
    pub heat: Vec<u32>,
    /// Cards due per day from today, overdue in day 0.
    #[serde(default)]
    pub forecast: Vec<u32>,
    #[serde(default)]
    pub stages: Vec<Stage>,
    #[serde(default)]
    pub retention: std::collections::BTreeMap<String, Retention>,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
pub struct Export {
    #[serde(default)]
    pub today: String,
    #[serde(default = "gap0")]
    pub relearn_gap: usize,
    #[serde(default)]
    pub cards: Vec<Card>,
    #[serde(default)]
    pub new_waiting: u32,
    #[serde(default)]
    pub stats: Stats,
}

fn gap0() -> usize {
    4
}

impl Export {
    /// What is left today: Home's count.
    pub fn left(&self) -> u32 {
        self.stats.today.due_left + self.stats.today.new_left
    }
}

/// The server's queue and statistics, read over ssh.
pub fn fetch() -> Result<Export, String> {
    let said = crate::live::server_locus(&["review".into(), "--json".into()])?;
    serde_json::from_str(&said).map_err(|e| format!("unreadable review: {e}"))
}

/// SM-2 with three grades, the server's scheduler before FSRS (R-D7, 25 Dec): only a fallback
/// for a queue that carries no `next` (an older server). The server's numbers win.
pub fn next_interval(interval: f64, ease: f64, reps: u32, grade: u8) -> f64 {
    match grade {
        1 => 0.0,
        2 if reps == 0 => 1.0,
        2 => (interval + 1.0).max((interval * 1.2).round()),
        _ if reps == 0 => 1.0,
        _ if reps == 1 => 3f64.max(interval + 1.0),
        _ => (interval + 1.0).max((interval * ease).round()),
    }
}

/// `today`, `1d`, `12d`, `3mo`, `1.2y`.
pub fn span(days: f64) -> String {
    let d = days.round() as i64;
    match d {
        i64::MIN..=0 => "today".into(),
        1..=59 => format!("{d}d"),
        60..=364 => format!("{}mo", d / 30),
        _ => format!("{:.1}y", days / 365.0),
    }
}

/// What a job asks the server.
#[derive(Debug, Clone, PartialEq)]
pub enum Job {
    Grade {
        card: u64,
        grade: u8,
        seen: String,
        ms: u64,
    },
    /// `w` (wrong) or `f` (rework: unhelpful or confusing, to be reworded in a session).
    Wrong {
        card: u64,
        note: String,
        seen: String,
        rework: bool,
    },
    Suspend {
        card: u64,
        seen: String,
    },
    Edit {
        card: u64,
        answer: bool,
        text: String,
        seen: String,
    },
    Undo {
        card: u64,
    },
    Fetch,
}

impl Job {
    pub fn card(&self) -> Option<u64> {
        match self {
            Job::Grade { card, .. }
            | Job::Wrong { card, .. }
            | Job::Suspend { card, .. }
            | Job::Edit { card, .. }
            | Job::Undo { card } => Some(*card),
            Job::Fetch => None,
        }
    }

    /// The `locus` arguments.
    pub fn args(&self) -> Vec<String> {
        let mut a: Vec<String> = vec!["review".into()];
        let seen = |a: &mut Vec<String>, s: &str| {
            if !s.is_empty() {
                a.extend(["--seen".into(), s.to_string()]);
            }
        };
        match self {
            Job::Grade {
                card,
                grade,
                seen: s,
                ms,
            } => {
                a.extend([card.to_string(), grade.to_string(), "--ms".into(), ms.to_string()]);
                seen(&mut a, s);
            }
            Job::Wrong {
                card,
                note,
                seen: s,
                rework,
            } => {
                let what = if *rework { "rework" } else { "wrong" };
                a.extend([card.to_string(), what.into()]);
                if !note.trim().is_empty() {
                    a.extend(["--note".into(), note.trim().to_string()]);
                }
                seen(&mut a, s);
            }
            Job::Suspend { card, seen: s } => {
                a.extend([card.to_string(), "suspend".into()]);
                seen(&mut a, s);
            }
            Job::Edit {
                card,
                answer,
                text,
                seen: s,
            } => {
                a.extend([card.to_string(), "edit".into()]);
                a.extend([if *answer { "--answer" } else { "--prompt" }.into(), text.clone()]);
                seen(&mut a, s);
            }
            Job::Undo { card } => a.extend([card.to_string(), "undo".into()]),
            Job::Fetch => a.push("--json".into()),
        }
        a
    }
}

/// What came back.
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

/// The thread that talks to the server for Review, and its fetch every few minutes.
pub struct Worker {
    tx: Sender<Job>,
    rx: Receiver<Outcome>,
}

/// How often the worker reads the export with nothing else to do (Home's count).
pub const FETCH_EVERY: Duration = Duration::from_secs(120);

impl Worker {
    pub fn start() -> Worker {
        let (tx, jobs) = channel::<Job>();
        let (out, rx) = channel::<Outcome>();
        std::thread::spawn(move || {
            // Read the export at the start, after each run of jobs (so the statistics and
            // Home's count follow a grade), when asked, and every FETCH_EVERY when idle.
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

/// A card graded (or put aside) in this session, for `u`.
#[derive(Debug, Clone)]
pub struct Done {
    pub card: Card,
    /// Where it was in the queue, and whether a copy went back in (a 1).
    pub again: bool,
}

/// The one-line input a key opened.
#[derive(Debug, Clone, PartialEq)]
pub enum Input {
    /// `w`: what is wrong with the card (false); `f`: why it should be reworded (true).
    Wrong(bool, String),
    /// `e`: the prompt (false) or the answer (true), being rewritten.
    Edit(bool, String),
}

#[derive(Default)]
pub struct Review {
    /// The server's last export: statistics and Home's count.
    pub export: Option<Export>,
    pub error: Option<String>,
    /// This session's cards, front first.
    pub queue: VecDeque<Card>,
    pub revealed: bool,
    pub shown_at: Option<Instant>,
    /// Jobs sent and not yet answered.
    pub pending: Vec<Job>,
    /// Graded this session, newest last.
    pub done: Vec<Done>,
    /// Grades the server confirmed this session, and how many were 1.
    pub confirmed: u32,
    /// Grades confirmed since the last export, which does not count them yet.
    pub since_fetch: u32,
    pub input: Option<Input>,
    /// Set once a queue was taken from an export; a later export refills only an idle session.
    pub started: bool,
    worker: Option<Worker>,
}

impl Review {
    pub fn with_export(export: Option<Export>) -> Review {
        let mut r = Review {
            export,
            ..Review::default()
        };
        r.refill();
        r
    }

    pub fn start_worker(&mut self) {
        self.worker = Some(Worker::start());
    }

    pub fn live(&self) -> bool {
        self.worker.is_some()
    }

    /// A new session from the last export (opening the screen): the cards not on their way.
    pub fn refill(&mut self) {
        let Some(e) = &self.export else { return };
        let busy: Vec<u64> = self.pending.iter().filter_map(Job::card).collect();
        self.queue = e.cards.iter().filter(|c| !busy.contains(&c.id)).cloned().collect();
        self.revealed = false;
        self.shown_at = Some(Instant::now());
        self.started = true;
    }

    /// The session is idle: nothing graded and nothing on its way, so a new export may replace
    /// the queue without losing his place.
    fn idle(&self) -> bool {
        self.pending.is_empty() && (self.done.is_empty() || self.queue.is_empty())
    }

    pub fn current(&self) -> Option<&Card> {
        self.queue.front()
    }

    pub fn send(&mut self, job: Job) -> Option<String> {
        if let Some(w) = &self.worker {
            if w.tx.send(job.clone()).is_ok() {
                if job != Job::Fetch {
                    self.pending.push(job);
                }
                return None;
            }
            return Some("the review worker stopped: restart the window".into());
        }
        if job != Job::Fetch {
            self.pending.push(job.clone());
        }
        let out = run_job(&job);
        self.apply(out)
    }

    /// Answers from the worker; a note for the footer if one says something.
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

    /// One answer: a fetch lays the statistics over the old ones; a job leaves pending, and a
    /// refused grade drops its card.
    pub fn apply(&mut self, o: Outcome) -> Option<String> {
        match o {
            Outcome::Fetched(Ok(e)) => {
                self.export = Some(e);
                self.error = None;
                self.since_fetch = 0;
                if !self.started || (self.idle() && self.queue.is_empty()) {
                    self.refill();
                }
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
                match res {
                    Ok(said) => {
                        if matches!(job, Job::Grade { .. }) {
                            self.confirmed += 1;
                            self.since_fetch += 1;
                        }
                        matches!(job, Job::Undo { .. } | Job::Edit { .. }).then_some(said)
                    }
                    Err(why) => {
                        let card = job.card();
                        if !matches!(job, Job::Undo { .. }) {
                            // The card moved on elsewhere: out of this session, any copy too.
                            self.queue.retain(|c| Some(c.id) != card);
                            self.done.retain(|d| Some(d.card.id) != card);
                        }
                        Some(format!("card {}: {why}", card.unwrap_or(0)))
                    }
                }
            }
        }
    }

    fn take_front(&mut self) -> Option<Card> {
        let c = self.queue.pop_front();
        self.revealed = false;
        self.shown_at = Some(Instant::now());
        c
    }

    /// 1, 2 or 3 on the card in front.
    pub fn grade(&mut self, grade: u8) -> Option<String> {
        let ms = self.shown_at.map_or(0, |t| t.elapsed().as_millis() as u64);
        let card = self.take_front()?;
        let again = grade == 1;
        if again {
            // Back in a few cards, as the server keeps it in today's queue. Its `changed` moves
            // on with the grade and this side does not learn the new one, so the copy goes
            // without a `seen` token.
            let mut copy = card.clone();
            copy.changed = String::new();
            copy.interval = 0.0;
            copy.reps = 0;
            copy.is_new = false;
            let gap = self.export.as_ref().map_or(4, |e| e.relearn_gap);
            let at = gap.min(self.queue.len());
            self.queue.insert(at, copy);
        }
        self.done.push(Done {
            card: card.clone(),
            again,
        });
        self.send(Job::Grade {
            card: card.id,
            grade,
            seen: card.changed.clone(),
            ms,
        })
    }

    pub fn wrong(&mut self, note: String, rework: bool) -> Option<String> {
        let card = self.take_front()?;
        self.done.push(Done {
            card: card.clone(),
            again: false,
        });
        let n = self.send(Job::Wrong {
            card: card.id,
            note,
            seen: card.changed,
            rework,
        });
        n.or(Some(if rework {
            "sent back to reword: a session rewrites it with you · u undoes".into()
        } else {
            "marked wrong: it goes back to a session to fix · u undoes".into()
        }))
    }

    pub fn suspend(&mut self) -> Option<String> {
        let card = self.take_front()?;
        self.done.push(Done {
            card: card.clone(),
            again: false,
        });
        let n = self.send(Job::Suspend {
            card: card.id,
            seen: card.changed,
        });
        n.or(Some("suspended · u undoes".into()))
    }

    pub fn edit(&mut self, answer: bool, text: String) -> Option<String> {
        let text = text.trim().to_string();
        let card = self.queue.front_mut()?;
        if text.is_empty() {
            return Some("not changed: an empty text".into());
        }
        let seen = std::mem::take(&mut card.changed);
        if answer {
            card.answer = text.clone();
        } else {
            card.prompt = text.clone();
        }
        let id = card.id;
        self.send(Job::Edit {
            card: id,
            answer,
            text,
            seen,
        })
    }

    /// `u`: the newest card back in front, as it was, and the server told to put it back.
    pub fn undo(&mut self) -> Option<String> {
        let Some(d) = self.done.pop() else {
            return Some("nothing to undo in this session".into());
        };
        if d.again {
            // The copy that went back into the queue goes again.
            if let Some(i) = self.queue.iter().position(|c| c.id == d.card.id) {
                self.queue.remove(i);
            }
        }
        let id = d.card.id;
        self.queue.push_front(d.card);
        self.revealed = false;
        self.shown_at = Some(Instant::now());
        self.send(Job::Undo { card: id })
            .or(Some(format!("card {id} back: undoing on the server")))
    }

    /// Graded today, as the server counts it plus what is on its way.
    pub fn done_today(&self) -> u32 {
        let server = self.export.as_ref().map_or(0, |e| e.stats.today.done);
        let flying = self.pending.iter().filter(|j| matches!(j, Job::Grade { .. })).count() as u32;
        server + self.since_fetch + flying
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_hint_schedule_matches_the_server() {
        // The same cases as tests/test_review.py::test_the_schedule_is_sm2_with_three_grades.
        assert_eq!(next_interval(0.0, 2.5, 0, 3), 1.0);
        assert_eq!(next_interval(1.0, 2.5, 1, 3), 3.0);
        assert_eq!(next_interval(3.0, 2.5, 2, 3), 8.0);
        assert_eq!(next_interval(10.0, 2.5, 3, 2), 12.0);
        assert_eq!(next_interval(0.0, 2.5, 0, 2), 1.0);
        assert_eq!(next_interval(10.0, 2.5, 3, 1), 0.0);
        assert_eq!(next_interval(1.0, 1.3, 3, 3), 2.0);
    }

    #[test]
    fn spans_read_short() {
        assert_eq!(span(0.0), "today");
        assert_eq!(span(3.0), "3d");
        assert_eq!(span(90.0), "3mo");
        assert_eq!(span(400.0), "1.1y");
    }

    #[test]
    fn job_args_are_what_the_cli_takes() {
        let g = Job::Grade {
            card: 7,
            grade: 3,
            seen: "t".into(),
            ms: 1200,
        };
        assert_eq!(g.args(), ["review", "7", "3", "--ms", "1200", "--seen", "t"]);
        let w = Job::Wrong {
            card: 7,
            note: " bad ".into(),
            seen: String::new(),
            rework: false,
        };
        assert_eq!(w.args(), ["review", "7", "wrong", "--note", "bad"]);
        let f = Job::Wrong {
            card: 7,
            note: String::new(),
            seen: "t".into(),
            rework: true,
        };
        assert_eq!(f.args(), ["review", "7", "rework", "--seen", "t"]);
        assert_eq!(Job::Undo { card: 7 }.args(), ["review", "7", "undo"]);
        assert_eq!(Job::Fetch.args(), ["review", "--json"]);
    }
}
