//! Carousel — one titled row of show cards.

use ratatui::{
    layout::Rect,
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::Paragraph,
    Frame,
};

use crate::backend::cache::ImageCache;
use crate::backend::providers::traits::Anime;
use crate::frontend::theme::Theme;
use crate::frontend::ui::hero::{poster_width_for, render_cover_placeholder};
use crate::frontend::widgets::poster::PosterRenderer;
use crate::frontend::widgets::scrollbar::ThemedScrollbar;

#[derive(Debug, Clone)]
pub struct CarouselState {
    pub title: String,
    pub items: Vec<Anime>,
    pub selected: usize,
    pub offset: usize,
    /// Items are being fetched; the row shows a spinner until `set_items`.
    pub loading: bool,
}

impl CarouselState {
    pub fn new(title: impl Into<String>, items: Vec<Anime>) -> Self {
        Self {
            title: title.into(),
            items,
            selected: 0,
            offset: 0,
            loading: false,
        }
    }
    pub fn selected_item(&self) -> Option<&Anime> {
        self.items.get(self.selected)
    }
    /// Replace the row's contents, reset the cursor and clear `loading`.
    pub fn set_items(&mut self, items: Vec<Anime>) {
        self.items = items;
        self.selected = 0;
        self.offset = 0;
        self.loading = false;
    }
    pub fn scroll_right(&mut self) {
        if self.selected + 1 < self.items.len() {
            self.selected += 1;
        }
    }
    pub fn scroll_left(&mut self) {
        self.selected = self.selected.saturating_sub(1);
    }
}

/// Lines under a card's poster: title, then score, year and episodes.
const TEXT_LINES: u16 = 2;
const MIN_POSTER_H: u16 = 4;
const MAX_POSTER_H: u16 = 18;
const MIN_CARD_W: u16 = 16;
/// Columns between cards.
const GAP: u16 = 2;

/// Card width for a given card height: that of an undistorted poster above the text.
pub fn card_width_for(card_h: u16) -> u16 {
    poster_width_for(card_h.saturating_sub(TEXT_LINES).min(MAX_POSTER_H)).max(MIN_CARD_W)
}

pub struct RowStyle<'a> {
    pub focused: bool,
    pub spinner: &'a str,
    /// Episodes or chapters out since a saved title was opened, by id.
    pub new: &'a dyn Fn(&str) -> u32,
}

/// How one card stands out.
struct Mark {
    selected: bool,
    new: u32,
}

/// Where each drawn card landed: (area, item index). Used for mouse clicks.
pub type CardAreas = Vec<(Rect, usize)>;

pub fn render(
    f: &mut Frame,
    state: &CarouselState,
    area: Rect,
    style: RowStyle,
    cache: &ImageCache,
    posters: &PosterRenderer,
    t: Theme,
) -> CardAreas {
    let RowStyle {
        focused,
        spinner,
        new,
    } = style;
    let title_style = if focused {
        Style::default().fg(t.accent).add_modifier(Modifier::BOLD)
    } else {
        Style::default().fg(t.text_dim)
    };
    let count = if state.items.is_empty() {
        String::new()
    } else {
        format!(" {}/{}", state.selected + 1, state.items.len())
    };
    let title = Line::from(vec![
        Span::styled(state.title.to_lowercase(), title_style),
        Span::styled(count, Style::default().fg(t.text_muted)),
    ]);
    let title_w = title.width() as u16;
    f.render_widget(
        Paragraph::new(title),
        Rect {
            height: area.height.min(1),
            ..area
        },
    );
    // the row's title sits on top and a blank line separates it from the next row
    let inner = Rect {
        y: area.y + 1,
        height: area.height.saturating_sub(2),
        ..area
    };
    let mut cards = CardAreas::new();
    if inner.width == 0 || inner.height == 0 {
        return cards;
    }
    if state.items.is_empty() {
        let msg = if state.loading {
            format!("{spinner} loading…")
        } else {
            "nothing here yet".to_string()
        };
        let p = Paragraph::new(Span::styled(
            msg,
            Style::default()
                .fg(t.text_muted)
                .add_modifier(Modifier::ITALIC),
        ))
        .centered();
        f.render_widget(
            p,
            Rect {
                y: inner.y + inner.height / 2,
                height: 1,
                ..inner
            },
        );
        return cards;
    }

    let card_h = inner.height.min(MAX_POSTER_H + TEXT_LINES);
    let avail = inner.width.saturating_sub(4); // 2 columns each side for the ‹ › arrows
    if card_h < TEXT_LINES || avail == 0 {
        return cards;
    }
    let card_w = card_width_for(card_h).min(avail);
    let visible = ((avail + GAP) / (card_w + GAP)).max(1) as usize;
    // `scroll_*` doesn't know the screen width, so clamp here to keep the selection on screen
    let offset = if state.selected >= state.offset + visible {
        state.selected + 1 - visible
    } else {
        state.offset.min(state.selected)
    };
    let end = (offset + visible).min(state.items.len());
    let left_more = offset > 0;
    let right_more = end < state.items.len();
    let arrow = Style::default().fg(t.accent);
    if left_more {
        f.render_widget(
            Paragraph::new(Span::styled("‹", arrow)),
            Rect {
                x: inner.x,
                y: inner.y + card_h / 2,
                width: 1,
                height: 1,
            },
        );
    }
    if right_more {
        f.render_widget(
            Paragraph::new(Span::styled("›", arrow)),
            Rect {
                x: inner.x + inner.width - 1,
                y: inner.y + card_h / 2,
                width: 1,
                height: 1,
            },
        );
    }
    // a full row spreads out to both edges; a short one keeps its cards together
    let gap = if state.items.len() >= visible && visible > 1 {
        (avail - visible as u16 * card_w) / (visible as u16 - 1)
    } else {
        GAP
    };
    for (idx, anime) in state.items[offset..end].iter().enumerate() {
        let x = inner.x + 2 + idx as u16 * (card_w + gap);
        let mark = Mark {
            selected: offset + idx == state.selected && focused,
            new: new(&anime.id),
        };
        let card = Rect {
            x,
            y: inner.y,
            width: card_w,
            height: card_h,
        };
        render_card(f, anime, card, mark, cache, posters, t);
        cards.push((card, offset + idx));
    }
    if state.items.len() > visible {
        // on the title's line, so it takes no height from the posters
        let bar = Rect {
            x: area.x + title_w + 2,
            y: area.y,
            width: area.width.saturating_sub(title_w + 2),
            height: 1,
        };
        ThemedScrollbar {
            total: state.items.len(),
            visible,
            offset,
            focused,
        }
        .render(f, bar, t);
    }
    cards
}

fn render_card(
    f: &mut Frame,
    anime: &Anime,
    area: Rect,
    Mark { selected, new }: Mark,
    cache: &ImageCache,
    posters: &PosterRenderer,
    t: Theme,
) {
    let poster_h = area.height.saturating_sub(TEXT_LINES);
    if poster_h >= MIN_POSTER_H {
        let poster = Rect {
            height: poster_h,
            ..area
        };
        let drew = anime
            .cover_image
            .as_deref()
            .is_some_and(|url| cache.is_cached(url) && posters.render(f, poster, url, cache));
        if !drew {
            render_cover_placeholder(f, poster, anime.cover_image.is_some(), t);
        }
    }

    let (mark, title_style) = if selected {
        let style = Style::default()
            .fg(t.bg)
            .bg(t.accent)
            .add_modifier(Modifier::BOLD);
        ("▸ ", style)
    } else {
        ("", Style::default().fg(t.text))
    };
    let width = area.width as usize;
    let title = cozy_truncate(&anime.title, width.saturating_sub(mark.chars().count()));
    let score = anime
        .score
        .map(|s| format!("★ {s}"))
        .unwrap_or_else(|| "☆ —".to_string());
    let mut facts = Line::default();
    if new > 0 {
        facts.push_span(Span::styled(
            format!("{new} new"),
            Style::default()
                .fg(t.accent_green)
                .add_modifier(Modifier::BOLD),
        ));
        facts.push_span("  ");
    }
    facts.push_span(Span::styled(score, Style::default().fg(t.accent)));
    let year = anime.year.map(|y| y.to_string());
    let episodes = anime
        .episodes
        .filter(|e| *e > 0)
        .map(|e| format!("{e} eps"));
    for fact in [year, episodes].into_iter().flatten() {
        // left out rather than cut in half
        if facts.width() + 2 + fact.len() <= width {
            facts.push_span(Span::styled(
                format!("  {fact}"),
                Style::default().fg(t.text_muted),
            ));
        }
    }
    let text = Rect {
        y: area.y
            + if poster_h >= MIN_POSTER_H {
                poster_h
            } else {
                0
            },
        height: TEXT_LINES,
        ..area
    };
    f.render_widget(
        Paragraph::new(format!("{mark}{title}")).style(title_style),
        Rect { height: 1, ..text },
    );
    f.render_widget(
        Paragraph::new(facts),
        Rect {
            y: text.y + 1,
            height: 1,
            ..text
        },
    );
}

fn cozy_truncate(s: &str, max: usize) -> String {
    let max = max.max(4);
    let chars: Vec<char> = s.chars().collect();
    if chars.len() <= max {
        return s.to_string();
    }
    let end = max - 1;
    let cut = (end.saturating_sub(4).max(1)..=end)
        .rev()
        .find(|i| chars[*i] == ' ')
        .unwrap_or(end);
    let mut t: String = chars[..cut].iter().collect();
    t = t.trim_end().to_string();
    t.push('…');
    t
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::frontend::ui::testkit::anime;

    fn row(n: usize) -> CarouselState {
        CarouselState::new("t", (0..n).map(|i| anime(&format!("show {i}"))).collect())
    }

    #[test]
    fn scroll_stays_in_bounds() {
        let mut c = row(3);
        c.scroll_left();
        assert_eq!(c.selected, 0);
        for _ in 0..10 {
            c.scroll_right();
        }
        assert_eq!(c.selected, 2);
        let mut empty = row(0);
        empty.scroll_right();
        assert_eq!(empty.selected, 0);
    }

    #[test]
    fn set_items_resets_cursor_and_loading() {
        let mut c = row(8);
        c.loading = true;
        for _ in 0..7 {
            c.scroll_right();
        }
        c.set_items(row(2).items);
        assert_eq!((c.selected, c.offset, c.loading), (0, 0, false));
    }

    #[test]
    fn card_width_grows_with_height() {
        assert_eq!(card_width_for(6), MIN_CARD_W); // no room for a poster
        assert!(card_width_for(20) > card_width_for(12));
        assert_eq!(card_width_for(60), poster_width_for(MAX_POSTER_H));
    }

    #[test]
    fn truncate_is_unicode_safe() {
        assert_eq!(cozy_truncate("short", 10), "short");
        // cut between words when one ends near the edge, otherwise use the whole width
        assert_eq!(cozy_truncate("Hello there world", 13), "Hello there…");
        assert_eq!(cozy_truncate("The Cold Something", 14), "The Cold Some…");
        let t = cozy_truncate("葬送のフリーレン 第2期 スペシャル", 8);
        assert!(t.ends_with('…') && t.chars().count() <= 8);
    }
}
