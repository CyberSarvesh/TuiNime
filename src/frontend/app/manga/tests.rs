//! Screen and key tests for the manga side, on the off-screen buffer. No network replies are
//! awaited: each test hands the app the event a background task would have sent.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui_image::picker::{Picker, ProtocolType};

use super::*;
use crate::backend::manga::{merge, parse_key, SourceChapter};
use crate::frontend::services::BgEvent;
use crate::frontend::state::SearchResults;
use crate::frontend::ui::testkit::{anime, app, draw};
use crate::frontend::widgets::poster::PosterRenderer;

async fn press(app: &mut App, code: KeyCode) {
    app.on_key(KeyEvent::new(code, KeyModifiers::NONE)).await;
}

fn list(chapters: &[&str], sources: usize) -> ChapterList {
    let one = |_| {
        chapters
            .iter()
            .map(|n| SourceChapter {
                key: parse_key(&format!("Chapter {n}")),
                id: n.to_string(),
                group: Some("Group".into()),
            })
            .collect::<Vec<_>>()
    };
    ChapterList {
        chapters: merge((0..sources).map(|s| (s, one(s))).collect()),
        names: ["MangaDex", "WeebCentral"][..sources].to_vec(),
        failed: vec![],
    }
}

/// An app whose terminal can show images.
fn graphic_app() -> App {
    let mut picker = Picker::halfblocks();
    picker.set_protocol_type(ProtocolType::Sixel);
    App::new(PosterRenderer::new(picker))
}

fn pages(n: usize) -> Pages {
    Pages {
        pages: (0..n)
            .map(|i| PageRef {
                url: format!("http://localhost/{i}"),
                referer: None,
            })
            .collect(),
        at: 0,
    }
}

/// A reader on chapter 1 of `chapters`, with `n` pages loaded.
async fn reading(app: &mut App, chapters: &[&str], sources: usize, n: usize) {
    app.open_manga_with(anime("m"), Some(list(chapters, sources)));
    press(app, KeyCode::Enter).await;
    let seq = app.reader.as_ref().unwrap().seq;
    app.on_background(BgEvent::ChapterPages {
        seq,
        result: Ok(pages(n)),
    })
    .await;
}

fn reader(app: &App) -> &ReaderState {
    app.reader.as_ref().unwrap()
}

#[tokio::test]
async fn tab_switches_mode_and_keeps_each_modes_rows() {
    let mut app = app();
    app.rows_of(false)[ROW_TRENDING].set_items(vec![anime("A Show")]);
    press(&mut app, KeyCode::Tab).await;
    assert!(app.manga_mode);
    app.on_background(BgEvent::MangaList {
        row: ROW_TRENDING,
        result: Ok(vec![anime("A Comic")]),
    })
    .await;
    let screen = draw(&app, 100, 30);
    assert!(screen.contains("A Comic") && screen.contains("trending manga"));
    assert!(!screen.contains("A Show"));
    press(&mut app, KeyCode::Tab).await;
    assert!(draw(&app, 100, 30).contains("A Show"));
}

#[tokio::test]
async fn anime_results_that_arrive_in_manga_mode_stay_with_anime() {
    let mut app = app();
    press(&mut app, KeyCode::Tab).await;
    app.on_background(BgEvent::Trending(vec![anime("A Show")]))
        .await;
    assert_eq!(app.rows_of(false)[ROW_TRENDING].items.len(), 1);
    assert!(app.rows_of(true)[ROW_TRENDING].items.is_empty());
}

#[tokio::test]
async fn show_page_line_follows_what_is_known() {
    let mut app = app();
    app.open_detail(anime("Frieren"));
    assert!(draw(&app, 100, 30).contains("Manga: ⠋ checking…"));
    let related = |manga: Vec<Anime>| BgEvent::Related {
        anime_id: "Frieren".into(),
        result: Ok(manga),
    };

    app.on_background(related(vec![])).await;
    assert!(!draw(&app, 100, 30).contains("Manga:"));
    press(&mut app, KeyCode::Char('m')).await;
    assert_eq!(app.view, AppView::Detail);

    app.on_background(related(vec![anime("m")])).await;
    app.on_background(BgEvent::Chapters {
        manga_id: "m".into(),
        result: Ok(list(&["1", "2"], 1)),
    })
    .await;
    assert!(draw(&app, 100, 30).contains("Manga: 2 chapters · press m"));
    press(&mut app, KeyCode::Char('m')).await;
    assert_eq!(app.view, AppView::Manga);
    assert!(draw(&app, 100, 30).contains("chapters · english · 2"));
    press(&mut app, KeyCode::Esc).await;
    assert_eq!(app.view, AppView::Detail);
}

#[tokio::test]
async fn show_page_says_when_nothing_is_readable_or_checkable() {
    let mut app = app();
    app.open_detail(anime("Frieren"));
    app.on_background(BgEvent::Related {
        anime_id: "Frieren".into(),
        result: Ok(vec![anime("m")]),
    })
    .await;
    app.on_background(BgEvent::Chapters {
        manga_id: "m".into(),
        result: Ok(ChapterList::default()),
    })
    .await;
    assert!(draw(&app, 100, 30).contains("no English chapters found"));
    app.on_background(BgEvent::Chapters {
        manga_id: "m".into(),
        result: Err("couldn't reach MangaDex".into()),
    })
    .await;
    assert!(draw(&app, 100, 30).contains("couldn't check · press m to retry"));
}

#[tokio::test]
async fn several_manga_are_offered_in_a_list() {
    let mut app = app();
    app.open_detail(anime("Re:Zero"));
    app.on_background(BgEvent::Related {
        anime_id: "Re:Zero".into(),
        result: Ok(vec![anime("Arc One"), anime("Arc Two")]),
    })
    .await;
    press(&mut app, KeyCode::Char('m')).await;
    assert!(draw(&app, 100, 30).contains("which manga?"));
    press(&mut app, KeyCode::Down).await;
    press(&mut app, KeyCode::Enter).await;
    assert_eq!(app.view, AppView::Manga);
    assert_eq!(app.manga.as_ref().unwrap().manga.title, "Arc Two");
}

#[tokio::test]
async fn search_results_tag_shows_that_have_a_manga() {
    let mut app = app();
    app.view = AppView::Search;
    let mut tagged = anime("Tagged");
    tagged.has_manga = true;
    app.search.results = SearchResults::Loaded(vec![tagged, anime("Plain")]);
    let screen = draw(&app, 100, 30);
    assert!(screen.contains("Tagged  manga"));
    assert!(!screen.contains("Plain  manga"));
}

#[tokio::test]
async fn a_terminal_without_images_is_told_so_instead_of_drawing_blocks() {
    let mut app = app();
    app.open_manga_with(anime("m"), Some(list(&["1"], 1)));
    press(&mut app, KeyCode::Enter).await;
    let screen = draw(&app, 100, 30);
    assert!(screen.contains("this terminal can't show images"));
    assert!(screen.contains("Windows Terminal"));
    press(&mut app, KeyCode::Esc).await;
    assert_eq!(app.view, AppView::Manga);
}

#[tokio::test]
async fn late_replies_are_ignored() {
    let mut app = graphic_app();
    reading(&mut app, &["1", "2"], 1, 3).await;
    let seq = reader(&app).seq;
    app.on_background(BgEvent::ChapterPages {
        seq: seq - 1,
        result: Err("old".into()),
    })
    .await;
    assert!(reader(&app).error.is_none());
    press(&mut app, KeyCode::Esc).await;
    app.on_background(BgEvent::ChapterPages {
        seq,
        result: Ok(pages(9)),
    })
    .await;
    assert!(reader(&app).pages.is_empty());
}

#[tokio::test]
async fn turning_past_either_end_crosses_chapters() {
    let mut app = graphic_app();
    reading(&mut app, &["1", "2"], 1, 2).await;
    press(&mut app, KeyCode::Left).await; // onward, right-to-left
    assert_eq!((reader(&app).chapter, reader(&app).page), (0, 1));
    press(&mut app, KeyCode::Char(' ')).await;
    assert_eq!((reader(&app).chapter, reader(&app).page), (1, 0));
    let seq = reader(&app).seq;
    app.on_background(BgEvent::ChapterPages {
        seq,
        result: Ok(pages(2)),
    })
    .await;
    press(&mut app, KeyCode::Right).await; // back into chapter 1, at its end
    let seq = reader(&app).seq;
    app.on_background(BgEvent::ChapterPages {
        seq,
        result: Ok(pages(5)),
    })
    .await;
    assert_eq!((reader(&app).chapter, reader(&app).page), (0, 4));
}

#[tokio::test]
async fn a_page_that_fails_moves_to_the_next_source_then_reports() {
    let mut app = graphic_app();
    reading(&mut app, &["1"], 2, 2).await;
    let fail = |seq| BgEvent::PageImage {
        seq,
        result: Err("page http 500".into()),
    };
    let seq = reader(&app).seq;
    app.on_background(fail(seq)).await;
    assert!(reader(&app).error.is_none() && reader(&app).pages.is_empty());
    let seq = reader(&app).seq;
    app.on_background(BgEvent::ChapterPages {
        seq,
        result: Ok(Pages { at: 1, ..pages(2) }),
    })
    .await;
    let seq = reader(&app).seq;
    app.on_background(fail(seq)).await;
    assert!(draw(&app, 100, 30).contains("page http 500"));
}

#[tokio::test]
async fn reading_resumes_where_it_stopped() {
    let mut app = graphic_app();
    app.reading.insert(
        "m".into(),
        Bookmark {
            chapter: "2".into(),
            page: 3,
        },
    );
    app.open_manga_with(anime("m"), Some(list(&["1", "2"], 1)));
    assert_eq!(app.manga.as_ref().unwrap().selected, 1);
    assert!(draw(&app, 100, 30).contains("from page 4"));
    press(&mut app, KeyCode::Enter).await;
    assert_eq!(reader(&app).page, 3);
    assert_eq!(app.rows_of(true)[ROW_CONTINUE].items.len(), 1);
}

#[tokio::test]
async fn tiny_windows_do_not_panic() {
    let mut app = graphic_app();
    app.open_detail(anime("s"));
    app.on_background(BgEvent::Related {
        anime_id: "s".into(),
        result: Ok(vec![anime("a"), anime("b")]),
    })
    .await;
    press(&mut app, KeyCode::Char('m')).await;
    for (w, h) in [(1, 1), (10, 3), (20, 6), (40, 10)] {
        draw(&app, w, h);
    }
    reading(&mut app, &["1"], 1, 1).await;
    for (w, h) in [(1, 1), (10, 3), (20, 6), (40, 10)] {
        draw(&app, w, h);
        app.view = AppView::Manga;
        draw(&app, w, h);
        app.view = AppView::Reader;
    }
}
