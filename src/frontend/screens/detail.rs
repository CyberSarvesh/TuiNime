//! Details — full screen: poster on the left; info, description and episodes on the right.

use ratatui::{
    layout::Rect,
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::{Block, BorderType, Borders, Padding, Paragraph, Wrap},
    Frame,
};

use crate::backend::Anime;
use crate::frontend::app::{clock, App, Chapters, MangaLine};
use crate::frontend::layout;
use crate::frontend::state::{add_hit, spinner_frame, DetailState, Episodes, HitTarget};
use crate::frontend::theme::Theme;
use crate::frontend::widgets::info;

/// Width of one cell in the episode grid, e.g. `  12  `.
const EP_CELL_W: u16 = 7;

/// Episodes per line in a box `width` wide (a border and a space on each side).
fn grid_cols(width: u16) -> usize {
    ((width.saturating_sub(4) / EP_CELL_W) as usize).max(1)
}

pub fn render(f: &mut Frame, app: &App, area: Rect, t: Theme) {
    let Some(d) = &app.detail else { return };
    let area = Rect {
        x: area.x + 1,
        width: area.width.saturating_sub(2),
        ..area
    };
    if area.width < 10 || area.height < 4 {
        return;
    }

    let (right, facts) = info::cover_column(f, app, &d.anime, area, t);
    render_info(f, d, right, facts, app, t);
    if let (Some(at), MangaLine::Known { manga, .. }) = (app.manga_pick, &d.manga) {
        render_pick(f, manga, at, area, t);
    }
}

fn render_info(
    f: &mut Frame,
    d: &DetailState,
    area: Rect,
    facts: Vec<Line<'static>>,
    app: &App,
    t: Theme,
) {
    let a = &d.anime;
    let mut head = vec![Line::from(Span::styled(
        a.title.clone(),
        Style::default().fg(t.accent).add_modifier(Modifier::BOLD),
    ))];
    head.extend(facts);
    if !a.alt_titles.is_empty() {
        let aka = a
            .alt_titles
            .iter()
            .take(2)
            .cloned()
            .collect::<Vec<_>>()
            .join(" / ");
        head.push(Line::from(Span::styled(
            format!("also known as {aka}"),
            Style::default()
                .fg(t.text_muted)
                .add_modifier(Modifier::ITALIC),
        )));
    }
    if let Some(line) = manga_line(&d.manga, app.tick, t) {
        head.push(line);
    }
    let head_h = (head.len() as u16).min(area.height);
    f.render_widget(
        Paragraph::new(head),
        Rect {
            height: head_h,
            ..area
        },
    );

    let rest = Rect {
        y: area.y + head_h + 1,
        height: area.height.saturating_sub(head_h + 1),
        ..area
    };
    if rest.height < 3 {
        return;
    }
    let text = info::description(a);
    let list_h = match &d.episodes {
        Episodes::Loading => 5,
        Episodes::Failed(_) => 8,
        // the borders and the line about the highlighted episode
        Episodes::Loaded(list) => list.episodes.len().div_ceil(grid_cols(rest.width)) + 3,
    };
    let (desc_h, eps_h) = info::split(rest.height, info::wrapped_lines(&text, rest.width), list_h);
    let desc_area = Rect {
        height: desc_h,
        ..rest
    };
    render_description(f, d, &text, desc_area, t);

    let eps_area = Rect {
        y: rest.y + desc_h + 1,
        height: eps_h,
        ..rest
    };
    render_episodes(f, d, eps_area, app, t);
}

/// What to say about the show's manga; nothing when it has none.
fn manga_line(manga: &MangaLine, tick: u64, t: Theme) -> Option<Line<'static>> {
    let checking = || format!("{} checking…", spinner_frame(tick));
    let text = match manga {
        MangaLine::Absent => return None,
        MangaLine::Checking => checking(),
        MangaLine::Unreachable => "couldn't check · press m to retry".to_string(),
        MangaLine::Known { manga, first } => {
            let several = if manga.len() > 1 {
                format!(" ({} manga)", manga.len())
            } else {
                String::new()
            };
            match first {
                Chapters::Loading => checking(),
                Chapters::Loaded(list) if !list.chapters.is_empty() => {
                    format!("{} chapters · press m{several}", list.chapters.len())
                }
                _ if manga.len() > 1 => format!("{} related · press m", manga.len()),
                Chapters::Loaded(_) => "no English chapters found".to_string(),
                Chapters::Failed(_) => "couldn't check · press m to retry".to_string(),
            }
        }
    };
    Some(Line::from(vec![
        Span::styled("Manga: ", Style::default().fg(t.accent_green)),
        Span::styled(text, Style::default().fg(t.text_dim)),
    ]))
}

/// The list to choose from when a show has several manga.
fn render_pick(f: &mut Frame, manga: &[Anime], at: usize, area: Rect, t: Theme) {
    let height = (manga.len() as u16 + 2).min(area.height);
    let inner = layout::popup(
        f,
        layout::centered(area, 60, height),
        t,
        "which manga?",
        t.border_focus,
    );
    let first = at.saturating_sub((inner.height as usize).saturating_sub(1));
    let lines: Vec<Line> = manga
        .iter()
        .enumerate()
        .skip(first)
        .map(|(i, m)| {
            let style = if i == at {
                Style::default()
                    .fg(t.bg)
                    .bg(t.accent)
                    .add_modifier(Modifier::BOLD)
            } else {
                Style::default().fg(t.text)
            };
            let year = m.year.map(|y| format!("  ({y})")).unwrap_or_default();
            Line::from(Span::styled(format!(" {}{year} ", m.title), style))
        })
        .collect();
    f.render_widget(Paragraph::new(lines), inner);
}

fn render_description(f: &mut Frame, d: &DetailState, text: &str, area: Rect, t: Theme) {
    if area.height == 0 {
        return;
    }
    let max = (info::wrapped_lines(text, area.width) as u16).saturating_sub(area.height);
    d.desc_max.set(max);
    let scroll = d.desc_scroll.min(max);
    let p = Paragraph::new(text.to_string())
        .style(Style::default().fg(t.text_dim))
        .wrap(Wrap { trim: true })
        .scroll((scroll, 0));
    f.render_widget(p, area);
    if max > 0 {
        let more = if scroll < max {
            "▼ ] more"
        } else {
            "▲ [ back"
        };
        let tag =
            Paragraph::new(Span::styled(more, Style::default().fg(t.text_muted))).right_aligned();
        f.render_widget(
            tag,
            Rect {
                y: area.y + area.height - 1,
                height: 1,
                ..area
            },
        );
    }
}

/// " listed as Sousou no Frieren " when the provider's name differs from AniList's.
fn listed_as(d: &DetailState) -> String {
    match &d.episodes {
        Episodes::Loaded(list) if !list.show.eq_ignore_ascii_case(&d.anime.title) => {
            format!(" from {} as {} ", list.source, list.show)
        }
        Episodes::Loaded(list) => format!(" from {} ", list.source),
        _ => String::new(),
    }
}

fn render_episodes(f: &mut Frame, d: &DetailState, area: Rect, app: &App, t: Theme) {
    let (dub, tick, hits) = (app.dub, app.tick, &app.hits);
    if area.height < 3 {
        return;
    }
    let lang = if dub { "dub" } else { "sub" };
    let count = d.episode_count();
    let title = match &d.episodes {
        Episodes::Loaded(list) => {
            let watched = list
                .episodes
                .iter()
                .filter(|e| app.is_watched(&d.anime.id, &e.label))
                .count();
            let watched = match watched {
                0 => String::new(),
                n => format!("· {n} watched "),
            };
            format!(" episodes · {lang} · {count} {watched}")
        }
        _ => format!(" episodes · {lang} "),
    };
    let block = Block::default()
        .title(Span::styled(
            title,
            Style::default().fg(t.accent).add_modifier(Modifier::BOLD),
        ))
        .title_bottom(
            Line::from(Span::styled(
                format!(" s: switch to {} ", if dub { "sub" } else { "dub" }),
                Style::default().fg(t.text_muted),
            ))
            .right_aligned(),
        )
        .title_bottom(Line::from(Span::styled(
            listed_as(d),
            Style::default().fg(t.text_muted),
        )))
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(t.border_focus))
        .style(Style::default().bg(t.surface))
        .padding(Padding::horizontal(1));
    let inner = block.inner(area);
    f.render_widget(block, area);
    if inner.height == 0 || inner.width == 0 {
        return;
    }
    let center = |f: &mut Frame, line: Line| {
        f.render_widget(
            Paragraph::new(line).centered(),
            Rect {
                y: inner.y + inner.height / 2,
                height: 1,
                ..inner
            },
        )
    };

    let list = match &d.episodes {
        Episodes::Loading => {
            center(
                f,
                Line::from(Span::styled(
                    format!("{} finding episodes…", spinner_frame(tick)),
                    Style::default().fg(t.text_muted),
                )),
            );
            return;
        }
        Episodes::Failed(e) => {
            let msg = Paragraph::new(vec![
                Line::from(Span::styled(
                    "couldn't load episodes",
                    Style::default().fg(t.error).add_modifier(Modifier::BOLD),
                )),
                Line::from(Span::styled(e.clone(), Style::default().fg(t.text_dim))),
                Line::from(""),
                Line::from(Span::styled(
                    "r to retry  ·  s to try the other language",
                    Style::default().fg(t.text_muted),
                )),
            ])
            .centered()
            .wrap(Wrap { trim: true });
            f.render_widget(msg, inner);
            return;
        }
        Episodes::Loaded(list) => list,
    };

    let resume = app.resume_point(&d.anime.id, list);
    let cols = grid_cols(area.width);
    d.grid_cols.set(cols);
    // last line shows which episode is highlighted
    let grid_h = inner.height.saturating_sub(1).max(1) as usize;
    let sel_row = d.selected / cols;
    let first_row = sel_row.saturating_sub(grid_h - 1);
    for row in 0..grid_h {
        let start = (first_row + row) * cols;
        if start >= list.episodes.len() {
            break;
        }
        let spans: Vec<Span> = list.episodes[start..(start + cols).min(list.episodes.len())]
            .iter()
            .enumerate()
            .map(|(i, ep)| {
                let here = resume.is_some_and(|(at, _)| at == start + i);
                let name = if here {
                    format!("▸ {}", ep.label)
                } else {
                    ep.label.clone()
                };
                let label = format!("{name:^w$}", w = EP_CELL_W as usize - 1);
                let style = if start + i == d.selected {
                    Style::default()
                        .fg(t.bg)
                        .bg(t.accent)
                        .add_modifier(Modifier::BOLD)
                } else if here {
                    Style::default()
                        .fg(t.accent_green)
                        .add_modifier(Modifier::BOLD)
                } else if app.is_watched(&d.anime.id, &ep.label) {
                    Style::default().fg(t.text_muted)
                } else {
                    Style::default().fg(t.text)
                };
                Span::styled(format!("{label} "), style)
            })
            .collect();
        let y = inner.y + row as u16;
        f.render_widget(
            Paragraph::new(Line::from(spans)),
            Rect {
                y,
                height: 1,
                ..inner
            },
        );
        for i in start..(start + cols).min(list.episodes.len()) {
            let x = inner.x + ((i - start) as u16) * EP_CELL_W;
            add_hit(
                hits,
                Rect {
                    x,
                    y,
                    width: EP_CELL_W - 1,
                    height: 1,
                },
                HitTarget::Episode(i),
            );
        }
    }
    if inner.height >= 2 {
        let ep = &list.episodes[d.selected.min(list.episodes.len() - 1)];
        let more = if (first_row + grid_h) * cols < list.episodes.len() {
            "  ▼ more below"
        } else {
            ""
        };
        let from = match resume {
            Some((at, seconds)) if at == d.selected && seconds > 0 => {
                format!(" from {}", clock(seconds))
            }
            _ => String::new(),
        };
        let status = Line::from(vec![
            Span::styled(
                format!("▶ episode {}", ep.label),
                Style::default()
                    .fg(t.accent_green)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled(
                format!("  ·  ⏎ to play{from}{more}"),
                Style::default().fg(t.text_muted),
            ),
        ]);
        f.render_widget(
            Paragraph::new(status),
            Rect {
                y: inner.y + inner.height - 1,
                height: 1,
                ..inner
            },
        );
    }
}
