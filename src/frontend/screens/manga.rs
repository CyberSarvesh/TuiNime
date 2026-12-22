//! Manga page — cover on the left; info, description and chapter grid on the right.

use ratatui::{
    layout::Rect,
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::{Block, BorderType, Borders, Padding, Paragraph, Wrap},
    Frame,
};

use crate::frontend::app::{App, Chapters, MangaState};
use crate::frontend::state::{add_hit, spinner_frame, HitTarget};
use crate::frontend::theme::Theme;
use crate::frontend::ui::hero::{poster_width_for, render_cover_placeholder};
use crate::frontend::widgets::meta;

/// Width of one cell in the chapter grid.
const CELL_W: u16 = 9;

pub fn render(f: &mut Frame, app: &App, area: Rect, t: Theme) {
    let Some(m) = &app.manga else { return };
    let area = Rect {
        x: area.x + 1,
        width: area.width.saturating_sub(2),
        ..area
    };
    if area.width < 10 || area.height < 4 {
        return;
    }
    let poster_w = if area.width >= 70 {
        poster_width_for(area.height).clamp(14, area.width / 4)
    } else {
        0
    };
    if poster_w > 0 {
        let cover = Rect {
            width: poster_w,
            height: (poster_w * 3 / 4).min(area.height),
            ..area
        };
        let url = m.manga.cover_image.as_deref();
        if !url.is_some_and(|u| app.posters.render(f, cover, u, &app.backend.cache)) {
            render_cover_placeholder(f, cover, url.is_some(), t);
        }
    }
    let gap = if poster_w > 0 { 2 } else { 0 };
    let right = Rect {
        x: area.x + poster_w + gap,
        width: area.width - poster_w - gap,
        ..area
    };

    let mut head = vec![
        Line::from(Span::styled(
            m.manga.title.clone(),
            Style::default().fg(t.accent).add_modifier(Modifier::BOLD),
        )),
        meta::meta_line(&m.manga, t),
    ];
    if !m.manga.genres.is_empty() {
        head.push(meta::genre_line(&m.manga, t));
    }
    let head_h = (head.len() as u16).min(right.height);
    f.render_widget(
        Paragraph::new(head),
        Rect {
            height: head_h,
            ..right
        },
    );
    let rest = Rect {
        y: right.y + head_h + 1,
        height: right.height.saturating_sub(head_h + 1),
        ..right
    };
    if rest.height < 3 {
        return;
    }
    let desc = m
        .manga
        .description
        .as_deref()
        .unwrap_or("no description yet.");
    let width = rest.width.max(1) as usize;
    let lines: usize = desc
        .lines()
        .map(|l| l.chars().count().div_ceil(width).max(1))
        .sum();
    let desc_h = (lines as u16)
        .clamp(1, (rest.height / 3).clamp(2, 10))
        .min(rest.height.saturating_sub(4));
    let max = (lines as u16).saturating_sub(desc_h);
    m.desc_max.set(max);
    f.render_widget(
        Paragraph::new(desc.to_string())
            .style(Style::default().fg(t.text_dim))
            .wrap(Wrap { trim: true })
            .scroll((m.desc_scroll.min(max), 0)),
        Rect {
            height: desc_h,
            ..rest
        },
    );
    let grid = Rect {
        y: rest.y + desc_h + 1,
        height: rest.height.saturating_sub(desc_h + 1),
        ..rest
    };
    render_chapters(f, app, m, grid, t);
}

fn render_chapters(f: &mut Frame, app: &App, m: &MangaState, area: Rect, t: Theme) {
    if area.height < 3 {
        return;
    }
    let title = match &m.chapters {
        Chapters::Loaded(list) => {
            let read = list
                .chapters
                .iter()
                .filter(|c| app.is_read(&m.manga.id, &c.label()))
                .count();
            let read = match read {
                0 => String::new(),
                n => format!("· {n} read "),
            };
            format!(" chapters · english · {} {read}", list.chapters.len())
        }
        _ => " chapters ".to_string(),
    };
    let block = Block::default()
        .title(Span::styled(
            title,
            Style::default().fg(t.accent).add_modifier(Modifier::BOLD),
        ))
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(t.border_focus))
        .style(Style::default().bg(t.surface))
        .padding(Padding::horizontal(1));
    let inner = block.inner(area);
    f.render_widget(block, area);
    if inner.height == 0 || inner.width < CELL_W {
        return;
    }
    let message = |f: &mut Frame, lines: Vec<Line>| {
        f.render_widget(
            Paragraph::new(lines).centered().wrap(Wrap { trim: true }),
            inner,
        );
    };
    let dim = |s: String| Line::from(Span::styled(s, Style::default().fg(t.text_muted)));
    let list = match &m.chapters {
        Chapters::Loading => {
            return message(
                f,
                vec![dim(format!(
                    "{} finding chapters…",
                    spinner_frame(app.tick)
                ))],
            )
        }
        Chapters::Failed(e) => {
            return message(
                f,
                vec![
                    Line::from(Span::styled(
                        "couldn't load chapters",
                        Style::default().fg(t.error).add_modifier(Modifier::BOLD),
                    )),
                    dim(e.clone()),
                    dim("r to retry".into()),
                ],
            )
        }
        Chapters::Loaded(list) if list.chapters.is_empty() => {
            return message(f, vec![dim("no English chapters found".into())])
        }
        Chapters::Loaded(list) => list,
    };

    let cols = (inner.width / CELL_W).max(1) as usize;
    m.grid_cols.set(cols);
    // the last line describes the highlighted chapter
    let grid_h = inner.height.saturating_sub(1).max(1) as usize;
    let selected = m.selected.min(list.chapters.len() - 1);
    let stopped = app.reading.get(&m.manga.id).map(|b| b.chapter.as_str());
    let first_row = (selected / cols).saturating_sub(grid_h - 1);
    for (i, chapter) in list
        .chapters
        .iter()
        .enumerate()
        .skip(first_row * cols)
        .take(grid_h * cols)
    {
        let name = chapter.label();
        let here = stopped == Some(name.as_str());
        let read = app.is_read(&m.manga.id, &name);
        let label = if here { format!("▸ {name}") } else { name };
        let label: String = label.chars().take(CELL_W as usize - 1).collect();
        let style = if i == selected {
            Style::default()
                .fg(t.bg)
                .bg(t.accent)
                .add_modifier(Modifier::BOLD)
        } else if here {
            Style::default()
                .fg(t.accent_green)
                .add_modifier(Modifier::BOLD)
        } else if read {
            Style::default().fg(t.text_muted)
        } else {
            Style::default().fg(t.text)
        };
        let cell = Rect {
            x: inner.x + (i % cols) as u16 * CELL_W,
            y: inner.y + (i / cols - first_row) as u16,
            width: CELL_W - 1,
            height: 1,
        };
        f.render_widget(
            Paragraph::new(Span::styled(label, style))
                .style(style)
                .centered(),
            cell,
        );
        add_hit(&app.hits, cell, HitTarget::Chapter(i));
    }
    if inner.height >= 2 {
        let chapter = &list.chapters[selected];
        let sources: Vec<&str> = chapter
            .sources
            .iter()
            .filter_map(|(s, _)| list.names.get(*s).copied())
            .collect();
        let resume = app
            .reading
            .get(&m.manga.id)
            .filter(|b| b.chapter == chapter.label())
            .map(|b| format!(" from page {}", b.page + 1))
            .unwrap_or_default();
        let read = if app.is_read(&m.manga.id, &chapter.label()) {
            "  ·  read"
        } else {
            ""
        };
        let jump = match m.typing() {
            Some(typed) => format!("go to {typed}_  "),
            None => String::new(),
        };
        let line = Line::from(vec![
            Span::styled(jump, Style::default().fg(t.accent)),
            Span::styled(
                format!("▶ chapter {}", chapter.label()),
                Style::default()
                    .fg(t.accent_green)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled(
                format!("{read}  ·  ⏎ to read{resume}  ·  {}", sources.join(", ")),
                Style::default().fg(t.text_muted),
            ),
        ]);
        f.render_widget(
            Paragraph::new(line),
            Rect {
                y: inner.y + inner.height - 1,
                height: 1,
                ..inner
            },
        );
    }
}
