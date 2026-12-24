//! Spec A, A3b: the Answers screen. `y` sends Understood, `n` Still unclear with the note typed
//! in place, `u` reopens the last; a refusal puts the answer back and says why; every decision
//! is an action in the log, seen once the next read agrees. The server is a stand-in
//! (`SERVER_FAKE`); the answers in the fixture are two of his real margin questions, answered
//! by the real prompt, model and verifier (24 Dec).

#![allow(clippy::unwrap_used)]

use locus_tui::app::App;
use locus_tui::dump;
use locus_tui::fixtures::{self, Fixtures};
use locus_tui::screen::ScreenId;
use locus_tui::uselog::UseLog;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

static ASKED: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());
/// The answer the stand-in server refuses, as if the phone had decided it first.
static REFUSE: std::sync::Mutex<u64> = std::sync::Mutex::new(0);
/// What the stand-in lists as open on a read.
static OPEN: std::sync::Mutex<String> = std::sync::Mutex::new(String::new());

fn fake(args: &[String]) -> Result<String, String> {
    ASKED.lock().unwrap().push(args.join(" "));
    if args.get(1).is_some_and(|a| a == "answers") {
        return Ok(OPEN.lock().unwrap().clone());
    }
    let refuse = *REFUSE.lock().unwrap();
    if args.get(2).is_some_and(|c| c == &refuse.to_string()) {
        return Err(format!("answer {refuse} has no answer yet (pending)"));
    }
    Ok(format!("ok: {}", args.join(" ")))
}

fn press(a: &mut App, c: char) {
    a.on_key(KeyEvent::new(KeyCode::Char(c), KeyModifiers::NONE));
}

fn enter(a: &mut App) {
    a.on_key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
}

fn asked() -> Vec<String> {
    std::mem::take(&mut *ASKED.lock().unwrap())
}

/// The fixture's export with only `ids` open, as the server would print it.
fn open_only(fx: &Fixtures, ids: &[u64]) -> String {
    let e = fx.answers.as_ref().unwrap();
    let answers: Vec<serde_json::Value> = e
        .answers
        .iter()
        .filter(|a| ids.contains(&a.id))
        .map(|a| {
            serde_json::json!({"id": a.id, "question": a.question, "line": a.line, "doc": a.doc,
                "page": a.page, "state": "open", "answer": a.answer, "depth": a.depth,
                "sources": a.sources.iter().map(|s| serde_json::json!({"ref": s.ptr, "title": s.title,
                    "kind": s.kind, "quote": s.quote})).collect::<Vec<_>>()})
        })
        .collect();
    serde_json::json!({"counts": {"open": answers.len(), "pending": 8}, "answers": answers}).to_string()
}

/// One test so the stand-in server and its record are never shared between threads.
#[test]
fn an_answers_session() {
    *locus_tui::live::SERVER_FAKE.lock().unwrap() = Some(fake);
    let dir = tempfile::tempdir().unwrap();
    let log = dir.path().join("actions.jsonl");
    let fx = Fixtures::load(&fixtures::resolve("default")).unwrap();
    let mut a = App::new(fx.clone(), ScreenId::Home, UseLog::off());

    // Home counts them, and R opens the screen.
    let home = dump::render(&a, 120, 40).unwrap();
    assert!(home.contains("2 answers"), "{home}");
    press(&mut a, 'R');
    assert_eq!(a.screen(), ScreenId::Answers);
    a.answers
        .log_to(locus_contract::actions::ActionLog::new("locus", Some(log.clone())));
    let first = a.answers.current().unwrap().clone();
    let text = dump::render(&a, 120, 40).unwrap();
    assert!(text.contains(&first.question), "{text}");
    assert!(
        text.contains("y understood") && text.contains("n still unclear"),
        "{text}"
    );
    assert!(text.contains("src:490#s54"), "the sources' pointers: {text}");

    // j and k move through them.
    press(&mut a, 'j');
    let second = a.answers.current().unwrap().clone();
    assert_ne!(second.id, first.id);
    press(&mut a, 'k');
    assert_eq!(a.answers.current().unwrap().id, first.id);

    // y: understood, sent, and gone from the list.
    press(&mut a, 'y');
    assert_eq!(asked(), [format!("reading answer {} understood", first.id)]);
    assert!(a.answers.list.iter().all(|x| x.id != first.id));
    assert_eq!(a.answers.current().unwrap().id, second.id);

    // u: open again, back in front.
    press(&mut a, 'u');
    assert_eq!(asked(), [format!("reading answer {} reopen", first.id)]);
    assert_eq!(a.answers.current().unwrap().id, first.id);

    // n: still unclear, with a note typed in place (keys are text while typing; Esc cancels).
    press(&mut a, 'n');
    a.on_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));
    assert!(asked().is_empty());
    assert_eq!(a.answers.current().unwrap().id, first.id);
    press(&mut a, 'n');
    for ch in "why squared dollars".chars() {
        press(&mut a, ch);
    }
    let typing = dump::render(&a, 120, 40).unwrap();
    assert!(typing.contains("why squared dollars"), "{typing}");
    enter(&mut a);
    assert_eq!(
        asked(),
        [format!(
            "reading answer {} unclear --note why squared dollars",
            first.id
        )]
    );
    assert!(a.note.as_deref().unwrap().contains("deeper answer"), "{:?}", a.note);

    // The next read agrees (the first is no longer open): the decision is seen.
    *OPEN.lock().unwrap() = open_only(&fx, &[second.id]);
    a.on_key(KeyEvent::new(KeyCode::Char('r'), KeyModifiers::CONTROL));
    assert_eq!(asked(), ["reading answers --json --state open --limit 40"]);
    assert_eq!(a.answers.list.len(), 1);

    // A refusal puts the answer back and says why.
    *REFUSE.lock().unwrap() = second.id;
    press(&mut a, 'y');
    assert!(a.note.as_deref().unwrap().contains("no answer yet"), "{:?}", a.note);
    assert_eq!(a.answers.current().unwrap().id, second.id);
    asked();
    *REFUSE.lock().unwrap() = 0;

    // The last one understood: the empty screen says when answers come.
    press(&mut a, 'y');
    asked();
    let text = dump::render(&a, 120, 40).unwrap();
    assert!(text.contains("No answers waiting"), "{text}");
    // Narrow, the answer alone, still in the window.
    press(&mut a, 'u');
    asked();
    for (w, h) in [(80, 30), (50, 14)] {
        let t = dump::render(&a, w, h).unwrap();
        assert_eq!(t.lines().count(), usize::from(h));
    }

    // The log holds each action's moments: key, sent, answer, and seen for the one the read agreed with.
    let events = locus_contract::actions::read(&log);
    let of = |what: &str| events.iter().filter(|e| e.what == what).count();
    assert_eq!(of("answer:understood"), 3);
    assert_eq!(of("answer:unclear"), 1);
    let unclear = events.iter().find(|e| e.what == "answer:unclear").unwrap().id.clone();
    let phases: Vec<&str> = events
        .iter()
        .filter(|e| e.id == unclear)
        .map(|e| e.phase.as_str())
        .collect();
    assert_eq!(phases, ["key", "sent", "answer", "seen"]);
    assert!(events.iter().any(|e| e.status.as_deref() == Some("refused")));

    a.on_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));
    assert_eq!(a.screen(), ScreenId::Home);
}
