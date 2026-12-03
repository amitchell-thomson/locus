//! What each action did and when (spec T, T1): one JSON line per moment of an action, in one
//! log for every window in the locus session, so "it vanished and came back" is read from what
//! happened rather than argued from the code. `locus actions` prints it.
//!
//! An action is one thing he asked for (an archive, a file, a mark, a block move, an Approve
//! decision), named by an id made here. Its moments:
//!
//! - `key`: the key that asked for it (the screen and what it acts on);
//! - `sent`: handed to the daemon;
//! - `answer`: the daemon's answer (`status` applied / pending / refused / failed, `detail` why);
//! - `seen`: the source the screen re-reads first agrees (the mirror, kairos's index, Approve's
//!   list), which is when the screen may stop holding it as pending (T2, D1);
//! - `back`: the item reappeared after the screen had shown it done (the bug T exists for);
//! - `unconfirmed`: answered, never seen within the limit; said on screen;
//! - `paint`: the first frame drawn after the key (`ms` is key to paint, T5).
//!
//! Writing is best effort: a log that cannot be written is switched off, never fatal (a window
//! must not die over its own bookkeeping), the same rule as [`crate::uselog`].

use serde::{Deserialize, Serialize};
use std::fs::OpenOptions;
use std::io::Write;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct Event {
    pub ts: String,
    /// `keryx`, `kairos`, `approve`.
    pub app: String,
    /// The action this moment belongs to.
    pub id: String,
    pub phase: String,
    /// What was asked: `archive`, `file:bh-2027`, `mark`, `move`, `decide:accept`, ...
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub what: String,
    /// What it acts on: thread refs, an event uid, a proposal id.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub target: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    /// Milliseconds since the action's key, where the moment has one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ms: Option<u64>,
}

/// `$LOCUS_ACTION_LOG`, else `actions.jsonl` in locus's state directory.
pub fn default_path() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("LOCUS_ACTION_LOG") {
        return Some(PathBuf::from(p));
    }
    crate::link::state_dir().map(|d| d.join("actions.jsonl"))
}

static NEXT: AtomicU64 = AtomicU64::new(1);

/// A fresh action id: `<app>-<pid>-<n>`, unique across the windows writing one log.
pub fn new_id(app: &str) -> String {
    format!("{app}-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed))
}

#[derive(Debug, Clone, Default)]
pub struct ActionLog {
    path: Option<PathBuf>,
    app: String,
}

impl ActionLog {
    pub fn new(app: &str, path: Option<PathBuf>) -> ActionLog {
        ActionLog { path, app: app.into() }
    }

    /// The real log for `app` (tests use [`ActionLog::off`] or a temp path).
    pub fn open(app: &str) -> ActionLog {
        ActionLog::new(app, default_path())
    }

    pub fn off() -> ActionLog {
        ActionLog::default()
    }

    pub fn is_on(&self) -> bool {
        self.path.is_some()
    }

    /// Start an action: its id, with the `key` moment written.
    pub fn start(&mut self, what: &str, target: &[String]) -> String {
        let id = new_id(&self.app);
        self.write(Event {
            id: id.clone(),
            phase: "key".into(),
            what: what.into(),
            target: target.to_vec(),
            ..Event::default()
        });
        id
    }

    /// A later moment of action `id`.
    pub fn moment(&mut self, id: &str, phase: &str, status: Option<&str>, detail: Option<&str>, ms: Option<u64>) {
        self.write(Event {
            id: id.into(),
            phase: phase.into(),
            status: status.map(str::to_string),
            detail: detail.map(str::to_string),
            ms,
            ..Event::default()
        });
    }

    /// Key to paint (T5): `key` was pressed `ms` ago and its frame is now on screen.
    pub fn paint(&mut self, key: &str, ms: u64) {
        let app = self.app.clone();
        self.write(Event {
            id: new_id(&app),
            phase: "paint".into(),
            what: format!("key:{key}"),
            ms: Some(ms),
            ..Event::default()
        });
    }

    pub fn write(&mut self, mut e: Event) {
        let Some(path) = &self.path else { return };
        if e.ts.is_empty() {
            e.ts = chrono::Local::now().to_rfc3339();
        }
        if e.app.is_empty() {
            e.app = self.app.clone();
        }
        let ok = (|| -> std::io::Result<()> {
            if let Some(dir) = path.parent() {
                std::fs::create_dir_all(dir)?;
            }
            let mut f = OpenOptions::new().create(true).append(true).open(path)?;
            writeln!(f, "{}", serde_json::to_string(&e).map_err(std::io::Error::other)?)?;
            Ok(())
        })();
        if ok.is_err() {
            self.path = None;
        }
    }
}

/// Read a log back (tests, and any Rust reader): lines that do not parse are skipped.
pub fn read(path: &std::path::Path) -> Vec<Event> {
    std::fs::read_to_string(path)
        .unwrap_or_default()
        .lines()
        .filter_map(|l| serde_json::from_str(l).ok())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_action_is_written_as_its_moments() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("a.jsonl");
        let mut log = ActionLog::new("keryx", Some(p.clone()));
        let id = log.start("archive", &["oxford:t1".into()]);
        log.moment(&id, "answer", Some("applied"), None, Some(120));
        log.moment(&id, "seen", None, None, Some(2300));
        let ev = read(&p);
        assert_eq!(ev.len(), 3);
        assert!(ev.iter().all(|e| e.id == id && e.app == "keryx"));
        assert_eq!(ev[0].target, vec!["oxford:t1".to_string()]);
        assert_eq!(ev[2].phase, "seen");
    }

    #[test]
    fn an_unwritable_log_switches_off() {
        let mut log = ActionLog::new("kairos", Some(PathBuf::from("/dev/null/no/a.jsonl")));
        log.start("move", &[]);
        assert!(!log.is_on());
    }

    #[test]
    fn ids_are_unique() {
        assert_ne!(new_id("x"), new_id("x"));
    }
}
