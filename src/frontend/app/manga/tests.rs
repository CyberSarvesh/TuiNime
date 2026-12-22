//! Screen and key tests for the manga side, on the off-screen buffer. No network replies are
//! awaited: each test hands the app the event a background task would have sent.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui_image::picker::{Picker, ProtocolType};
use ratatui_image::sliced::SlicedProtocol;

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

/// A reader in a terminal without images, with `program` standing in for mpv.
async fn reading_in_mpv(program: &str) -> App {
    let mut app = app();
    app.backend.player_mut().set_program(program);
    reading(&mut app, &["1", "2"], 1, 3).await;
    app
}

async fn files_arrive(app: &mut App) {
    let seq = reader(app).seq;
    app.on_background(BgEvent::PageFiles {
        seq,
        result: Ok(vec!["1.page".into(), "2.page".into()]),
    })
    .await;
}

#[tokio::test]
async fn a_terminal_without_images_reads_in_mpv() {
    let stand_in = if cfg!(windows) { "cmd" } else { "true" };
    let mut app = reading_in_mpv(stand_in).await;
    assert!(draw(&app, 100, 30).contains("opening in mpv"));
    files_arrive(&mut app).await;
    assert!(draw(&app, 100, 30).contains("reading in mpv"));
    assert_eq!(app.reading["m"].chapter, "1");

    app.on_reader_closed(Exit::Finished);
    let screen = draw(&app, 100, 30);
    assert!(screen.contains("mpv closed") && !screen.contains("opening"));
    press(&mut app, KeyCode::Char('?')).await;
    let help = draw(&app, 100, 45);
    assert!(help.contains("next chapter") && !help.contains("one or two pages"));
    press(&mut app, KeyCode::Char('?')).await;

    press(&mut app, KeyCode::Left).await;
    assert_eq!(reader(&app).chapter, 1);
    press(&mut app, KeyCode::Right).await;
    assert_eq!(reader(&app).chapter, 0);
    press(&mut app, KeyCode::Esc).await;
    assert_eq!(app.view, AppView::Manga);
}

#[tokio::test]
async fn a_missing_mpv_is_reported() {
    let mut app = reading_in_mpv("tuinime-no-such-program").await;
    files_arrive(&mut app).await;
    let screen = draw(&app, 100, 30);
    assert!(screen.contains("failed to spawn mpv"), "{screen}");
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

/// Stand in for the background task: deliver the picture last asked for, showing `span` pages.
async fn arrive(app: &mut App, span: usize) {
    draw(app, 160, 40);
    app.sync_reader();
    let r = app.reader.as_ref().unwrap();
    let (seq, key) = (r.seq, r.asked.expect("a picture was asked for"));
    let protocol = SlicedProtocol::new(&Picker::halfblocks(), portrait(1), None).unwrap();
    let image = PageImage {
        protocol,
        cols: 10,
        rows: 10,
        span,
        key,
    };
    app.on_background(BgEvent::PageImage {
        seq,
        result: Ok(image),
    })
    .await;
}

fn portrait(shade: u8) -> image::DynamicImage {
    let pixel = image::Rgba([shade, 0, 0, 255]);
    image::DynamicImage::ImageRgba8(image::RgbaImage::from_pixel(20, 30, pixel))
}

#[tokio::test]
async fn two_pages_are_the_default_and_turn_together() {
    let mut app = graphic_app();
    reading(&mut app, &["1"], 1, 7).await;
    arrive(&mut app, 1).await; // the cover
    assert!(!reader(&app).image.as_ref().unwrap().key.pair);
    press(&mut app, KeyCode::Left).await;
    arrive(&mut app, 2).await;
    assert_eq!(reader(&app).page, 1);
    assert!(draw(&app, 160, 40).contains("page 2-3/7"));
    press(&mut app, KeyCode::Left).await;
    arrive(&mut app, 2).await;
    assert_eq!(reader(&app).page, 3);
    press(&mut app, KeyCode::Right).await;
    arrive(&mut app, 2).await;
    assert_eq!(reader(&app).page, 1);
    press(&mut app, KeyCode::Right).await;
    arrive(&mut app, 1).await;
    assert_eq!(reader(&app).page, 0);
}

#[tokio::test]
async fn turning_back_past_a_wide_page_skips_nothing() {
    let mut app = graphic_app();
    reading(&mut app, &["1"], 1, 7).await;
    app.reader.as_mut().unwrap().page = 5;
    draw(&app, 160, 40);
    press(&mut app, KeyCode::Right).await;
    assert_eq!(reader(&app).page, 3);
    arrive(&mut app, 1).await; // page 3 stands alone, so page 4 must still be seen
    assert_eq!(reader(&app).page, 4);
    arrive(&mut app, 1).await;
    assert_eq!(reader(&app).page, 4);
    assert!(!reader(&app).image.as_ref().unwrap().key.pair);
}

#[tokio::test]
async fn d_switches_to_one_page() {
    let mut app = graphic_app();
    reading(&mut app, &["1"], 1, 7).await;
    app.reader.as_mut().unwrap().page = 1;
    press(&mut app, KeyCode::Char('d')).await;
    assert!(!app.two_pages);
    arrive(&mut app, 1).await;
    assert!(!reader(&app).image.as_ref().unwrap().key.pair);
    press(&mut app, KeyCode::Left).await;
    assert_eq!(reader(&app).page, 2);
}

#[test]
fn a_spread_puts_the_first_page_on_the_right() {
    let (both, span) = crate::frontend::services::spread(portrait(1), Some(portrait(2)));
    let both = both.to_rgba8();
    assert_eq!((span, both.width()), (2, 40));
    assert_eq!((both.get_pixel(0, 0)[0], both.get_pixel(39, 0)[0]), (2, 1));
    let wide = portrait(3).rotate90();
    assert_eq!(
        crate::frontend::services::spread(portrait(1), Some(wide)).1,
        1
    );
}

#[test]
fn a_page_beside_a_printed_spread_keeps_its_size() {
    let key = PageKey {
        page: 1,
        width: 90,
        full: 200,
        pair: true,
    };
    let columns = crate::frontend::services::columns;
    assert_eq!(columns(key, 40, 30), 180);
    assert_eq!(columns(key, 20, 30), 90);
}

#[tokio::test]
async fn a_printed_spread_is_full_size_however_it_is_reached() {
    let columns = crate::frontend::services::columns;
    let mut app = graphic_app();
    reading(&mut app, &["1"], 1, 15).await;
    draw(&app, 160, 40);
    // turning back from page 12 lands on page 11 with nothing to pair it with
    app.reader.as_mut().unwrap().page = 11;
    press(&mut app, KeyCode::Right).await;
    arrive(&mut app, 1).await;
    let back = reader(&app).asked.unwrap();
    assert_eq!((back.page, back.pair), (10, false));
    assert_eq!(columns(back, 40, 30), 160);
    // and in one-page mode
    press(&mut app, KeyCode::Char('d')).await;
    let one = reader(&app).asked.unwrap();
    assert_eq!(columns(one, 40, 30), 160);
    assert_eq!(columns(one, 20, 30), 90);
}

#[tokio::test]
async fn a_narrow_screen_reads_one_page() {
    let mut app = graphic_app();
    reading(&mut app, &["1"], 1, 7).await;
    app.reader.as_mut().unwrap().page = 1;
    draw(&app, 80, 30);
    app.sync_reader();
    assert!(!reader(&app).asked.unwrap().pair);
}

#[tokio::test]
async fn the_reader_keeps_one_line_which_i_hides() {
    let mut app = graphic_app();
    reading(&mut app, &["1"], 1, 7).await;
    arrive(&mut app, 1).await;
    let screen = draw(&app, 160, 40);
    assert_eq!(reader(&app).view.get(), (160, 39));
    assert!(!screen.contains("tuinime") && !screen.contains("1 chapters"));
    let line = screen.lines().last().unwrap();
    assert!(line.contains("page 1/7 · MangaDex · Group") && line.contains("esc close"));
    press(&mut app, KeyCode::Char('i')).await;
    assert!(!draw(&app, 160, 40).contains("page 1/7"));
    press(&mut app, KeyCode::Char('i')).await;
    assert!(draw(&app, 160, 40).contains("page 1/7"));
}

#[tokio::test]
async fn the_reader_line_says_when_there_is_no_further_chapter() {
    let mut app = graphic_app();
    reading(&mut app, &["1"], 1, 2).await;
    arrive(&mut app, 1).await;
    press(&mut app, KeyCode::Char('i')).await;
    press(&mut app, KeyCode::Right).await;
    assert!(draw(&app, 160, 40).contains("this is the first chapter"));
    press(&mut app, KeyCode::Left).await;
    assert!(!draw(&app, 160, 40).contains("this is the first chapter"));
}

#[tokio::test]
async fn a_chapter_is_read_once_its_last_page_was_shown() {
    let mut app = graphic_app();
    reading(&mut app, &["1", "2"], 1, 3).await;
    arrive(&mut app, 1).await;
    assert!(!app.is_read("m", "1"));
    press(&mut app, KeyCode::Left).await;
    arrive(&mut app, 2).await;
    assert!(app.is_read("m", "1") && !app.is_read("m", "2"));
    press(&mut app, KeyCode::Esc).await;
    let screen = draw(&app, 100, 30);
    assert!(
        screen.contains("chapters · english · 2 · 1 read"),
        "{screen}"
    );
}

#[tokio::test]
async fn moving_on_in_mpv_marks_the_chapter_read() {
    let stand_in = if cfg!(windows) { "cmd" } else { "true" };
    let mut app = reading_in_mpv(stand_in).await;
    files_arrive(&mut app).await;
    assert!(!app.is_read("m", "1"));
    press(&mut app, KeyCode::Left).await;
    assert!(app.is_read("m", "1"));
}

#[tokio::test]
async fn the_chapter_list_marks_where_reading_stopped() {
    let mut app = app();
    app.reading.insert(
        "m".into(),
        Bookmark {
            chapter: "2".into(),
            page: 4,
        },
    );
    app.open_manga_with(anime("m"), Some(list(&["1", "2", "3"], 1)));
    press(&mut app, KeyCode::Left).await;
    assert!(draw(&app, 100, 30).contains("▸ 2"));
}

#[tokio::test]
async fn typing_a_number_goes_to_that_chapter() {
    let mut app = app();
    let labels = ["1", "2", "12", "12.5", "120", "Omake"];
    app.open_manga_with(anime("m"), Some(list(&labels, 1)));
    let at = |app: &App| app.manga.as_ref().unwrap().selected;
    press(&mut app, KeyCode::Char('1')).await;
    assert_eq!(at(&app), 0);
    press(&mut app, KeyCode::Char('2')).await;
    assert_eq!(at(&app), 2);
    assert!(draw(&app, 100, 30).contains("go to 12"));
    press(&mut app, KeyCode::Char('.')).await;
    press(&mut app, KeyCode::Char('5')).await;
    assert_eq!(at(&app), 3);
    // backspace and esc deal with the number before they leave the page
    press(&mut app, KeyCode::Backspace).await;
    press(&mut app, KeyCode::Backspace).await;
    assert_eq!(at(&app), 2);
    press(&mut app, KeyCode::Esc).await;
    assert_eq!(app.view, AppView::Manga);
    // a missing number goes to the next one there is, or the last numbered chapter
    press(&mut app, KeyCode::Char('9')).await;
    assert_eq!(at(&app), 2);
    press(&mut app, KeyCode::Char('9')).await;
    press(&mut app, KeyCode::Char('9')).await;
    assert_eq!(at(&app), 4);
    press(&mut app, KeyCode::Left).await;
    press(&mut app, KeyCode::Char('2')).await;
    assert_eq!(at(&app), 1);
}
