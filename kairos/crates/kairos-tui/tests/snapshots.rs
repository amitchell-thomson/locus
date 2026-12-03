#![allow(clippy::unwrap_used, clippy::expect_used)]
//! Layout snapshots (text only) at fixed times over `fixtures/edge`.

use chrono::{DateTime, Utc};
use kairos_core::changeset::{Changeset, Item, Op, Risk, Status};
use kairos_core::config::Config;
use kairos_core::model::Author;
use kairos_core::task::{Due, Task};
use kairos_tui::app::{App, Key};
use kairos_tui::{load, render_to_string};
use std::fs;

fn fixture(name: &str) -> String {
    fs::read_to_string(format!("{}/../../fixtures/edge/{name}", env!("CARGO_MANIFEST_DIR"))).unwrap()
}

fn now(s: &str) -> DateTime<Utc> {
    DateTime::parse_from_rfc3339(s).unwrap().with_timezone(&Utc)
}

fn setup(dir: &std::path::Path) -> Config {
    for (d, name, files) in [
        (
            "p1",
            "Personal",
            vec![
                "dedup_personal.ics",
                "recur_override_moved.ics",
                "deadline_and_block.ics",
                "dst_weekly_sunday.ics",
                "allday.ics",
            ],
        ),
        ("o1", "OQTS", vec!["dedup_oqts.ics"]),
        ("f1", "Family", vec!["dedup_family.ics"]),
    ] {
        let p = dir.join("vdir").join(d);
        fs::create_dir_all(&p).unwrap();
        fs::write(p.join("displayname"), name).unwrap();
        for f in files {
            fs::write(p.join(f), fixture(f)).unwrap();
        }
    }
    let toml = format!(
        r#"
inbox = "Errands"
[paths]
vdir = "{root}/vdir"
data = "{root}/data"
cache = "{root}/cache"
[sync]
full_cmd = ""
[[keys]]
name = "Careers"
index = 3
colour = "peach"
[[keys]]
name = "Errands"
index = 8
colour = "lavender"
area = "Personal"
aliases = ["Personal"]
[[sources]]
id = "personal"
kind = "icloud"
calendar = "Personal"
overlay = "personal"
key = "Errands"
writable = true
[[sources]]
id = "oqts"
kind = "icloud"
calendar = "OQTS"
overlay = "personal"
key = "Careers"
writable = true
[[sources]]
id = "family"
kind = "icloud"
calendar = "Family"
overlay = "family"
writable = true
"#,
        root = dir.display()
    );
    let path = dir.join("config.toml");
    fs::write(&path, toml).unwrap();
    Config::load(&path).unwrap()
}

fn app(at: &str) -> (App, tempfile::TempDir) {
    let t = tempfile::tempdir().unwrap();
    let cfg = setup(t.path());
    let a = load(cfg, &t.path().join("config.toml"), now(at)).unwrap();
    (a, t)
}

#[test]
fn week_wide() {
    let (a, _t) = app("2026-10-22T08:00:00+01:00");
    insta::assert_snapshot!(render_to_string(&a, 140, 34));
}

#[test]
fn week_80_cols_collapses_to_three_days() {
    let (a, _t) = app("2026-10-22T08:00:00+01:00");
    let s = render_to_string(&a, 80, 24);
    assert!(s.contains("wed 21") && s.contains("thu 22") && s.contains("fri 23") && !s.contains("mon 19"));
    insta::assert_snapshot!(s);
}

#[test]
fn day_view_with_deadline_marker_and_task_block() {
    let (mut a, _t) = app("2026-10-21T08:00:00+01:00");
    a.key(Key::Tab);
    insta::assert_snapshot!(render_to_string(&a, 100, 30));
    a.key(Key::Right);
    a.key(Key::Right);
    let s = render_to_string(&a, 100, 30);
    assert!(s.contains("⚑ Lab report"), "all-day deadline in the strip:\n{s}");
    assert!(s.contains("⚑ 17:00 B4 sheet"), "timed deadline marker:\n{s}");
    insta::assert_snapshot!("deadline_day", s);
}

#[test]
fn hjkl_move_like_the_arrows() {
    let (mut arrows, _t) = app("2026-10-21T08:00:00+01:00");
    let (mut vim, _u) = app("2026-10-21T08:00:00+01:00");
    for (a, v) in [
        (Key::Right, 'l'),
        (Key::Right, 'l'),
        (Key::Down, 'j'),
        (Key::Up, 'k'),
        (Key::Left, 'h'),
        (Key::Down, 'j'),
    ] {
        arrows.key(a);
        vim.key(Key::Char(v));
    }
    assert_eq!(render_to_string(&arrows, 100, 30), render_to_string(&vim, 100, 30));
}

#[test]
fn agenda_view() {
    let (mut a, _t) = app("2026-10-15T08:00:00+01:00");
    a.key(Key::BackTab); // week → agenda
    insta::assert_snapshot!(render_to_string(&a, 100, 40));
}

#[test]
fn dedup_cluster_expands() {
    let (mut a, _t) = app("2026-10-15T08:00:00+01:00");
    a.key(Key::Enter);
    let s = render_to_string(&a, 100, 30);
    assert!(s.contains("⧉ 3 copies"), "{s}");
    assert!(s.contains("family") && s.contains("personal") && s.contains("oqts"));
    insta::assert_snapshot!(s);
}

#[test]
fn toggles_hide_and_reveal() {
    let (mut a, _t) = app("2026-10-15T08:00:00+01:00");
    a.key(Key::Char('f'));
    let c = a.day_clusters(a.cursor);
    assert_eq!(
        c[0].primary.source, "personal",
        "hiding Family reveals the personal copy"
    );
    a.key(Key::Char('3'));
    let c = a.day_clusters(a.cursor);
    assert!(c.iter().all(|c| c.primary.key.as_deref() != Some("Careers")));
    a.key(Key::Char('p'));
    assert!(a.day_clusters(a.cursor).is_empty());
}

#[test]
fn search_filters() {
    let (mut a, _t) = app("2026-10-19T08:00:00+01:00");
    a.key(Key::Char('/'));
    for ch in "squash".chars() {
        a.key(Key::Char(ch));
    }
    a.key(Key::Enter);
    let c = a.day_clusters(a.cursor);
    assert!(
        c.iter().all(|c| c.primary.title.to_lowercase().contains("squash")),
        "{c:?}"
    );
    assert!(!c.is_empty());
}

#[test]
fn navigation() {
    let (mut a, _t) = app("2026-10-15T08:00:00+01:00");
    a.key(Key::Right);
    assert_eq!(a.cursor.to_string(), "2026-10-16");
    a.key(Key::Char(']'));
    assert_eq!(a.cursor.to_string(), "2026-10-23");
    a.key(Key::Char('t'));
    assert_eq!(a.cursor.to_string(), "2026-10-15");
    a.key(Key::Char('['));
    assert_eq!(a.cursor.to_string(), "2026-10-08");
}

fn pending_move() -> Changeset {
    let before = fixture("dedup_personal.ics");
    let after = before
        .replace("20261019T190000", "20261020T183000")
        .replace("20261019T200000", "20261020T193000");
    Changeset {
        id: "cs-ghost".into(),
        author: Author::Claude,
        created_at: now("2026-10-18T10:00:00+01:00"),
        ops: vec![Op::UpdateEvent {
            item: Item {
                source: "personal".into(),
                href: "dedup_personal.ics".into(),
            },
            uid: "squash-mon@kairos.test".into(),
            before,
            after,
        }],
        risk: Risk::High,
        reasons: vec!["changes an event not created by kairos".into()],
        status: Status::Pending,
        summary: "Update \"Squash\" → Tue 20 Oct 18:30–19:30".into(),
        error: None,
        decided_at: None,
    }
}

#[test]
fn a_pending_change_shows_as_a_ghost_block() {
    let (mut a, _t) = app("2026-10-19T08:00:00+01:00");
    a.pending = vec![pending_move()];
    let week = render_to_string(&a, 140, 34);
    assert!(week.contains("◌"), "ghost block for the pending change:\n{week}");
}

#[test]
fn help_popup() {
    let (mut a, _t) = app("2026-10-19T08:00:00+01:00");
    a.key(Key::Char('?'));
    insta::assert_snapshot!(render_to_string(&a, 100, 30));
}

#[test]
fn writes_without_daemon_explain_themselves() {
    let (mut a, _t) = app("2026-10-19T08:00:00+01:00");
    a.key(Key::Char('+'));
    for ch in "Coffee @ tomorrow 10:00".chars() {
        a.key(Key::Char(ch));
    }
    a.key(Key::Enter);
    let (m, err) = a.message.clone().unwrap();
    assert!(err && m.contains("kairosd"), "{m}");
}

#[test]
fn add_form_with_live_preview() {
    let (mut a, _t) = app("2026-10-19T08:00:00+01:00");
    a.key(Key::Char('+'));
    a.key(Key::Char('e'));
    for ch in "Squash".chars() {
        a.key(Key::Char(ch));
    }
    a.key(Key::Tab);
    for ch in "19:00".chars() {
        a.key(Key::Char(ch));
    }
    a.key(Key::Tab);
    for ch in "90m".chars() {
        a.key(Key::Char(ch));
    }
    insta::assert_snapshot!(render_to_string(&a, 100, 30));
}

#[test]
fn work_week_shows_five_wider_days() {
    let (mut a, _t) = app("2026-10-22T08:00:00+01:00");
    a.key(Key::Char('w'));
    let s = render_to_string(&a, 140, 34);
    assert!(s.contains("fri 23") && !s.contains("sat 24"), "{s}");
}

#[test]
fn local_patches_survive_a_stale_reload() {
    let (mut a, _t) = app("2026-10-22T08:00:00+01:00");
    let squash = a
        .index
        .instances
        .iter()
        .find(|i| i.title == "Squash" && !i.recurring)
        .cloned()
        .expect("fixture has a one-off Squash");
    let mut moved = squash.clone();
    moved.key = Some("OQTS".into());
    a.patches.push(kairos_tui::app::LocalPatch {
        uid: squash.uid.clone(),
        inst: Some(moved),
        made: chrono::Utc::now(),
        until: chrono::Utc::now() + chrono::Duration::seconds(90),
        answered: None,
        action: None,
    });
    // A reload that still has the old copy (the local copy not caught up yet).
    let stale = a.index.clone();
    a.set_index(stale.clone());
    let key_of = |a: &App| {
        let v: Vec<_> = a.index.instances.iter().filter(|i| i.uid == squash.uid).collect();
        assert_eq!(v.len(), 1);
        v[0].key.clone()
    };
    assert_eq!(key_of(&a).as_deref(), Some("OQTS"));
    // kairosd's index, requested before the change was made, can't show it either…
    a.set_server_index(stale.clone(), chrono::Utc::now() - chrono::Duration::seconds(5));
    assert_eq!(key_of(&a).as_deref(), Some("OQTS"));
    // …nor can one requested after it but before kairosd answered the write (spec T: this
    // put a held move back where it was, then forward again)…
    a.set_server_index(stale.clone(), chrono::Utc::now() + chrono::Duration::seconds(1));
    assert_eq!(key_of(&a).as_deref(), Some("OQTS"));
    // …one requested after the answer is the truth (here: the change didn't happen).
    let answered = chrono::Utc::now();
    a.patches[0].answered = Some(answered);
    a.set_server_index(stale, answered + chrono::Duration::seconds(1));
    assert_eq!(key_of(&a), squash.key);
    assert!(a.patches.is_empty());
}

#[test]
fn selected_timed_deadline_is_a_red_block() {
    use ratatui::{Terminal, backend::TestBackend};
    let (mut a, _t) = app("2026-10-21T08:00:00+01:00");
    a.key(Key::Tab);
    a.key(Key::Right);
    a.key(Key::Right);
    let red = kairos_tui::ui::selected_style(kairos_tui::ui::c("red")).bg.unwrap();
    // Background of the cell holding the timed deadline's ⚑, if drawn.
    let flag_bg = |a: &App| {
        let mut term = Terminal::new(TestBackend::new(100, 30)).unwrap();
        term.draw(|f| kairos_tui::ui::draw(f, a)).unwrap();
        let buf = term.backend().buffer().clone();
        (0..30u16)
            .flat_map(|y| (0..100u16).map(move |x| (x, y)))
            .find(|&(x, y)| buf[(x, y)].symbol() == "⚑" && buf[(x + 2, y)].symbol() == "1")
            .map(|p| buf[p].bg)
    };
    let idx = a
        .day_clusters(a.cursor)
        .iter()
        .position(|c| c.primary.title.contains("B4 sheet"))
        .expect("B4 deadline on the day");
    a.sel = usize::from(idx == 0); // something else selected
    assert_ne!(flag_bg(&a), Some(red), "unselected deadline is a line, not a block");
    a.sel = idx;
    assert_eq!(flag_bg(&a), Some(red), "selected deadline is a red block");
    let s = render_to_string(&a, 100, 30);
    assert!(s.contains("⚑ 17:00 B4 sheet") && !s.contains("B4 sheet ━"), "{s}");
}

#[test]
fn deadline_over_a_selected_event_stays_unhighlighted() {
    use ratatui::{Terminal, backend::TestBackend};
    // An event 16:30–17:30 under the 17:00 B4 deadline (the 2026-10-12 bug:
    // selecting the event painted the deadline line blue too).
    let t = tempfile::tempdir().unwrap();
    let cfg = setup(t.path());
    let ics = fixture("deadline_and_block.ics");
    let head = &ics[..ics.find("BEGIN:VEVENT").unwrap()];
    fs::write(
        t.path().join("vdir/p1/under.ics"),
        format!(
            "{head}BEGIN:VEVENT\r\nUID:under@kairos.test\r\nDTSTAMP:20261001T000000Z\r\n\
             DTSTART;TZID=Europe/London:20261023T163000\r\nDTEND;TZID=Europe/London:20261023T173000\r\n\
             SUMMARY:Under\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n"
        ),
    )
    .unwrap();
    let mut a = load(cfg, &t.path().join("config.toml"), now("2026-10-21T08:00:00+01:00")).unwrap();
    a.key(Key::Tab);
    a.key(Key::Right);
    a.key(Key::Right);
    a.sel = a
        .day_clusters(a.cursor)
        .iter()
        .position(|c| c.primary.title == "Under")
        .expect("Under on the day");
    let mut term = Terminal::new(TestBackend::new(100, 30)).unwrap();
    term.draw(|f| kairos_tui::ui::draw(f, &a)).unwrap();
    let buf = term.backend().buffer();
    let flag = (0..30u16)
        .flat_map(|y| (0..100u16).map(move |x| (x, y)))
        .find(|&(x, y)| buf[(x, y)].symbol() == "⚑" && buf[(x + 2, y)].symbol() == "1")
        .expect("timed deadline drawn");
    assert_ne!(
        buf[flag].bg,
        kairos_tui::ui::selected_style(kairos_tui::ui::c("lavender"))
            .bg
            .unwrap(),
        "deadline took the selection's highlight"
    );
    // The selected event itself is highlighted in its own colour (Personal: lavender).
    let under = (0..30u16)
        .flat_map(|y| (0..100u16).map(move |x| (x, y)))
        .find(|&(x, y)| buf[(x, y)].symbol() == "U" && buf[(x + 1, y)].symbol() == "n")
        .expect("event drawn");
    assert_eq!(
        Some(buf[under].bg),
        kairos_tui::ui::selected_style(kairos_tui::ui::c("lavender")).bg
    );
}

#[test]
fn selected_work_block_highlights_its_deadline() {
    use ratatui::{Terminal, backend::TestBackend};
    // Week view: the B4 block (Wed 21 09:00) and its ⚑ deadline (Fri 23 17:00) are both visible.
    let (mut a, _t) = app("2026-10-21T08:00:00+01:00");
    let flag_bg = |a: &App| {
        let mut term = Terminal::new(TestBackend::new(160, 40)).unwrap();
        term.draw(|f| kairos_tui::ui::draw(f, a)).unwrap();
        let buf = term.backend().buffer().clone();
        let flag = (0..40u16)
            .flat_map(|y| (0..160u16).map(move |x| (x, y)))
            .find(|&(x, y)| buf[(x, y)].symbol() == "⚑" && buf[(x + 2, y)].symbol() == "1")
            .expect("timed deadline drawn");
        buf[flag].bg
    };
    let red = kairos_tui::ui::linked_style(kairos_tui::ui::c("red")).bg.unwrap();
    let block = a
        .day_clusters(a.cursor)
        .iter()
        .position(|c| c.primary.meta.task_id.as_deref() == Some("task-b4"))
        .expect("B4 block on Wed");
    a.sel = usize::from(block == 0);
    assert_ne!(flag_bg(&a), red, "nothing linked selected");
    a.sel = block;
    assert_eq!(flag_bg(&a), red, "the block's deadline lights up");
}

#[test]
fn selected_deadline_highlights_its_work_blocks() {
    use ratatui::{Terminal, backend::TestBackend};
    // Week view: select the ⚑ B4 deadline (Fri 23); its block (Wed 21 09:00) turns blue.
    let (mut a, _t) = app("2026-10-21T08:00:00+01:00");
    let block_bg = |a: &App| {
        let mut term = Terminal::new(TestBackend::new(160, 40)).unwrap();
        term.draw(|f| kairos_tui::ui::draw(f, a)).unwrap();
        let buf = term.backend().buffer().clone();
        // The block: "┆󰄱 B4 sheet" (dashed edge: a scheduler slot; the box: work to do).
        let at = (0..40u16)
            .flat_map(|y| (0..158u16).map(move |x| (x, y)))
            .find(|&(x, y)| {
                buf[(x, y)].symbol() == "┆" && buf[(x + 1, y)].symbol() == "󰄱" && buf[(x + 3, y)].symbol() == "B"
            })
            .expect("B4 block drawn");
        buf[(at.0 + 1, at.1)].bg
    };
    let blue = kairos_tui::ui::linked_style(kairos_tui::ui::c("lavender")).bg.unwrap(); // linked: a tint of its own colour
    // Off Wednesday (where the block itself would be selected) and off the deadline.
    a.key(Key::Right);
    assert_ne!(block_bg(&a), blue);
    a.key(Key::Right);
    a.sel = a
        .day_clusters(a.cursor)
        .iter()
        .position(|c| c.primary.title.contains("B4 sheet"))
        .expect("B4 deadline on Fri");
    assert_eq!(block_bg(&a), blue, "the deadline's work block lights up");
}

#[test]
fn an_old_project_sessions_diamond_is_not_drawn() {
    let (a, _t) = app("2026-10-21T08:00:00+01:00");
    let mut i = a
        .index
        .instances
        .iter()
        .find(|i| i.meta.kind == kairos_core::model::EventKind::Event)
        .unwrap()
        .clone();
    i.title = "◆ locus".into();
    assert_eq!(kairos_tui::ui::label(&a, &i), "locus");
}

#[test]
fn squeezed_work_blocks_carry_a_warning() {
    let (mut a, _t) = app("2026-10-21T08:00:00+01:00");
    a.key(Key::Tab);
    a.squeezed = vec![(
        "task-b4".into(),
        now("2026-10-21T09:00:00+01:00"),
        vec!["into a short gap".into()],
    )];
    a.sel = a
        .day_clusters(a.cursor)
        .iter()
        .position(|c| c.primary.meta.task_id.as_deref() == Some("task-b4"))
        .unwrap();
    let s = render_to_string(&a, 160, 30);
    assert!(s.contains("┆󰄱 ⚠ B4 sheet"), "{s}");
    assert!(s.contains("⚠ squeezed into a short gap"), "{s}");
}

#[test]
fn a_task_edited_from_locus_opens_kairos_s_form() {
    use kairos_tui::app::Mode;
    let (mut a, _t) = app("2026-10-19T08:00:00+01:00");
    let mut t = Task::new(
        "Purchase furniture",
        "Personal",
        60,
        Author::Alec,
        now("2026-10-12T08:00:00Z"),
    );
    t.id = "t-1".into();
    t.due = Some(Due::At(now("2026-10-12T22:59:00Z")));
    let mut done = Task::new(
        "Populate calendar",
        "Personal",
        30,
        Author::Alec,
        now("2026-10-12T08:00:00Z"),
    );
    done.id = "t-0".into();
    done.status = kairos_core::task::TaskStatus::Done;
    done.remaining_min = 0;
    done.updated_at = now("2026-10-12T21:46:00Z");
    a.tasks = vec![t];
    a.done_tasks = vec![done];
    // locus's Tasks page asks for its edit form ("edit-task t-1"); clearing Due means no due date.
    a.open_edit_task("t-1");
    let Mode::Form(f) = &a.mode else { panic!("no form") };
    assert_eq!(f.get("Due"), "2026-10-12 23:59");
    assert_eq!(f.get("Left"), "1h");
    for _ in 0..3 {
        a.key(Key::Tab); // Title → For → Left → Due
    }
    for _ in 0..16 {
        a.key(Key::Backspace);
    }
    let Mode::Form(f) = &a.mode else { panic!("no form") };
    assert_eq!(f.get("Due"), "");
    assert!(a.form_preview(f).unwrap().contains("no due date"));
}

#[test]
fn work_block_edges_say_who_controls_them_and_boxes_say_their_state() {
    let (mut a, _t) = app("2026-10-21T08:00:00+01:00");
    a.key(Key::Tab);
    let s = render_to_string(&a, 100, 30);
    assert!(s.contains("┆󰄱 B4 sheet"), "kairos's slot: thin dashed, to do\n{s}");
    // Alec placed it (moved by hand / started now): heavy dashed, stays put.
    for i in a
        .index
        .instances
        .iter_mut()
        .filter(|i| i.meta.task_id.as_deref() == Some("task-b4"))
    {
        i.meta.pinned = true;
    }
    let s = render_to_string(&a, 100, 30);
    assert!(s.contains("╏󰄱 B4 sheet"), "{s}");
    // Once it's over it's history: solid; a waiting box until checked in…
    a.now = now("2026-10-21T11:00:00+01:00");
    let s = render_to_string(&a, 100, 30);
    assert!(s.contains("▌󰡖 B4 sheet"), "{s}");
    // …and ✓ once it is.
    for i in a
        .index
        .instances
        .iter_mut()
        .filter(|i| i.meta.kind == kairos_core::model::EventKind::TaskBlock)
    {
        i.title = "✓ B4 sheet".into();
    }
    let s = render_to_string(&a, 100, 30);
    assert!(s.contains("▌󰄵 B4 sheet") && !s.contains("󰄱 ✓"), "{s}");
}

#[test]
fn a_finished_tasks_flag_stays_ticked_and_takes_more_time() {
    use kairos_tui::app::{Mode, PromptKind};
    // 2026-11-13: a ⚑ no longer vanishes when its task is done; `a` on any ⚑ asks for more time.
    let (mut a, _t) = app("2026-10-21T08:00:00+01:00");
    let mut t = Task::new("B4 sheet", "Personal", 240, Author::Claude, now("2026-10-12T08:00:00Z"));
    t.id = "task-b4".into();
    t.due = Some(Due::At(now("2026-10-23T16:00:00Z")));
    t.status = kairos_core::task::TaskStatus::Done;
    a.tasks = vec![];
    a.done_tasks = vec![t];
    a.key(Key::Tab);
    a.key(Key::Right);
    a.key(Key::Right);
    let s = render_to_string(&a, 100, 30);
    assert!(s.contains("✓ 17:00 B4 sheet"), "ticked, not gone:\n{s}");
    assert!(!s.contains("⚑ 17:00 B4 sheet"), "{s}");
    a.sel = a
        .day_clusters(a.cursor)
        .iter()
        .position(|c| c.primary.title.contains("B4 sheet"))
        .expect("the flag");
    assert_eq!(a.key_hints(), "a more time · m move · x remove ⚑");
    a.key(Key::Char('a'));
    assert!(matches!(&a.mode, Mode::Prompt(PromptKind::MoreTime { task_id, .. }, _) if task_id == "task-b4"));
    // 2026-11-26: given a time as well, `a` places the block there ("3 h of B2 left, no block
    // tomorrow"); one key, not a second one for the same thing.
    // "when length" parses (no kairosd here, so it stops at the write).
    for c in "tomorrow 9:00 2h".chars() {
        a.key(Key::Char(c));
    }
    a.key(Key::Enter);
    let msg = a.message.clone().map(|m| m.0).unwrap_or_default();
    assert!(!msg.contains("e.g."), "{msg}");
    assert!(matches!(a.mode, Mode::Normal), "{:?}", a.mode);
    // Neither a length nor a time: it says so and keeps the prompt open.
    a.key(Key::Char('a'));
    for c in "soonish".chars() {
        a.key(Key::Char(c));
    }
    a.key(Key::Enter);
    assert!(
        matches!(a.mode, Mode::Prompt(PromptKind::MoreTime { .. }, _)),
        "{:?}",
        a.mode
    );
    assert!(a.message.clone().is_some_and(|m| m.0.contains("tomorrow 9:00 2h")));
}

#[test]
fn a_flag_due_as_an_event_starts_sits_above_its_title() {
    // 2026-11-13: prep due when its meeting starts drew over the meeting's first line.
    let (mut a, _t) = app("2026-10-20T08:00:00+01:00");
    let mut t = Task::new("Lecture prep", "Studies", 60, Author::Alec, now("2026-10-12T08:00:00Z"));
    t.id = "task-prep".into();
    t.due = Some(Due::At(now("2026-10-20T10:00:00+01:00")));
    a.tasks = vec![t];
    a.key(Key::Tab); // day view, Tue 20: B4 Lecture 10:00
    let s = render_to_string(&a, 100, 40);
    let lines: Vec<&str> = s.lines().collect();
    let ev = lines.iter().position(|l| l.contains("B4 Lecture")).expect(&s);
    assert!(
        lines[ev - 1].contains("⚑ 10:00 Lecture prep"),
        "the flag on the row above:\n{s}"
    );
}

#[test]
fn keys_do_what_the_hints_say_for_each_kind_of_item() {
    use kairos_tui::app::{Confirm, Mode, PromptKind, View};
    let (mut a, _t) = app("2026-10-21T08:00:00+01:00");
    // The B4 task is open (so its ⚑ can edit it).
    let mut t = Task::new("B4 sheet", "Personal", 240, Author::Claude, now("2026-10-12T08:00:00Z"));
    t.id = "task-b4".into();
    t.due = Some(Due::At(now("2026-10-23T16:00:00Z")));
    a.tasks = vec![t];
    let pick = |a: &mut App, pred: &dyn Fn(&kairos_core::model::Instance) -> bool| {
        a.sel = a.day_clusters(a.cursor).iter().position(|c| pred(&c.primary)).unwrap();
    };
    // Work block (Wed 21): hints, and x = skip (L4: x removes, d is done).
    pick(&mut a, &|i| i.meta.kind == kairos_core::model::EventKind::TaskBlock);
    assert_eq!(a.key_hints(), "s start · ⌥↑↓ length · e edit · d done · x skip");
    a.key(Key::Char('x'));
    assert!(matches!(a.mode, Mode::Confirm(Confirm::Skip)));
    a.key(Key::Char('n')); // cancel
    // Its ⚑ (Fri 23): e opens the task's form at Due; m moves the due date; x drops the task
    // with all its planned time.
    a.key(Key::Right);
    a.key(Key::Right);
    pick(&mut a, &|i| i.title.contains("B4 sheet"));
    assert_eq!(
        a.key_hints(),
        "d done · a more time · e edit · m move · s start · x drop"
    );
    a.key(Key::Char('e'));
    let Mode::Form(f) = &a.mode else { panic!("no form") };
    assert_eq!(f.title(), "edit task");
    assert_eq!(f.fields[f.focus].label, "Due");
    a.key(Key::Esc);
    a.key(Key::Char('m'));
    assert!(matches!(&a.mode, Mode::Prompt(PromptKind::MoveDeadline { task_id }, _) if task_id == "task-b4"));
    a.key(Key::Esc);
    a.key(Key::Char('x'));
    assert!(matches!(&a.mode, Mode::Confirm(Confirm::DropTask(id)) if id == "task-b4"));
    a.key(Key::Char('n'));
    // +: event or task?
    a.key(Key::Char('+'));
    assert!(matches!(a.mode, Mode::AddChoice));
    a.key(Key::Char('t'));
    let Mode::Form(f) = &a.mode else { panic!("no form") };
    assert_eq!(f.title(), "new task");
    a.key(Key::Esc);
    // Tab: week → day → month → agenda → week; Shift-Tab back.
    a.view = View::Week;
    a.key(Key::Tab);
    assert_eq!(a.view, View::Day);
    a.key(Key::Tab);
    assert_eq!(a.view, View::Month);
    a.key(Key::Tab);
    assert_eq!(a.view, View::Agenda);
    a.key(Key::Tab);
    assert_eq!(a.view, View::Week);
    a.key(Key::BackTab);
    assert_eq!(a.view, View::Agenda);
    // g is no key here (13 Nov: "go to" went from the calendar); the agenda is on ⇥.
    a.view = View::Week;
    a.key(Key::Char('g'));
    assert_eq!(a.view, View::Week);
    // A T P L ask for Home's screens; outside the window they only say where.
    for (c, screen) in [('A', "approve"), ('T', "tasks"), ('P', "projects"), ('L', "autolog")] {
        a.key(Key::Char(c));
        assert_eq!(
            a.message.as_ref().map(|m| m.0.clone()),
            Some(format!("would open {screen} in the home window")),
            "{c}"
        );
    }
}

#[test]
fn month_view_cycles_in_with_tab() {
    use kairos_tui::app::View;
    let (mut a, _t) = app("2026-10-21T08:00:00+01:00");
    a.key(Key::Tab);
    a.key(Key::Tab);
    assert_eq!(a.view, View::Month);
    let s = render_to_string(&a, 120, 34);
    assert!(s.contains("October 2026"), "{s}");
    assert!(
        s.contains("┆09:00 󰄱 B4 sh"),
        "work blocks keep their dashed mark and box:\n{s}"
    );
    insta::assert_snapshot!(s);
    // The arrows work as elsewhere; Tab goes on to the agenda, then back to the week.
    a.key(Key::Right);
    assert_eq!(a.cursor.to_string(), "2026-10-22");
    a.key(Key::Tab);
    assert_eq!(a.view, View::Agenda);
    a.key(Key::Tab);
    assert_eq!(a.view, View::Week);
}

#[test]
fn work_blocks_are_italic_and_say_where_their_task_stands() {
    use ratatui::{Terminal, backend::TestBackend, style::Modifier};
    let (mut a, _t) = app("2026-10-21T08:00:00+01:00");
    a.key(Key::Tab); // day view
    let mut t = Task::new("B4 sheet", "Personal", 240, Author::Claude, now("2026-10-12T08:00:00Z"));
    t.id = "task-b4".into();
    t.remaining_min = 150;
    a.tasks = vec![t];
    a.sel = a
        .day_clusters(a.cursor)
        .iter()
        .position(|c| c.primary.meta.task_id.as_deref() == Some("task-b4"))
        .unwrap();
    let s = render_to_string(&a, 150, 30);
    // A future block: where the task will stand when it starts.
    assert!(
        s.contains("task: 1h30/4h done by then · 1h left after · no due date"),
        "{s}"
    );
    // With another of its blocks earlier (1 h), that counts too.
    let mut earlier = a
        .index
        .instances
        .iter()
        .find(|i| {
            i.meta.task_id.as_deref() == Some("task-b4") && i.meta.kind == kairos_core::model::EventKind::TaskBlock
        })
        .unwrap()
        .clone();
    earlier.uid = "earlier".into();
    earlier.span = kairos_core::model::Span::Timed {
        start: now("2026-10-20T19:00:00+01:00"),
        end: now("2026-10-20T20:00:00+01:00"),
    };
    a.index.instances.push(earlier);
    let s = render_to_string(&a, 150, 30);
    assert!(
        s.contains("task: 2h30/4h done by then · done after this · no due date"),
        "{s}"
    );
    a.sel = usize::from(a.sel == 0); // something else selected, so the block isn't highlighted
    let mut term = Terminal::new(TestBackend::new(130, 30)).unwrap();
    term.draw(|f| kairos_tui::ui::draw(f, &a)).unwrap();
    let buf = term.backend().buffer().clone();
    let at = (0..30u16)
        .flat_map(|y| (0..129u16).map(move |x| (x, y)))
        .find(|&(x, y)| buf[(x, y)].symbol() == "┆" && buf[(x + 1, y)].symbol() == "󰄱")
        .unwrap();
    assert!(buf[(at.0 + 1, at.1)].modifier.contains(Modifier::ITALIC));
}

#[test]
fn off_grid_starts_get_a_minutes_tag_not_a_time_in_the_title() {
    let (mut a, _t) = app("2026-10-21T07:00:00+01:00");
    a.key(Key::Tab); // day view (half-hour rows)
    // Move the B4 block to 09:15 (between rows) and the lecture-free day stays.
    for i in a
        .index
        .instances
        .iter_mut()
        .filter(|i| i.meta.task_id.as_deref() == Some("task-b4"))
    {
        if let kairos_core::model::Span::Timed { start, end } = &mut i.span {
            *start += chrono::Duration::minutes(15);
            *end += chrono::Duration::minutes(15);
        }
    }
    let s = render_to_string(&a, 100, 40);
    let line = s.lines().find(|l| l.contains("B4 sheet") && l.contains('┆')).unwrap();
    assert!(
        line.contains("󰄱 B4 sheet") && line.trim_end().trim_end_matches('│').trim_end().ends_with(":15"),
        "{line}"
    );
    assert!(!s.contains("09:15 󰄱"), "no time in front of the title:\n{s}");
}

#[test]
fn past_blocks_wait_for_a_check_in_right_on_the_calendar() {
    use kairos_tui::app::{Mode, PromptKind};
    let (mut a, _t) = app("2026-10-21T11:00:00+01:00"); // after the 09:00–10:30 block
    a.key(Key::Tab);
    a.sel = a
        .day_clusters(a.cursor)
        .iter()
        .position(|c| c.primary.meta.task_id.as_deref() == Some("task-b4"))
        .unwrap();
    // Waiting box (not a tick yet), and the check-in keys as hints.
    let s = render_to_string(&a, 130, 30);
    assert!(
        s.contains(&format!("▌{} B4 sheet", kairos_core::build::WAITING_ICON)),
        "{s}"
    );
    assert_eq!(a.key_hints(), "y done · ⌥↑↓ length · n missed · d task done");
    // No more c (partly) or l (took longer; l is → now): ⌥↑↓ makes the block what happened, then y.
    a.key(Key::Char('c'));
    assert!(matches!(a.mode, Mode::Normal));
    // W logs work on its task.
    a.key(Key::Char('W'));
    assert!(matches!(&a.mode, Mode::Prompt(PromptKind::LogWork { task_id, .. }, _) if task_id == "task-b4"));
    a.key(Key::Esc);
    // The status bar nudges when something waits.
    a.checkins = vec![kairos_core::api::CheckinItem {
        block_uid: "x".into(),
        task_id: "task-b4".into(),
        title: "B4 sheet".into(),
        start: now("2026-10-21T09:00:00+01:00"),
        end: now("2026-10-21T10:30:00+01:00"),
        planned_min: 90,
        outcome: None,
        ask_remaining: false,
        remaining_min: 90,
    }];
    a.message = None;
    let s = render_to_string(&a, 130, 30);
    assert!(s.contains("1 to check in · C"), "{s}");
}

#[test]
fn a_title_cut_short_by_a_tag_ends_in_an_ellipsis() {
    // One row, "☐ Populate Calendar" beside ":15": the cut is marked.
    let lines = kairos_tui::ui::wrap_first_narrow("󰄱 Populate Calendar", 12, 16, 1);
    assert_eq!(lines.len(), 1);
    assert!(lines[0].ends_with('…'), "{lines:?}");
    // With a second row it wraps instead.
    let lines = kairos_tui::ui::wrap_first_narrow("󰄱 Populate Calendar", 12, 16, 2);
    assert_eq!(lines, ["󰄱 Populate", "Calendar"]);
}

#[test]
fn every_hour_is_the_same_height_and_the_day_scrolls() {
    // Spec K6: two rows an hour on any screen; a day that does not fit scrolls rather than
    // squashing, ↑/↓ past the first or last item moving it an hour.
    let (mut a, _t) = app("2026-10-21T08:00:00+01:00");
    a.key(Key::Tab); // day view
    let short = render_to_string(&a, 100, 24);
    let rows_per_hour = |s: &str| {
        let hours: Vec<usize> = s
            .lines()
            .enumerate()
            .filter(|(_, l)| l.strip_prefix('│').is_some_and(|r| r.get(2..5) == Some(":00")))
            .map(|(i, _)| i)
            .collect();
        hours.windows(2).map(|w| w[1] - w[0]).min().unwrap_or(0)
    };
    assert!(rows_per_hour(&short) >= 2, "{short}");
    let (h0, h1, e0, e1) = a.grid.get();
    assert!(
        h0 > e0 || h1 < e1,
        "a short window shows part of the day: {:?}",
        a.grid.get()
    );
    // Past the last item, ↓ scrolls an hour later.
    let n = a.day_clusters(a.cursor).len();
    for _ in 0..n + 1 {
        a.key(Key::Down);
    }
    render_to_string(&a, 100, 24);
    assert!(a.grid.get().0 > h0 || h1 == e1, "{:?} -> {:?}", (h0, h1), a.grid.get());
    // A tall screen shows more hours, not taller ones.
    let tall = render_to_string(&a, 100, 60);
    assert_eq!(rows_per_hour(&tall), rows_per_hour(&short), "{tall}");
}

#[test]
fn a_tasks_due_date_is_drawn_as_a_flag_on_its_day() {
    // Spec K5: the date is the task's attribute, not an event on any calendar.
    let (mut a, _t) = app("2026-10-19T08:00:00+01:00");
    let mut t = kairos_core::task::Task::new(
        "B15 sheet 3",
        "Studies",
        300,
        kairos_core::model::Author::Alec,
        now("2026-10-19T08:00:00+01:00"),
    );
    t.due = Some(kairos_core::task::Due::At(now("2026-10-23T12:00:00+01:00")));
    a.tasks.push(t.clone());
    let s = render_to_string(&a, 140, 34);
    assert!(s.contains("▌⚑ 12:00 B15 she"), "{s}");
    let fri = chrono::NaiveDate::from_ymd_opt(2026, 10, 23).unwrap();
    let mark = a
        .day_clusters(fri)
        .into_iter()
        .find(|c| c.primary.title.contains("B15 sheet 3"))
        .unwrap();
    assert_eq!(mark.primary.meta.task_id.as_deref(), Some(t.id.as_str()));
}

#[test]
fn worked_time_is_a_faint_bar_not_an_event() {
    let (mut a, _t) = app("2026-10-21T18:00:00+01:00");
    a.key(Key::Tab); // day view
    let mut idx = a.index.clone();
    idx.instances.push(kairos_core::model::Instance {
        uid: "worked-locus-1".into(),
        recurrence_id: None,
        source: "worked".into(),
        overlay: kairos_core::config::Overlay::Personal,
        key: Some("Careers".into()),
        title: "locus".into(),
        location: None,
        description: None,
        span: kairos_core::model::Span::Timed {
            start: now("2026-10-21T14:00:00+01:00"),
            end: now("2026-10-21T16:00:00+01:00"),
        },
        recurring: false,
        transparent: true,
        tentative: false,
        meta: kairos_core::model::Meta {
            kind: kairos_core::model::EventKind::Worked,
            ..Default::default()
        },
        href: None,
        alarms: Vec::new(),
    });
    a.set_index(idx);
    assert!(
        a.day_clusters(a.cursor)
            .iter()
            .all(|c| c.primary.uid != "worked-locus-1"),
        "not selectable"
    );
    let s = render_to_string(&a, 100, 40);
    assert!(s.contains("worked · locus"), "{s}");
    assert!(s.matches('│').count() >= 3, "{s}");
}

#[test]
fn a_linked_item_says_where_it_opens_and_locus_can_open_a_day() {
    // Spec K8. A test app has no links (`App::links`), so ⏎ only says where it would open.
    let (mut a, _t) = app("2026-10-19T08:00:00+01:00");
    let mut idx = a.index.clone();
    let monday = now("2026-10-19T00:00:00+01:00");
    let squash = idx
        .instances
        .iter_mut()
        .find(|i| i.title.contains("Squash") && i.span.bounds(chrono_tz::UTC).0 >= monday)
        .unwrap();
    squash.meta.locus = Some("millennium".into());
    let (uid, day) = (squash.uid.clone(), squash.start(a.tz).with_timezone(&a.tz).date_naive());
    a.set_index(idx);
    // Locus asks for that day and event: the day view opens with it selected.
    a.open_day(day, Some(&uid));
    assert_eq!(a.view, kairos_tui::app::View::Day);
    assert_eq!(a.selected().unwrap().primary.uid, uid);
    let s = render_to_string(&a, 120, 30);
    assert!(s.contains("→ millennium"), "{s}");
    // ⏎ shows the details (they were on v, which marks several now: C4); ⏎ again opens it in
    // locus.
    a.key(Key::Enter);
    assert!(a.expanded);
    a.key(Key::Enter);
    assert!(!a.expanded);
    assert_eq!(
        a.message.as_ref().map(|m| m.0.as_str()),
        Some("would open millennium in locus")
    );
}

#[test]
fn adding_asks_what_it_is_for_and_l_links_afterwards() {
    // ADR-009 / spec E1: For, by type-ahead over the registry and Personal's streams, in place of
    // a calendar and a type; how it is planned follows from the estimate.
    use kairos_tui::app::Mode;
    let (mut a, _t) = app("2026-10-19T08:00:00+01:00");
    assert!(a.fors.iter().any(|o| o.id == "b15"), "the registry's items are offered");
    a.key(Key::Char('+'));
    a.key(Key::Char('t'));
    for c in "B15 sheet 4".chars() {
        a.key(Key::Char(c));
    }
    a.key(Key::Tab);
    for c in "b15".chars() {
        a.key(Key::Char(c));
    }
    let s = render_to_string(&a, 120, 34);
    assert!(s.contains("● B15 Control Systems"), "the matches as you type:\n{s}");
    let Mode::Form(f) = &a.mode else { panic!("no form") };
    let p = a.form_preview(f).unwrap();
    assert!(
        p.contains("5h in 2–3 h blocks") && p.contains("for B15 Control Systems"),
        "{p}"
    );
    assert!(!f.fields.iter().any(|x| x.label == "Type" || x.label == "Calendar"));
    // An errand needs nothing but its name.
    a.key(Key::Esc);
    a.key(Key::Char('+'));
    a.key(Key::Char('t'));
    for c in "laundry".chars() {
        a.key(Key::Char(c));
    }
    a.key(Key::Tab);
    for c in "err".chars() {
        a.key(Key::Char(c));
    }
    let Mode::Form(f) = &a.mode else { panic!("no form") };
    assert!(
        a.form_preview(f).unwrap().starts_with("20m in one go"),
        "{:?}",
        a.form_preview(f)
    );
    a.key(Key::Esc);
    // e on an event: its form, whose For links it afterwards (L folded into e, cleanup C4: Tab
    // reaches every field).
    a.key(Key::Esc);
    a.sel = a
        .day_clusters(a.cursor)
        .iter()
        .position(|c| {
            c.primary.overlay == kairos_core::config::Overlay::Personal
                && c.primary.meta.kind == kairos_core::model::EventKind::Event
                && !c.primary.recurring
        })
        .expect("one of your own events");
    a.key(Key::Char('e'));
    let Mode::Form(f) = &a.mode else {
        panic!("e opens the form")
    };
    assert_eq!(f.title(), "edit event");
    while matches!(&a.mode, Mode::Form(f) if f.fields[f.focus].label != "For") {
        a.key(Key::Tab);
    }
    for c in "b15".chars() {
        a.key(Key::Char(c));
    }
    a.key(Key::Enter);
    assert!(
        !matches!(a.mode, Mode::Form(_)),
        "Enter closes the form: {:?}",
        a.message
    );
    assert!(
        !a.message.as_ref().is_some_and(|(m, _)| m.contains("Title")),
        "{:?}",
        a.message
    );
}

#[test]
fn shift_arrows_nudge_the_selected_item() {
    // Spec E3: Shift-↑/↓ 30 minutes, Shift-←/→ a day; weeks with [ ].
    let (mut a, _t) = app("2026-10-19T08:00:00+01:00");
    a.key(Key::Tab); // day view, Mon 19
    let sel = a
        .day_clusters(a.cursor)
        .into_iter()
        .position(|c| c.primary.title.contains("Squash"))
        .unwrap();
    a.sel = sel;
    let (i, start, day) = a.nudge_target(30).unwrap().unwrap();
    assert_eq!(start - i.span.bounds(a.tz).0, chrono::Duration::minutes(30));
    assert_eq!(day, a.cursor);
    let (_, start, day) = a.nudge_target(24 * 60).unwrap().unwrap();
    assert_eq!(day, a.cursor.succ_opt().unwrap());
    assert_eq!(start.with_timezone(&a.tz).format("%H:%M").to_string(), "19:00");
    // Without kairosd the key says so and changes nothing.
    a.key(Key::ShiftDown);
    assert!(a.message.as_ref().is_some_and(|m| m.0.contains("kairosd")));
    // [ ] move a week.
    let c = a.cursor;
    a.key(Key::Char(']'));
    assert_eq!(a.cursor, c + chrono::Duration::days(7));
}

#[test]
fn a_due_date_shows_at_its_time_or_at_the_top_without_one() {
    // Spec E5: a flag on the day at its time; with no time, at the top with the all-day items.
    let (mut a, _t) = app("2026-10-19T08:00:00+01:00");
    let mk = |title: &str, due: kairos_core::task::Due| {
        let mut t = kairos_core::task::Task::new(
            title,
            "Personal",
            60,
            kairos_core::model::Author::Alec,
            now("2026-10-19T08:00:00+01:00"),
        );
        t.due = Some(due);
        t
    };
    a.tasks.push(mk(
        "Apps close",
        kairos_core::task::Due::Date(chrono::NaiveDate::from_ymd_opt(2026, 10, 21).unwrap()),
    ));
    a.tasks.push(mk(
        "Report in",
        kairos_core::task::Due::At(now("2026-10-21T15:00:00+01:00")),
    ));
    a.key(Key::Right);
    a.key(Key::Right);
    a.key(Key::Tab); // Wed 21, day view
    let s = render_to_string(&a, 100, 40);
    let lines: Vec<&str> = s.lines().collect();
    let rule = lines
        .iter()
        .position(|l| l.starts_with("│────"))
        .unwrap_or_else(|| panic!("{s}"));
    let top = lines
        .iter()
        .position(|l| l.contains("Apps close"))
        .unwrap_or_else(|| panic!("{s}"));
    let timed = lines
        .iter()
        .position(|l| l.contains("Report in"))
        .unwrap_or_else(|| panic!("{s}"));
    assert!(top < rule, "no time: at the top\n{s}");
    assert!(timed > rule && lines[timed].contains("15:00"), "at its time\n{s}");
}

#[test]
fn an_items_detail_lays_out_its_area_what_it_is_for_its_task_and_who_made_it() {
    // Your call 25 Oct: the taxonomy laid out, what it is linked to, and who made it; the
    // duplicates line only when there are copies.
    let (mut a, _t) = app("2026-10-21T08:00:00+01:00");
    let mut t = Task::new("B4 sheet", "Personal", 240, Author::Claude, now("2026-10-12T08:00:00Z"));
    t.id = "task-b4".into();
    a.tasks = vec![t];
    a.key(Key::Tab); // day view
    a.sel = a
        .day_clusters(a.cursor)
        .iter()
        .position(|c| c.primary.meta.task_id.as_deref() == Some("task-b4"))
        .unwrap();
    a.key(Key::Enter);
    let s = render_to_string(&a, 120, 34);
    for want in [
        "area     ●",
        "for      Errands  e links it to something specific",
        "task     B4 sheet",
        "made by  the scheduler (kairos)",
    ] {
        assert!(s.contains(want), "{want:?} missing:\n{s}");
    }
    assert!(!s.contains("no duplicates") && !s.contains("copies"), "{s}");
}

#[test]
fn an_area_on_its_own_is_an_answer_for_what_is_general_within_it() {
    // Your call 30 Oct: general prep for the application process, a project with no thread yet,
    // study for no one course. For offers each area that has a calendar (this config: Careers)
    // as itself: that calendar, and no item.
    let (a, _t) = app("2026-10-21T08:00:00+01:00");
    let areas: Vec<String> = a
        .cfg
        .keys
        .iter()
        .filter(|k| k.area.is_none())
        .map(|k| k.name.clone())
        .collect();
    assert!(areas.contains(&"Careers".to_string()), "{areas:?}");
    for area in &areas {
        let o = a
            .fors
            .iter()
            .find(|o| o.label == format!("{area} (general)"))
            .unwrap_or_else(|| panic!("{area} (general) offered: {:?}", a.fors));
        assert_eq!((o.key.as_str(), o.locus.as_deref()), (area.as_str(), None));
    }
    let mut f = kairos_tui::form::Form::add_task(a.key_names()).with_fors(a.fors.clone());
    f.focus_on("For");
    for c in "careers".chars() {
        f.key(Key::Char(c));
    }
    assert_eq!(f.chosen_for().map(|o| o.label.as_str()), Some("Careers (general)"));
    assert_eq!(a.for_label(None, Some("Careers")), "Careers (general)");
}

/// L4: a shared key means here what it means in locus (d done, x remove, + add).
#[test]
fn shared_keys_keep_their_meaning_on_every_kind_of_item() {
    let (mut a, _t) = app("2026-10-21T11:00:00+01:00");
    let mut t = Task::new("B4 sheet", "Personal", 240, Author::Claude, now("2026-10-12T08:00:00Z"));
    t.id = "task-b4".into();
    t.due = Some(Due::At(now("2026-10-23T16:00:00Z")));
    a.tasks = vec![t];
    for _ in 0..7 {
        for sel in 0..a.day_clusters(a.cursor).len() {
            a.sel = sel;
            for (k, what) in a.key_hint_pairs() {
                assert!(locus_theme::keeps_shared_meaning(k, what), "{k} means {what:?}");
            }
        }
        a.key(Key::Right);
    }
}

#[test]
fn overlapping_work_blocks_are_all_drawn_and_the_selection_stays_put() {
    // 2026-10-27: two B14 blocks at 11:10 hid under the 11:00 one (same title, starts 10 min
    // apart: "duplicates"), and a reload moved the selection onto the next event.
    let (mut a, _t) = app("2026-10-21T08:00:00+01:00");
    a.key(Key::Tab); // day view
    let b4 = a
        .index
        .instances
        .iter()
        .find(|i| i.meta.task_id.as_deref() == Some("task-b4"))
        .unwrap()
        .clone();
    let mut twin = b4.clone();
    twin.uid = "twin@kairos".into();
    if let kairos_core::model::Span::Timed { start, .. } = &mut twin.span {
        *start += chrono::Duration::minutes(10);
    }
    let mut idx = a.index.clone();
    idx.instances.push(twin);
    a.set_index(idx);
    let clusters = a.day_clusters(a.cursor);
    let blocks: Vec<_> = clusters
        .iter()
        .filter(|c| c.primary.meta.task_id.as_deref() == Some("task-b4"))
        .collect();
    assert_eq!(blocks.len(), 2, "both drawn");
    assert!(blocks.iter().all(|c| !c.is_merged()));
    // Select the twin; a reload with an earlier item added keeps it selected.
    a.sel = clusters.iter().position(|c| c.primary.uid == "twin@kairos").unwrap();
    let mut idx = a.index.clone();
    let mut early = b4.clone();
    early.uid = "early".into();
    early.title = "Breakfast".into();
    early.meta = Default::default();
    early.span = kairos_core::model::Span::Timed {
        start: now("2026-10-21T06:00:00Z"),
        end: now("2026-10-21T06:30:00Z"),
    };
    idx.instances.insert(0, early);
    a.set_index(idx);
    assert_eq!(a.selected().unwrap().primary.uid, "twin@kairos");
    // ⌥↓ asks kairosd (none here: it says so).
    a.key(Key::AltDown);
    assert!(a.message.as_ref().is_some_and(|m| m.0.contains("kairosd")));
}

#[test]
fn moving_between_days_keeps_the_time_of_day() {
    // 2026-10-27: ←/→ selected the new day's first item (an all-day one) and the day jumped
    // to the top. Now it stays at the time: the item running then, or the nearest.
    let (mut a, _t) = app("2026-10-21T08:00:00+01:00");
    a.key(Key::Tab); // day view
    let proto = a.index.instances[0].clone();
    let ev = |uid: &str, s: &str, e: &str| {
        let mut i = proto.clone();
        i.uid = uid.into();
        i.title = uid.into();
        i.recurring = false;
        i.recurrence_id = None;
        i.meta = Default::default();
        i.span = kairos_core::model::Span::Timed {
            start: now(s),
            end: now(e),
        };
        i
    };
    let term = |d: &str| {
        let mut i = proto.clone();
        i.uid = format!("term-{d}");
        i.title = "Term".into();
        i.recurring = false;
        i.recurrence_id = None;
        i.meta = Default::default();
        let d: chrono::NaiveDate = d.parse().unwrap();
        i.span = kairos_core::model::Span::AllDay {
            start: d,
            end: d.succ_opt().unwrap(),
        };
        i
    };
    let mut idx = a.index.clone();
    idx.instances = vec![
        term("2026-12-07"),
        ev("mon-09", "2026-12-07T09:00:00Z", "2026-12-07T10:00:00Z"),
        ev("mon-14", "2026-12-07T14:00:00Z", "2026-12-07T15:00:00Z"),
        term("2026-12-08"),
        ev("tue-08", "2026-12-08T08:00:00Z", "2026-12-08T09:00:00Z"),
        ev("tue-1330", "2026-12-08T13:30:00Z", "2026-12-08T14:30:00Z"),
        ev("tue-18", "2026-12-08T18:00:00Z", "2026-12-08T19:00:00Z"),
        term("2026-12-09"),
        ev("thu-15", "2026-12-10T15:00:00Z", "2026-12-10T16:00:00Z"),
    ];
    a.set_index(idx);
    a.tasks.clear();
    a.cursor = "2026-12-07".parse().unwrap();
    let pick = |a: &mut App, uid: &str| {
        a.sel = a
            .day_clusters(a.cursor)
            .iter()
            .position(|c| c.primary.uid == uid)
            .unwrap();
    };
    let on = |a: &App| a.selected().map(|c| c.primary.uid).unwrap_or_default();
    pick(&mut a, "mon-14");
    a.key(Key::Right);
    assert_eq!(on(&a), "tue-1330", "running at 14:00");
    a.key(Key::Right);
    assert_eq!(on(&a), "term-2026-12-09", "nothing timed: the day's first");
    a.key(Key::Right);
    assert_eq!(on(&a), "thu-15", "14:00 remembered across the empty day");
    a.key(Key::Left);
    a.key(Key::Left);
    assert_eq!(on(&a), "tue-1330", "15:00: 13:30–14:30 is nearer than 18:00");
    // An all-day item selected: the next day's top.
    pick(&mut a, "term-2026-12-08");
    a.key(Key::Left);
    assert_eq!(on(&a), "term-2026-12-07");
    // ] keeps it too.
    pick(&mut a, "mon-14");
    a.key(Key::Char(']'));
    a.key(Key::Char('['));
    assert_eq!(on(&a), "mon-14");
}

#[test]
fn moving_a_flag_by_hand_unties_it_from_its_event() {
    // 2026-11-11: a prep task's ⚑ followed its meeting (`before`), so the next plan put a
    // hand-moved flag straight back. Moving it by hand is the say-so to stop following.
    let (mut a, _t) = app("2026-10-21T08:00:00+01:00");
    a.daemon = Some(kairos_store::client::Daemon::new("http://127.0.0.1:9", "t").unwrap());
    let mut t = Task::new("B4 sheet", "Personal", 240, Author::Claude, now("2026-10-12T08:00:00Z"));
    t.id = "task-b4".into();
    t.due = Some(Due::At(now("2026-10-23T16:00:00Z")));
    t.before = Some("meeting@kairos".into());
    let due0 = t.due;
    a.tasks = vec![t];
    a.key(Key::Tab);
    a.key(Key::Right);
    a.key(Key::Right);
    a.sel = a
        .day_clusters(a.cursor)
        .iter()
        .position(|c| {
            c.primary.meta.kind == kairos_core::model::EventKind::Deadline
                && c.primary.meta.task_id.as_deref() == Some("task-b4")
        })
        .expect("B4 flag on Fri");
    a.key(Key::ShiftDown);
    let t = a.tasks.iter().find(|t| t.id == "task-b4").unwrap();
    assert_eq!(t.before, None, "untied");
    assert_ne!(t.due, due0, "moved");
    assert_eq!(a.deferred.len(), 1, "one write");
}

#[test]
fn a_run_of_nudges_is_one_write_sent_when_the_keys_stop() {
    // 2026-11-03: one blocking write per key repeat queued behind the keyboard, so a held ⇧↓
    // lagged, then raced many places and froze. The run shows at once and is written once.
    let (mut a, _t) = app("2026-10-21T08:00:00+01:00");
    a.daemon = Some(kairos_store::client::Daemon::new("http://127.0.0.1:9", "t").unwrap());
    a.key(Key::Tab);
    let block = a
        .day_clusters(a.cursor)
        .iter()
        .position(|c| c.primary.meta.task_id.as_deref() == Some("task-b4"))
        .expect("B4 block on Wed");
    a.sel = block;
    let (s0, e0) = a.selected().unwrap().primary.span.bounds(a.tz);
    for _ in 0..3 {
        a.key(Key::ShiftDown);
    }
    a.key(Key::AltDown);
    assert!(a.deferred.is_empty(), "nothing sent while the keys run");
    let (s1, e1) = a.selected().unwrap().primary.span.bounds(a.tz);
    assert_eq!(s1 - s0, chrono::Duration::minutes(90), "shown at once");
    assert_eq!(e1 - e0, chrono::Duration::minutes(105));
    let h = a.held.as_ref().unwrap();
    assert_eq!(h.start.as_deref(), Some(s1.to_rfc3339().as_str()));
    assert_eq!(h.end, Some(e1));
    assert_eq!(h.orig.span.bounds(a.tz), (s0, e0), "the original kept for a refusal");
    a.key(Key::Down);
    assert!(a.held.is_none());
    assert_eq!(a.deferred.len(), 1, "one write for the run");
}

#[test]
fn a_poll_during_a_held_move_does_not_put_it_back() {
    // Spec T (3 Dec): kairosd's 3 s index, asked for while the arrows were held (or before the
    // write was answered), dropped the move: the block snapped back, then jumped forward again.
    let (mut a, _t) = app("2026-10-21T08:00:00+01:00");
    a.daemon = Some(kairos_store::client::Daemon::new("http://127.0.0.1:9", "t").unwrap());
    a.key(Key::Tab);
    a.sel = a
        .day_clusters(a.cursor)
        .iter()
        .position(|c| c.primary.meta.task_id.as_deref() == Some("task-b4"))
        .expect("B4 block on Wed");
    let stale = a.index.clone();
    let (s0, _) = a.selected().unwrap().primary.span.bounds(a.tz);
    a.key(Key::ShiftDown);
    // A poll requested after the key, answered with the old position.
    a.set_server_index(stale.clone(), chrono::Utc::now() + chrono::Duration::seconds(1));
    let (s1, _) = a.selected().unwrap().primary.span.bounds(a.tz);
    assert_eq!(s1 - s0, chrono::Duration::minutes(30), "held: stays where you put it");
    // Released and sent, not yet answered: still held on screen.
    a.release_held();
    a.set_server_index(stale, chrono::Utc::now() + chrono::Duration::seconds(2));
    let (s2, _) = a.selected().unwrap().primary.span.bounds(a.tz);
    assert_eq!(s2, s1, "sent, not answered: still where you put it");
}

#[test]
fn a_held_run_moves_only_the_item_it_started_on() {
    // Backlog 5: "my selection jumps to a different thing and I end up moving something I did
    // not want to". Whatever the list does under the keys, the run moves its own item.
    let (mut a, _t) = app("2026-10-21T08:00:00+01:00");
    a.daemon = Some(kairos_store::client::Daemon::new("http://127.0.0.1:9", "t").unwrap());
    a.key(Key::Tab);
    a.sel = a
        .day_clusters(a.cursor)
        .iter()
        .position(|c| c.primary.meta.task_id.as_deref() == Some("task-b4"))
        .expect("B4 block on Wed");
    let uid = a.selected().unwrap().primary.uid;
    a.key(Key::ShiftDown);
    // The selection slides onto another item (a reload reordered the day).
    let n = a.day_clusters(a.cursor).len();
    a.sel = (a.sel + 1) % n;
    assert_ne!(a.selected().unwrap().primary.uid, uid);
    a.key(Key::ShiftDown);
    assert_eq!(a.held.as_ref().unwrap().orig.uid, uid, "still the run's item");
    assert!(a.deferred.is_empty(), "no other item's move was sent");
}

#[test]
fn a_lost_selection_moves_nothing() {
    let (mut a, _t) = app("2026-10-21T08:00:00+01:00");
    a.daemon = Some(kairos_store::client::Daemon::new("http://127.0.0.1:9", "t").unwrap());
    a.key(Key::Tab);
    a.sel = a
        .day_clusters(a.cursor)
        .iter()
        .position(|c| c.primary.meta.task_id.as_deref() == Some("task-b4"))
        .expect("B4 block on Wed");
    let uid = a.selected().unwrap().primary.uid;
    // A replan made the block anew: its uid is gone from the index.
    let mut idx = a.index.clone();
    idx.instances.retain(|i| i.uid != uid);
    a.set_index(idx);
    assert!(a.selected().is_none(), "nothing selected, not the neighbour");
    a.key(Key::ShiftDown);
    assert!(a.held.is_none() && a.deferred.is_empty(), "nothing moved");
    assert!(a.message.as_ref().unwrap().0.contains("select it again"));
    // Any other key ends it.
    a.key(Key::Down);
    assert!(!a.sel_lost);
}

#[test]
fn a_held_move_is_written_off_the_screen_thread_and_put_back_if_refused() {
    // Spec T, T5: the move's write no longer blocks the keys; its answer comes back later.
    let (mut a, _t) = app("2026-10-21T08:00:00+01:00");
    a.daemon = Some(kairos_store::client::Daemon::new("http://127.0.0.1:9", "t").unwrap());
    let (tx, rx) = std::sync::mpsc::channel();
    a.write_worker = Some(tx);
    a.key(Key::Tab);
    a.sel = a
        .day_clusters(a.cursor)
        .iter()
        .position(|c| c.primary.meta.task_id.as_deref() == Some("task-b4"))
        .expect("B4 block on Wed");
    let (s0, _) = a.selected().unwrap().primary.span.bounds(a.tz);
    a.key(Key::ShiftDown);
    a.release_held();
    assert!(a.deferred.is_empty(), "nothing waits on the screen's thread");
    assert_eq!(a.writes_in_flight, 1);
    let w = rx.try_recv().expect("sent to the writer");
    // The writer could not reach kairosd: the move is put back, and said.
    let d = kairos_store::client::Daemon::new("http://127.0.0.1:9", "t").unwrap();
    a.held_done(kairos_tui::app::write_held(&d, w));
    assert_eq!(a.writes_in_flight, 0);
    let (s1, _) = a.selected().unwrap().primary.span.bounds(a.tz);
    assert_eq!(s1, s0, "back where it was");
    assert!(a.message.as_ref().unwrap().1, "said as an error");
}

#[test]
fn u_unpins_a_block_you_placed_and_puts_it_back_if_refused() {
    // 1 Dec 2026: a block moved by hand stays put through every plan; U hands it back to the
    // scheduler. Shown at once (the thin dashed edge of a slot kairos may move); refused, the pin
    // comes back.
    let (mut a, _t) = app("2026-10-21T08:00:00+01:00");
    a.daemon = Some(kairos_store::client::Daemon::new("http://127.0.0.1:9", "t").unwrap());
    a.key(Key::Tab);
    a.sel = a
        .day_clusters(a.cursor)
        .iter()
        .position(|c| c.primary.meta.task_id.as_deref() == Some("task-b4"))
        .expect("B4 block on Wed");
    // Not pinned: U says why and writes nothing.
    assert!(!a.key_hints().contains("U unpin"), "{}", a.key_hints());
    a.key(Key::Char('U'));
    assert!(a.deferred.is_empty());
    assert!(
        a.message.as_ref().unwrap().0.contains("the scheduler's already"),
        "{:?}",
        a.message
    );
    for i in a
        .index
        .instances
        .iter_mut()
        .filter(|i| i.meta.task_id.as_deref() == Some("task-b4"))
    {
        i.meta.pinned = true;
        i.meta.flex = false;
    }
    assert_eq!(
        a.key_hints(),
        "s start · ⌥↑↓ length · e edit · d done · x skip · U unpin"
    );
    assert!(render_to_string(&a, 100, 30).contains("╏󰄱 B4 sheet"));
    a.key(Key::Char('U'));
    let sel = a.selected().unwrap().primary;
    assert!(!sel.meta.pinned && sel.meta.flex, "shown at once");
    assert!(render_to_string(&a, 100, 30).contains("┆󰄱 B4 sheet"));
    assert_eq!(a.deferred.len(), 1, "one write");
    // kairosd unreachable: the write fails and the pin is shown again.
    a.run_deferred();
    assert!(a.selected().unwrap().primary.meta.pinned, "rolled back");
    assert!(a.message.as_ref().unwrap().1, "an error: {:?}", a.message);
}

// ------------------------------------------------------------ the one key table (C4)

/// The presses a key as the help shows it stands for (`⇧↑↓` is two).
fn presses(shown: &str) -> Vec<Vec<Key>> {
    let mut out = Vec::new();
    for tok in shown.split_whitespace() {
        let keys: Vec<Key> = match tok {
            "esc" => vec![Key::Esc],
            "^r" => vec![Key::Ctrl('r')],
            "⇧↑↓" => vec![Key::ShiftUp, Key::ShiftDown],
            "⇧←→" => vec![Key::ShiftLeft, Key::ShiftRight],
            "⌥↑↓" => vec![Key::AltUp, Key::AltDown],
            "⇥" => vec![Key::Tab],
            "⇧⇥" => vec![Key::BackTab],
            "⏎" => vec![Key::Enter],
            "←" => vec![Key::Left],
            "→" => vec![Key::Right],
            "↑" => vec![Key::Up],
            "↓" => vec![Key::Down],
            "1–9" => vec![Key::Char('3')],
            t if t.chars().count() == 1 => vec![Key::Char(t.chars().next().unwrap())],
            t => panic!("help names a key the test cannot press: {t:?}"),
        };
        out.extend(keys.into_iter().map(|k| vec![k]));
    }
    out
}

/// Everything a key can visibly change.
fn state(a: &App) -> String {
    format!(
        "{:?}",
        (
            a.view,
            a.cursor,
            a.sel,
            a.expanded,
            &a.mode,
            &a.message,
            &a.search,
            &a.filter,
            a.work_week,
            a.quit,
            a.day_top.get(),
        )
    )
}

/// The places a key may need to be pressed on: a task's ⚑ (with its task open), one of your
/// own events, a Family event, and an item with its details open.
fn contexts() -> Vec<(App, tempfile::TempDir)> {
    let mk = || {
        let (mut a, t) = app("2026-10-21T08:00:00+01:00");
        let mut task = Task::new("B4 sheet", "Personal", 240, Author::Claude, now("2026-10-12T08:00:00Z"));
        task.id = "task-b4".into();
        task.due = Some(Due::At(now("2026-10-23T16:00:00Z")));
        a.tasks = vec![task];
        (a, t)
    };
    let pick = |a: &mut App, pred: &dyn Fn(&kairos_core::model::Instance) -> bool| {
        a.sel = a.day_clusters(a.cursor).iter().position(|c| pred(&c.primary)).unwrap();
    };
    let (mut flag, t1) = mk();
    flag.key(Key::Right);
    flag.key(Key::Right);
    pick(&mut flag, &|i| i.title.contains("B4 sheet"));
    let (mut own, t2) = mk();
    own.cursor = chrono::NaiveDate::from_ymd_opt(2026, 10, 19).unwrap();
    pick(&mut own, &|i| i.title == "Squash");
    let (mut family, t3) = mk();
    family.cursor = chrono::NaiveDate::from_ymd_opt(2026, 10, 15).unwrap();
    pick(&mut family, &|i| i.overlay == kairos_core::config::Overlay::Family);
    let (mut details, t4) = mk();
    details.key(Key::Enter);
    assert!(details.expanded);
    vec![(flag, t1), (own, t2), (family, t3), (details, t4)]
}

#[test]
fn kairos_own_keys_never_shadow_the_table() {
    for (shown, what) in kairos_tui::app::APP_KEYS {
        for tok in shown.split_whitespace() {
            assert!(
                locus_theme::keys::app_key_is_free(tok),
                "{tok:?} ({what}) is the table's key"
            );
        }
    }
}

#[test]
fn every_key_the_help_names_does_something_on_the_calendar() {
    for (shown, what) in locus_theme::keys::help(kairos_tui::app::APP_KEYS) {
        for keys in presses(&shown) {
            let handled = contexts().into_iter().any(|(mut a, _t)| {
                let before = state(&a);
                for k in &keys {
                    a.key(*k);
                }
                state(&a) != before
            });
            assert!(handled, "{shown} ({what}): {keys:?} changed nothing anywhere");
        }
    }
}

#[test]
fn table_keys_mean_the_same_on_the_calendar() {
    use kairos_tui::app::{Confirm, Mode};
    let (mut a, _t) = app("2026-10-21T08:00:00+01:00");
    // q quits only at the top; with the details open it is back.
    a.key(Key::Enter);
    a.key(Key::Char('q'));
    assert!(!a.expanded && !a.quit);
    // v marks several (it showed details before C4): not the details any more.
    a.key(Key::Char('v'));
    assert!(!a.expanded);
    // x always asks; n refuses.
    a.sel = 0;
    a.cursor = chrono::NaiveDate::from_ymd_opt(2026, 10, 19).unwrap();
    a.sel = a
        .day_clusters(a.cursor)
        .iter()
        .position(|c| c.primary.title == "Squash")
        .unwrap();
    a.key(Key::Char('x'));
    assert!(matches!(a.mode, Mode::Confirm(Confirm::Delete)));
    a.key(Key::Char('n'));
    assert!(matches!(a.mode, Mode::Normal));
    // u undoes at once (no question), and says so; without kairosd it says why not.
    a.key(Key::Char('u'));
    assert!(matches!(a.mode, Mode::Normal));
    assert!(
        a.message.as_ref().is_some_and(|m| m.0.contains("nothing to undo")),
        "{:?}",
        a.message
    );
    // ^r refreshes (r is free now); ^c quits from inside a form.
    a.key(Key::Ctrl('r'));
    assert!(a.message.as_ref().is_some_and(|m| m.0.contains("refreshing")));
    a.key(Key::Char('e'));
    assert!(matches!(a.mode, Mode::Form(_)));
    a.key(Key::Ctrl('c'));
    assert!(a.quit);
    // Outside the window, A only says where it would go; g is no shared key.
    let (mut b, _t) = app("2026-10-21T08:00:00+01:00");
    b.key(Key::Char('A'));
    assert_eq!(
        b.message.as_ref().map(|m| m.0.as_str()),
        Some("would open approve in the home window")
    );
    let before = format!("{:?}", (b.view, b.cursor, b.sel, &b.mode));
    b.key(Key::Char('g'));
    assert_eq!(format!("{:?}", (b.view, b.cursor, b.sel, &b.mode)), before);
}

#[test]
fn a_task_with_nothing_on_the_calendar_can_be_given_time_from_locus() {
    use kairos_tui::app::{Mode, PromptKind};
    // 3 Dec: "there was no way to myself force plan the time" for a task with no due date, or
    // none left before it: no ⚑ and no block, so nothing to press `a` on. locus's Tasks `t`
    // asks for the same prompt ("time-task <id>").
    let (mut a, _t) = app("2026-10-21T08:00:00+01:00");
    let mut t = Task::new(
        "Read the GR paper",
        "Personal",
        120,
        Author::Alec,
        now("2026-10-12T08:00:00Z"),
    );
    t.id = "task-nodue".into();
    a.tasks = vec![t];
    a.open_more_time("task-nodue");
    assert!(
        matches!(&a.mode, Mode::Prompt(PromptKind::MoreTime { task_id, title }, _) if task_id == "task-nodue" && title == "Read the GR paper"),
        "{:?}",
        a.mode
    );
    for c in "tomorrow 9:00 2h".chars() {
        a.key(Key::Char(c));
    }
    a.key(Key::Enter);
    assert!(matches!(a.mode, Mode::Normal), "parsed as a placed block: {:?}", a.mode);
    a.open_more_time("task-gone");
    assert!(a.message.clone().is_some_and(|m| m.1 && m.0.contains("task-gone")));
}
