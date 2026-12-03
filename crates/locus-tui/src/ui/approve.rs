//! The approve list (grouped by kind; `Y` approves a group) and the live log of automatic
//! actions (`l`, with undo).

use crate::app::{App, Mark, nav};
use crate::screen::ScreenId;
use crate::ui::home::{approve_one, approve_rows};
use crate::ui::widgets::*;
use crate::ui::{esc_back, frame, hints, lines, title};
use locus_contract::{ApproveDetail, ApproveGroup, ApproveItem, ApproveKind};
use locus_theme::{c, glyph};
use ratatui::Frame;
use ratatui::crossterm::event::{KeyCode, KeyEvent};
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use unicode_width::UnicodeWidthStr;

/// Approve's own keys, after the shared table (cleanup C4): there y n approve and refuse, e
/// changes a filing's place or a fact's value (it was `c`), v marks a run of lines for y n a e,
/// / narrows this list, u undoes the last decision.
pub const KEYS: &[(&str, &str)] = &[
    ("Y", "approve the group (filtered: all shown)"),
    ("a", "a filing: archive it instead"),
    ("⏎", "the item whole"),
    ("↑ ↓ j k", "walk the list"),
    ("PgUp PgDn", "a page at a time"),
    ("Home End", "the ends"),
    ("← →", "a date from mail: which application"),
];
pub const ITEM_KEYS: &[(&str, &str)] = &[("a", "a filing: archive it instead"), ("↑ ↓ j k", "scroll")];
pub const LOG_KEYS: &[(&str, &str)] = &[("↑ ↓ j k", "walk the entries")];

fn group_name(k: ApproveKind) -> &'static str {
    match k {
        ApproveKind::Date => "dates from mail",
        ApproveKind::Calendar => "calendar changes",
        ApproveKind::MailSend => "mail to send",
        ApproveKind::MailFiling => "mail to file",
        ApproveKind::Fact => "facts from mail",
        ApproveKind::Curriculum => "curricula to agree",
    }
}

/// The badge for an item: its detail's action, else a word for its kind.
fn badge_text(kind: ApproveKind, it: &ApproveItem) -> String {
    if let Some(d) = &it.detail {
        return d.action.clone();
    }
    match kind {
        ApproveKind::Date => "DATE",
        ApproveKind::Calendar => "CALENDAR",
        ApproveKind::MailSend => "SEND",
        ApproveKind::MailFiling => "MAIL",
        ApproveKind::Fact => "FACT",
        ApproveKind::Curriculum => "LEARN",
    }
    .into()
}

/// A colour per kind of action, so a page of them reads at a glance: archive quiet, filing blue,
/// the calendar peach, anything else mauve.
fn badge_colour(badge: &str) -> &'static str {
    let b = badge.to_uppercase();
    if b.starts_with("ARCHIVE") {
        "overlay2"
    } else if b.starts_with("FILE") {
        "blue"
    } else if b.starts_with("SNOOZE") {
        "yellow"
    } else if b.contains("EVENT") || b.starts_with("CALENDAR") || b.starts_with("DATE") || b.starts_with("DEADLINE") {
        "peach"
    } else {
        "mauve"
    }
}

fn badge(text: &str, width: usize) -> Span<'static> {
    let t = crate::ui::truncate(text, width.saturating_sub(2));
    let pad = width.saturating_sub(t.width() + 2);
    Span::styled(
        format!(" {t}{} ", " ".repeat(pad)),
        Style::default()
            .fg(c("base"))
            .bg(c(badge_colour(text)))
            .add_modifier(Modifier::BOLD),
    )
}

/// The action in the list: coloured text, not a block. Solid badges stacked row on row made
/// one large block of colour (10 Nov: "forms one big blue block and looks odd").
fn tag(text: &str, width: usize) -> Span<'static> {
    let t = crate::ui::truncate(text, width.saturating_sub(1));
    let pad = width.saturating_sub(t.width());
    Span::styled(
        format!("{t}{}", " ".repeat(pad)),
        Style::default().fg(c(badge_colour(text))).add_modifier(Modifier::BOLD),
    )
}

fn group_label(g: &ApproveGroup) -> String {
    g.label.clone().unwrap_or_else(|| group_name(g.kind).to_string())
}

/// Text wrapped to `width`, keeping its own line breaks (one blank line at most in a row).
fn wrap_keep(s: &str, width: usize) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for para in s.lines() {
        if para.trim().is_empty() {
            if out.last().is_some_and(|l| !l.is_empty()) {
                out.push(String::new());
            }
        } else {
            out.extend(wrap(para.trim_end(), width.max(10)));
        }
    }
    out
}

/// The selected item: (group, item).
fn selected(app: &App, sel: usize) -> Option<(usize, usize)> {
    visible(app).get(sel).copied()
}

/// Whether an item has every word of the filter in what it shows: who, what, the action,
/// its group.
fn item_matches(group: &ApproveGroup, it: &ApproveItem, filter: &str) -> bool {
    if filter.trim().is_empty() {
        return true;
    }
    let mut hay = format!(
        "{} {} {}",
        it.text,
        it.to.clone().unwrap_or_default(),
        group_label(group)
    );
    if let Some(d) = &it.detail {
        hay.push_str(&format!(" {} {} {} {}", d.action, d.who, d.subject, d.meta));
    }
    let hay = hay.to_lowercase();
    filter.split_whitespace().all(|w| hay.contains(&w.to_lowercase()))
}

/// The lines the list shows, in order, as (group, item): every one, or those the filter keeps.
fn visible(app: &App) -> Vec<(usize, usize)> {
    let mut v = Vec::new();
    for (g, group) in app.fixtures.approve.groups.iter().enumerate() {
        for (i, it) in group.items.iter().enumerate() {
            if item_matches(group, it, &app.approve_filter) {
                v.push((g, i));
            }
        }
    }
    v
}

/// The approve list (10 Nov redesign): the action first as a coloured badge, then who and what,
/// in columns; a group per kind of action; the list follows the cursor (it did not scroll at
/// all before, so 750 of 784 proposals could not be reached); beside it, when the window is
/// wide enough, the selected item whole.
pub fn draw(f: &mut Frame, area: Rect, app: &App) {
    let ap = &app.fixtures.approve;
    let shown_items = visible(app);
    let total = shown_items.len();
    let inner = frame(f, area, title("approve", &ap.len().to_string()), Some(esc_back()));
    let [body, foot] = Layout::vertical([Constraint::Min(0), Constraint::Length(1)]).areas(inner);
    let split = body.width >= 100 && total > 0;
    let (list_r, detail_r) = if split {
        let [l, r] = Layout::horizontal([Constraint::Percentage(56), Constraint::Percentage(44)]).areas(body);
        (l, Some(r))
    } else {
        (body, None)
    };
    let sel = app.sel(' ').min(total.saturating_sub(1));
    let visual = app.approve_visual.map(|v| (v.min(sel), v.max(sel)));
    // The filter line, while typing or while a filter holds.
    let filtering = app.approve_filtering || !app.approve_filter.is_empty();
    let list_r = if filtering {
        let [fl, rest] = Layout::vertical([Constraint::Length(1), Constraint::Min(0)]).areas(list_r);
        let mut spans = vec![
            Span::styled(" / ", keyst()),
            Span::styled(app.approve_filter.clone(), bold(text())),
        ];
        if app.approve_filtering {
            spans.push(Span::styled("▏", keyst()));
        }
        spans.push(Span::styled(format!("   {total} of {}", ap.len()), dim()));
        lines(f, fl, vec![Line::from(spans)]);
        rest
    } else {
        list_r
    };
    // One column for the scrollbar.
    let bar_r = Rect {
        x: list_r.x + list_r.width.saturating_sub(1),
        width: 1,
        ..list_r
    };
    let list_r = Rect {
        width: list_r.width.saturating_sub(1),
        ..list_r
    };
    let w = usize::from(list_r.width);

    let who_w = (w / 5).clamp(10, 22);
    let mut out: Vec<Line<'static>> = Vec::new();
    let mut at_sel = 0;
    let mut n = 0;
    for (g, group) in ap.groups.iter().enumerate() {
        let here: Vec<usize> = (0..group.items.len())
            .filter(|i| shown_items.contains(&(g, *i)))
            .collect();
        if here.is_empty() {
            continue;
        }
        if !out.is_empty() {
            out.push(Line::from(""));
        }
        let decided_here = group
            .items
            .iter()
            .enumerate()
            .filter(|(i, _)| app.marked(&format!("approve:{g}:{i}")).is_some())
            .count();
        // A ruled heading per group (10 Nov: "better separated with horizontal rules").
        let left = here.len().saturating_sub(decided_here);
        out.push(rule(
            &group_label(group),
            &if group.kind == ApproveKind::Fact {
                format!("{left} · y n each")
            } else {
                format!("{left} · Y all")
            },
            None,
            false,
            list_r.width,
        ));
        // The action column fits this group's own badges: one long name elsewhere does not
        // push every row's text right.
        let bw = group
            .items
            .iter()
            .map(|it| badge_text(group.kind, it).width() + 1)
            .max()
            .unwrap_or(8)
            .clamp(8, 30);
        for (i, it) in group.items.iter().enumerate() {
            if !here.contains(&i) {
                continue;
            }
            let k = format!("approve:{g}:{i}");
            let mark = app.marked(&k);
            let is_sel = n == sel;
            if is_sel {
                at_sel = out.len();
            }
            let base = match mark {
                Some(Mark::Approved) => st("green"),
                Some(Mark::Rejected) => struck(text()),
                _ => text(),
            };
            let (who, what) = match &it.detail {
                Some(d) if !d.who.is_empty() => (d.who.clone(), d.subject.clone()),
                _ => (String::new(), it.text.clone()),
            };
            let mut left = vec![
                pointer(n, Some(sel)),
                tag(&badge_text(group.kind, it), bw),
                Span::raw(" "),
            ];
            if !who.is_empty() {
                let wcut = crate::ui::truncate(&who, who_w);
                let pad = who_w.saturating_sub(wcut.width());
                left.push(Span::styled(format!("{wcut}{} ", " ".repeat(pad)), bold(base)));
            }
            left.push(Span::styled(what, base));
            let right = match (mark, &it.refused) {
                (Some(Mark::Approved), _) => vec![Span::styled("approved ", st("green"))],
                (Some(Mark::Rejected), _) => vec![Span::styled("refused ", st("red"))],
                // Said on the item, in its place (spec T, D2).
                (_, Some(why)) => vec![Span::styled(
                    format!("keryx said no: {} ", crate::ui::truncate(why, 40)),
                    st("red"),
                )],
                (_, None) if it.stale => vec![Span::styled("changed since · y decides it as it is ", st("yellow"))],
                _ => vec![],
            };
            let line = row(left, right, list_r.width);
            out.push(if visual.is_some_and(|(lo, hi)| (lo..=hi).contains(&n)) {
                // The theme's purple, faded (10 Nov: "and in the themes purple").
                line.patch_style(Style::default().bg(locus_theme::fade(c("mauve"), 0.6)))
            } else {
                line
            });
            n += 1;
        }
    }
    if ap.is_empty() {
        out.push(Line::from(Span::styled("  nothing to approve", dim())));
    } else if total == 0 {
        out.push(Line::from(Span::styled(
            "  nothing matches · esc clears the filter",
            dim(),
        )));
    }
    // Follow the cursor: keep it a few rows from either edge (and show its group's heading
    // when it is the first item).
    let h = usize::from(list_r.height);
    let margin = 3.min(h / 4);
    let scroll = app.approve_scroll.get();
    let mut top = scroll.min(out.len().saturating_sub(h));
    if at_sel < top + margin {
        top = at_sel.saturating_sub(margin);
    } else if at_sel + margin >= top + h {
        top = (at_sel + margin + 1).saturating_sub(h);
    }
    top = top.min(out.len().saturating_sub(h));
    app.approve_scroll.set(top);
    // How far through the list (10 Nov: "an indication of how far through the list I am"): a
    // thumb on the right edge, its size what fits on screen.
    let len = out.len();
    if len > h && h > 0 {
        let size = (h * h / len).max(1);
        let at = (top * h / len).min(h - size);
        let bar: Vec<Line<'static>> = (0..h)
            .map(|y| {
                if (at..at + size).contains(&y) {
                    Line::from(Span::styled("┃", st("mauve")))
                } else {
                    Line::from(Span::styled("│", st("surface1")))
                }
            })
            .collect();
        lines(f, bar_r, bar);
    }
    let shown: Vec<Line<'static>> = out.into_iter().skip(top).take(h).collect();
    lines(f, list_r, shown);
    if let Some(r) = detail_r {
        let it = selected(app, sel).and_then(|(g, i)| Some((ap.groups.get(g)?, ap.groups[g].items.get(i)?)));
        if let Some((group, it)) = it {
            draw_detail(f, r, group, it, 0, true);
        }
    }
    let failed = app.mail_queue.as_ref().map_or(0, |q| q.failed_total());
    let waiting = app.mail_queue.as_ref().map_or(0, |q| q.waiting());
    // What keryx still has to do, and what it refused (those came back to the list).
    let status = match (waiting, failed) {
        (0, 0) => String::new(),
        (w, 0) => format!("{w} with keryx · "),
        (0, f) => format!("{f} failed, back in the list · "),
        (w, f) => format!("{w} with keryx · {f} failed · "),
    };
    let pos = match visual {
        Some((lo, hi)) => format!("VISUAL · {} selected  ", hi - lo + 1),
        None if total > 0 => format!("{}/{total} · {}%  ", sel + 1, (sel + 1) * 100 / total),
        None => String::new(),
    };
    let mut foot_line = hints(&[
        ("y n", "one"),
        ("Y", "the group"),
        ("e", "change"),
        ("a", "archive"),
        ("⏎", "open"),
    ]);
    foot_line.spans.insert(0, Span::styled(pos, dim()));
    if !status.is_empty() {
        foot_line.spans.insert(
            0,
            Span::styled(status, st(if failed > 0 { "peach" } else { "overlay1" })),
        );
    }
    lines(f, foot, vec![foot_line.right_aligned()]);
    if let Some(p) = &app.approve_pick {
        draw_picker(f, body, p);
    }
}

/// `c`: where the filing goes instead. Type to narrow (every word must appear), ↑ ↓ to choose,
/// ⏎ to approve it there.
fn draw_picker(f: &mut Frame, over: Rect, p: &crate::mail::Picker) {
    let w = over.width.saturating_sub(8).min(84);
    let h = over.height.saturating_sub(4).min(22);
    let area = Rect {
        x: over.x + (over.width - w) / 2,
        y: over.y + (over.height - h) / 2,
        width: w,
        height: h,
    };
    f.render_widget(ratatui::widgets::Clear, area);
    let inner = frame(f, area, title("file it where?", "type to find"), None);
    let iw = usize::from(inner.width);
    let mut out = vec![
        Line::from(vec![
            Span::styled(" › ", keyst()),
            Span::styled(p.query.clone(), bold(text())),
            Span::styled("▏", keyst()),
        ]),
        Line::from(Span::styled("─".repeat(iw), st("surface1"))),
    ];
    let m = p.matches();
    let room = usize::from(inner.height).saturating_sub(out.len() + 1);
    let first = p.sel.saturating_sub(room.saturating_sub(1));
    for (i, d) in m.iter().enumerate().skip(first).take(room) {
        let label_w = iw.saturating_sub(4).min(44);
        let l = crate::ui::truncate(&d.label, label_w);
        let pad = label_w.saturating_sub(l.width());
        let left = vec![
            pointer(i, Some(p.sel)),
            Span::styled(format!("{l}{} ", " ".repeat(pad)), text()),
            Span::styled(d.hint.clone(), dim()),
        ];
        out.push(row(left, vec![], inner.width));
    }
    if m.is_empty() {
        out.push(Line::from(Span::styled("  nothing matches", dim())));
    }
    let foot = Rect {
        y: inner.y + inner.height.saturating_sub(1),
        height: 1,
        ..inner
    };
    lines(f, inner, out);
    lines(
        f,
        foot,
        vec![hints(&[("⏎", "file it there"), ("↑ ↓", "choose"), ("esc", "never mind")]).right_aligned()],
    );
}

/// Approve the item at `at` as changed to `action` (`c` and `a`): queued like `y`.
fn change_item(app: &mut App, at: (usize, usize), action: keryx_store::state::Action, label: &str) {
    let (g, i) = at;
    let Some(it) = app.fixtures.approve.groups.get(g).and_then(|x| x.items.get(i)).cloned() else {
        return;
    };
    let Some(locus_contract::MailDecision::Proposal(id)) = it.mail.clone() else {
        app.note = Some("only a mail filing can be put somewhere else here".into());
        return;
    };
    let sent = match (&app.mail_queue, app.mail.clone()) {
        (Some(q), _) => {
            q.push_change(id, action, it.text.clone(), it.stale);
            app.mail_decided_at = Some(std::time::Instant::now());
            Ok(format!("→ {label}: on its way ({} with keryx)", q.waiting()))
        }
        (None, Some(live)) => live.change(&id, &action).map(|_| format!("→ {label}: done")),
        (None, None) => Ok(format!("would file it: {label}")),
    };
    match sent {
        Ok(msg) => {
            app.fixtures.approve.groups[g].items.remove(i);
            app.fixtures.approve.groups.retain(|x| !x.items.is_empty());
            app.note = Some(msg);
        }
        Err(e) => app.note = Some(format!("keryx said no: {e}")),
    }
}

/// The picker's keys, while it is open: everything goes to it.
fn picker_key(app: &mut App, k: KeyEvent) {
    let Some(p) = app.approve_pick.as_mut() else { return };
    match k.code {
        KeyCode::Esc => app.approve_pick = None,
        KeyCode::Up => p.sel = p.sel.saturating_sub(1),
        KeyCode::Down => p.sel = (p.sel + 1).min(p.matches().len().saturating_sub(1)),
        KeyCode::Backspace => {
            p.query.pop();
            p.sel = 0;
        }
        KeyCode::Char(c) => {
            p.query.push(c);
            p.sel = 0;
        }
        KeyCode::Enter => {
            let chosen = p.matches().get(p.sel).map(|d| (d.action.clone(), d.label.clone()));
            let mut at = p.at.clone();
            app.approve_pick = None;
            if let Some((action, label)) = chosen {
                // Last first, so removing one leaves the others' places as they were.
                at.sort_unstable_by(|a, b| b.cmp(a));
                let n = at.len();
                for t in at {
                    change_item(app, t, action.clone(), &label);
                }
                if n > 1 {
                    app.note = Some(format!("→ {label}: {n} on their way to keryx"));
                }
            }
        }
        _ => {}
    }
}

/// One item laid out for reviewing: the action, whom and what, when and where, why, then the
/// thing itself. `scroll` skips lines of the body; `pane` draws it beside the list, with a rule
/// on its left instead of a frame.
fn draw_detail(f: &mut Frame, area: Rect, group: &ApproveGroup, it: &ApproveItem, scroll: usize, pane: bool) {
    let area = if pane {
        let rule: Vec<Line<'static>> = (0..area.height).map(|_| Line::from(Span::styled("│", dim()))).collect();
        lines(f, Rect { width: 1, ..area }, rule);
        Rect {
            x: area.x + 2,
            width: area.width.saturating_sub(3),
            ..area
        }
    } else {
        Rect {
            x: area.x + 1,
            width: area.width.saturating_sub(2),
            ..area
        }
    };
    let w = usize::from(area.width);
    let d = it.detail.clone().unwrap_or_else(|| ApproveDetail {
        action: badge_text(group.kind, it),
        who: String::new(),
        subject: it.text.clone(),
        meta: match &it.to {
            Some(t) => format!("{} · → {t}", it.from),
            None => it.from.clone(),
        },
        reason: String::new(),
        body: String::new(),
    });
    let mut head: Vec<Line<'static>> = vec![
        Line::from(""),
        Line::from({
            let mut v = vec![badge(&d.action, d.action.width() + 2)];
            let g = group_label(group);
            if !g.eq_ignore_ascii_case(&d.action) {
                v.push(Span::styled(format!("  {g}"), dim()));
            }
            v
        }),
        Line::from(""),
    ];
    if !d.who.is_empty() {
        head.push(Line::from(Span::styled(crate::ui::truncate(&d.who, w), bold(text()))));
    }
    for l in wrap(&d.subject, w).into_iter().take(3) {
        head.push(Line::from(Span::styled(l, text())));
    }
    if !d.meta.is_empty() {
        head.push(Line::from(Span::styled(crate::ui::truncate(&d.meta, w), dim())));
    }
    if !d.reason.is_empty() {
        head.push(Line::from(""));
        for (j, l) in wrap(&d.reason, w.saturating_sub(5)).into_iter().enumerate() {
            head.push(Line::from(vec![
                Span::styled(if j == 0 { "why  " } else { "     " }, st("overlay1")),
                Span::styled(l, st("subtext1")),
            ]));
        }
    }
    let body = wrap_keep(&d.body, w);
    if !body.is_empty() {
        head.push(Line::from(""));
        head.push(Line::from(Span::styled("─".repeat(w), st("surface1"))));
    }
    let room = usize::from(area.height).saturating_sub(head.len() + 1);
    let more = body.len().saturating_sub(scroll + room);
    let mut out = head;
    out.extend(
        body.into_iter()
            .skip(scroll)
            .take(room)
            .map(|l| Line::from(Span::styled(l, st("subtext0")))),
    );
    if more > 0 {
        out.push(Line::from(Span::styled(
            format!(
                "… {more} more lines{}",
                if pane { " · ⏎ to read it all" } else { " · ↓" }
            ),
            dim(),
        )));
    }
    lines(f, area, out);
}

/// `⏎` on Approve: the selected item, whole.
pub fn draw_item(f: &mut Frame, area: Rect, app: &App) {
    let ap = &app.fixtures.approve;
    let sel = app.approve_sel();
    let n = ap.len();
    let inner = frame(
        f,
        area,
        title("approve", &format!("{} of {n}", (sel + 1).min(n))),
        Some(esc_back()),
    );
    let [body, foot] = Layout::vertical([Constraint::Min(0), Constraint::Length(1)]).areas(inner);
    match selected(app, sel).and_then(|(g, i)| Some((ap.groups.get(g)?, ap.groups[g].items.get(i)?))) {
        Some((group, it)) => draw_detail(f, body, group, it, app.sel(' '), false),
        None => lines(
            f,
            body,
            vec![Line::from(Span::styled("  nothing left to approve", dim()))],
        ),
    }
    lines(
        f,
        foot,
        vec![
            hints(&[
                ("y", "approve"),
                ("n", "refuse"),
                ("e", "change"),
                ("a", "archive"),
                ("↑ ↓", "scroll"),
                ("esc", "the list"),
            ])
            .right_aligned(),
        ],
    );
}

pub fn draw_log(f: &mut Frame, area: Rect, app: &App) {
    let log = &app.fixtures.autolog;
    let today = app.fixtures.now().date_naive();
    let inner = frame(f, area, title("automatic actions", "live"), Some(esc_back()));
    let sel = app.sel(' ');
    let mut out = Vec::new();
    let mut last = None;
    for (i, e) in log.entries.iter().enumerate() {
        let d = e.at.date_naive();
        if last != Some(d) && d != today {
            let label = if (today - d).num_days() == 1 {
                "yesterday".to_string()
            } else {
                day(d)
            };
            out.push(rule(&label, "", None, false, inner.width));
        }
        last = Some(d);
        let undone = app.marked(&format!("log:{i}")) == Some(&Mark::Undone);
        let left = vec![
            pointer(i, Some(sel)),
            Span::styled(format!("{} ", hm(e.at)), dim()),
            Span::styled(format!("{} ", glyph::AUTO_ACTION), st("overlay2")),
            Span::styled(e.text.clone(), if undone { struck(text()) } else { text() }),
        ];
        let right = if undone {
            vec![Span::styled("undone ", st("peach"))]
        } else if e.undo {
            vec![Span::styled("u", keyst()), Span::styled(" undo ", dim())]
        } else {
            vec![]
        };
        out.push(row(left, right, inner.width));
    }
    if log.entries.is_empty() {
        out.push(Line::from(Span::styled("  nothing done automatically yet", dim())));
    }
    lines(f, inner, out);
}

/// Run `k` on every visible line in `idxs` (highest first, so removals don't shift the rest),
/// skipping facts, which are decided one at a time. Says how many were decided and, if any were
/// not, why the first one was not: bulk actions used to overwrite every refusal with "approved N"
/// (16 Nov).
fn bulk(app: &mut App, idxs: Vec<usize>, k: KeyEvent, verb: &str) {
    let total = |app: &App| app.fixtures.approve.groups.iter().map(|g| g.items.len()).sum::<usize>();
    let before = total(app);
    let (mut tried, mut facts, mut first_err) = (0, 0, None);
    for idx in idxs.into_iter().rev() {
        let Some((g, i)) = selected(app, idx) else { continue };
        let it = &app.fixtures.approve.groups[g].items[i];
        if it.fact.is_some() || it.goal.is_some() {
            facts += 1;
            continue;
        }
        tried += 1;
        app.sel.insert((ScreenId::Approve, ' '), idx);
        app.note = None;
        key(app, k);
        if let Some(n) = &app.note
            && first_err.is_none()
            && (n.contains("said no")
                || n.contains("isn't connected")
                || n.contains("only a mail")
                || n.contains("one at a time"))
        {
            first_err = Some(n.clone());
        }
    }
    let done = before.saturating_sub(total(app));
    let mut note = format!("{verb} {done} of {tried}");
    if done < tried {
        note += &format!("; {} still waiting", tried - done);
        if let Some(e) = first_err {
            note += &format!(" ({e})");
        }
    }
    if facts > 0 {
        note += &format!("; {facts} fact(s) or curricula skipped: y or n on each");
    }
    app.note = Some(note);
}

/// A fact decided here, kept so `u` can put it back: the item as it was shown, and its group
/// (with only that item) in case the group went when its last item did.
#[derive(Debug, Clone)]
pub struct FactDecided {
    pub id: u64,
    pub at: (usize, usize),
    pub group: locus_contract::ApproveGroup,
    pub when: std::time::Instant,
}

/// Approve or refuse a proposed fact in heuris's ledger; with `value`, approved as corrected.
pub fn decide_fact(app: &mut App, (g, i): (usize, usize), id: u64, yes: bool, value: Option<String>) {
    let mut args: Vec<String> = vec![
        "facts".into(),
        if yes { "approve" } else { "reject" }.into(),
        "--id".into(),
        id.to_string(),
    ];
    if let Some(v) = value {
        args.push("--value".into());
        args.push(v);
    }
    match crate::live::server_locus(&args) {
        Ok(msg) => {
            // Found by its id: a refresh while he typed a correction can move it (16 Nov).
            let (g, i) = find_fact(app, id).unwrap_or((g, i));
            if let Some(grp) = app.fixtures.approve.groups.get(g)
                && let Some(it) = grp.items.get(i).filter(|it| it.fact == Some(id))
            {
                let mut group = grp.clone();
                group.items = vec![it.clone()];
                app.fact_undo.push(FactDecided {
                    id,
                    at: (g, i),
                    group,
                    when: std::time::Instant::now(),
                });
                app.fixtures.approve.groups[g].items.remove(i);
                app.fixtures.approve.groups.retain(|x| !x.items.is_empty());
            }
            let said = msg.lines().last().unwrap_or("done").to_string();
            app.note = Some(format!("{said} · u puts it back"));
        }
        Err(e) => app.note = Some(format!("heuris said no: {e}")),
    }
}

fn find_fact(app: &App, id: u64) -> Option<(usize, usize)> {
    app.fixtures
        .approve
        .groups
        .iter()
        .enumerate()
        .find_map(|(g, grp)| grp.items.iter().position(|it| it.fact == Some(id)).map(|i| (g, i)))
}

/// `u` on a fact: back to waiting in the ledger (an approval's value taken back, what it
/// replaced restored), and back in the list where it was.
fn reopen_fact(app: &mut App, d: FactDecided) {
    match crate::live::server_locus(&["facts".into(), "reopen".into(), "--id".into(), d.id.to_string()]) {
        Ok(msg) => {
            let (g, i) = d.at;
            let groups = &mut app.fixtures.approve.groups;
            let same = groups
                .get(g)
                .is_some_and(|x| x.kind == d.group.kind && x.label == d.group.label);
            if same {
                let n = groups[g].items.len();
                groups[g].items.insert(i.min(n), d.group.items[0].clone());
            } else {
                let at = g.min(groups.len());
                groups.insert(at, d.group);
            }
            app.note = Some(msg.lines().last().unwrap_or("back in Approve").to_string());
        }
        Err(e) => {
            app.note = Some(format!("heuris said no: {e}"));
            app.fact_undo.push(d);
        }
    }
}

/// `u` on Approve: undo the newest decision, a fact's (y or n) or keryx's (a y; a refused mail
/// proposal changes nothing in keryx).
fn undo(app: &mut App) {
    let fact_newer = match (app.fact_undo.last(), app.mail_decided_at) {
        (Some(f), Some(m)) => f.when >= m,
        (Some(_), None) => true,
        (None, _) => false,
    };
    if fact_newer {
        if let Some(d) = app.fact_undo.pop() {
            reopen_fact(app, d);
        }
        return;
    }
    let mail = match &app.mail_queue {
        Some(q) => q.undo_last(),
        None => Err("nothing to undo here".into()),
    };
    match (mail, app.fact_undo.pop()) {
        (Ok(m), back) => {
            if let Some(d) = back {
                app.fact_undo.push(d);
            }
            // Older mail decisions may remain: the next u still prefers mail unless a fact was
            // decided after the newest of them. Without a time per mail entry, keep the mark.
            app.note = Some(m);
        }
        // keryx is still carrying out the newest decision: say so, never reach past it.
        (Err(e), back) if e.contains("still doing") => {
            if let Some(d) = back {
                app.fact_undo.push(d);
            }
            app.note = Some(e);
        }
        (Err(_), Some(d)) => reopen_fact(app, d),
        (Err(e), None) => app.note = Some(e),
    }
}

pub fn key(app: &mut App, k: KeyEvent) -> bool {
    match app.screen() {
        ScreenId::ApproveItem => {
            if let Some(d) = nav(&k) {
                app.move_sel(' ', 10_000, d);
                return true;
            }
            match k.code {
                KeyCode::PageDown => app.move_sel(' ', 10_000, 15),
                KeyCode::PageUp => app.move_sel(' ', 10_000, -15),
                // Somewhere else: the picker opens over the list.
                KeyCode::Char('e') => {
                    app.close_top();
                    key(app, k);
                }
                // Decide it as the list would, then show the next one.
                KeyCode::Char('y' | 'n' | 'Y' | 'a') => {
                    app.close_top();
                    key(app, k);
                    if !app.fixtures.approve.is_empty() {
                        app.sel.insert((ScreenId::ApproveItem, ' '), 0);
                        app.open(ScreenId::ApproveItem);
                    }
                }
                _ => return false,
            }
            true
        }
        ScreenId::Approve => {
            if app.approve_pick.is_some() {
                picker_key(app, k);
                return true;
            }
            // `/`: filter this list (not the window's search). Typing narrows; Enter keeps the
            // filter and goes back to the list; Esc clears it.
            if app.approve_filtering {
                match k.code {
                    KeyCode::Enter => app.approve_filtering = false,
                    KeyCode::Esc => {
                        app.approve_filtering = false;
                        app.approve_filter.clear();
                    }
                    KeyCode::Backspace => {
                        app.approve_filter.pop();
                    }
                    KeyCode::Char(c) => app.approve_filter.push(c),
                    _ => return true,
                }
                app.sel.insert((ScreenId::Approve, ' '), 0);
                app.approve_visual = None;
                return true;
            }
            // u: put back the last decision (10 Nov: "add undo"), a fact's too (16 Nov).
            if k.code == KeyCode::Char('u') {
                undo(app);
                return true;
            }
            if k.code == KeyCode::Char('/') {
                app.approve_filtering = true;
                app.approve_visual = None;
                return true;
            }
            if k.code == KeyCode::Esc && app.approve_visual.is_none() && !app.approve_filter.is_empty() {
                app.approve_filter.clear();
                app.sel.insert((ScreenId::Approve, ' '), 0);
                return true;
            }
            // With a filter, Y approves every line it shows (a group can be half shown).
            if k.code == KeyCode::Char('Y') && app.approve_visual.is_none() && !app.approve_filter.is_empty() {
                let n = visible(app).len();
                bulk(
                    app,
                    (0..n).collect(),
                    KeyEvent::new(KeyCode::Char('y'), k.modifiers),
                    "approved",
                );
                app.sel.insert((ScreenId::Approve, ' '), 0);
                return true;
            }
            // The lines as shown, so a selection (filtered or not) names the right item.
            let all = approve_rows(app);
            let offsets: Vec<usize> = app
                .fixtures
                .approve
                .groups
                .iter()
                .scan(0, |n, g| {
                    let at = *n;
                    *n += g.items.len();
                    Some(at)
                })
                .collect();
            let rows: Vec<_> = visible(app)
                .into_iter()
                .filter_map(|(g, i)| all.get(offsets[g] + i).cloned())
                .collect();
            // Visual mode (10 Nov: "press v to do visual mode to select multiple lines and do
            // that action over those lines"): v marks where it starts, moving extends it, and
            // y n a e act on every line in it.
            match (k.code, app.approve_visual) {
                (KeyCode::Char('v'), v) => {
                    app.approve_visual = if v.is_some() { None } else { Some(app.sel(' ')) };
                    return true;
                }
                (KeyCode::Esc, Some(_)) => {
                    app.approve_visual = None;
                    return true;
                }
                (KeyCode::Char(c @ ('y' | 'n' | 'a')), Some(start)) => {
                    let (lo, hi) = (start.min(app.sel(' ')), start.max(app.sel(' ')));
                    app.approve_visual = None;
                    let verb = match c {
                        'y' => "approved",
                        'n' => "refused",
                        _ => "archiving instead:",
                    };
                    bulk(app, (lo..=hi.min(rows.len().saturating_sub(1))).collect(), k, verb);
                    let left = app.fixtures.approve.len();
                    app.sel.insert((ScreenId::Approve, ' '), lo.min(left.saturating_sub(1)));
                    return true;
                }
                (KeyCode::Char('e'), Some(start)) => {
                    let (lo, hi) = (start.min(app.sel(' ')), start.max(app.sel(' ')));
                    let at: Vec<(usize, usize)> = (lo..=hi)
                        .filter_map(|i| selected(app, i))
                        .filter(|&(g, i)| {
                            matches!(
                                app.fixtures.approve.groups[g].items[i].mail,
                                Some(locus_contract::MailDecision::Proposal(_))
                            )
                        })
                        .collect();
                    app.approve_visual = None;
                    if at.is_empty() {
                        app.note = Some("none of those is a mail filing".into());
                        return true;
                    }
                    let dests = crate::mail::destinations(
                        &app.fixtures.registry,
                        &crate::mail::key_names(),
                        &crate::mail::pairs(&app.fixtures),
                    );
                    app.approve_pick = Some(crate::mail::Picker {
                        at,
                        query: String::new(),
                        sel: 0,
                        dests,
                    });
                    return true;
                }
                (KeyCode::Char('Y'), Some(_)) => {
                    app.note = Some("in visual mode y approves the selection; esc leaves it".into());
                    return true;
                }
                _ => {}
            }
            if let Some(d) = nav(&k) {
                app.move_sel(' ', rows.len(), d);
                return true;
            }
            let page = isize::try_from(app.approve_page()).unwrap_or(10);
            if let KeyCode::Char(c @ ('e' | 'a')) = k.code
                && let Some(at) = selected(app, app.sel(' '))
            {
                let it = app.fixtures.approve.groups[at.0].items[at.1].clone();
                // e on a fact (it was c, C4): correct its value, as text (heuris H2); ⏎ approves it as written.
                if let (Some(id), 'e') = (it.fact, c) {
                    let value = it
                        .text
                        .split_once(" = ")
                        .map(|(_, v)| v.to_string())
                        .unwrap_or_default();
                    app.mode = crate::app::Mode::FactEdit(at, id, value);
                    return true;
                }
                if !matches!(it.mail, Some(locus_contract::MailDecision::Proposal(_))) {
                    app.note = Some("only a mail filing can be put somewhere else here".into());
                    return true;
                }
                if c == 'a' {
                    change_item(app, at, keryx_store::state::Action::Archive, "archive");
                } else {
                    let dests = crate::mail::destinations(
                        &app.fixtures.registry,
                        &crate::mail::key_names(),
                        &crate::mail::pairs(&app.fixtures),
                    );
                    app.approve_pick = Some(crate::mail::Picker {
                        at: vec![at],
                        query: String::new(),
                        sel: 0,
                        dests,
                    });
                }
                return true;
            }
            match k.code {
                KeyCode::PageDown => {
                    app.move_sel(' ', rows.len(), page);
                    return true;
                }
                KeyCode::PageUp => {
                    app.move_sel(' ', rows.len(), -page);
                    return true;
                }
                KeyCode::Home => {
                    app.move_sel(' ', rows.len(), -(rows.len() as isize));
                    return true;
                }
                KeyCode::End => {
                    app.move_sel(' ', rows.len(), rows.len() as isize);
                    return true;
                }
                _ => {}
            }
            let Some((key, text, to)) = rows.get(app.sel(' ')).cloned() else {
                return false;
            };
            // A date from mail (spec E6): y puts it on the calendar (or moves its event) through
            // kairosd, n says no for good; outside the live window both only say what they would do.
            let date = key
                .strip_prefix("approve:")
                .and_then(|r| r.split_once(':'))
                .and_then(|(g, i)| {
                    let g: usize = g.parse().ok()?;
                    let i: usize = i.parse().ok()?;
                    app.fixtures
                        .approve
                        .groups
                        .get(g)?
                        .items
                        .get(i)?
                        .date
                        .clone()
                        .map(|d| (g, i, d))
                });
            // Which application a date is for, when the mail did not say (←/→ through them).
            if let (Some((g, i, d)), KeyCode::Left | KeyCode::Right) = (&date, k.code)
                && d.choices.len() > 1
            {
                let n = d.choices.len();
                let at = d.choices.iter().position(|c| *c == d.for_id).unwrap_or(0);
                let next = if k.code == KeyCode::Right {
                    (at + 1) % n
                } else {
                    (at + n - 1) % n
                };
                let id = d.choices[next].clone();
                let name = app.fixtures.registry.get(&id).map_or(id.clone(), |p| p.name.clone());
                let old = app
                    .fixtures
                    .registry
                    .get(&d.for_id)
                    .map_or(d.for_id.clone(), |p| p.name.clone());
                let it = &mut app.fixtures.approve.groups[*g].items[*i];
                it.text = it.text.replacen(&old, &name, 1);
                if let Some(x) = it.date.as_mut() {
                    x.for_id = id;
                }
                return true;
            }
            if matches!(k.code, KeyCode::Left | KeyCode::Right) {
                app.note =
                    Some("← → choose which application a date from mail is for, when it could be several".into());
                return true;
            }
            // Mail from keryx (keryx-joins-locus X2): a draft to send, or a thread to file.
            let mail = key
                .strip_prefix("approve:")
                .and_then(|r| r.split_once(':'))
                .and_then(|(g, i)| {
                    let g: usize = g.parse().ok()?;
                    let i: usize = i.parse().ok()?;
                    app.fixtures
                        .approve
                        .groups
                        .get(g)?
                        .items
                        .get(i)?
                        .mail
                        .clone()
                        .map(|m| (g, i, m))
                });
            if let (Some((g, i, m)), KeyCode::Char(c @ ('y' | 'n'))) = (mail.clone(), k.code)
                && let Some(q) = &app.mail_queue
            {
                // Off the key's path: the item goes now, keryxd catches up behind.
                let what = text.clone();
                let action = to.clone().unwrap_or_default();
                // Decided alone: a stale one is decided on its thread as it is now (D2).
                let fresh = app.fixtures.approve.groups[g].items[i].stale;
                q.push(m, c == 'y', what, fresh);
                let waiting = q.waiting();
                app.mail_decided_at = Some(std::time::Instant::now());
                app.fixtures.approve.groups[g].items.remove(i);
                app.fixtures.approve.groups.retain(|x| !x.items.is_empty());
                app.note = Some(if c == 'y' {
                    format!("{action}: on its way ({waiting} with keryx)")
                } else {
                    format!("left as it is ({waiting} with keryx)")
                });
                return true;
            }
            if let (Some((g, i, m)), KeyCode::Char(c @ ('y' | 'n'))) = (mail, k.code)
                && let Some(live) = app.mail.clone()
            {
                match live.decide(&m, c == 'y') {
                    Ok(msg) => {
                        app.fixtures.approve.groups[g].items.remove(i);
                        app.fixtures.approve.groups.retain(|x| !x.items.is_empty());
                        app.note = Some(msg);
                    }
                    Err(e) => app.note = Some(format!("keryx said no: {e}")),
                }
                return true;
            }
            // A fact from mail (heuris H2.5): approved or rejected in the ledger, on the server.
            let fact = key
                .strip_prefix("approve:")
                .and_then(|r| r.split_once(':'))
                .and_then(|(g, i)| {
                    let g: usize = g.parse().ok()?;
                    let i: usize = i.parse().ok()?;
                    app.fixtures
                        .approve
                        .groups
                        .get(g)?
                        .items
                        .get(i)?
                        .fact
                        .map(|f| (g, i, f))
                });
            if let (Some((g, i, id)), KeyCode::Char(c @ ('y' | 'n'))) = (fact, k.code)
                && app.home_live
            {
                decide_fact(app, (g, i), id, c == 'y', None);
                return true;
            }
            // A learning goal's proposed curriculum (spec L3): agreed or refused on the server.
            let goal = key
                .strip_prefix("approve:")
                .and_then(|r| r.split_once(':'))
                .and_then(|(g, i)| {
                    let g: usize = g.parse().ok()?;
                    let i: usize = i.parse().ok()?;
                    app.fixtures
                        .approve
                        .groups
                        .get(g)?
                        .items
                        .get(i)?
                        .goal
                        .clone()
                        .map(|id| (g, i, id))
                });
            if let (Some((g, i, id)), KeyCode::Char(c @ ('y' | 'n'))) = (goal, k.code)
                && app.home_live
            {
                match crate::ui::learning::decide(&id, c == 'y') {
                    Ok(msg) => {
                        app.fixtures.approve.groups[g].items.remove(i);
                        app.fixtures.approve.groups.retain(|x| !x.items.is_empty());
                        app.note = Some(msg);
                    }
                    Err(e) => app.note = Some(format!("heuris said no: {e}")),
                }
                return true;
            }

            // A calendar change from kairos (round 7c): approved or refused here, the one place.
            let changeset = key
                .strip_prefix("approve:")
                .and_then(|r| r.split_once(':'))
                .and_then(|(g, i)| {
                    let g: usize = g.parse().ok()?;
                    let i: usize = i.parse().ok()?;
                    app.fixtures
                        .approve
                        .groups
                        .get(g)?
                        .items
                        .get(i)?
                        .changeset
                        .clone()
                        .map(|c| (g, i, c))
                });
            if let (Some((g, i, id)), KeyCode::Char(c @ ('y' | 'n'))) = (changeset.clone(), k.code)
                && let Some(live) = app.calendar.clone()
            {
                match live.decide(&id, c == 'y') {
                    Ok(msg) => {
                        app.fixtures.approve.groups[g].items.remove(i);
                        app.fixtures.approve.groups.retain(|x| !x.items.is_empty());
                        app.note = Some(format!("{}: {msg}", if c == 'y' { "approved" } else { "refused" }));
                    }
                    Err(e) => app.note = Some(format!("kairos said no: {e}")),
                }
                return true;
            }
            // A real changeset with no kairosd to send it to: say so, never mark it green.
            if changeset.is_some() && matches!(k.code, KeyCode::Char('y' | 'n')) && app.calendar.is_none() {
                app.note = Some("kairosd isn't connected in this window: nothing decided".into());
                return true;
            }
            if let (Some((g, i, d)), KeyCode::Char(c @ ('y' | 'n'))) = (date, k.code)
                && let Some(live) = app.calendar.clone()
            {
                let r = if c == 'n' {
                    crate::maildates::dismiss(&d.for_id, d.at)
                        .map(|_| "not putting it on the calendar".to_string())
                        .map_err(|e| e.to_string())
                } else {
                    match &d.moves {
                        Some((source, uid)) => live.move_to(source, uid, d.at),
                        None => live.add_for(&d.title, d.at, d.minutes, "Careers", &d.for_id),
                    }
                };
                match r {
                    Ok(msg) => {
                        app.fixtures.approve.groups[g].items.remove(i);
                        app.fixtures.approve.groups.retain(|x| !x.items.is_empty());
                        app.note = Some(msg);
                    }
                    Err(e) => app.note = Some(format!("kairos said no: {e}")),
                }
                return true;
            }
            match k.code {
                KeyCode::Char(_) if app.home_live && matches!(k.code, KeyCode::Char('y' | 'n')) => {
                    // Live, nothing above decided it: never mark it green as if it were done.
                    app.note = Some("this one isn't decided from here: nothing changed".into());
                }
                KeyCode::Char(c @ ('y' | 'n')) => {
                    approve_one(app, key, &text, to.as_deref(), c == 'y');
                    // Marked, not removed (fixtures): the next one comes up.
                    app.move_sel(' ', rows.len(), 1);
                }
                KeyCode::Char('Y') => {
                    let group = key.split(':').nth(1).unwrap_or_default().to_string();
                    // Facts are decided one at a time: each is something you will be told as
                    // true from then on (heuris H2.5). Y would mark them here and change nothing.
                    if let Some(g) = group
                        .parse::<usize>()
                        .ok()
                        .and_then(|g| app.fixtures.approve.groups.get(g))
                        && g.items.iter().any(|i| i.fact.is_some() || i.goal.is_some())
                    {
                        app.note = Some("facts and curricula are agreed one at a time: y or n on each".into());
                        return true;
                    }
                    // A mail group (X2) is decided in keryx, every item in it.
                    if let (Some(q), Some(g)) = (&app.mail_queue, group.parse::<usize>().ok())
                        && let Some(grp) = app.fixtures.approve.groups.get(g)
                        && grp.items.iter().any(|i| i.mail.is_some())
                    {
                        // Y skips what changed since it was proposed: those stay, each to be
                        // decided alone (keryxd would refuse them in a pile anyway).
                        let all: Vec<_> = grp
                            .items
                            .iter()
                            .filter(|i| !i.stale)
                            .filter_map(|i| Some((i.mail.clone()?, i.text.clone())))
                            .collect();
                        for (m, what) in &all {
                            q.push(m.clone(), true, what.clone(), false);
                        }
                        app.mail_decided_at = Some(std::time::Instant::now());
                        app.fixtures.approve.groups[g]
                            .items
                            .retain(|i| i.stale || i.mail.is_none());
                        let left = app.fixtures.approve.groups[g].items.len();
                        app.fixtures.approve.groups.retain(|x| !x.items.is_empty());
                        app.note = Some(if left > 0 {
                            format!(
                                "approved the group: {} on their way to keryx · {left} changed since, left to decide one by one",
                                all.len()
                            )
                        } else {
                            format!("approved the group: {} on their way to keryx", all.len())
                        });
                        return true;
                    }
                    if let (Some(live), Some(g)) = (app.mail.clone(), group.parse::<usize>().ok())
                        && let Some(grp) = app.fixtures.approve.groups.get(g)
                        && grp.items.iter().any(|i| i.mail.is_some())
                    {
                        let all: Vec<_> = grp.items.iter().filter_map(|i| i.mail.clone()).collect();
                        let ok = all.iter().filter(|m| live.decide(m, true).is_ok()).count();
                        app.fixtures.approve.groups.remove(g);
                        app.note = Some(format!("approved the group: {ok} of {}", all.len()));
                        return true;
                    }
                    // A calendar group is decided in kairosd, every changeset in it. Without this
                    // Y fell through to the fixtures' marking: the items went green and kairos
                    // never heard (15 Nov).
                    if let Some(g) = group.parse::<usize>().ok()
                        && let Some(grp) = app.fixtures.approve.groups.get(g)
                        && grp.items.iter().any(|i| i.changeset.is_some())
                    {
                        let Some(live) = app.calendar.clone() else {
                            app.note = Some("kairosd isn't connected in this window: nothing approved".into());
                            return true;
                        };
                        let ids: Vec<String> = grp.items.iter().filter_map(|i| i.changeset.clone()).collect();
                        let mut failed = Vec::new();
                        for id in &ids {
                            if let Err(e) = live.decide(id, true) {
                                failed.push(e);
                            }
                        }
                        let ok = ids.len() - failed.len();
                        if failed.is_empty() {
                            app.fixtures.approve.groups.remove(g);
                        }
                        app.note = Some(match failed.first() {
                            None => format!("approved the group: {ok} calendar change(s)"),
                            Some(e) => format!("approved {ok} of {}; kairos said no: {e}", ids.len()),
                        });
                        return true;
                    }
                    // Anything else live (dates from mail): one at a time, with y on each. Y here
                    // turned them green and told kairos nothing (16 Nov).
                    if app.home_live {
                        app.note = Some("these are added one at a time: y on each".into());
                        return true;
                    }
                    let mut n = 0;
                    for (k2, t2, to2) in rows.iter().filter(|r| r.0.split(':').nth(1) == Some(group.as_str())) {
                        approve_one(app, k2.clone(), t2, to2.as_deref(), true);
                        n += 1;
                    }
                    app.note = Some(format!("approved the group: {n} items"));
                }
                KeyCode::Enter => {
                    app.sel.insert((ScreenId::ApproveItem, ' '), 0);
                    app.open(ScreenId::ApproveItem);
                }
                _ => return false,
            }
            true
        }
        ScreenId::AutoLog => {
            let n = app.fixtures.autolog.entries.len();
            if let Some(d) = nav(&k) {
                app.move_sel(' ', n, d);
                return true;
            }
            if k.code == KeyCode::Char('u') {
                let i = app.sel(' ');
                if let Some(e) = app.fixtures.autolog.entries.get(i).cloned() {
                    if let (Some(id), true) = (e.fact, e.undo) {
                        // A fact written from mail: retired in the ledger, the value it replaced
                        // restored (heuris H2.5).
                        match crate::live::server_locus(&["facts".into(), "undo".into(), "--id".into(), id.to_string()])
                        {
                            Ok(msg) => {
                                app.fixtures.autolog.entries[i].undo = false;
                                app.mark(
                                    format!("log:{i}"),
                                    Mark::Undone,
                                    msg.lines().last().unwrap_or("undone").to_string(),
                                );
                            }
                            Err(e) => app.note = Some(format!("heuris said no: {e}")),
                        }
                    } else if e.undo {
                        app.mark(format!("log:{i}"), Mark::Undone, format!("would undo: {}", e.text));
                    } else {
                        app.note = Some("that one cannot be undone".into());
                    }
                }
                return true;
            }
            false
        }
        _ => false,
    }
}

/// What an item is, whatever position it is at: a refresh rebuilds the list.
fn item_key(it: &ApproveItem) -> String {
    if let Some(f) = it.fact {
        return format!("fact:{f}");
    }
    if let Some(g) = &it.goal {
        return format!("goal:{g}");
    }
    if let Some(cs) = &it.changeset {
        return format!("cs:{cs}");
    }
    if let Some(m) = &it.mail {
        return format!("mail:{m:?}");
    }
    if let Some(d) = &it.date {
        return format!("date:{}:{}:{:?}", d.thread, d.for_id, d.at);
    }
    format!("text:{}", it.text)
}

/// Where the cursor and an open picker point, by what they point at, before a refresh.
pub struct Anchor {
    sel: Option<String>,
    picker: Vec<String>,
}

pub fn anchor(app: &App) -> Anchor {
    let key_at = |idx: usize| selected(app, idx).map(|(g, i)| item_key(&app.fixtures.approve.groups[g].items[i]));
    Anchor {
        sel: key_at(app.sel.get(&(ScreenId::Approve, ' ')).copied().unwrap_or(0)),
        picker: app
            .approve_pick
            .as_ref()
            .map(|p| {
                p.at.iter()
                    .filter_map(|&(g, i)| app.fixtures.approve.groups.get(g)?.items.get(i).map(item_key))
                    .collect()
            })
            .unwrap_or_default(),
    }
}

/// After a refresh (16 Nov): the groups in one fixed order by kind (each source put its own
/// groups first, so the list reordered every minute and y could decide a different item);
/// facts decided here stay hidden until the server stops listing them; the cursor and an open
/// picker follow their items; position-keyed marks are dropped, since they no longer name the
/// same items.
pub fn settle(app: &mut App, before: Anchor) {
    let decided: std::collections::HashSet<u64> = app.fact_undo.iter().map(|d| d.id).collect();
    let groups = &mut app.fixtures.approve.groups;
    for g in groups.iter_mut() {
        g.items.retain(|it| it.fact.is_none_or(|f| !decided.contains(&f)));
    }
    groups.retain(|g| !g.items.is_empty());
    groups.sort_by_key(|g| match g.kind {
        locus_contract::ApproveKind::Calendar => 0,
        locus_contract::ApproveKind::Date => 1,
        locus_contract::ApproveKind::Fact => 2,
        locus_contract::ApproveKind::Curriculum => 3,
        locus_contract::ApproveKind::MailSend => 4,
        locus_contract::ApproveKind::MailFiling => 5,
    });
    if app.home_live {
        app.marks
            .retain(|k, _| !k.starts_with("approve:") && !k.starts_with("log:"));
    }
    let find = |app: &App, key: &str| {
        visible(app)
            .iter()
            .position(|&(g, i)| item_key(&app.fixtures.approve.groups[g].items[i]) == key)
    };
    if let Some(k) = &before.sel
        && let Some(idx) = find(app, k)
    {
        app.sel.insert((ScreenId::Approve, ' '), idx);
    }
    if !before.picker.is_empty() {
        let at: Vec<(usize, usize)> = before
            .picker
            .iter()
            .filter_map(|k| find(app, k).and_then(|idx| selected(app, idx)))
            .collect();
        if at.is_empty() {
            app.approve_pick = None;
            app.note = Some("the item you were filing went from the list: nothing filed".into());
        } else if let Some(p) = app.approve_pick.as_mut() {
            p.at = at;
        }
    }
}
