//! What the anime and manga pages share: the cover column and how the text and list split
//! the rest of the window.

use ratatui::{
    layout::Rect,
    style::{Modifier, Style},
    text::{Line, Span, Text},
    widgets::{Paragraph, Wrap},
    Frame,
};

use crate::backend::Anime;
use crate::frontend::app::App;
use crate::frontend::theme::Theme;
use crate::frontend::ui::hero::{poster_width_for, render_cover_placeholder};
use crate::frontend::widgets::meta;

/// Covers are about 230 pixels wide, so a wider column would only show a blurry one.
const MAX_COVER_W: u16 = 32;

/// The title, and whether it is on my list.
pub fn title_line(app: &App, anime: &Anime, t: Theme) -> Line<'static> {
    let mut line = Line::from(Span::styled(
        anime.title.clone(),
        Style::default().fg(t.accent).add_modifier(Modifier::BOLD),
    ));
    if app.is_listed(&anime.id) {
        line.push_span(Span::styled(
            "  ✓ in my list",
            Style::default().fg(t.accent_green),
        ));
    }
    line
}

/// Draw the cover with the year, score and genres under it. Returns the area left for the text
/// and those facts again when the window is too narrow for a cover column.
pub fn cover_column(
    f: &mut Frame,
    app: &App,
    anime: &Anime,
    area: Rect,
    t: Theme,
) -> (Rect, Vec<Line<'static>>) {
    let mut facts = vec![meta::meta_line(anime, t)];
    if !anime.genres.is_empty() {
        facts.push(meta::genre_line(anime, t));
    }
    if area.width < 70 {
        return (area, facts);
    }
    let max_w = (area.width / 4).min(MAX_COVER_W);
    // start a new line at the last part rather than ending one with its separator
    if facts[0].width() > max_w as usize {
        if let Some(last) = facts[0].spans.pop() {
            facts[0].spans.pop();
            facts.insert(1, Line::from(last));
        }
    }
    let lines_at = |w: u16| -> u16 {
        facts
            .iter()
            .map(|l| wrapped_lines(&l.to_string(), w) as u16)
            .sum()
    };
    let width = poster_width_for(area.height.saturating_sub(lines_at(max_w) + 1)).clamp(14, max_w);
    let cover = Rect {
        width,
        height: (width * 3 / 4).min(area.height),
        ..area
    };
    let url = anime.cover_image.as_deref();
    if !url.is_some_and(|u| app.posters.render(f, cover, u, &app.backend.cache)) {
        render_cover_placeholder(f, cover, url.is_some(), t);
    }
    let below = (cover.height + 1).min(area.height);
    f.render_widget(
        Paragraph::new(Text::from(facts)).wrap(Wrap { trim: true }),
        Rect {
            y: area.y + below,
            width,
            height: area.height - below,
            ..area
        },
    );
    let right = Rect {
        x: area.x + width + 2,
        width: area.width - width - 2,
        ..area
    };
    (right, Vec::new())
}

/// Heights of the description and the list under it (one blank line apart). The list gets the
/// `list_h` it needs, the description the lines it needs; when both can't fit, the description
/// keeps about a third.
pub fn split(height: u16, desc_lines: usize, list_h: usize) -> (u16, u16) {
    let list_h = list_h.clamp(4, u16::MAX as usize - 1) as u16;
    let desc_max = height
        .saturating_sub(list_h + 1)
        .max((height / 3).clamp(2, 10))
        .min(height.saturating_sub(4));
    let desc_h = desc_lines
        .clamp(1, u16::MAX as usize)
        .min(desc_max as usize) as u16;
    (desc_h, list_h.min(height.saturating_sub(desc_h + 1)))
}

/// The description with runs of blank lines reduced to one.
pub fn description(anime: &Anime) -> String {
    let text = anime.description.as_deref().unwrap_or("");
    let paragraphs: Vec<&str> = text
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect();
    if paragraphs.is_empty() {
        return "no description yet.".into();
    }
    paragraphs.join("\n\n")
}

/// Lines `text` takes when wrapped between words at `width`.
pub fn wrapped_lines(text: &str, width: u16) -> usize {
    let width = width.max(1) as usize;
    text.lines()
        .map(|line| {
            let (mut lines, mut used) = (1, 0);
            for word in line.split_whitespace() {
                let w = Line::from(word).width();
                if used > 0 && used + 1 + w > width {
                    lines += 1;
                    used = 0;
                }
                used += w + usize::from(used > 0);
                // a word longer than the line is broken up
                lines += used.saturating_sub(1) / width;
                used = used.saturating_sub(1) % width + usize::from(used > 0);
            }
            lines
        })
        .sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wrapping_counts_whole_words() {
        assert_eq!(wrapped_lines("", 10), 0);
        assert_eq!(wrapped_lines("one\n\ntwo", 10), 3);
        // 14 letters would fit twice 8, but the words don't
        assert_eq!(wrapped_lines("aaaaa bbbbb cc", 8), 2);
        assert_eq!(wrapped_lines("aaaaa bbbbb ccccc", 8), 3);
        assert_eq!(wrapped_lines(&"x".repeat(25), 10), 3);
        assert_eq!(wrapped_lines(&"x".repeat(20), 10), 2);
    }

    #[test]
    fn a_short_list_leaves_room_for_the_whole_description() {
        assert_eq!(split(40, 20, 4), (20, 4));
        // a long list and a long description share the height
        assert_eq!(split(40, 50, 100), (10, 29));
        // a short description leaves the rest to the list
        assert_eq!(split(40, 2, 100), (2, 37));
        for h in 0..12 {
            let (desc, list) = split(h, 9, 9);
            assert!(desc + list <= h);
        }
    }

    #[test]
    fn description_keeps_one_blank_line_between_paragraphs() {
        let mut a = crate::frontend::ui::testkit::anime("x");
        assert_eq!(description(&a), "no description yet.");
        a.description = Some("one\n\n\n two \n".into());
        assert_eq!(description(&a), "one\n\ntwo");
    }
}
