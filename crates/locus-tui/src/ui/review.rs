//! Review (spec R, R3): one card at a time on the left, Anki's statistics on the right (below,
//! in a narrow window). His words (20 Dec): "review cards in an anki style way and see a nice
//! anki style card reviewal visualisation".
//!
//! Space shows the answer, then 1 again, 2 hard, 3 good (space again is good, as in Anki); each
//! grade's next interval is drawn under the card. `w` says the card itself is wrong (with a
//! note: it goes back to a learning session to be fixed), `s` suspends it, `e` rewrites the
//! prompt or, once shown, the answer, `u` undoes the last. The session's state and the server
//! are `crate::review`'s.

use crate::app::App;
use crate::review::{Card, Export, Input, next_interval, span};
use crate::ui::widgets::*;
use crate::ui::{esc_back, frame, title, truncate};
use locus_theme::{SEP, c, glyph};
use ratatui::Frame;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::Style;
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;

/// Review's own keys, after the shared table (u undoes, e edits, as everywhere).
pub const KEYS: &[(&str, &str)] = &[
    ("␣ ⏎", "show the answer; then good"),
    ("1 2 3", "again, hard, good"),
    ("w", "the card is wrong (a note, then back to a session)"),
    ("f", "reword: unhelpful or confusing (a note, then back to a session)"),
    ("s", "suspend the card"),
];

pub fn key(app: &mut App, k: KeyEvent) -> bool {
    let r = &mut app.review;
    if let Some(input) = r.input.as_mut() {
        match k.code {
            KeyCode::Esc => {
                r.input = None;
                app.note = Some("not changed".into());
            }
            KeyCode::Enter => {
                let done = r.input.take();
                app.note = match done {
                    Some(Input::Wrong(rework, note)) => r.wrong(note, rework),
                    Some(Input::Edit(answer, text)) => r.edit(answer, text),
                    None => None,
                };
            }
            KeyCode::Backspace => match input {
                Input::Wrong(_, s) | Input::Edit(_, s) => {
                    s.pop();
                }
            },
            KeyCode::Char(ch) if !k.modifiers.contains(KeyModifiers::CONTROL) => match input {
                Input::Wrong(_, s) | Input::Edit(_, s) => s.push(ch),
            },
            _ => {}
        }
        return true;
    }
    let ctrl = k.modifiers.contains(KeyModifiers::CONTROL);
    match k.code {
        KeyCode::Char('r') if ctrl => {
            app.note = r
                .send(crate::review::Job::Fetch)
                .or(Some("asking the server again".into()));
            true
        }
        KeyCode::Char('u') => {
            app.note = r.undo();
            true
        }
        _ if r.current().is_none() => match k.code {
            KeyCode::Char(' ' | '1' | '2' | '3' | 'w' | 'f' | 's' | 'e') | KeyCode::Enter => {
                app.note = Some("no card in front: done for today".into());
                true
            }
            _ => false,
        },
        KeyCode::Char(' ') | KeyCode::Enter if !r.revealed => {
            r.revealed = true;
            true
        }
        KeyCode::Char(' ') | KeyCode::Enter => {
            app.note = r.grade(3);
            true
        }
        KeyCode::Char(ch @ '1'..='3') if r.revealed => {
            app.note = r.grade(ch as u8 - b'0');
            true
        }
        KeyCode::Char('1'..='3') => {
            app.note = Some("␣ shows the answer first".into());
            true
        }
        KeyCode::Char('w') => {
            r.input = Some(Input::Wrong(false, String::new()));
            true
        }
        KeyCode::Char('f') => {
            r.input = Some(Input::Wrong(true, String::new()));
            true
        }
        KeyCode::Char('s') => {
            app.note = r.suspend();
            true
        }
        KeyCode::Char('e') => {
            let answer = r.revealed;
            let text = r
                .current()
                .map(|c| if answer { c.answer.clone() } else { c.prompt.clone() })
                .unwrap_or_default();
            r.input = Some(Input::Edit(answer, text));
            true
        }
        _ => false,
    }
}

pub fn draw(f: &mut Frame, area: Rect, app: &App) {
    let r = &app.review;
    let left = r.queue.len();
    let extra = match &r.export {
        Some(_) => format!("{left} left{SEP}{} done today", r.done_today()),
        None => String::new(),
    };
    let mut right = Line::from(Vec::<Span>::new());
    if !r.pending.is_empty() {
        right
            .spans
            .push(Span::styled(format!(" {} sending ", r.pending.len()), st("peach")));
    }
    right.spans.extend(esc_back().spans);
    let inner = frame(f, area, title("review", &extra), Some(right));
    if inner.width < 20 || inner.height < 6 {
        return;
    }
    let (card_r, stats_r) = if inner.width >= 90 {
        let sw = (inner.width / 2).min(64);
        let [a, _, b] =
            Layout::horizontal([Constraint::Min(30), Constraint::Length(1), Constraint::Length(sw)]).areas(inner);
        (a, b)
    } else {
        let ch = (inner.height / 2).max(8).min(inner.height);
        let [a, b] = Layout::vertical([Constraint::Length(ch), Constraint::Min(0)]).areas(inner);
        (a, b)
    };
    draw_card(f, card_r, app);
    if stats_r.height > 0 {
        draw_stats(f, stats_r, app);
    }
}

/// Words onto lines of at most `width` columns, keeping his line breaks (code in an answer).
pub(crate) fn wrap(text: &str, width: usize) -> Vec<String> {
    let width = width.max(10);
    let mut out = Vec::new();
    for para in text.lines() {
        if para.chars().count() <= width {
            out.push(para.to_string());
            continue;
        }
        let mut cur = String::new();
        for word in para.split_whitespace() {
            if !cur.is_empty() && cur.chars().count() + 1 + word.chars().count() > width {
                out.push(std::mem::take(&mut cur));
            }
            if !cur.is_empty() {
                cur.push(' ');
            }
            cur.push_str(word);
        }
        out.push(cur);
    }
    out
}

fn draw_card(f: &mut Frame, area: Rect, app: &App) {
    let r = &app.review;
    let w = area.width;
    let text_w = usize::from(w.saturating_sub(4));
    let Some(card) = r.current() else {
        return draw_done(f, area, app);
    };
    let n = r.done.len() + 1;
    let mut out = vec![rule(
        if card.is_new { "new card" } else { "review" },
        &format!("{}{SEP}{}", card.goal, card.track),
        None,
        true,
        w,
    )];
    let mut meta = String::new();
    if let Some(t) = &card.topic_title {
        meta.push_str(t);
    }
    if !card.is_new {
        if !meta.is_empty() {
            meta.push_str(SEP);
        }
        meta.push_str(&format!("every {}", span(card.interval)));
        if card.lapses > 0 {
            meta.push_str(&format!("{SEP}failed {}×", card.lapses));
        }
    }
    out.push(Line::from(Span::styled(
        format!("  {}", truncate(&format!("#{n} · {meta}"), text_w)),
        dim(),
    )));
    out.push(Line::from(""));
    for l in wrap(&card.prompt, text_w) {
        out.push(Line::from(Span::styled(format!("  {l}"), bold(st("text")))));
    }
    if r.revealed {
        out.push(Line::from(""));
        out.push(Line::from(Span::styled(
            format!("  {}", "╌".repeat(text_w.min(40))),
            st("surface2"),
        )));
        for l in wrap(&card.answer, text_w) {
            out.push(Line::from(Span::styled(format!("  {l}"), st("green"))));
        }
        out.push(Line::from(""));
        let from = match &card.quote {
            Some(q) => format!("from a {} moment: “{}”", card.moment, q.trim()),
            None => format!("from a {} moment", card.moment),
        };
        for l in wrap(&from, text_w) {
            out.push(Line::from(Span::styled(format!("  {l}"), dim())));
        }
    }
    let foot = 3u16.min(area.height);
    let [body, bottom] = Layout::vertical([Constraint::Min(0), Constraint::Length(foot)]).areas(area);
    f.render_widget(Paragraph::new(out), body);
    f.render_widget(Paragraph::new(card_foot(card, app, w)), bottom);
}

/// The grades and what each would do, or the line being typed.
fn card_foot(card: &Card, app: &App, w: u16) -> Vec<Line<'static>> {
    let r = &app.review;
    let mut out = vec![rule("", "", None, false, w)];
    if let Some(input) = &r.input {
        let (label, text) = match input {
            Input::Wrong(false, s) => ("what is wrong: ", s.clone()),
            Input::Wrong(true, s) => ("why reword it: ", s.clone()),
            Input::Edit(true, s) => ("answer: ", s.clone()),
            Input::Edit(false, s) => ("prompt: ", s.clone()),
        };
        let room = usize::from(w).saturating_sub(label.len() + 4);
        let shown: String = {
            let n = text.chars().count();
            text.chars().skip(n.saturating_sub(room)).collect()
        };
        out.push(Line::from(vec![
            Span::styled(format!(" {label}"), st("yellow")),
            Span::raw(shown),
            Span::styled("▏", st("blue")),
        ]));
        out.push(Line::from(
            locus_theme::hints(&[("⏎", "save"), ("esc", "cancel")]).spans,
        ));
        return out;
    }
    if !r.revealed {
        out.push(Line::from(vec![
            Span::styled("  ␣ ", bold(keyst())),
            Span::styled("show the answer", st("text")),
        ]));
        out.push(Line::from(
            [
                vec![Span::raw("  ")],
                locus_theme::hints(&[("w", "wrong"), ("f", "reword"), ("s", "suspend"), ("u", "undo")]).spans,
            ]
            .concat(),
        ));
        return out;
    }
    let mut g = vec![Span::raw("  ")];
    for (k, name, col) in [(1u8, "again", "red"), (2, "hard", "peach"), (3, "good", "green")] {
        let ivl = next_interval(card.interval, card.ease, card.reps, k);
        g.push(Span::styled(format!("{k} "), bold(st(col))));
        g.push(Span::styled(format!("{name} "), st("text")));
        g.push(Span::styled(format!("{}  ", span(ivl)), dim()));
    }
    g.push(Span::styled("␣", keyst()));
    g.push(Span::styled(" good", dim()));
    out.push(Line::from(g));
    out.push(Line::from(
        [
            vec![Span::raw("  ")],
            locus_theme::hints(&[("w", "wrong"), ("f", "reword"), ("s", "suspend"), ("u", "undo")]).spans,
        ]
        .concat(),
    ));
    out
}

fn draw_done(f: &mut Frame, area: Rect, app: &App) {
    let r = &app.review;
    let w = area.width;
    let mut out = vec![rule("review", "", None, true, w), Line::from("")];
    match (&r.export, &r.error) {
        (None, None) => out.push(Line::from(Span::styled("  asking the server…", dim()))),
        (None, Some(e)) => out.push(Line::from(vec![
            Span::styled(format!("  {} ", glyph::FAILED), st("red")),
            Span::styled("server not reached: ", st("red")),
            Span::styled(e.clone(), dim()),
        ])),
        (Some(e), _) => {
            out.push(Line::from(vec![
                Span::styled(format!("  {} ", glyph::DONE), bold(st("green"))),
                Span::styled("Done for today", bold(st("green"))),
            ]));
            out.push(Line::from(""));
            let tomorrow = e.stats.forecast.get(1).copied().unwrap_or(0);
            out.push(Line::from(Span::styled(
                format!(
                    "  {} reviewed today{SEP}{tomorrow} due tomorrow{SEP}{} new waiting",
                    r.done_today(),
                    e.new_waiting
                ),
                st("text"),
            )));
            if let Some(err) = &r.error {
                out.push(Line::from(Span::styled(format!("  (last read failed: {err})"), dim())));
            }
            if !r.done.is_empty() {
                out.push(Line::from(""));
                out.push(Line::from(
                    [
                        vec![Span::raw("  ")],
                        locus_theme::hints(&[("u", "undo the last")]).spans,
                    ]
                    .concat(),
                ));
            }
        }
    }
    f.render_widget(Paragraph::new(out), area);
}

const SHADES: [&str; 5] = ["·", "░", "▒", "▓", "█"];

fn shade(n: u32, max: u32) -> (usize, &'static str) {
    if n == 0 {
        return (0, "surface1");
    }
    let q = (n as f32 / max.max(1) as f32 * 4.0).ceil() as usize;
    (q.clamp(1, 4), "green")
}

/// The statistics pane: today, a year of reviews, the next 30 days, cards by stage per track.
fn draw_stats(f: &mut Frame, area: Rect, app: &App) {
    let w = area.width;
    let Some(e) = &app.review.export else {
        f.render_widget(Paragraph::new(vec![rule("statistics", "", None, false, w)]), area);
        return;
    };
    let mut out = Vec::new();
    today_lines(e, app, w, &mut out);
    heat_lines(e, w, &mut out);
    forecast_lines(e, w, &mut out);
    stage_lines(e, w, &mut out);
    f.render_widget(Paragraph::new(out), area);
}

fn today_lines(e: &Export, app: &App, w: u16, out: &mut Vec<Line<'static>>) {
    let t = &e.stats.today;
    let done = app.review.done_today();
    let left = app.review.queue.len() as u32;
    let all = done + left;
    let streak = e.stats.streak + u32::from(t.done == 0 && done > 0);
    out.push(rule(
        "today",
        &format!(
            "{done} of {all}{SEP}streak {streak}, best {}",
            e.stats.best_streak.max(streak)
        ),
        None,
        false,
        w,
    ));
    let bw = usize::from(w).saturating_sub(4).max(4);
    let frac = if all == 0 { 1.0 } else { done as f32 / all as f32 };
    let mut l = vec![Span::raw(" ")];
    l.extend(bar(frac, bw, None, c("green")));
    out.push(Line::from(l));
    out.push(Line::from(vec![
        Span::styled(format!(" {} due", t.due_left), st("blue")),
        Span::styled(format!("{SEP}{} new", t.new_left), st("text")),
        Span::styled(format!("{SEP}{} again", t.again), st("red")),
        Span::styled(format!("{SEP}{:.0} min", t.minutes), dim()),
    ]));
}

/// A year of reviews as GitHub draws it: a column a week, Monday on top, today bottom right.
fn heat_lines(e: &Export, w: u16, out: &mut Vec<Line<'static>>) {
    let heat = &e.stats.heat;
    let weeks_fit = usize::from(w).saturating_sub(4);
    let today =
        chrono::NaiveDate::parse_from_str(&e.today, "%Y-%m-%d").unwrap_or_else(|_| chrono::Local::now().date_naive());
    use chrono::Datelike;
    let dow = today.weekday().num_days_from_monday() as usize; // 0 Monday
    // Days in the grid: whole weeks back to fit, today in the last column at its weekday.
    let weeks = weeks_fit.clamp(1, 53);
    let total = (weeks - 1) * 7 + dow + 1;
    let max = heat.iter().copied().max().unwrap_or(0);
    let year: u32 = heat.iter().sum();
    out.push(rule(
        "reviews",
        &format!("{weeks} weeks{SEP}{year} in a year"),
        None,
        false,
        w,
    ));
    let labels = ["mo", "  ", "we", "  ", "fr", "  ", "su"];
    for (row, label) in labels.iter().enumerate() {
        let mut l = vec![Span::styled(format!(" {label} "), dim())];
        for col in 0..weeks {
            let idx = col * 7 + row; // position in the grid, 0 = oldest
            if idx >= total {
                l.push(Span::raw(" "));
                continue;
            }
            let back = total - 1 - idx; // days before today
            let n = heat
                .len()
                .checked_sub(1 + back)
                .and_then(|i| heat.get(i))
                .copied()
                .unwrap_or(0);
            let (q, col_name) = shade(n, max);
            let style = if back == 0 {
                bold(st("yellow"))
            } else {
                Style::default().fg(c(col_name))
            };
            l.push(Span::styled(SHADES[q], style));
        }
        out.push(Line::from(l));
    }
}

const EIGHTHS: [&str; 9] = [" ", "▁", "▂", "▃", "▄", "▅", "▆", "▇", "█"];

/// Cards due each of the next 30 days, as bars four rows tall.
fn forecast_lines(e: &Export, w: u16, out: &mut Vec<Line<'static>>) {
    let fc = &e.stats.forecast;
    let days = fc.len().min(usize::from(w).saturating_sub(6) / 2).max(1);
    let fc = &fc[..days.min(fc.len())];
    let max = fc.iter().copied().max().unwrap_or(0);
    let week: u32 = fc.iter().skip(1).take(7).sum();
    out.push(rule(
        "due",
        &format!("next {days} days{SEP}{week} this week"),
        None,
        false,
        w,
    ));
    const ROWS: usize = 4;
    if max == 0 {
        out.push(Line::from(Span::styled(
            "    nothing due yet: cards get dates as you grade them",
            dim(),
        )));
        return;
    }
    for row in (0..ROWS).rev() {
        let label = if row == ROWS - 1 {
            format!("{max:>3} ")
        } else {
            "    ".into()
        };
        let mut l = vec![Span::styled(label, dim())];
        for (i, &n) in fc.iter().enumerate() {
            let h = if max == 0 {
                0
            } else {
                (n as f32 / max as f32 * (ROWS * 8) as f32).round() as usize
            };
            let cell = h.saturating_sub(row * 8).min(8);
            let col = if i == 0 { "peach" } else { "blue" };
            l.push(Span::styled(EIGHTHS[cell], st(col)));
            l.push(Span::raw(" "));
        }
        out.push(Line::from(l));
    }
    let axis_w = days * 2;
    let mut axis = format!("    today{}", " ".repeat(axis_w.saturating_sub(5 + 3)));
    axis.push_str(&format!("+{days}"));
    out.push(Line::from(Span::styled(axis, dim())));
}

/// Cards by stage on each track, as stacked bars, with each track's pass rate.
fn stage_lines(e: &Export, w: u16, out: &mut Vec<Line<'static>>) {
    let ret = e.stats.retention.get("all");
    let pass = match ret {
        Some(r) if r.of > 0 => format!("pass {}% of {}{SEP}30 days", r.passed * 100 / r.of, r.of),
        _ => "no true reviews yet".into(),
    };
    out.push(rule("cards", &pass, None, false, w));
    let name_w = 18usize;
    let bar_w = usize::from(w).saturating_sub(name_w + 12).max(4);
    let max = e.stats.stages.iter().map(|s| s.total()).max().unwrap_or(0).max(1);
    for s in &e.stats.stages {
        if s.total() == 0 && s.suspended == 0 && s.flagged == 0 {
            continue;
        }
        let mut l = vec![Span::styled(
            format!(" {:<name_w$}", truncate(&s.track, name_w - 1)),
            st("text"),
        )];
        let total = s.total();
        let width_of = |n: u32| -> usize { (n as usize * bar_w).div_ceil(max as usize) };
        let mut used = 0;
        for (n, col) in [
            (s.mature, "teal"),
            (s.young, "green"),
            (s.learning, "peach"),
            (s.new, "blue"),
        ] {
            let k = width_of(n).min(bar_w - used);
            used += k;
            l.push(Span::styled("█".repeat(k), st(col)));
        }
        l.push(Span::raw(" ".repeat(bar_w - used)));
        l.push(Span::styled(format!(" {total:>3}"), dim()));
        let pr = e.stats.retention.get(&s.track).filter(|r| r.of > 0);
        l.push(Span::styled(
            match pr {
                Some(r) => format!(" {:>3}%", r.passed * 100 / r.of),
                None => "     ".into(),
            },
            dim(),
        ));
        out.push(Line::from(l));
    }
    out.push(Line::from(vec![
        Span::raw(" "),
        Span::styled("█", st("blue")),
        Span::styled(" new  ", dim()),
        Span::styled("█", st("peach")),
        Span::styled(" learning  ", dim()),
        Span::styled("█", st("green")),
        Span::styled(" young  ", dim()),
        Span::styled("█", st("teal")),
        Span::styled(" mature", dim()),
    ]));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wrapping_keeps_his_line_breaks() {
        assert_eq!(wrap("a\nb", 20), ["a", "b"]);
        assert_eq!(wrap("one two three four", 10), ["one two", "three four"]);
    }

    #[test]
    fn review_keys_are_free_of_the_shared_table() {
        for (k, _) in KEYS {
            for one in k.split_whitespace() {
                assert!(locus_theme::keys::app_key_is_free(one), "{one}");
            }
        }
    }
}
