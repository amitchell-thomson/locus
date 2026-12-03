//! `kairos tui`: ratatui front end. Draws kairosd's own index (polled every
//! few seconds, at once after a write), so changes show as soon as they're
//! made; starts from the local cache (fast first frame) and falls back to it
//! (pulled by `sync.full_cmd`) when kairosd can't be reached. Writes go to
//! kairosd.

pub mod app;
pub mod form;
pub mod ui;

use app::{App, Key, Mode};
use chrono::Utc;
use crossterm::event::{self, Event, KeyCode, KeyEventKind, KeyModifiers};
use kairos_core::config::Config;
use kairos_store::cache;
use kairos_store::client::Daemon;
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use std::path::PathBuf;
use std::sync::mpsc;
use std::time::{Duration, Instant};

/// Load the app state the way the TUI does at startup (no terminal).
pub fn load(cfg: Config, path: &std::path::Path, now: chrono::DateTime<Utc>) -> Result<App, String> {
    let (from, to) = cache::default_window(&cfg, now);
    let (idx, _) = cache::get(&cfg, Some(path), now, from, to).map_err(|e| e.to_string())?;
    Ok(App::new(cfg, idx, now, None))
}

/// Render one frame to text (snapshot tests, perf budget).
pub fn render_to_string(app: &App, w: u16, h: u16) -> String {
    let Ok(mut term) = Terminal::new(TestBackend::new(w, h));
    let _ = term.draw(|f| ui::draw(f, app));
    let buf = term.backend().buffer();
    let mut out = String::new();
    for y in 0..h {
        let mut line = String::new();
        let mut skip = 0;
        for x in 0..w {
            if skip > 0 {
                skip -= 1;
                continue;
            }
            let s = buf[(x, y)].symbol();
            line.push_str(s);
            skip = unicode_width::UnicodeWidthStr::width(s).saturating_sub(1);
        }
        out.push_str(line.trim_end());
        out.push('\n');
    }
    out
}

fn map_key(k: event::KeyEvent) -> Option<Key> {
    if k.kind != KeyEventKind::Press {
        return None;
    }
    // ^r refreshes and ^c quits (the shared table, D1); other control keys mean nothing here.
    if k.modifiers.contains(KeyModifiers::CONTROL) {
        return match k.code {
            KeyCode::Char(c) => Some(Key::Ctrl(c)),
            _ => None,
        };
    }
    Some(match k.code {
        KeyCode::Char(c) => Key::Char(c),
        KeyCode::Enter => Key::Enter,
        KeyCode::Esc => Key::Esc,
        KeyCode::Tab => Key::Tab,
        KeyCode::BackTab => Key::BackTab,
        KeyCode::Backspace => Key::Backspace,
        KeyCode::Up if k.modifiers.contains(KeyModifiers::ALT) => Key::AltUp,
        KeyCode::Down if k.modifiers.contains(KeyModifiers::ALT) => Key::AltDown,
        KeyCode::Up if k.modifiers.contains(KeyModifiers::SHIFT) => Key::ShiftUp,
        KeyCode::Down if k.modifiers.contains(KeyModifiers::SHIFT) => Key::ShiftDown,
        KeyCode::Up => Key::Up,
        KeyCode::Down => Key::Down,
        KeyCode::Left if k.modifiers.contains(KeyModifiers::SHIFT) => Key::ShiftLeft,
        KeyCode::Right if k.modifiers.contains(KeyModifiers::SHIFT) => Key::ShiftRight,
        KeyCode::Left => Key::Left,
        KeyCode::Right => Key::Right,
        _ => return None,
    })
}

/// Background (offline only): run the configured sync command (the pull of
/// kairosd's vdir on the Mac) so the local copy stays fresh.
fn spawn_sync(cfg: &Config, done: mpsc::Sender<()>) {
    let cfg = cfg.clone();
    std::thread::spawn(move || {
        let _ = kairos_store::sync::run_full(&cfg);
        kairos_store::sync::pull_sidecar(&cfg);
        kairos_store::sync::pull_tasks(&cfg);
        let _ = done.send(());
    });
}

pub fn run(cfg: Config, path: PathBuf) -> Result<(), String> {
    // Colours from the current scheme (`theme`, ~/local-projects/taxis), live; Mocha if none.
    locus_theme::follow_theme();
    // KAIROS_NOW=2026-10-12T09:40:00+01:00 previews the TUI at another time
    // (the clock keeps running from there). Display only; writes are real.
    let skew = std::env::var("KAIROS_NOW")
        .ok()
        .and_then(|s| chrono::DateTime::parse_from_rfc3339(&s).ok())
        .map(|t| t.with_timezone(&Utc) - Utc::now())
        .unwrap_or_else(chrono::Duration::zero);
    let now = Utc::now() + skew;
    let mut app = load(cfg.clone(), &path, now)?;
    app.uselog = locus_contract::uselog::UseLog::new(locus_contract::uselog::default_path());
    app.uselog.record(&format!("calendar:{}", app.view.name()), "open");
    app.actions = locus_contract::actions::ActionLog::open("kairos");
    app.daemon = Daemon::from_config(&cfg).ok().map(|d| d.interactive(true));
    app.links = true;
    let (tx, rx) = mpsc::channel::<()>();
    // kairosd's index, fetched in the background: (requested at, result).
    type Fetched = (chrono::DateTime<Utc>, Result<Option<(cache::Index, String)>, String>);
    let poller = Daemon::from_config(&cfg).ok().map(std::sync::Arc::new);
    let (itx, irx) = mpsc::channel::<Fetched>();
    // kairosd's state beside the calendar, fetched off the screen's thread (spec T, T5).
    let (rtx, rrx) = mpsc::channel::<app::Remote>();
    if let Some(d) = Daemon::from_config(&cfg).ok().map(|d| d.interactive(true)) {
        let (qtx, qrx) = mpsc::channel::<()>();
        std::thread::spawn(move || {
            while qrx.recv().is_ok() {
                // A burst of asks is one fetch.
                while qrx.try_recv().is_ok() {}
                if rtx.send(app::fetch_remote(&d)).is_err() {
                    return;
                }
            }
        });
        app.remote_worker = Some(qtx);
    }
    // A held move's write, off the screen's thread (T5), one at a time and in order.
    let (dtx, drx) = mpsc::channel::<app::HeldDone>();
    if let Some(d) = Daemon::from_config(&cfg).ok().map(|d| d.interactive(true)) {
        let (wtx, wrx) = mpsc::channel::<app::HeldWrite>();
        std::thread::spawn(move || {
            while let Ok(w) = wrx.recv() {
                if dtx.send(app::write_held(&d, w)).is_err() {
                    return;
                }
            }
        });
        app.write_worker = Some(wtx);
    }
    // Back on the view and day it showed before a rebuild restarted it (cleanup C7).
    if let Some(v) = std::env::var("KAIROS_REEXEC_VIEW")
        .ok()
        .and_then(|n| app::View::from_name(&n))
    {
        app.view = v;
    }
    if let Some(d) = std::env::var("KAIROS_REEXEC_DATE")
        .ok()
        .and_then(|d| chrono::NaiveDate::parse_from_str(&d, "%Y-%m-%d").ok())
    {
        app.cursor = d;
    }
    let mut rebuilt = locus_theme::rebuilt::Rebuilt::new();
    let mut reexec = false;
    let mut terminal = ratatui::try_init().map_err(|e| e.to_string())?;
    let result = (|| -> Result<(), String> {
        let long_ago = Instant::now() - Duration::from_secs(3600);
        let mut last_remote = long_ago;
        let mut last_reload = Instant::now();
        let mut syncing = false;
        let mut last_pull = Instant::now();
        let mut last_fetch = long_ago;
        let mut fetching = false;
        let mut etag: Option<String> = None;
        let mut server_idx: Option<cache::Index> = None;
        // Until the first fetch answers, assume kairosd is there.
        let mut online = poller.is_some();
        let mut write_done = chrono::DateTime::<Utc>::MIN_UTC;
        // Days locus asks to open (spec K8).
        let mut inbox = locus_contract::link::OpenFile::kairos();
        let mut last_key: Option<Instant> = None;
        // Drawn only when something changed, and once a second for the clock (T5: it redrew 4
        // times a second idle, 20 while a key was held, whatever happened).
        let mut dirty = true;
        let mut last_draw = Instant::now();
        // The first key since the last frame: key-to-paint is logged when that frame is drawn.
        let mut key_at: Option<(Instant, String)> = None;
        loop {
            // A rebuilt binary takes over in place, once nothing is being typed or open (C7).
            if rebuilt.ready() && app.idle() && last_key.is_none_or(|t| t.elapsed() > locus_theme::rebuilt::IDLE) {
                reexec = true;
                return Ok(());
            }
            if let Some(req) = inbox.poll() {
                dirty = true;
                // "add-task [for]": the add-task form, For filled (round 7a: one add form).
                if let Some(rest) = req.strip_prefix("add-task") {
                    let id = rest.trim();
                    app.open_add_task_for((!id.is_empty()).then_some(id));
                } else if let Some(id) = req.strip_prefix("edit-task ") {
                    app.refresh_remote();
                    app.open_edit_task(id.trim());
                } else if let Some(id) = req.strip_prefix("time-task ") {
                    app.refresh_remote();
                    app.open_more_time(id.trim());
                } else if let Some((day, uid)) = locus_contract::link::parse_kairos_request(&req) {
                    app.open_day(day, uid.as_deref());
                }
            }
            app.now = Utc::now() + skew;
            if dirty || last_draw.elapsed() >= Duration::from_secs(1) {
                terminal.draw(|f| ui::draw(f, &app)).map_err(|e| e.to_string())?;
                last_draw = Instant::now();
                dirty = false;
                if let Some((t, k)) = key_at.take() {
                    app.actions.paint(&k, t.elapsed().as_millis() as u64);
                }
            }
            // Remote state (pending approvals, tasks) every 30 s, off this thread.
            if last_remote.elapsed() > Duration::from_secs(30) {
                app.refresh_remote_soon();
                last_remote = Instant::now();
            }
            while let Ok(d) = drx.try_recv() {
                app.held_done(d);
                dirty = true;
            }
            if let Ok(r) = rrx.try_recv() {
                app.apply_remote(r);
                maybe_prompt_checkin(&mut app);
                dirty = true;
            }
            // A write just finished: fetch the index now (and ignore one
            // requested before the write, which can't show it).
            if app.wants_sync {
                app.wants_sync = false;
                write_done = Utc::now();
                last_fetch = long_ago;
            }
            if let Some(d) = &poller
                && !fetching
                && last_fetch.elapsed() > Duration::from_secs(3)
            {
                fetching = true;
                last_fetch = Instant::now();
                let (from, to) = cache::default_window(&app.cfg, app.now);
                let (d, tag, tx) = (d.clone(), etag.clone(), itx.clone());
                std::thread::spawn(move || {
                    let requested = Utc::now();
                    let r = d.index(from, to, tag.as_deref()).map_err(|e| e.to_string());
                    let _ = tx.send((requested, r));
                });
            }
            if let Ok((requested, r)) = irx.try_recv() {
                fetching = false;
                match r {
                    Ok(_) if requested < write_done => last_fetch = long_ago,
                    Ok(Some((idx, tag))) => {
                        online = true;
                        etag = Some(tag);
                        server_idx = Some(idx.clone());
                        app.set_server_index(idx, requested);
                        dirty = true;
                    }
                    Ok(None) => {
                        online = true;
                        if app.has_patches_before(requested)
                            && let Some(idx) = &server_idx
                        {
                            app.set_server_index(idx.clone(), requested);
                            dirty = true;
                        }
                    }
                    Err(_) => online = false,
                }
            }
            if !online {
                // Offline: keep the local copy fresh and draw that.
                if !syncing && last_pull.elapsed() > Duration::from_secs(20) {
                    last_pull = Instant::now();
                    syncing = true;
                    spawn_sync(&app.cfg, tx.clone());
                }
                if rx.try_recv().is_ok() {
                    syncing = false;
                    last_reload = Instant::now() - Duration::from_secs(60);
                }
                // Reload the index if the vdir changed (cheap fingerprint check).
                // Another process (`kairos sync` from launchd, `kairos today`) may
                // have rebuilt the cache first, so compare with what's shown
                // rather than asking whether this call rebuilt it.
                if last_reload.elapsed() > Duration::from_secs(2) {
                    let (from, to) = cache::default_window(&app.cfg, app.now);
                    if let Ok((idx, rebuilt)) = cache::get(&app.cfg, Some(&path), app.now, from, to)
                        && (rebuilt || idx.built_at != app.index.built_at)
                    {
                        app.set_index(idx);
                        dirty = true;
                    }
                    last_reload = Instant::now();
                }
            }
            // A held move is written once the arrows rest (HOLD_QUIET), so wake up for it.
            let wait = if app.held.is_some() { 50 } else { 250 };
            if event::poll(Duration::from_millis(wait)).map_err(|e| e.to_string())? {
                // Take every key already waiting before drawing again: a held arrow's
                // repeats are handled as they arrive instead of queueing behind frames.
                loop {
                    if let Event::Key(k) = event::read().map_err(|e| e.to_string())?
                        && let Some(key) = map_key(k)
                    {
                        last_key = Some(Instant::now());
                        dirty = true;
                        if key_at.is_none() {
                            key_at = Some((Instant::now(), format!("{key:?}").to_lowercase()));
                        }
                        if app.message.is_some() && matches!(app.mode, Mode::Normal) {
                            app.message = None;
                        }
                        app.key(key);
                        if app.quit {
                            app.release_held();
                            settle_writes(&mut app, &drx);
                            app.run_deferred();
                            return Ok(());
                        }
                    }
                    if !event::poll(Duration::ZERO).map_err(|e| e.to_string())? {
                        break;
                    }
                }
            }
            if app.held_due() {
                app.release_held();
            }
            if !app.deferred.is_empty() {
                // Draw the optimistic change first, then do the round trip.
                terminal.draw(|f| ui::draw(f, &app)).map_err(|e| e.to_string())?;
                last_draw = Instant::now();
                if let Some((t, k)) = key_at.take() {
                    app.actions.paint(&k, t.elapsed().as_millis() as u64);
                }
                settle_writes(&mut app, &drx);
                app.run_deferred();
                dirty = true;
            }
        }
    })();
    ratatui::restore();
    if reexec && result.is_ok() {
        let err = locus_theme::rebuilt::reexec(&[
            ("KAIROS_REEXEC_VIEW", app.view.name().to_string()),
            ("KAIROS_REEXEC_DATE", app.cursor.format("%Y-%m-%d").to_string()),
        ]);
        // exec returns only on failure: say so, and stop as a quit would.
        return Err(format!("could not restart after the rebuild: {err}"));
    }
    result
}

/// Wait for held moves still being written before any other write, so writes stay in the order
/// they were made (an undo cannot overtake the move it undoes).
fn settle_writes(app: &mut App, drx: &mpsc::Receiver<app::HeldDone>) {
    while app.writes_in_flight > 0 {
        match drx.recv_timeout(Duration::from_secs(15)) {
            Ok(d) => app.held_done(d),
            Err(_) => {
                app.writes_in_flight = 0;
                app.set_message("kairosd did not answer a move in 15 s", true);
            }
        }
    }
}

/// After the evening check-in time, show the check-in once per day.
fn maybe_prompt_checkin(app: &mut App) {
    let Some(hm) = kairos_core::constraints::Hm::parse(&app.cfg.notify.evening_checkin) else {
        return;
    };
    let local = app.now.with_timezone(&app.tz);
    let mins = (chrono::Timelike::hour(&local) * 60 + chrono::Timelike::minute(&local)) as u16;
    if mins < hm.minutes() || !matches!(app.mode, Mode::Normal) {
        return;
    }
    let marker = app.cfg.cache_dir().join("checkin-prompted");
    let today = local.date_naive().to_string();
    if std::fs::read_to_string(&marker).is_ok_and(|s| s.trim() == today) {
        return;
    }
    if app.checkins.iter().any(|c| c.outcome.is_none()) {
        app.mode = Mode::Checkin(0);
        let _ = std::fs::write(&marker, &today);
    }
}
