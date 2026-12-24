//! Answers (spec A, A3b): the questions he wrote in margins, answered from his library and
//! sources, one at a time, with Understood and Still unclear (the phone's Answers widget, here).
//! `R` on Home.
//!
//! On the left (in a wide window) the open questions; on the right the one in front: his
//! question, the line it sits on, the answer, and each source with the words it was quoted for.
//! `y` understood and `n` still unclear (with an optional note, for the deeper answer) are the
//! shared table's yes and no, used as such; `u` undoes the last, as everywhere. The state and
//! the server are `crate::answers`'s.

use crate::answers::Answer;
use crate::app::App;
use crate::ui::review::wrap;
use crate::ui::widgets::*;
use crate::ui::{esc_back, frame, title, truncate};
use locus_theme::{SEP, glyph};
use ratatui::Frame;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;

/// The screen's own keys, after the shared table (y understood, n still unclear, u undo: drawn
/// under the answer, since the table's help names them only as yes, no and undo).
pub const KEYS: &[(&str, &str)] = &[("↑ ↓ j k", "through the answers"), ("␣", "scroll the answer")];

/// What the empty screen says.
pub const EMPTY: &str = "No answers waiting. Questions you write in margins are answered within the hour or two.";

pub fn key(app: &mut App, k: KeyEvent) -> bool {
    let a = &mut app.answers;
    if let Some(input) = a.input.as_mut() {
        match k.code {
            KeyCode::Esc => {
                a.input = None;
                app.note = Some("not changed".into());
            }
            KeyCode::Enter => {
                let note = a.input.take().unwrap_or_default();
                app.note = a.unclear(note);
            }
            KeyCode::Backspace => {
                input.pop();
            }
            KeyCode::Char(ch) if !k.modifiers.contains(KeyModifiers::CONTROL) => input.push(ch),
            _ => {}
        }
        return true;
    }
    let ctrl = k.modifiers.contains(KeyModifiers::CONTROL);
    match k.code {
        KeyCode::Char('r') if ctrl => {
            app.note = a.refresh();
            true
        }
        KeyCode::Char('u') => {
            app.note = a.undo();
            true
        }
        KeyCode::Down | KeyCode::Char('j') => {
            a.move_by(1);
            true
        }
        KeyCode::Up | KeyCode::Char('k') => {
            a.move_by(-1);
            true
        }
        KeyCode::Char('y' | 'n' | ' ') if a.current().is_none() => {
            app.note = Some("no answer in front".into());
            true
        }
        KeyCode::Char(' ') => {
            // On by a page; past the end, back to the top.
            a.scroll = if a.scroll >= a.over.get() {
                0
            } else {
                a.scroll.saturating_add(8)
            };
            true
        }
        KeyCode::Char('y') => {
            app.note = a.understood();
            true
        }
        KeyCode::Char('n') => {
            a.input = Some(String::new());
            true
        }
        _ => false,
    }
}

pub fn draw(f: &mut Frame, area: Rect, app: &App) {
    let a = &app.answers;
    let extra = match &a.export {
        Some(e) => {
            let mut s = format!("{} to read", a.list.len());
            if e.counts.unclear > 0 {
                s.push_str(&format!("{SEP}{} being answered again", e.counts.unclear));
            }
            if e.counts.pending > 0 {
                s.push_str(&format!("{SEP}{} waiting for an answer", e.counts.pending));
            }
            s
        }
        None => String::new(),
    };
    let mut right = Line::from(Vec::<Span>::new());
    if !a.pending.is_empty() {
        right
            .spans
            .push(Span::styled(format!(" {} sending ", a.pending.len()), st("peach")));
    }
    right.spans.extend(esc_back().spans);
    let inner = frame(f, area, title("answers", &extra), Some(right));
    if inner.width < 20 || inner.height < 6 {
        return;
    }
    if a.current().is_none() {
        return draw_empty(f, inner, app);
    }
    if inner.width >= 100 {
        let lw = (inner.width / 3).min(44);
        let [l, _, r] =
            Layout::horizontal([Constraint::Length(lw), Constraint::Length(1), Constraint::Min(40)]).areas(inner);
        draw_list(f, l, app);
        draw_answer(f, r, app);
    } else {
        draw_answer(f, inner, app);
    }
}

fn draw_list(f: &mut Frame, area: Rect, app: &App) {
    let a = &app.answers;
    let w = area.width;
    let text_w = usize::from(w.saturating_sub(4));
    let mut out = vec![rule("questions", "", None, false, w)];
    // Two rows each: the question, then where it was asked; scrolled to keep the one in front.
    let per = 2usize;
    let room = usize::from(area.height.saturating_sub(1)) / per;
    let first = a.sel.saturating_sub(room.saturating_sub(1));
    for (i, q) in a.list.iter().enumerate().skip(first).take(room) {
        let on = i == a.sel;
        out.push(Line::from(vec![
            Span::styled(if on { " ▸ " } else { "   " }, st("blue")),
            Span::styled(
                truncate(&q.question, text_w),
                if on { bold(st("text")) } else { st("text") },
            ),
        ]));
        out.push(Line::from(Span::styled(
            format!("   {}", truncate(&q.place(), text_w)),
            dim(),
        )));
    }
    f.render_widget(Paragraph::new(out), area);
}

/// The answer in front, as lines (scrolled in `draw_answer`).
pub fn answer_lines(q: &Answer, n: usize, of: usize, w: u16) -> Vec<Line<'static>> {
    let text_w = usize::from(w.saturating_sub(4));
    let mut out = vec![rule("answer", &format!("{n} of {of}"), None, true, w)];
    let mut meta = q.place();
    if q.depth > 0 {
        meta.push_str(&format!("{SEP}a deeper answer, as you asked"));
    }
    out.push(Line::from(Span::styled(
        format!("  {}", truncate(&meta, text_w)),
        dim(),
    )));
    out.push(Line::from(""));
    for l in wrap(&q.question, text_w) {
        out.push(Line::from(Span::styled(format!("  {l}"), bold(st("yellow")))));
    }
    if let Some(line) = q.line.as_deref().map(str::trim).filter(|l| !l.is_empty()) {
        for l in wrap(&format!("“{line}”"), text_w.saturating_sub(2)) {
            out.push(Line::from(Span::styled(format!("    {l}"), dim())));
        }
    }
    out.push(Line::from(""));
    for l in wrap(q.answer.as_deref().unwrap_or(""), text_w) {
        out.push(Line::from(Span::styled(format!("  {l}"), st("text"))));
    }
    if !q.sources.is_empty() {
        out.push(Line::from(""));
        out.push(Line::from(Span::styled("  sources", bold(st("subtext0")))));
        for (i, s) in q.sources.iter().enumerate() {
            out.push(Line::from(vec![
                Span::styled(format!("  {} ", i + 1), st("blue")),
                Span::styled(truncate(&s.title, text_w.saturating_sub(4)), st("text")),
            ]));
            if !s.quote.trim().is_empty() {
                for l in wrap(&format!("“{}”", s.quote.trim()), text_w.saturating_sub(4)) {
                    out.push(Line::from(Span::styled(format!("    {l}"), dim())));
                }
            }
            out.push(Line::from(Span::styled(format!("    {}", s.ptr), st("surface2"))));
        }
    }
    out
}

fn draw_answer(f: &mut Frame, area: Rect, app: &App) {
    let a = &app.answers;
    let Some(q) = a.current() else { return };
    let w = area.width;
    let lines = answer_lines(q, a.sel + 1, a.list.len(), w);
    let foot = 3u16.min(area.height);
    let [body, bottom] = Layout::vertical([Constraint::Min(0), Constraint::Length(foot)]).areas(area);
    let over = (lines.len() as u16).saturating_sub(body.height);
    a.over.set(over);
    let scroll = a.scroll.min(over);
    f.render_widget(Paragraph::new(lines).scroll((scroll, 0)), body);
    f.render_widget(Paragraph::new(foot_lines(app, w, over > 0)), bottom);
}

fn foot_lines(app: &App, w: u16, more: bool) -> Vec<Line<'static>> {
    let a = &app.answers;
    let mut out = vec![rule("", "", None, false, w)];
    if let Some(text) = &a.input {
        let label = "what is still unclear (or ⏎): ";
        let room = usize::from(w).saturating_sub(label.chars().count() + 4);
        let n = text.chars().count();
        let shown: String = text.chars().skip(n.saturating_sub(room)).collect();
        out.push(Line::from(vec![
            Span::styled(format!(" {label}"), st("yellow")),
            Span::raw(shown),
            Span::styled("▏", st("blue")),
        ]));
        out.push(Line::from(
            locus_theme::hints(&[("⏎", "send"), ("esc", "cancel")]).spans,
        ));
        return out;
    }
    out.push(Line::from(vec![
        Span::styled("  y ", bold(st("green"))),
        Span::styled("understood   ", st("text")),
        Span::styled("n ", bold(st("peach"))),
        Span::styled("still unclear", st("text")),
        Span::styled(" (a deeper answer next run)", dim()),
    ]));
    let mut hints = vec![("u", "undo"), ("j k", "next, previous")];
    if more {
        hints.push(("␣", "more"));
    }
    out.push(Line::from(
        [vec![Span::raw("  ")], locus_theme::hints(&hints).spans].concat(),
    ));
    out
}

fn draw_empty(f: &mut Frame, area: Rect, app: &App) {
    let a = &app.answers;
    let w = area.width;
    let text_w = usize::from(w.saturating_sub(4));
    let mut out = vec![rule("answers", "", None, true, w), Line::from("")];
    match (&a.export, &a.error) {
        (None, None) => out.push(Line::from(Span::styled("  asking the server…", dim()))),
        (None, Some(e)) => out.push(Line::from(vec![
            Span::styled(format!("  {} ", glyph::FAILED), st("red")),
            Span::styled("server not reached: ", st("red")),
            Span::styled(e.clone(), dim()),
        ])),
        (Some(e), _) => {
            for l in wrap(EMPTY, text_w) {
                out.push(Line::from(Span::styled(format!("  {l}"), st("text"))));
            }
            if e.counts.pending + e.counts.unclear > 0 {
                out.push(Line::from(""));
                out.push(Line::from(Span::styled(
                    format!(
                        "  {} on their way{SEP}{} understood so far",
                        e.counts.pending + e.counts.unclear,
                        e.counts.understood
                    ),
                    dim(),
                )));
            }
            if let Some(err) = &a.error {
                out.push(Line::from(Span::styled(format!("  (last read failed: {err})"), dim())));
            }
            if !a.done.is_empty() {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn answers_keys_are_free_of_the_shared_table() {
        for (k, _) in KEYS {
            for one in k.split_whitespace() {
                assert!(locus_theme::keys::app_key_is_free(one), "{one}");
            }
        }
    }
}
