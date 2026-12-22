//! Spec R, R3: the Review screen. Grades leave for the server with the card's `seen` token and
//! the time taken; a failed card comes back a few cards later; a refusal drops the card and says
//! why; `u` puts the last card back; `w` and `f` send a note. The server is a stand-in (`SERVER_FAKE`).

#![allow(clippy::unwrap_used)]

use locus_tui::app::App;
use locus_tui::dump;
use locus_tui::fixtures::{self, Fixtures};
use locus_tui::screen::ScreenId;
use locus_tui::uselog::UseLog;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

static ASKED: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());
/// The card the stand-in server refuses, as if the phone had graded it first.
static REFUSE: std::sync::Mutex<u64> = std::sync::Mutex::new(0);

fn fake(args: &[String]) -> Result<String, String> {
    ASKED.lock().unwrap().push(args.join(" "));
    let refuse = *REFUSE.lock().unwrap();
    if args.get(1).is_some_and(|c| c == &refuse.to_string()) && args.get(2).is_some_and(|a| a != "undo") {
        return Err("already graded (changed since the queue was read, on another device?)".into());
    }
    Ok(format!("ok: {}", args.join(" ")))
}

fn press(a: &mut App, c: char) {
    let code = if c == ' ' { KeyCode::Char(' ') } else { KeyCode::Char(c) };
    a.on_key(KeyEvent::new(code, KeyModifiers::NONE));
}

fn asked() -> Vec<String> {
    std::mem::take(&mut *ASKED.lock().unwrap())
}

/// One test so the stand-in server and its record are never shared between threads.
#[test]
fn a_review_session() {
    *locus_tui::live::SERVER_FAKE.lock().unwrap() = Some(fake);
    let fx = Fixtures::load(&fixtures::resolve("default")).unwrap();
    let mut a = App::new(fx, ScreenId::Home, UseLog::off());
    press(&mut a, 'r');
    assert_eq!(a.screen(), ScreenId::Review);
    let first = a.review.current().unwrap().clone();
    let n = a.review.queue.len();
    assert!(n >= 6, "the fixture holds today's cards");

    // A grade needs the answer shown first.
    press(&mut a, '3');
    assert!(a.note.as_deref().unwrap().contains("answer first"));
    assert!(asked().is_empty());

    // Good: the card leaves with its seen token and the time taken.
    press(&mut a, ' ');
    assert!(a.review.revealed);
    press(&mut a, '3');
    let got = asked();
    assert_eq!(got.len(), 1);
    assert!(
        got[0].starts_with(&format!("review {} 3 --ms ", first.id))
            && got[0].ends_with(&format!("--seen {}", first.changed)),
        "{got:?}"
    );
    assert_eq!(a.review.queue.len(), n - 1);
    assert_eq!(a.review.confirmed, 1);
    assert!(!a.review.revealed);

    // Again: back in the queue `relearn_gap` cards later, with no seen token.
    let second = a.review.current().unwrap().clone();
    press(&mut a, ' ');
    press(&mut a, '1');
    assert!(asked()[0].starts_with(&format!("review {} 1 ", second.id)));
    let gap = a.review.export.as_ref().unwrap().relearn_gap;
    assert_eq!(a.review.queue[gap].id, second.id);
    assert!(a.review.queue[gap].changed.is_empty());

    // u: the again undone; the copy goes and the card is back in front.
    press(&mut a, 'u');
    assert_eq!(asked(), [format!("review {} undo", second.id)]);
    assert_eq!(a.review.current().unwrap().id, second.id);
    assert_eq!(a.review.queue.iter().filter(|c| c.id == second.id).count(), 1);

    // A refusal drops the card and says why.
    *REFUSE.lock().unwrap() = second.id;
    press(&mut a, ' ');
    press(&mut a, '2');
    assert!(a.note.as_deref().unwrap().contains("already graded"), "{:?}", a.note);
    assert!(a.review.queue.iter().all(|c| c.id != second.id));
    asked();
    *REFUSE.lock().unwrap() = 0;

    // w: the card is wrong, with a note typed in place (keys are text while typing).
    let third = a.review.current().unwrap().clone();
    press(&mut a, 'w');
    for ch in "the answer is u wrong".chars() {
        press(&mut a, ch);
    }
    a.on_key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
    let got = asked();
    assert!(
        got[0].starts_with(&format!("review {} wrong --note the answer is u wrong", third.id)),
        "{got:?}"
    );
    assert!(a.review.queue.iter().all(|c| c.id != third.id));

    // f: send it back to be reworded (unhelpful or confusing), with a note; Esc first cancels.
    let reword = a.review.current().unwrap().clone();
    press(&mut a, 'f');
    a.on_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));
    assert_eq!(a.review.current().unwrap().id, reword.id);
    press(&mut a, 'f');
    for ch in "too vague".chars() {
        press(&mut a, ch);
    }
    a.on_key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
    let got = asked();
    assert!(
        got[0].starts_with(&format!("review {} rework --note too vague", reword.id)),
        "{got:?}"
    );
    assert!(a.review.queue.iter().all(|c| c.id != reword.id));
    assert!(a.note.as_deref().unwrap().contains("reword"), "{:?}", a.note);

    // e: the prompt rewritten in place.
    let fourth = a.review.current().unwrap().clone();
    press(&mut a, 'e');
    for _ in 0..fourth.prompt.chars().count() {
        a.on_key(KeyEvent::new(KeyCode::Backspace, KeyModifiers::NONE));
    }
    for ch in "A new prompt".chars() {
        press(&mut a, ch);
    }
    a.on_key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
    assert!(asked()[0].starts_with(&format!("review {} edit --prompt A new prompt", fourth.id)));
    assert_eq!(a.review.current().unwrap().prompt, "A new prompt");

    // s suspends; the screen draws throughout, and Esc goes back to Home.
    press(&mut a, 's');
    assert!(asked()[0].starts_with(&format!("review {} suspend", fourth.id)));
    let text = dump::render(&a, 95, 38).unwrap();
    assert!(text.contains("review"), "{text}");
    while a.review.current().is_some() {
        press(&mut a, ' ');
        press(&mut a, '3');
    }
    let text = dump::render(&a, 95, 38).unwrap();
    assert!(text.contains("Done for today"), "{text}");
    a.on_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));
    assert_eq!(a.screen(), ScreenId::Home);
    let home = dump::render(&a, 95, 38).unwrap();
    assert!(home.contains("cards done today"), "{home}");
}

/// The statistics draw what the server counted: a year of reviews, the next days' bars, the
/// stages and the pass rate.
#[test]
fn the_statistics_draw_their_numbers() {
    let fx = Fixtures::load(&fixtures::resolve("default")).unwrap();
    let mut a = App::new(fx, ScreenId::Home, UseLog::off());
    let e = a.review.export.as_mut().unwrap();
    e.stats.heat = (0..365).map(|i| (i % 5) as u32).collect();
    e.stats.forecast = (0..30).map(|i| if i == 3 { 12 } else { 2 }).collect();
    e.stats.streak = 6;
    e.stats.best_streak = 9;
    e.stats
        .retention
        .insert("all".into(), locus_tui::review::Retention { passed: 8, of: 10 });
    e.stats.stages[0].mature = 5;
    press(&mut a, 'r');
    let text = dump::render(&a, 140, 40).unwrap();
    assert!(text.contains("streak 6, best 9"), "{text}");
    assert!(text.contains("pass 80% of 10"), "{text}");
    assert!(text.contains(" 12 "), "the forecast's top: {text}");
    assert!(text.contains('▓') && text.contains('█'), "{text}");
    // Narrow, the statistics go below the card and still fit.
    for (w, h) in [(80, 40), (60, 20)] {
        let t = dump::render(&a, w, h).unwrap();
        assert_eq!(t.lines().count(), usize::from(h));
    }
}
