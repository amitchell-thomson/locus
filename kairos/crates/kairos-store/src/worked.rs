//! Time worked on each project, measured from your Claude Code sessions (spec K6: "project time
//! = measured from Claude sessions", drawn as faint bars after the fact, no check-in). This is the
//! stand-in for locus's own session measure (Slice 3's hooks), reading what Claude Code already
//! writes: one JSONL transcript per session under `~/.claude/projects/`, each line stamped with a
//! time and the working directory.
//!
//! A span opens at a prompt you typed and runs while the session stays active, closing after a
//! quiet gap; subagents' own lines are not you working. The item is the registry entry the
//! working directory belongs to, of any kind (spec T, T6: course folders count; only repos did,
//! so 16 sessions in `~/files/Studies/b*` counted for nothing), and a span is charged to the
//! item most of its lines were in (a session that starts in `~` and works in a repo is that
//! repo's; it used to go by the first folder only). Reading is incremental: each file is read on from where the last
//! scan stopped (state in the cache directory), so a scan every minute costs only what is new.

use chrono::{DateTime, Duration, Utc};
use kairos_core::api::WorkedSpan;
use locus_contract::{ProjectKind, Registry};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

/// A gap longer than this ends a span.
pub const GAP_MIN: i64 = 10;
/// A span is at least this long (one prompt and a quick answer is still a sitting).
pub const MIN_SPAN_MIN: i64 = 5;
/// The scan's state in the cache directory (v2: spans carry their activity; v3: each file keeps
/// its working directory, so a session from before its project was registered is read again).
/// v4 (T6): spans charged by majority, courses counted; every transcript is read again.
pub const STATE_FILE: &str = "worked-scan-v4.json";
/// Spans older than this are forgotten. 56 (eight weeks, H1 fix 6, 10 Nov): Home's area chart
/// covers eight weeks and had nothing past thirty days to draw; it was sample data until then.
pub const KEEP_DAYS: i64 = 56;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct FileState {
    offset: u64,
    project: Option<String>,
    /// The session's working directory, as soon as a line names it.
    #[serde(default)]
    cwd: Option<String>,
    open: Option<(DateTime<Utc>, DateTime<Utc>)>,
    /// Lines per ten minutes of the open span.
    #[serde(default)]
    activity: Vec<u16>,
    /// Lines of the open span per item their folder named (T6: the span goes to the most).
    #[serde(default)]
    votes: BTreeMap<String, u32>,
    spans: Vec<WorkedSpan>,
}

impl FileState {
    /// The item most of the open span's lines were in; ties go to the first named.
    fn charged(&self) -> Option<String> {
        let best = self.votes.values().copied().max()?;
        self.votes.iter().find(|(_, n)| **n == best).map(|(p, _)| p.clone())
    }
}

/// The registry entry a working directory belongs to: the deepest path segment that names one
/// (its id or an old one, its name, its folder, one of its tmux sessions, or one of its
/// components' repositories). Any kind counts (T6: a course's folder is its course); where a
/// repo and a course share a folder (3YP and B3) the repo, where the work is done, wins.
pub fn project_for_cwd(cwd: &str, reg: &Registry) -> Option<String> {
    for seg in cwd.rsplit('/').filter(|s| !s.is_empty()) {
        let seg = seg.to_lowercase();
        let names = |p: &&locus_contract::Project| {
            p.id.to_lowercase() == seg
                || p.aliases.iter().any(|a| a.to_lowercase() == seg)
                || p.name.to_lowercase() == seg
                || p.folder.as_deref().is_some_and(|f| f.to_lowercase() == seg)
                || p.sessions.iter().any(|s| s.to_lowercase() == seg)
                || p.components
                    .iter()
                    .any(|c| c.repo.rsplit('/').next().is_some_and(|r| r.to_lowercase() == seg))
        };
        let hit = reg
            .projects
            .iter()
            .filter(|p| p.kind == ProjectKind::Repo)
            .find(names)
            .or_else(|| reg.projects.iter().find(names));
        if let Some(p) = hit {
            return Some(p.id.clone());
        }
    }
    None
}

fn close(st: &mut FileState) {
    let activity = std::mem::take(&mut st.activity);
    let charged = st.charged();
    st.votes.clear();
    if let (Some((s, e)), Some(p)) = (st.open.take(), charged) {
        st.spans.push(WorkedSpan {
            project: p,
            start: s,
            end: e.max(s + Duration::minutes(MIN_SPAN_MIN)),
            activity,
        });
    }
}

/// Count a line at `ts` in the open span's activity, and as a vote for the item its folder is.
fn count(st: &mut FileState, ts: DateTime<Utc>) {
    if let Some(p) = st.project.clone() {
        *st.votes.entry(p).or_insert(0) += 1;
    }
    if let Some((s, _)) = st.open {
        let slot = ((ts - s).num_minutes().max(0) / 10) as usize;
        if st.activity.len() <= slot {
            st.activity.resize(slot + 1, 0);
        }
        st.activity[slot] = st.activity[slot].saturating_add(1);
    }
}

/// Read one transcript from `st.offset` on.
fn read_file(path: &Path, st: &mut FileState, reg: &Registry) -> std::io::Result<()> {
    let mut f = std::fs::File::open(path)?;
    let len = f.metadata()?.len();
    if len < st.offset {
        *st = FileState::default();
    }
    f.seek(SeekFrom::Start(st.offset))?;
    let mut buf = Vec::new();
    f.read_to_end(&mut buf)?;
    // Only whole lines: a line being written stays for the next scan.
    let Some(last_nl) = buf.iter().rposition(|b| *b == b'\n') else {
        return Ok(());
    };
    let gap = Duration::minutes(GAP_MIN);
    for line in buf[..=last_nl].split(|b| *b == b'\n') {
        let Ok(v) = serde_json::from_slice::<serde_json::Value>(line) else {
            continue;
        };
        if v["isSidechain"].as_bool() == Some(true) {
            continue;
        }
        let Some(ts) = v["timestamp"].as_str().and_then(|t| t.parse::<DateTime<Utc>>().ok()) else {
            continue;
        };
        // Each line says where the session is now; a `cd` moves its votes.
        if let Some(cwd) = v["cwd"].as_str()
            && st.cwd.as_deref() != Some(cwd)
        {
            st.cwd = Some(cwd.to_string());
            st.project = project_for_cwd(cwd, reg);
        }
        let kind = v["type"].as_str().unwrap_or("");
        let typed = kind == "user" && v["origin"]["kind"].as_str() == Some("human");
        let active = typed || kind == "assistant" || kind == "user";
        match st.open {
            Some((s, e)) if active && ts >= e && ts - e <= gap => {
                st.open = Some((s, ts));
                count(st, ts);
            }
            // A line from inside the span (logs are not always in order): it counts there.
            Some((s, e)) if active && ts >= s && ts < e => count(st, ts),
            _ if typed => {
                close(st);
                st.open = Some((ts, ts));
                count(st, ts);
            }
            _ => {}
        }
    }
    st.offset += last_nl as u64 + 1;
    Ok(())
}

/// Every `*.jsonl` one level under each project directory of `root`, modified within `KEEP_DAYS`.
fn transcripts(root: &Path, now: DateTime<Utc>) -> Vec<PathBuf> {
    let cutoff = std::time::SystemTime::from(now - Duration::days(KEEP_DAYS));
    let mut out = Vec::new();
    let Ok(dirs) = std::fs::read_dir(root) else {
        return out;
    };
    for d in dirs.flatten() {
        let Ok(files) = std::fs::read_dir(d.path()) else {
            continue;
        };
        for f in files.flatten() {
            let p = f.path();
            let fresh = f.metadata().and_then(|m| m.modified()).is_ok_and(|m| m >= cutoff);
            if fresh && p.extension().is_some_and(|e| e == "jsonl") {
                out.push(p);
            }
        }
    }
    out
}

/// Scan `root` (`~/.claude/projects`), keeping state at `state_path`; return every span of the
/// last `KEEP_DAYS`, a session still active counted up to its last line, spans of one project
/// that overlap merged.
pub fn scan(root: &Path, state_path: &Path, reg: &Registry, now: DateTime<Utc>) -> Vec<WorkedSpan> {
    let mut state: BTreeMap<String, FileState> = std::fs::read_to_string(state_path)
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default();
    let files = transcripts(root, now);
    let keep = now - Duration::days(KEEP_DAYS);
    state.retain(|k, _| files.iter().any(|f| f.to_string_lossy() == *k));
    let mut all = Vec::new();
    for f in &files {
        let st = state.entry(f.to_string_lossy().into_owned()).or_default();
        // A session whose folder named no project when it was read, and names one now (the
        // project was registered since): read again from the start, or its time is lost. The
        // weekend's gr-ai-ml sessions were read before gr-ai-ml was registered (10 Nov).
        if st.project.is_none() && st.cwd.as_deref().is_some_and(|c| project_for_cwd(c, reg).is_some()) {
            *st = FileState::default();
        }
        let _ = read_file(f, st, reg);
        // A span quiet for longer than the gap is over.
        if st.open.is_some_and(|(_, e)| now - e > Duration::minutes(GAP_MIN)) {
            close(st);
        }
        st.spans.retain(|s| s.end >= keep);
        all.extend(st.spans.iter().cloned());
        if let (Some((s, e)), Some(p)) = (st.open, st.charged()) {
            all.push(WorkedSpan {
                project: p,
                start: s,
                end: e.max(s + Duration::minutes(MIN_SPAN_MIN)),
                activity: st.activity.clone(),
            });
        }
    }
    if let Some(dir) = state_path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if let Ok(t) = serde_json::to_string(&state) {
        let _ = std::fs::write(state_path, t);
    }
    merge(all)
}

/// Overlapping spans of the same project become one (two sessions at once are one sitting),
/// their activity added slot by slot. A resumed session repeats its history in a new file, so
/// identical spans count once.
pub fn merge(mut v: Vec<WorkedSpan>) -> Vec<WorkedSpan> {
    v.sort_by(|a, b| (&a.project, a.start, a.end).cmp(&(&b.project, b.start, b.end)));
    v.dedup_by(|b, a| a.project == b.project && a.start == b.start && a.end == b.end);
    let mut out: Vec<WorkedSpan> = Vec::new();
    for s in v {
        match out.last_mut() {
            Some(l) if l.project == s.project && s.start <= l.end => {
                let off = ((s.start - l.start).num_minutes().max(0) / 10) as usize;
                if l.activity.len() < off + s.activity.len() {
                    l.activity.resize(off + s.activity.len(), 0);
                }
                for (i, n) in s.activity.iter().enumerate() {
                    l.activity[off + i] = l.activity[off + i].saturating_add(*n);
                }
                l.end = l.end.max(s.end);
            }
            _ => out.push(s),
        }
    }
    out.sort_by_key(|s| s.start);
    out
}

/// No minute counted twice (spec T, T6): two sessions at once, or a session and a checked
/// block, made a day add up to more than the clock. Spans earlier in `v` own their minutes
/// (the caller puts measured sessions before check-ins); a later span keeps only the minutes
/// nobody owns yet, as one span per uncovered piece, its activity cut to match.
pub fn exclusive(v: Vec<WorkedSpan>) -> Vec<WorkedSpan> {
    let mut taken: Vec<(DateTime<Utc>, DateTime<Utc>)> = Vec::new();
    let mut out = Vec::new();
    for s in v {
        let mut pieces = vec![(s.start, s.end)];
        for &(a, b) in &taken {
            pieces = pieces
                .into_iter()
                .flat_map(|(x, y)| {
                    if b <= x || a >= y {
                        vec![(x, y)]
                    } else {
                        let mut left = Vec::new();
                        if x < a {
                            left.push((x, a));
                        }
                        if b < y {
                            left.push((b, y));
                        }
                        left
                    }
                })
                .collect();
        }
        for (x, y) in pieces {
            if y <= x {
                continue;
            }
            let from = ((x - s.start).num_minutes() / 10) as usize;
            let to = ((y - s.start).num_minutes() + 9) as usize / 10;
            let activity = s
                .activity
                .get(from..to.min(s.activity.len()))
                .map(<[u16]>::to_vec)
                .unwrap_or_default();
            taken.push((x, y));
            out.push(WorkedSpan {
                project: s.project.clone(),
                start: x,
                end: y,
                activity,
            });
        }
    }
    out.sort_by_key(|s| s.start);
    out
}

/// Minutes per item per day, each span split at local midnight (T6: a span crossing midnight
/// was put whole on its start day). The one view behind Home's plot.
pub fn daily(spans: &[WorkedSpan], tz: chrono_tz::Tz) -> BTreeMap<(String, chrono::NaiveDate), i64> {
    let mut out = BTreeMap::new();
    for s in spans {
        let mut t = s.start;
        while t < s.end {
            let local = t.with_timezone(&tz);
            let next_day = local.date_naive().succ_opt().and_then(|d| d.and_hms_opt(0, 0, 0));
            let midnight = next_day
                .map(|d| kairos_core::time::resolve_local(d, tz))
                .unwrap_or(s.end);
            let end = midnight.min(s.end).max(t + Duration::seconds(1));
            *out.entry((s.project.clone(), local.date_naive())).or_insert(0) += (end - t).num_seconds();
            t = end;
        }
    }
    out.into_iter().map(|(k, secs)| (k, (secs + 30) / 60)).collect()
}

/// A focus-log minute with no input for longer than this is away from the keyboard (spec T, T6:
/// "5 minutes, a guess"; the log records `idle` so `worked_scan` prints the distribution and the
/// number is picked from it).
pub const IDLE_MAX_S: i64 = 300;

/// What kosmos's taxisd saw in front, once a minute (`focus.jsonl` in locus's state directory on
/// the laptop). Titles never leave this machine: only the item a minute was for does.
#[derive(Debug, Clone, Deserialize)]
pub struct FocusLine {
    pub ts: DateTime<Utc>,
    #[serde(default)]
    pub app: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub workspace: String,
    #[serde(default)]
    pub idle: i64,
}

/// `$LOCUS_STATE_DIR` or the XDG state dir, as locus_contract says: `focus.jsonl`.
pub fn focus_path() -> Option<PathBuf> {
    locus_contract::link::state_dir().map(|d| d.join("focus.jsonl"))
}

/// The registry entry a window title names: a word of the title that is an entry's folder, one
/// of its tmux sessions, or an old id (or its id, where the id is also one of those). Bare ids
/// alone are not matched: `learning` or `cv` in a web page's title is not that item.
pub fn item_for_title(title: &str, reg: &Registry) -> Option<String> {
    let t = title.to_lowercase();
    let words: Vec<&str> = t
        .split(|c: char| !(c.is_ascii_alphanumeric() || c == '-' || c == '_'))
        .filter(|w| w.len() >= 3)
        .collect();
    let names = |p: &locus_contract::Project| -> Vec<String> {
        let mut v: Vec<String> = p
            .sessions
            .iter()
            .chain(p.aliases.iter())
            .map(|s| s.to_lowercase())
            .collect();
        v.extend(p.folder.iter().map(|f| f.to_lowercase()));
        v
    };
    let hit = |p: &&locus_contract::Project| {
        let n = names(p);
        words.iter().any(|w| n.iter().any(|x| x == w))
    };
    reg.projects
        .iter()
        .filter(|p| p.kind == ProjectKind::Repo)
        .find(hit)
        .or_else(|| reg.projects.iter().find(hit))
        .map(|p| p.id.clone())
}

/// Focus minutes as spans per item: each counted minute is the minute up to its sample, runs of
/// the same item with no gap (samples are a minute apart, give or take the timer's leeway) are
/// one span, so an idle minute in the middle is not bridged. Idle minutes and minutes whose title
/// names no item count for nothing.
pub fn focus_spans(lines: &[FocusLine], reg: &Registry, since: DateTime<Utc>) -> Vec<WorkedSpan> {
    let mut out: Vec<WorkedSpan> = Vec::new();
    for l in lines.iter().filter(|l| l.ts >= since && l.idle <= IDLE_MAX_S) {
        let Some(item) = item_for_title(&l.title, reg) else {
            continue;
        };
        let start = l.ts - Duration::minutes(1);
        match out.last_mut() {
            Some(s) if s.project == item && start - s.end <= Duration::seconds(30) => s.end = l.ts,
            _ => out.push(WorkedSpan {
                project: item,
                start,
                end: l.ts,
                activity: Vec::new(),
            }),
        }
    }
    out
}

/// The focus log read from disk; lines that do not parse are skipped.
pub fn read_focus(path: &Path) -> Vec<FocusLine> {
    std::fs::read_to_string(path)
        .unwrap_or_default()
        .lines()
        .filter_map(|l| serde_json::from_str(l).ok())
        .collect()
}

/// Measure this machine's sessions and send them to kairosd (the Mac's `kairos sync`).
pub fn push(cfg: &kairos_core::config::Config, machine: &str, now: DateTime<Utc>) -> Option<usize> {
    let (shared, _) = crate::taxonomy::get(cfg)?;
    let mut spans = scan(&claude_root(), &cfg.cache_dir().join(STATE_FILE), &shared.registry, now);
    // What was in front (kosmos's focus log, T6), after the sessions: kairosd counts a minute once.
    if let Some(p) = focus_path() {
        spans.extend(focus_spans(
            &read_focus(&p),
            &shared.registry,
            now - Duration::days(KEEP_DAYS),
        ));
    }
    let spans = exclusive(merge(spans));
    let req = kairos_core::api::WorkedReq {
        machine: machine.into(),
        from: now - Duration::days(KEEP_DAYS),
        to: now + Duration::minutes(1),
        spans,
    };
    let d = crate::client::Daemon::from_config(cfg).ok()?;
    match d.post_worked(&req) {
        Ok(Ok(_)) => Some(req.spans.len()),
        _ => None,
    }
}

/// Where Claude Code keeps its transcripts on this machine.
pub fn claude_root() -> PathBuf {
    kairos_core::config::expand_home("~/.claude/projects")
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    fn reg() -> Registry {
        locus_contract::taxonomy::load(&locus_contract::taxonomy::root())
            .unwrap()
            .registry
    }

    fn line(ts: &str, kind: &str, human: bool, cwd: &str) -> String {
        let origin = if human { r#","origin":{"kind":"human"}"# } else { "" };
        format!(r#"{{"type":"{kind}","timestamp":"{ts}","cwd":"{cwd}"{origin}}}"#) + "\n"
    }

    #[test]
    fn a_working_directory_finds_its_registry_repo() {
        let r = reg();
        let p = |c: &str| project_for_cwd(c, &r);
        assert_eq!(p("/Users/a/local-projects/locus").as_deref(), Some("locus"));
        assert_eq!(
            p("/Users/a/local-projects/locus/.claude/worktrees/x").as_deref(),
            Some("locus")
        );
        assert_eq!(p("/home/alec/server-projects/nabla").as_deref(), Some("nabla"));
        assert_eq!(p("/Users/a/local-projects/med-ml-3yp").as_deref(), Some("3yp"));
        assert_eq!(
            p("/Users/a/files/Studies/b3-group-design-project").as_deref(),
            Some("3yp")
        );
        assert_eq!(p("/home/alec/server-projects/oqts/oxdaq-core").as_deref(), Some("oqts"));
        assert_eq!(p("/tmp"), None);
    }

    #[test]
    fn spans_open_at_your_prompt_and_close_after_a_quiet_gap() {
        let dir = tempfile::tempdir().unwrap();
        let proj = dir.path().join("projects/-x-locus");
        std::fs::create_dir_all(&proj).unwrap();
        let cwd = "/Users/a/local-projects/locus";
        let mut t = String::new();
        // Claude's own lines before you typed: not a span.
        t += &line("2026-10-24T08:00:00Z", "assistant", false, cwd);
        t += &line("2026-10-24T09:00:00Z", "user", true, cwd);
        t += &line("2026-10-24T09:05:00Z", "assistant", false, cwd);
        t += &line("2026-10-24T09:40:00Z", "assistant", false, cwd);
        t += &line("2026-10-24T09:44:00Z", "user", true, cwd);
        let f = proj.join("s.jsonl");
        std::fs::write(&f, &t).unwrap();
        let state = dir.path().join("state.json");
        let now: DateTime<Utc> = "2026-10-24T12:00:00Z".parse().unwrap();
        let v = scan(&dir.path().join("projects"), &state, &reg(), now);
        let got: Vec<_> = v
            .iter()
            .map(|s| (s.start.format("%H:%M").to_string(), s.end.format("%H:%M").to_string()))
            .collect();
        // 09:05 -> 09:40 is longer than the gap: two spans, the second at least five minutes.
        assert_eq!(
            got,
            [
                ("09:00".to_string(), "09:05".to_string()),
                ("09:44".into(), "09:49".into())
            ]
        );
        assert!(v.iter().all(|s| s.project == "locus"));
        // Appended lines are read from where the last scan stopped.
        let mut more = t.clone();
        more += &line("2026-10-24T09:50:00Z", "assistant", false, cwd);
        std::fs::write(&f, &more).unwrap();
        let v = scan(&dir.path().join("projects"), &state, &reg(), now);
        assert_eq!(v.len(), 2);
    }

    #[test]
    fn course_folders_and_old_ids_count() {
        // Spec T, T6 and D7: a course's folder is its course; gr-ai-ml is out-of-bits.
        let r = reg();
        let p = |c: &str| project_for_cwd(c, &r);
        assert_eq!(p("/Users/a/files/Studies/b15-control-systems").as_deref(), Some("b15"));
        assert_eq!(p("/Users/a/files/Studies/b1").as_deref(), Some("b1"));
        assert_eq!(p("/Users/a/local-projects/gr-ai-ml").as_deref(), Some("out-of-bits"));
        assert_eq!(r.canonical("gr-ai-ml"), "out-of-bits");
    }

    #[test]
    fn a_session_is_charged_to_the_folder_it_was_mostly_in() {
        let dir = tempfile::tempdir().unwrap();
        let proj = dir.path().join("projects/-x-home");
        std::fs::create_dir_all(&proj).unwrap();
        let (home, b15) = ("/Users/a", "/Users/a/files/Studies/b15-control-systems");
        let mut t = String::new();
        t += &line("2026-10-24T09:00:00Z", "user", true, home);
        t += &line("2026-10-24T09:01:00Z", "assistant", false, home);
        for m in 2..9 {
            t += &line(&format!("2026-10-24T09:0{m}:00Z"), "assistant", false, b15);
        }
        std::fs::write(proj.join("s.jsonl"), &t).unwrap();
        let now: DateTime<Utc> = "2026-10-24T12:00:00Z".parse().unwrap();
        let v = scan(&dir.path().join("projects"), &dir.path().join("st.json"), &reg(), now);
        assert_eq!(v.len(), 1);
        assert_eq!(v[0].project, "b15", "started in ~, worked in b15");
    }

    fn span(p: &str, a: &str, b: &str) -> WorkedSpan {
        WorkedSpan {
            project: p.into(),
            start: format!("2026-11-20T{a}:00Z").parse().unwrap(),
            end: format!("2026-11-20T{b}:00Z").parse().unwrap(),
            activity: vec![1; 12],
        }
    }

    #[test]
    fn no_minute_counts_twice() {
        // Two sessions at once, and a checked block under a session.
        let v = exclusive(vec![
            span("locus", "09:00", "11:00"),
            span("b15", "10:00", "12:00"),
            span("b1", "09:30", "10:30"),
        ]);
        let total: i64 = v.iter().map(|s| (s.end - s.start).num_minutes()).sum();
        assert_eq!(total, 180, "09:00 to 12:00 once: {v:?}");
        let b15: Vec<_> = v.iter().filter(|s| s.project == "b15").collect();
        assert_eq!(b15.len(), 1);
        assert_eq!(b15[0].start.format("%H:%M").to_string(), "11:00");
        assert!(v.iter().all(|s| s.project != "b1"), "wholly covered");
    }

    #[test]
    fn a_span_across_midnight_is_split_between_its_days() {
        let s = WorkedSpan {
            project: "locus".into(),
            // 23:00 to 01:30 London (GMT in November).
            start: "2026-11-20T23:00:00Z".parse().unwrap(),
            end: "2026-11-21T01:30:00Z".parse().unwrap(),
            activity: vec![],
        };
        let d = daily(&[s], chrono_tz::Europe::London);
        let day = |x: &str| d.get(&("locus".to_string(), x.parse().unwrap())).copied();
        assert_eq!(day("2026-11-20"), Some(60));
        assert_eq!(day("2026-11-21"), Some(90));
    }

    #[test]
    fn focus_minutes_go_to_the_item_their_title_names_and_idle_ones_to_nothing() {
        let r = reg();
        let l = |ts: &str, title: &str, idle: i64| FocusLine {
            ts: format!("2026-11-20T{ts}:00Z").parse().unwrap(),
            app: "Ghostty".into(),
            title: title.into(),
            workspace: "2".into(),
            idle,
        };
        assert_eq!(
            item_for_title("b15-control-systems — sheet 3.pdf", &r).as_deref(),
            Some("b15")
        );
        assert_eq!(item_for_title("gr-ai-ml", &r).as_deref(), Some("out-of-bits"));
        assert_eq!(
            item_for_title("Machine learning - Wikipedia", &r),
            None,
            "a bare word is not an item"
        );
        let v = focus_spans(
            &[
                l("10:01", "b15-control-systems", 3),
                l("10:02", "b15-control-systems", 40),
                l("10:03", "b15-control-systems", 900),
                l("10:04", "b15-control-systems", 1),
                l("10:05", "Safari", 0),
            ],
            &r,
            "2026-11-20T00:00:00Z".parse().unwrap(),
        );
        assert_eq!(v.len(), 2, "{v:?}");
        assert!(v.iter().all(|s| s.project == "b15"));
        let total: i64 = v.iter().map(|s| (s.end - s.start).num_minutes()).sum();
        assert_eq!(
            total, 3,
            "10:00 to 10:02 and 10:03 to 10:04: the idle minute is not counted"
        );
    }
}
