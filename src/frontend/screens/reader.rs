//! Reader — one manga page, centred, with a status line under it.

use ratatui::{
    layout::Rect,
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::{Paragraph, Wrap},
    Frame,
};
use ratatui_image::sliced::SlicedImage;

use crate::frontend::app::{App, ReaderState};
use crate::frontend::state::spinner_frame;
use crate::frontend::theme::Theme;

pub fn render(f: &mut Frame, app: &App, area: Rect, t: Theme) {
    let Some(r) = &app.reader else { return };
    if area.width < 4 || area.height < 2 {
        return;
    }
    let body = Rect {
        height: area.height - 1,
        ..area
    };
    r.view.set((body.width, body.height));
    status_line(
        f,
        r,
        Rect {
            y: area.y + body.height,
            height: 1,
            ..area
        },
        t,
    );

    if let Some(e) = &r.error {
        return message(
            f,
            body,
            vec![
                "couldn't load this page".into(),
                e.clone(),
                "r to retry  ·  esc to go back".into(),
            ],
            t,
        );
    }
    if !app.posters.draws_images() {
        let lines = if r.in_mpv {
            vec![
                "reading in mpv".into(),
                "in its window: ← next page  ·  → back  ·  ↑ ↓ scroll  ·  + - zoom".into(),
                "here: ← next chapter  ·  → previous  ·  esc close".into(),
            ]
        } else if r.mpv_closed {
            vec![
                "mpv closed".into(),
                "enter to open it again  ·  ← → change chapter  ·  esc to go back".into(),
            ]
        } else {
            vec![
                format!("{} opening in mpv…", spinner_frame(app.tick)),
                "this terminal can't show images, so pages open in a window".into(),
                "enter to open it again  ·  esc to go back".into(),
            ]
        };
        return message(f, body, lines, t);
    }
    match r.image.as_ref().filter(|i| i.key.page == r.page) {
        Some(image) => {
            let width = image.cols.min(body.width);
            r.top_max.set(image.rows.saturating_sub(body.height));
            let top = r.top.min(r.top_max.get());
            let at = Rect {
                x: body.x + (body.width - width) / 2,
                width,
                ..body
            };
            f.render_widget(
                SlicedImage::new(
                    &image.protocol,
                    (0, -(top.min(i16::MAX as u16) as i16)).into(),
                ),
                at,
            );
        }
        None => message(
            f,
            body,
            vec![format!("{} loading page…", spinner_frame(app.tick))],
            t,
        ),
    }
}

fn status_line(f: &mut Frame, r: &ReaderState, area: Rect, t: Theme) {
    let Some(chapter) = r.list.chapters.get(r.chapter) else {
        return;
    };
    let mut text = format!(" {} · chapter {}", r.manga.title, chapter.label());
    // mpv keeps its own place
    if !r.pages.is_empty() && !r.in_mpv {
        let shown = r
            .image
            .as_ref()
            .filter(|i| i.key.page == r.page)
            .map_or(1, |i| i.span);
        let mut number = (r.page + 1).to_string();
        if shown == 2 {
            number.push_str(&format!("-{}", r.page + 2));
        }
        text.push_str(&format!(" · page {number}/{}", r.pages.len()));
    }
    // credit whoever served and translated it
    if let Some((source, listed)) = chapter.sources.get(r.at) {
        if let Some(name) = r.list.names.get(*source) {
            text.push_str(&format!(" · {name}"));
        }
        if let Some(group) = &listed.group {
            text.push_str(&format!(" · {group}"));
        }
    }
    f.render_widget(
        Paragraph::new(Line::from(Span::styled(
            text,
            Style::default().fg(t.text_muted),
        ))),
        area,
    );
}

fn message(f: &mut Frame, area: Rect, lines: Vec<String>, t: Theme) {
    let lines: Vec<Line> = lines
        .into_iter()
        .enumerate()
        .map(|(i, s)| {
            let style = if i == 0 {
                Style::default().fg(t.text).add_modifier(Modifier::BOLD)
            } else {
                Style::default().fg(t.text_muted)
            };
            Line::from(Span::styled(s, style))
        })
        .collect();
    f.render_widget(
        Paragraph::new(lines).centered().wrap(Wrap { trim: true }),
        Rect {
            y: area.y + area.height / 3,
            height: area.height - area.height / 3,
            ..area
        },
    );
}
