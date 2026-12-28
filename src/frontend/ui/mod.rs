//! Top-level render: header bar, the current screen, footer bar.
//! All colors come from `app.theme`.

pub mod carousel;
#[cfg(test)]
mod demo;
pub mod hero;

use ratatui::{
    layout::Rect,
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Paragraph},
    Frame,
};

use crate::frontend::app::{App, AppView};
use crate::frontend::screens;
use crate::frontend::state::{spinner_frame, StatusKind};
use crate::frontend::theme::Theme;

pub fn render(f: &mut Frame, app: &App) {
    let area = f.area();
    let t = app.theme;
    app.hits.take(); // clickable areas are rebuilt every frame
    f.render_widget(Block::default().style(Style::default().bg(t.bg)), area);
    if area.height < 3 {
        return;
    }
    let header = Rect { height: 1, ..area };
    let footer = Rect {
        y: area.y + area.height - 1,
        height: 1,
        ..area
    };
    let body = Rect {
        y: area.y + 1,
        height: area.height - 2,
        ..area
    };

    // pages get the whole screen; the reader draws its own line
    let whole_screen = app.view == AppView::Reader && app.posters.draws_images();
    if whole_screen {
        screens::reader::render(f, app, area, t);
        if app.show_help {
            screens::help::render(f, body, t, true, true);
        }
        return;
    }

    render_header(f, app, header, t);
    // full-screen base: the player popup sits over whichever screen started playback
    let base = if app.view == AppView::Player {
        app.player_return
    } else {
        app.view
    };
    match base {
        AppView::Detail => screens::detail::render(f, app, body, t),
        AppView::Search => screens::search::render(f, app, body, t),
        AppView::Manga => screens::manga::render(f, app, body, t),
        AppView::Reader => screens::reader::render(f, app, body, t),
        _ => screens::browse::render(f, app, body, t),
    }
    if app.view == AppView::Player {
        screens::player::render(f, app, body, t);
    }
    if let Some(next) = &app.next_up {
        screens::player::render_next_up(f, next, body, t);
    }
    if app.show_help {
        let manga = app.manga_mode || matches!(app.view, AppView::Manga | AppView::Reader);
        screens::help::render(f, body, t, manga, app.posters.draws_images());
    }
    render_footer(f, app, footer, t);
}

fn render_header(f: &mut Frame, app: &App, area: Rect, t: Theme) {
    let bar = Style::default().bg(t.surface).fg(t.text);
    f.render_widget(Block::default().style(bar), area);
    let brand = Line::from(vec![
        Span::styled(
            " ฅ tuinime ",
            Style::default().fg(t.accent).add_modifier(Modifier::BOLD),
        ),
        Span::styled(
            format!(" {}", view_name(app.view)),
            Style::default().fg(t.text_muted),
        ),
    ]);
    f.render_widget(Paragraph::new(brand), area);
    let theme = Span::styled(
        format!("{} theme ", t.name()),
        Style::default().fg(t.text_muted),
    );
    f.render_widget(Paragraph::new(theme).right_aligned(), area);
}

fn view_name(v: AppView) -> &'static str {
    match v {
        AppView::Browse => "browse",
        AppView::Detail => "details",
        AppView::Search => "search",
        AppView::Player => "now playing",
        AppView::Manga => "manga",
        AppView::Reader => "reading",
    }
}

/// Key hints for the footer, per screen.
pub fn hints(v: AppView) -> &'static str {
    match v {
        AppView::Browse => {
            "←→ move  ↑↓ rows  ⏎ details  p play  a my list  tab manga  / search  ? help  q quit"
        }
        AppView::Detail => {
            "←↑↓→ episode  ⏎ play  s sub/dub  a my list  [ ] scroll text  ? help  esc back"
        }
        AppView::Search => "type to search  ↑↓ pick  ⏎ open  esc clear/back  F1 help",
        AppView::Player => "esc stop  ? help",
        AppView::Manga => {
            "←↑↓→ chapter  0-9 go to  ⏎ read  a my list  [ ] scroll text  ? help  esc back"
        }
        // only without images; otherwise the reader draws its own line
        AppView::Reader => "space/← next chapter  → previous  ⏎ reopen  ? help  esc close",
    }
}

fn render_footer(f: &mut Frame, app: &App, area: Rect, t: Theme) {
    f.render_widget(Block::default().style(Style::default().bg(t.surface)), area);
    let (icon, color) = match app.status.kind {
        StatusKind::Busy => (spinner_frame(app.tick), t.accent),
        StatusKind::Error => ("✗", t.error),
        StatusKind::Info => ("•", t.text_muted),
    };
    let text_color = if app.status.kind == StatusKind::Error {
        t.error
    } else {
        t.text_dim
    };
    let status = Line::from(vec![
        Span::styled(
            format!(" {icon} "),
            Style::default().fg(color).add_modifier(Modifier::BOLD),
        ),
        Span::styled(app.status.text.clone(), Style::default().fg(text_color)),
    ]);
    let hint = if app.show_help {
        "esc close"
    } else if app.view == AppView::Browse && app.manga_mode {
        "←→ move  ↑↓ rows  ⏎ open  a my list  tab anime  / search  ? help  q quit"
    } else {
        hints(app.view)
    };
    let hint_w = hint.chars().count() as u16 + 1;
    let status_w = status.width() as u16;
    // hints only when they fit next to the status; the status always wins
    if area.width >= status_w + hint_w + 2 {
        f.render_widget(
            Paragraph::new(Span::styled(
                format!("{hint} "),
                Style::default().fg(t.text_muted),
            ))
            .right_aligned(),
            area,
        );
    }
    f.render_widget(Paragraph::new(status), area);
}

/// Helpers for rendering the app off-screen in tests.
#[cfg(test)]
pub(crate) mod testkit {
    use ratatui::{backend::TestBackend, Terminal};

    use crate::backend::Anime;
    use crate::frontend::app::App;
    use crate::frontend::widgets::poster::PosterRenderer;

    pub fn app() -> App {
        App::new(PosterRenderer::new(
            ratatui_image::picker::Picker::halfblocks(),
        ))
    }

    pub fn anime(title: &str) -> Anime {
        Anime {
            id: title.into(),
            title: title.into(),
            description: None,
            cover_image: None,
            banner_image: None,
            score: None,
            year: None,
            episodes: None,
            status: None,
            genres: vec![],
            alt_titles: vec![],
            has_manga: false,
        }
    }

    /// A fully filled-in show for screen tests.
    pub fn rich(title: &str, i: u32) -> Anime {
        Anime {
            description: Some(format!("{title} is a show about a lot of things. It has a long description that should wrap nicely across several lines in the hero panel.")),
            score: Some(70 + (i % 20) as u8),
            year: Some(2026),
            episodes: Some(12 + i),
            status: Some(if i.is_multiple_of(2) { "RELEASING" } else { "FINISHED" }.into()),
            genres: vec!["Action".into(), "Fantasy".into()],
            ..anime(title)
        }
    }

    /// Draw the whole app into a `w`×`h` buffer and return it as text, one line per row.
    pub fn draw(app: &App, w: u16, h: u16) -> String {
        let mut term = Terminal::new(TestBackend::new(w, h)).unwrap();
        term.draw(|f| super::render(f, app)).unwrap();
        let buf = term.backend().buffer();
        (0..h)
            .map(|y| {
                (0..w)
                    .map(|x| buf[(x, y)].symbol())
                    .collect::<String>()
                    .trim_end()
                    .to_string()
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// Print a screen when `TUINIME_SNAPSHOTS=1`, so a human can look at it.
    pub fn show(name: &str, screen: &str) {
        if std::env::var_os("TUINIME_SNAPSHOTS").is_some() {
            println!("\n===== {name} =====\n{screen}\n");
        }
    }
}

#[cfg(test)]
mod screen_tests {
    use super::testkit::{app, draw, rich, show};
    use crate::frontend::services::BgEvent;
    use crate::frontend::state::Status;

    async fn loaded_app() -> crate::frontend::app::App {
        let mut a = app();
        let trending = (0..12)
            .map(|i| rich(&format!("Trending Show {i}"), i))
            .collect();
        a.on_background(BgEvent::Trending(trending)).await;
        let season = (0..8)
            .map(|i| rich(&format!("Season Pick {i}"), i))
            .collect();
        a.on_background(BgEvent::Seasonal {
            label: "fall 2026".into(),
            result: Ok(season),
        })
        .await;
        a
    }

    #[tokio::test]
    async fn browse_while_loading() {
        let a = app();
        let s = draw(&a, 100, 30);
        show("browse while loading (100x30)", &s);
        assert!(s.contains("welcome home"));
        assert!(s.contains("loading…"));
        assert!(
            !s.contains("continue watching"),
            "empty continue row should be hidden"
        );
    }

    #[tokio::test]
    async fn browse_loaded_wide() {
        let a = loaded_app().await;
        let s = draw(&a, 140, 42);
        show("browse loaded (140x42)", &s);
        assert!(
            s.contains("Trending Show 0"),
            "hero shows the selected show"
        );
        assert!(s.contains("airing"));
        assert!(s.contains("Action · Fantasy"));
        assert!(s.contains("trending now 1/12"));
        assert!(s.contains("popular this season (fall 2026)"));
        assert!(s.contains("⏎ details"), "hints fit on a wide window");
    }

    #[tokio::test]
    async fn browse_names_the_rows_that_do_not_fit() {
        let mut a = loaded_app().await;
        let s = draw(&a, 100, 30);
        show("browse (100x30)", &s);
        assert!(s.contains("trending now 1/12"));
        assert!(s.contains("↓ popular this season (fall 2026)"));
        a.on_key(key(KeyCode::Down)).await;
        let s = draw(&a, 100, 30);
        assert!(s.contains("↑ trending now") && s.contains("popular this season (fall 2026) 1/8"));
        assert!(!draw(&a, 140, 50).contains("↑ trending now"), "both fit");
    }

    #[tokio::test]
    async fn the_highlighted_card_is_marked() {
        let mut a = loaded_app().await;
        a.on_key(key(KeyCode::Right)).await;
        let s = draw(&a, 100, 30);
        assert!(s.contains("▸ Trending") && s.matches('▸').count() == 1);
        assert!(s.contains("★ 71  2026  13 eps"));
    }

    #[tokio::test]
    async fn details_box_is_as_tall_as_its_episodes() {
        let a = detail_app(12).await;
        let s = draw(&a, 170, 50);
        show("details, 12 episodes (170x50)", &s);
        let at = |what: &str| s.lines().position(|l| l.contains(what)).unwrap();
        assert_eq!(at("from hianime.at") - at("episodes · sub"), 3);
        // the facts sit under the cover, not next to it
        assert!(at("★ 70") > at("no cover"));
        let long = detail_app(2000).await;
        assert!(draw(&long, 170, 50).contains("▼ more below"));
    }

    #[tokio::test]
    async fn narrow_details_keep_the_facts_under_the_title() {
        let a = detail_app(12).await;
        let s = draw(&a, 60, 30);
        let at = |what: &str| s.lines().position(|l| l.contains(what)).unwrap();
        assert_eq!(at("★ 70"), at("Trending Show 0") + 1);
        assert!(s.contains("Action · Fantasy"));
    }

    #[tokio::test]
    async fn browse_small_window_keeps_status_over_hints() {
        let mut a = loaded_app().await;
        a.status = Status::error("search failed: connection refused");
        let s = draw(&a, 70, 20);
        show("browse small (70x20) with error", &s);
        assert!(s.contains("✗ search failed"));
        assert!(
            !s.contains("⏎ details"),
            "hints drop out before the status does"
        );
        assert!(!s.contains("welcome"), "hero hides on short windows");
    }

    #[tokio::test]
    async fn any_window_size_renders_without_panicking() {
        let a = loaded_app().await;
        for w in [1, 2, 5, 10, 20, 33, 60, 80, 120, 250] {
            for h in [1, 2, 3, 5, 8, 12, 19, 20, 24, 40, 80] {
                draw(&a, w, h);
            }
        }
    }

    use crate::backend::{Episode, EpisodeList};
    use crate::frontend::app::AppView;
    use crate::frontend::state::Episodes;
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    fn key(c: KeyCode) -> KeyEvent {
        KeyEvent::new(c, KeyModifiers::NONE)
    }

    fn episodes(n: u32) -> EpisodeList {
        EpisodeList {
            provider: 0,
            source: "hianime.at",
            show: "Trending Show Zero (romaji)".into(),
            episodes: (1..=n)
                .map(|i| Episode {
                    id: format!("x:{i}"),
                    number: i,
                    label: i.to_string(),
                    title: None,
                    thumbnail: None,
                })
                .collect(),
        }
    }

    async fn detail_app(n: u32) -> crate::frontend::app::App {
        let mut a = loaded_app().await;
        a.on_key(key(KeyCode::Enter)).await;
        let id = a.detail.as_ref().unwrap().anime.id.clone();
        a.on_background(BgEvent::Episodes {
            anime_id: id,
            dub: false,
            result: Ok(episodes(n)),
        })
        .await;
        a
    }

    #[tokio::test]
    async fn enter_opens_details_and_shows_loading() {
        let mut a = loaded_app().await;
        a.on_key(key(KeyCode::Enter)).await;
        assert_eq!(a.view, AppView::Detail);
        let s = draw(&a, 120, 36);
        show("details while loading episodes (120x36)", &s);
        assert!(s.contains("Trending Show 0"));
        assert!(s.contains("finding episodes…"));
        assert!(s.contains("episodes · sub"));
    }

    #[tokio::test]
    async fn details_episode_grid_and_keys() {
        let mut a = detail_app(30).await;
        let s = draw(&a, 120, 36);
        show("details with 30 episodes (120x36)", &s);
        assert!(s.contains("episodes · sub · 30"));
        assert!(s.contains("▶ episode 1"));
        assert!(s.contains("from hianime.at as Trending Show Zero (romaji)"));
        assert!(s.contains("⏎ play"));

        a.on_key(key(KeyCode::Right)).await;
        assert_eq!(a.detail.as_ref().unwrap().selected, 1);
        let cols = a.detail.as_ref().unwrap().grid_cols.get();
        assert!(cols > 1, "grid should have several columns at 120 wide");
        a.on_key(key(KeyCode::Down)).await;
        assert_eq!(a.detail.as_ref().unwrap().selected, 1 + cols);
        a.on_key(key(KeyCode::End)).await;
        assert!(draw(&a, 120, 36).contains("▶ episode 30"));
        a.on_key(key(KeyCode::Down)).await; // already at the end: stays put
        assert_eq!(a.detail.as_ref().unwrap().selected, 29);

        a.on_key(key(KeyCode::Esc)).await;
        assert_eq!(a.view, AppView::Browse);
    }

    #[tokio::test]
    async fn switching_to_dub_reloads_and_ignores_stale_results() {
        let mut a = detail_app(12).await;
        a.on_key(key(KeyCode::Char('s'))).await;
        assert!(a.dub);
        assert!(matches!(
            a.detail.as_ref().unwrap().episodes,
            Episodes::Loading
        ));
        // a late "sub" answer must not replace the pending "dub" list
        let id = a.detail.as_ref().unwrap().anime.id.clone();
        a.on_background(BgEvent::Episodes {
            anime_id: id.clone(),
            dub: false,
            result: Ok(episodes(12)),
        })
        .await;
        assert!(matches!(
            a.detail.as_ref().unwrap().episodes,
            Episodes::Loading
        ));
        a.on_background(BgEvent::Episodes {
            anime_id: id,
            dub: true,
            result: Ok(episodes(5)),
        })
        .await;
        assert_eq!(a.detail.as_ref().unwrap().episode_count(), 5);
        assert!(draw(&a, 120, 36).contains("episodes · dub · 5"));
    }

    #[tokio::test]
    async fn details_failure_message() {
        let mut a = loaded_app().await;
        a.on_key(key(KeyCode::Enter)).await;
        let id = a.detail.as_ref().unwrap().anime.id.clone();
        a.on_background(BgEvent::Episodes {
            anime_id: id,
            dub: false,
            result: Err("no stream provider has Trending Show 0".into()),
        })
        .await;
        let s = draw(&a, 100, 30);
        show("details when episodes fail (100x30)", &s);
        assert!(s.contains("couldn't load episodes"));
        assert!(s.contains("r to retry"));
        assert!(s.contains("✗ couldn't load episodes"));
    }

    #[tokio::test]
    async fn details_any_size_renders_without_panicking() {
        let a = detail_app(200).await;
        for w in [1, 5, 20, 40, 69, 70, 100, 200] {
            for h in [1, 3, 6, 10, 20, 50] {
                draw(&a, w, h);
            }
        }
    }

    use crate::frontend::state::SearchResults;

    async fn type_text(a: &mut crate::frontend::app::App, text: &str) {
        for c in text.chars() {
            a.on_key(key(KeyCode::Char(c))).await;
        }
    }

    /// Pretend the debounce delay has passed and let the tick send the search.
    async fn fire_debounce(a: &mut crate::frontend::app::App) {
        a.search.due = Some(std::time::Instant::now() - std::time::Duration::from_millis(1));
        a.on_tick().await;
    }

    #[tokio::test]
    async fn live_search_flow() {
        let mut a = loaded_app().await;
        a.on_key(key(KeyCode::Char('/'))).await;
        assert_eq!(a.view, AppView::Search);
        let s = draw(&a, 100, 30);
        show("search, empty (100x30)", &s);
        assert!(s.contains("type a show name…"));

        type_text(&mut a, "jojo q").await; // `q` is a letter here, not quit
        assert!(a.running);
        assert_eq!(a.search.query, "jojo q");
        assert!(a.search.due.is_some(), "typing schedules a live search");
        fire_debounce(&mut a).await;
        assert!(matches!(a.search.results, SearchResults::Loading));
        assert_eq!((a.search.seq, a.search.sent.as_str()), (1, "jojo q"));
        assert!(draw(&a, 100, 30).contains("searching…"));

        // an older search answering late is ignored
        a.on_background(BgEvent::Search {
            seq: 0,
            query: "jo".into(),
            result: Ok(vec![rich("Wrong", 0)]),
        })
        .await;
        assert!(matches!(a.search.results, SearchResults::Loading));

        let results = (0..6).map(|i| rich(&format!("JoJo Part {i}"), i)).collect();
        a.on_background(BgEvent::Search {
            seq: 1,
            query: "jojo q".into(),
            result: Ok(results),
        })
        .await;
        a.on_key(key(KeyCode::Down)).await;
        let s = draw(&a, 100, 30);
        show("search results, second highlighted (100x30)", &s);
        assert!(s.contains("JoJo Part 0") && s.contains("JoJo Part 1"));
        assert!(s.contains("2/6"));

        a.on_key(key(KeyCode::Enter)).await;
        assert_eq!(a.view, AppView::Detail);
        assert_eq!(a.detail.as_ref().unwrap().anime.title, "JoJo Part 1");
        assert_eq!(a.recent_searches, vec!["jojo q".to_string()]);
        a.on_key(key(KeyCode::Esc)).await;
        assert_eq!(
            a.view,
            AppView::Search,
            "esc from details goes back to the results"
        );

        a.on_key(key(KeyCode::Esc)).await; // clears the box
        assert!(a.search.query.is_empty() && a.view == AppView::Search);
        let s = draw(&a, 100, 30);
        show("search, empty with recent searches (100x30)", &s);
        assert!(s.contains("recent searches") && s.contains("↺ jojo q"));
        a.on_key(key(KeyCode::Enter)).await; // re-run the recent search
        assert_eq!(a.search.query, "jojo q");
        assert!(matches!(a.search.results, SearchResults::Loading));

        a.on_key(key(KeyCode::Esc)).await;
        a.on_key(key(KeyCode::Esc)).await;
        assert_eq!(a.view, AppView::Browse);
    }

    #[tokio::test]
    async fn search_waits_for_two_characters_and_reports_errors() {
        let mut a = loaded_app().await;
        a.on_key(key(KeyCode::Char('/'))).await;
        type_text(&mut a, "x").await;
        fire_debounce(&mut a).await;
        assert!(
            !matches!(a.search.results, SearchResults::Loading),
            "one letter is too short for live search"
        );
        type_text(&mut a, "y").await;
        fire_debounce(&mut a).await;
        let seq = a.search.seq;
        a.on_background(BgEvent::Search {
            seq,
            query: "xy".into(),
            result: Err("AniList http 500".into()),
        })
        .await;
        let s = draw(&a, 90, 24);
        show("search failure (90x24)", &s);
        assert!(s.contains("search failed: AniList http 500"));
    }

    #[tokio::test]
    async fn search_any_size_renders_without_panicking() {
        let mut a = loaded_app().await;
        a.on_key(key(KeyCode::Char('/'))).await;
        type_text(&mut a, "show").await;
        fire_debounce(&mut a).await;
        let seq = a.search.seq;
        a.on_background(BgEvent::Search {
            seq,
            query: "show".into(),
            result: Ok((0..40).map(|i| rich("S", i)).collect()),
        })
        .await;
        for _ in 0..30 {
            a.on_key(key(KeyCode::Down)).await;
        }
        for w in [1, 5, 10, 11, 30, 80, 200] {
            for h in [1, 3, 4, 5, 8, 20, 60] {
                draw(&a, w, h);
            }
        }
    }

    #[tokio::test]
    async fn help_popup_opens_and_blocks_other_keys() {
        let mut a = loaded_app().await;
        a.on_key(key(KeyCode::Char('?'))).await;
        assert!(a.show_help);
        let s = draw(&a, 100, 44);
        show("help popup (100x44)", &s);
        assert!(
            s.contains("keys") && s.contains("switch sub ↔ dub") && s.contains("esc or ? to close")
        );
        a.on_key(key(KeyCode::Char('q'))).await; // closes help, does not quit
        assert!(!a.show_help && a.running);

        // on the search screen `?` is typed; F1 opens help
        a.on_key(key(KeyCode::Char('/'))).await;
        a.on_key(key(KeyCode::Char('?'))).await;
        assert_eq!(a.search.query, "?");
        assert!(!a.show_help);
        a.on_key(key(KeyCode::F(1))).await;
        assert!(a.show_help);
        for (w, h) in [(10, 5), (40, 12), (66, 30)] {
            draw(&a, w, h);
        }
    }

    #[tokio::test]
    async fn settings_and_history_survive_a_restart() {
        let path = std::env::temp_dir()
            .join(format!("tuinime-test-{}", uuid::Uuid::new_v4()))
            .join("state.json");
        let mut a = detail_app(3).await;
        a.restore(path.clone()); // nothing saved yet → defaults
        a.on_key(key(KeyCode::Char('s'))).await; // dub on (saves)
        a.on_key(key(KeyCode::Esc)).await;
        a.on_key(key(KeyCode::Char('t'))).await; // next theme (saves)
        a.recent_searches = vec!["frieren".into()];
        a.on_key(key(KeyCode::Char('t'))).await;

        let mut b = app();
        b.restore(path.clone());
        assert!(b.dub);
        assert_eq!(b.theme.kind, a.theme.kind);
        assert_eq!(b.recent_searches, vec!["frieren".to_string()]);
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    use crate::frontend::state::HitTarget;

    /// Left-click the middle of the area recorded for `target` in the last frame.
    async fn click(a: &mut crate::frontend::app::App, target: HitTarget) {
        let hits = a.hits.take();
        let rect = hits
            .iter()
            .find(|(_, t)| *t == target)
            .map(|(r, _)| *r)
            .unwrap_or_else(|| panic!("{target:?} not on screen"));
        a.hits.set(hits);
        let ev = crossterm::event::MouseEvent {
            kind: crossterm::event::MouseEventKind::Down(crossterm::event::MouseButton::Left),
            column: rect.x + rect.width / 2,
            row: rect.y + rect.height / 2,
            modifiers: KeyModifiers::NONE,
        };
        a.on_mouse(ev).await;
    }

    #[tokio::test]
    async fn clicking_selects_then_opens() {
        let mut a = loaded_app().await;
        draw(&a, 140, 42);
        let card = HitTarget::Card {
            row: crate::frontend::app::ROW_SEASON,
            index: 2,
        };
        click(&mut a, card).await;
        assert_eq!(a.active_carousel, crate::frontend::app::ROW_SEASON);
        assert_eq!(a.carousels[crate::frontend::app::ROW_SEASON].selected, 2);
        assert_eq!(a.view, AppView::Browse, "first click only selects");
        draw(&a, 140, 42);
        click(&mut a, card).await;
        assert_eq!(a.view, AppView::Detail);
        assert_eq!(a.detail.as_ref().unwrap().anime.title, "Season Pick 2");

        let id = a.detail.as_ref().unwrap().anime.id.clone();
        a.on_background(BgEvent::Episodes {
            anime_id: id,
            dub: false,
            result: Ok(episodes(24)),
        })
        .await;
        draw(&a, 140, 42);
        click(&mut a, HitTarget::Episode(7)).await;
        assert_eq!(a.detail.as_ref().unwrap().selected, 7);
        assert!(draw(&a, 140, 42).contains("▶ episode 8"));
        click(&mut a, HitTarget::Episode(7)).await; // second click plays it
        assert!(a
            .status
            .text
            .contains("looking up streams for Season Pick 2 episode 8"));
    }

    #[tokio::test]
    async fn clicking_search_results_and_ignoring_clicks_under_help() {
        let mut a = loaded_app().await;
        a.on_key(key(KeyCode::Char('/'))).await;
        type_text(&mut a, "pick").await;
        fire_debounce(&mut a).await;
        let seq = a.search.seq;
        a.on_background(BgEvent::Search {
            seq,
            query: "pick".into(),
            result: Ok((0..5).map(|i| rich(&format!("Pick {i}"), i)).collect()),
        })
        .await;
        draw(&a, 100, 30);
        click(&mut a, HitTarget::SearchResult(3)).await;
        assert_eq!(a.search.selected, 3);
        draw(&a, 100, 30);
        click(&mut a, HitTarget::SearchResult(3)).await;
        assert_eq!(a.view, AppView::Detail);
        assert_eq!(a.detail.as_ref().unwrap().anime.title, "Pick 3");

        a.on_key(key(KeyCode::Char('?'))).await;
        draw(&a, 100, 30);
        let before = a.detail.as_ref().unwrap().selected;
        let ev = crossterm::event::MouseEvent {
            kind: crossterm::event::MouseEventKind::ScrollDown,
            column: 50,
            row: 15,
            modifiers: KeyModifiers::NONE,
        };
        a.on_mouse(ev).await;
        assert_eq!(
            a.detail.as_ref().unwrap().selected,
            before,
            "mouse is ignored while help is open"
        );
    }
}
