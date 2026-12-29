use std::time::{Duration, Instant};

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use super::*;
use crate::backend::player::Progress;
use crate::backend::providers::traits::StreamSource;
use crate::backend::{Episode, Streams};
use crate::frontend::services::BgEvent;
use crate::frontend::state::{AppView, StatusKind};
use crate::frontend::ui::testkit::{anime, app, draw};

fn list(labels: &[&str]) -> EpisodeList {
    EpisodeList {
        provider: 0,
        source: "hianime.at",
        show: "Show".into(),
        episodes: labels
            .iter()
            .map(|l| Episode {
                id: format!("x:{l}"),
                number: 0,
                label: l.to_string(),
                title: None,
                thumbnail: None,
            })
            .collect(),
    }
}

fn stopped(episode: &str, seconds: u64) -> Stopped {
    Stopped {
        episode: episode.into(),
        seconds,
    }
}

async fn press(app: &mut App, code: KeyCode) {
    app.on_key(KeyEvent::new(code, KeyModifiers::NONE)).await;
}

/// The details screen of `show` with its episodes listed.
async fn open(app: &mut App, labels: &[&str]) {
    app.open_detail(anime("show"));
    app.on_background(BgEvent::Episodes {
        anime_id: "show".into(),
        dub: false,
        result: Ok(list(labels)),
    })
    .await;
}

fn selected(app: &App) -> usize {
    app.detail.as_ref().unwrap().selected
}

/// Episode `index` starts in a program that closes at once, like mpv being closed.
async fn start(app: &mut App, labels: &[&str], index: usize, from: u64) {
    let program = if cfg!(windows) { "cmd" } else { "true" };
    app.backend.player_mut().set_program(program);
    app.on_background(BgEvent::Resolved {
        wanted: Wanted {
            anime: anime("show"),
            list: list(labels),
            index,
            start: from,
            fullscreen: false,
        },
        result: Ok(Streams {
            sources: vec![StreamSource {
                url: "x".into(),
                quality: None,
                headers: None,
                is_m3u8: true,
                subtitles: vec![],
            }],
            source: "hianime.at",
            failed: vec![],
        }),
    })
    .await;
    assert_eq!(app.view, AppView::Player);
}

/// mpv got to `position` of a 1400 second episode and closed.
async fn close_at(app: &mut App, position: f64, ended: bool) {
    app.backend.player_mut().set_progress(Progress {
        position: Some(position),
        duration: Some(1400.0),
        ended: Some(ended),
        fullscreen: true,
    });
    for _ in 0..200 {
        app.on_tick().await;
        if app.view != AppView::Player {
            return;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    panic!("still playing");
}

#[test]
fn resuming_goes_to_the_stopped_episode_or_the_one_after_a_watched_one() {
    let l = list(&["1", "2", "2.5", "3"]);
    let seen = |labels: &[&str]| labels.iter().map(|s| s.to_string()).collect();
    assert_eq!(resume_at(&l, &stopped("2", 90), &seen(&[])), (1, 90));
    assert_eq!(resume_at(&l, &stopped("2", 0), &seen(&["2"])), (2, 0));
    // stopped while watching it again
    assert_eq!(resume_at(&l, &stopped("2", 90), &seen(&["2"])), (1, 90));
    // nothing after it yet
    assert_eq!(resume_at(&l, &stopped("3", 0), &seen(&["3"])), (3, 0));
    // this list doesn't have it, so its time means nothing here
    assert_eq!(resume_at(&l, &stopped("9", 90), &seen(&[])), (0, 0));
}

#[tokio::test]
async fn closing_mpv_midway_remembers_the_time() {
    let mut app = app();
    open(&mut app, &["1", "2", "3"]).await;
    start(&mut app, &["1", "2", "3"], 1, 0).await;
    close_at(&mut app, 754.6, false).await;
    assert_eq!(app.watching["show"], stopped("2", 754));
    assert!(!app.is_watched("show", "2"));
    assert!(app.next_up.is_none(), "closing it is not finishing it");
    assert_eq!(selected(&app), 1);
    assert!(app.status.text.contains("12:34"), "{}", app.status.text);

    // reopening the show comes back to it
    app.view = AppView::Browse;
    open(&mut app, &["1", "2", "3"]).await;
    assert_eq!(selected(&app), 1);
    let screen = draw(&app, 120, 40);
    assert!(screen.contains("⏎ to play from 12:34"), "{screen}");
    press(&mut app, KeyCode::Left).await;
    let screen = draw(&app, 120, 40);
    assert!(screen.contains("▸ 2") && !screen.contains("play from"));
}

#[tokio::test]
async fn stopping_with_esc_remembers_the_time() {
    let mut app = app();
    start(&mut app, &["1", "2"], 0, 0).await;
    app.backend.player_mut().set_progress(Progress {
        position: Some(100.0),
        duration: Some(1400.0),
        ..Progress::default()
    });
    assert!(draw(&app, 100, 30).contains("1:40 / 23:20"));
    press(&mut app, KeyCode::Esc).await;
    assert_eq!(app.watching["show"], stopped("1", 100));
    assert_eq!(app.view, AppView::Browse);
}

#[tokio::test]
async fn a_start_that_never_plays_keeps_the_old_time() {
    let mut app = app();
    start(&mut app, &["1", "2"], 0, 600).await;
    press(&mut app, KeyCode::Esc).await;
    assert_eq!(app.watching["show"], stopped("1", 600));
}

#[tokio::test]
async fn the_first_seconds_and_the_credits_do_not_count() {
    let mut app = app();
    start(&mut app, &["1", "2"], 0, 0).await;
    close_at(&mut app, 12.0, false).await;
    assert_eq!(app.watching["show"], stopped("1", 0));
    start(&mut app, &["1", "2"], 0, 0).await;
    close_at(&mut app, 1300.0, false).await; // during the ending
    assert!(app.is_watched("show", "1"));
    assert_eq!(app.watching["show"], stopped("1", 0));
    assert!(app.next_up.is_none(), "closed by hand");
    open(&mut app, &["1", "2"]).await;
    assert_eq!(selected(&app), 1);
    assert!(draw(&app, 120, 40).contains("episodes · sub · 2 · 1 watched"));
}

#[tokio::test]
async fn an_ended_episode_counts_down_to_the_next() {
    let mut app = app();
    open(&mut app, &["1", "2", "3"]).await;
    start(&mut app, &["1", "2", "3"], 0, 0).await;
    close_at(&mut app, 1399.0, true).await;
    assert_eq!(app.next_up.as_ref().unwrap().wanted.index, 1);
    assert_eq!(selected(&app), 1);
    let screen = draw(&app, 100, 30);
    assert!(
        screen.contains("next: episode 2") && screen.contains("starts in"),
        "{screen}"
    );
    app.on_tick().await;
    assert!(app.next_up.is_some() && app.resolving.is_none());

    // time's up
    app.next_up.as_mut().unwrap().at = Instant::now();
    app.on_tick().await;
    assert!(app.next_up.is_none());
    assert_eq!(app.resolving.as_deref(), Some("show episode 2"));
}

#[tokio::test]
async fn enter_skips_the_countdown_and_any_other_key_cancels_it() {
    for (code, plays) in [(KeyCode::Enter, true), (KeyCode::Esc, false)] {
        let mut app = app();
        open(&mut app, &["1", "2"]).await;
        start(&mut app, &["1", "2"], 0, 0).await;
        close_at(&mut app, 1400.0, true).await;
        press(&mut app, code).await;
        assert!(app.next_up.is_none());
        assert_eq!(app.resolving.is_some(), plays);
        assert_eq!(app.view, AppView::Detail, "the key goes no further");
    }
}

#[tokio::test]
async fn no_countdown_after_the_last_episode_or_a_broken_stream() {
    let mut app = app();
    start(&mut app, &["1", "2"], 1, 0).await;
    close_at(&mut app, 1400.0, true).await;
    assert!(app.next_up.is_none());
    assert!(app.status.text.contains("last episode"));

    // mpv calls a dropped connection the end of the file too
    start(&mut app, &["1", "2"], 0, 0).await;
    close_at(&mut app, 300.0, true).await;
    assert!(app.next_up.is_none() && !app.is_watched("show", "1"));
    assert_eq!(app.watching["show"], stopped("1", 300));
    assert_eq!(app.status.kind, StatusKind::Error);
}

#[tokio::test]
async fn p_on_browse_carries_on_where_the_show_was_stopped() {
    let mut app = app();
    app.watching.insert("show".into(), stopped("2", 90));
    app.on_background(BgEvent::Listed {
        anime: anime("show"),
        result: Ok(list(&["1", "2"])),
    })
    .await;
    assert_eq!(app.resolving.as_deref(), Some("show episode 2"));
}

#[tokio::test]
async fn the_place_survives_a_restart() {
    let path = std::env::temp_dir()
        .join(format!("tuinime-test-{}", uuid::Uuid::new_v4()))
        .join("state.json");
    let mut a = app();
    a.restore(path.clone());
    start(&mut a, &["1", "2"], 0, 0).await;
    close_at(&mut a, 1350.0, false).await;
    start(&mut a, &["1", "2"], 1, 0).await;
    close_at(&mut a, 200.0, false).await;
    let mut b = app();
    b.restore(path.clone());
    assert!(b.is_watched("show", "1"));
    assert_eq!(b.watching["show"], stopped("2", 200));
    let _ = std::fs::remove_dir_all(path.parent().unwrap());
}

/// Opens an mpv window for a few seconds.
#[tokio::test]
#[ignore = "needs mpv"]
async fn real_mpv_reports_the_end_and_the_next_episode_is_offered() {
    let mut app = app();
    app.on_background(BgEvent::Resolved {
        wanted: Wanted {
            anime: anime("show"),
            list: list(&["1", "2"]),
            index: 0,
            start: 0,
            fullscreen: false,
        },
        result: Ok(Streams {
            sources: vec![StreamSource {
                url: "av://lavfi:testsrc=duration=3".into(),
                quality: None,
                headers: None,
                is_m3u8: false,
                subtitles: vec![],
            }],
            source: "test",
            failed: vec![],
        }),
    })
    .await;
    assert_eq!(app.view, AppView::Player, "{}", app.status.text);
    let began = Instant::now();
    while app.view == AppView::Player && began.elapsed() < Duration::from_secs(20) {
        tokio::time::sleep(Duration::from_millis(120)).await;
        app.on_tick().await;
    }
    let progress = app.backend.player_mut().progress();
    println!("{progress:?} after {:?}", began.elapsed());
    assert_eq!(progress.ended, Some(true));
    assert!(progress.position.unwrap() > 2.5);
    assert!(app.is_watched("show", "1") && app.next_up.is_some());
}

#[tokio::test]
async fn skips_only_reach_the_episode_they_are_for() {
    let mut app = app();
    start(&mut app, &["1", "2"], 1, 0).await;
    let skips = vec![Skip {
        what: "intro",
        start: 10.0,
        end: 100.0,
    }];
    for (anime_id, episode, expected) in [("show", "1", 0), ("other", "2", 0), ("show", "2", 1)] {
        app.on_background(BgEvent::Skips {
            anime_id: anime_id.into(),
            episode: episode.into(),
            skips: skips.clone(),
        })
        .await;
        assert_eq!(app.backend.player().skips().len(), expected, "{episode}");
    }
    // the next one starts without them
    start(&mut app, &["1", "2"], 0, 0).await;
    assert!(app.backend.player().skips().is_empty());
}

#[tokio::test]
async fn skips_are_looked_up_once_the_length_is_known() {
    let mut app = app();
    start(&mut app, &["1"], 0, 0).await;
    app.ask_for_skips();
    assert!(!app.playing.as_ref().unwrap().skips_asked);
    app.backend.player_mut().set_progress(Progress {
        duration: Some(1400.0),
        ..Progress::default()
    });
    app.ask_for_skips();
    assert!(app.playing.as_ref().unwrap().skips_asked);
}
