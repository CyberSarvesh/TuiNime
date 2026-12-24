//! Player — small popups: one while mpv plays in its own window, one before the next episode.

use ratatui::{layout::Rect, style::Style, widgets::Paragraph, Frame};

use crate::frontend::app::{clock, App, NextUp};
use crate::frontend::layout;
use crate::frontend::theme::Theme;

pub fn render(f: &mut Frame, app: &App, area: Rect, t: Theme) {
    let title = format!("▶ {}", app.now_playing.as_deref().unwrap_or("playback"));
    let progress = app.backend.player().progress();
    let text = match (progress.position, progress.duration) {
        (Some(p), Some(d)) => format!(
            "{} / {} in mpv · esc to stop",
            clock(p as u64),
            clock(d as u64)
        ),
        _ => "playing in mpv · esc to stop".to_string(),
    };
    popup(f, &title, text, area, t);
}

pub fn render_next_up(f: &mut Frame, next: &NextUp, area: Rect, t: Theme) {
    let title = format!("next: episode {}", next.wanted.label());
    let text = format!(
        "starts in {} · ⏎ play now · any other key cancels",
        next.seconds_left()
    );
    popup(f, &title, text, area, t);
}

fn popup(f: &mut Frame, title: &str, text: String, area: Rect, t: Theme) {
    let inner = layout::popup(f, layout::centered(area, 56, 3), t, title, t.accent_green);
    let p = Paragraph::new(text)
        .style(Style::default().fg(t.text))
        .centered();
    f.render_widget(p, inner);
}
