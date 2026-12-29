//! Help — popup listing every key, opened with `?` (F1 on the search screen).

use ratatui::{
    layout::Rect,
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::Paragraph,
    Frame,
};

use crate::frontend::layout;
use crate::frontend::theme::Theme;

/// (section, [(keys, what they do)])
pub const SECTIONS: &[(&str, &[(&str, &str)])] = &[
    (
        "browse",
        &[
            ("← → / h l", "move along a row"),
            ("↑ ↓ / k j", "switch rows"),
            ("enter", "open details"),
            ("p", "play, or carry on where you stopped"),
            ("a", "add to my list, or take off"),
            ("/", "search"),
            ("tab", "switch anime ↔ manga"),
            ("t", "next theme"),
            ("q", "quit"),
        ],
    ),
    (
        "details",
        &[
            ("arrows / hjkl", "pick an episode"),
            ("pgup pgdn  g G", "jump / first / last"),
            ("enter / p", "play the episode"),
            ("tab in mpv", "skip the intro or ending"),
            ("s", "switch sub ↔ dub"),
            ("[ ]", "scroll the description"),
            ("r", "retry loading episodes"),
            ("m", "open the show's manga"),
            ("a", "add to my list, or take off"),
            ("esc", "back"),
        ],
    ),
    (
        "search",
        &[
            ("type", "results appear as you type"),
            ("↑ ↓ / tab", "pick a result"),
            ("enter", "open it (or re-run a recent search)"),
            ("esc", "clear, then leave"),
            ("F1", "this help"),
        ],
    ),
    (
        "anywhere",
        &[
            ("mouse", "click selects, click again opens/plays"),
            ("mouse wheel", "scroll the list"),
            ("?", "this help"),
            ("ctrl+c", "quit"),
        ],
    ),
];

/// Shown instead of the "details" page while reading manga.
const MANGA: (&str, &[(&str, &str)]) = (
    "manga",
    &[
        ("arrows / hjkl", "pick a chapter"),
        ("0-9", "go to a chapter"),
        ("enter", "read it"),
        ("a", "add to my list, or take off"),
        ("j k / wheel", "scroll the page"),
        ("space n ←", "next page"),
        ("p →", "previous page"),
        ("+ -", "zoom"),
        ("d", "one or two pages"),
        ("i", "hide the page line"),
        ("r", "retry"),
        ("esc", "back"),
    ],
);

/// The same for a terminal without images, where pages open in mpv.
const MANGA_MPV: (&str, &[(&str, &str)]) = (
    "manga",
    &[
        ("arrows / hjkl", "pick a chapter"),
        ("0-9", "go to a chapter"),
        ("enter", "read it in mpv"),
        ("a", "add to my list, or take off"),
        ("← → in mpv", "next / previous page"),
        ("↑ ↓ + - in mpv", "scroll, zoom"),
        ("space n ←", "next chapter"),
        ("p →", "previous chapter"),
        ("enter r", "open it again"),
        ("esc", "back"),
    ],
);

pub fn render(f: &mut Frame, area: Rect, t: Theme, manga: bool, images: bool) {
    let sections: Vec<_> = SECTIONS
        .iter()
        .map(|s| match (manga && s.0 == "details", images) {
            (false, _) => s,
            (true, true) => &MANGA,
            (true, false) => &MANGA_MPV,
        })
        .collect();
    let key_w = sections
        .iter()
        .flat_map(|(_, keys)| keys.iter())
        .map(|(k, _)| k.chars().count())
        .max()
        .unwrap_or(8);
    let mut lines = Vec::new();
    for (i, (section, keys)) in sections.iter().copied().enumerate() {
        if i > 0 {
            lines.push(Line::from(""));
        }
        lines.push(Line::from(Span::styled(
            *section,
            Style::default().fg(t.accent).add_modifier(Modifier::BOLD),
        )));
        for (k, what) in keys.iter() {
            lines.push(Line::from(vec![
                Span::styled(
                    format!("  {k:<key_w$}  "),
                    Style::default().fg(t.text).add_modifier(Modifier::BOLD),
                ),
                Span::styled(*what, Style::default().fg(t.text_dim)),
            ]));
        }
    }
    lines.push(Line::from(""));
    lines.push(Line::from(Span::styled(
        "esc or ? to close",
        Style::default()
            .fg(t.text_muted)
            .add_modifier(Modifier::ITALIC),
    )));

    let h = (lines.len() as u16 + 2).min(area.height);
    let inner = layout::popup(f, layout::centered(area, 66, h), t, "keys", t.border_focus);
    f.render_widget(Paragraph::new(lines), inner);
}
