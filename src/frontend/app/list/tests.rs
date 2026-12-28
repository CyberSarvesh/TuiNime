use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use super::*;
use crate::backend::manga::{merge, parse_key, SourceChapter};
use crate::backend::Episode;
use crate::frontend::app::ROW_TRENDING;
use crate::frontend::services::BgEvent;
use crate::frontend::ui::testkit::{anime, app, draw};

async fn press(app: &mut App, code: KeyCode) {
    app.on_key(KeyEvent::new(code, KeyModifiers::NONE)).await;
}

/// Browse with `titles` trending; `a` on the first few saves them.
async fn browsing(titles: &[&str]) -> App {
    let mut app = app();
    app.on_background(BgEvent::Trending(titles.iter().map(|t| anime(t)).collect()))
        .await;
    app
}

async fn aired(app: &mut App, id: &str, out: Option<u32>) {
    app.on_background(BgEvent::Aired(vec![Aired {
        id: id.into(),
        out,
        status: Some("RELEASING".into()),
        episodes: None,
    }]))
    .await;
}

fn episodes(n: u32) -> EpisodeList {
    EpisodeList {
        provider: 0,
        source: "x",
        show: "x".into(),
        episodes: (1..=n)
            .map(|i| Episode {
                id: i.to_string(),
                number: i,
                label: i.to_string(),
                title: None,
                thumbnail: None,
            })
            .collect(),
    }
}

fn chapters(labels: &[&str], failed: Vec<&'static str>) -> ChapterList {
    let one = labels
        .iter()
        .map(|l| SourceChapter {
            key: parse_key(l),
            id: l.to_string(),
            group: None,
        })
        .collect();
    ChapterList {
        chapters: merge(vec![(0, one)]),
        names: vec!["a", "b"],
        failed,
    }
}

async fn checked(app: &mut App, id: &str, labels: &[&str], failed: Vec<&'static str>) {
    app.on_background(BgEvent::ListedChapters {
        manga_id: id.into(),
        list: chapters(labels, failed),
    })
    .await;
}

fn manga_app() -> App {
    let mut app = app();
    app.manga_mode = true;
    app.toggle_listed(anime("m"), true);
    app
}

#[tokio::test]
async fn a_saves_a_show_and_a_again_takes_it_off() {
    let mut app = browsing(&["One", "Two"]).await;
    assert!(!draw(&app, 120, 50).contains("my list 1"));
    press(&mut app, KeyCode::Char('a')).await;
    assert!(app.is_listed("One"));
    assert_eq!(app.active_carousel, ROW_TRENDING, "the cursor stays put");
    assert!(draw(&app, 120, 50).contains("my list 1/1"));

    // on the show's own page
    press(&mut app, KeyCode::Enter).await;
    assert!(draw(&app, 120, 40).contains("in my list"));
    press(&mut app, KeyCode::Char('a')).await;
    assert!(!app.is_listed("One"));
    assert!(!draw(&app, 120, 40).contains("in my list"));
}

#[tokio::test]
async fn taking_the_last_one_off_from_its_row_moves_on() {
    let mut app = browsing(&["One"]).await;
    press(&mut app, KeyCode::Char('a')).await;
    press(&mut app, KeyCode::Up).await;
    assert_eq!(app.active_carousel, ROW_LIST);
    let before = app.generation;
    press(&mut app, KeyCode::Char('a')).await;
    assert_eq!(app.active_carousel, ROW_TRENDING);
    assert!(app.generation > before, "old pictures are cleared");
    draw(&app, 120, 50);
}

#[tokio::test]
async fn an_episode_aired_since_the_show_was_saved_is_marked() {
    let mut app = browsing(&["One", "Two"]).await;
    press(&mut app, KeyCode::Char('a')).await;
    press(&mut app, KeyCode::Right).await;
    press(&mut app, KeyCode::Char('a')).await;
    aired(&mut app, "One", Some(10)).await;
    assert_eq!(app.new_count("One"), 0, "nothing is new on day one");
    aired(&mut app, "One", None).await;
    aired(&mut app, "One", Some(12)).await;
    assert_eq!(app.new_count("One"), 2);
    // the one with something new comes first, everywhere it is shown
    assert_eq!(app.carousels[ROW_LIST].items[0].title, "One");
    let screen = draw(&app, 120, 50);
    assert!(screen.contains("my list · 1 with new"), "{screen}");
    assert_eq!(screen.matches("2 new").count(), 2, "{screen}");
}

#[tokio::test]
async fn opening_a_show_clears_only_what_the_source_has() {
    let mut app = browsing(&["One"]).await;
    press(&mut app, KeyCode::Char('a')).await;
    aired(&mut app, "One", Some(10)).await;
    aired(&mut app, "One", Some(12)).await;
    // the page alone clears nothing: the episodes may fail to load
    press(&mut app, KeyCode::Enter).await;
    assert_eq!(app.new_count("One"), 2);
    for (listed, left) in [(11, 1), (11, 1), (12, 0)] {
        app.on_background(BgEvent::Episodes {
            anime_id: "One".into(),
            dub: false,
            result: Ok(episodes(listed)),
        })
        .await;
        assert_eq!(app.new_count("One"), left);
    }
    // a source that starts each season at 1 can't say it is behind
    aired(&mut app, "One", Some(13)).await;
    app.saw_episodes("One", &episodes(3));
    assert_eq!(app.new_count("One"), 0);
}

#[tokio::test]
async fn playing_straight_from_browse_clears_it_too() {
    let mut app = browsing(&["One"]).await;
    press(&mut app, KeyCode::Char('a')).await;
    aired(&mut app, "One", Some(1)).await;
    aired(&mut app, "One", Some(2)).await;
    app.on_background(BgEvent::Listed {
        anime: anime("One"),
        result: Ok(episodes(2)),
    })
    .await;
    assert_eq!(app.new_count("One"), 0);
}

#[tokio::test]
async fn a_late_answer_does_not_bring_a_title_back() {
    let mut app = browsing(&["One"]).await;
    press(&mut app, KeyCode::Char('a')).await;
    press(&mut app, KeyCode::Char('a')).await;
    aired(&mut app, "One", Some(3)).await;
    checked(&mut app, "One", &["Chapter 1"], vec![]).await;
    assert!(app.list.is_empty());
}

#[tokio::test]
async fn new_chapters_are_counted_by_number() {
    let mut app = manga_app();
    checked(&mut app, "m", &["Chapter 9", "Chapter 10"], vec![]).await;
    assert_eq!(app.new_count("m"), 0);
    // an old gap filled in is not news
    checked(
        &mut app,
        "m",
        &["Chapter 8", "Chapter 9", "Chapter 10"],
        vec![],
    )
    .await;
    assert_eq!(app.new_count("m"), 0);
    let more = ["Chapter 10", "Chapter 11", "Chapter 12", "Omake"];
    checked(&mut app, "m", &more, vec![]).await;
    assert_eq!(app.new_count("m"), 2);
    // the source that had them is down: still two
    checked(&mut app, "m", &["Chapter 10"], vec!["b"]).await;
    checked(&mut app, "m", &["S1 Chapter 3"], vec!["b"]).await;
    assert_eq!(app.new_count("m"), 2);

    app.open_manga(anime("m"));
    assert_eq!(app.new_count("m"), 2);
    app.on_background(BgEvent::Chapters {
        manga_id: "m".into(),
        result: Ok(chapters(&more, vec![])),
    })
    .await;
    assert_eq!(app.new_count("m"), 0);
    assert!(draw(&app, 120, 40).contains("in my list"));
}

#[tokio::test]
async fn manga_saved_during_a_check_are_looked_up_after_it() {
    let mut app = manga_app();
    app.toggle_listed(anime("n"), true);
    app.tick_list();
    assert!(app.manga_check_again, "the first check is still running");
    app.manga_check.take().unwrap().abort();
    app.tick_list();
    assert!(app.manga_check.is_some() && !app.manga_check_again);
}

#[tokio::test]
async fn a_manga_opened_from_a_show_goes_on_the_manga_list() {
    let mut app = browsing(&["One"]).await;
    app.open_manga(anime("m"));
    press(&mut app, KeyCode::Char('a')).await;
    assert_eq!(app.rows_of(true)[ROW_LIST].items.len(), 1);
    assert!(app.rows_of(false)[ROW_LIST].items.is_empty());
}

#[tokio::test]
async fn the_list_survives_a_restart() {
    let path = std::env::temp_dir()
        .join(format!("tuinime-test-{}", uuid::Uuid::new_v4()))
        .join("state.json");
    let mut a = browsing(&["One"]).await;
    a.restore(path.clone());
    press(&mut a, KeyCode::Char('a')).await;
    aired(&mut a, "One", Some(4)).await;
    aired(&mut a, "One", Some(5)).await;
    a.toggle_listed(anime("m"), true);
    let mut b = app();
    b.restore(path.clone());
    assert_eq!(b.new_count("One"), 1);
    assert!(b.is_listed("m"));
    assert!(draw(&b, 120, 50).contains("my list · 1 with new"));
    let _ = std::fs::remove_dir_all(path.parent().unwrap());
}
