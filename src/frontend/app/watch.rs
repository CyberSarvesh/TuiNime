//! Following what mpv plays: where each show was stopped, which episodes were watched, and the
//! countdown to the next one.

use std::collections::BTreeSet;
use std::time::{Duration, Instant};

use crossterm::event::{KeyCode, KeyEvent};

use super::{short, App};
use crate::backend::{Anime, EpisodeList, Exit, Skip, Streams};
use crate::frontend::persist::Stopped;
use crate::frontend::services;
use crate::frontend::state::{AppView, Episodes, Status};

/// Pause before the next episode starts by itself.
const COUNTDOWN: Duration = Duration::from_secs(5);
/// Stopping earlier than this starts the episode over next time.
const TOO_EARLY: f64 = 30.0;
/// How often the place is saved while playing, in case tuinime doesn't get to exit normally.
const SAVE_EVERY: Duration = Duration::from_secs(20);

/// An episode to play: which one, from what second, and how mpv's window should open.
#[derive(Debug, Clone)]
pub struct Wanted {
    pub anime: Anime,
    pub list: EpisodeList,
    pub index: usize,
    pub start: u64,
    pub fullscreen: bool,
}

impl Wanted {
    pub fn label(&self) -> &str {
        &self.list.episodes[self.index].label
    }
}

/// The episode in mpv right now.
pub(super) struct Playing {
    wanted: Wanted,
    saved: Instant,
    /// Whether its opening and ending have been looked up.
    skips_asked: bool,
}

/// The next episode, waiting for the countdown.
pub struct NextUp {
    pub wanted: Wanted,
    at: Instant,
}

impl NextUp {
    /// Seconds left, rounded up.
    pub fn seconds_left(&self) -> u64 {
        let left = self.at.saturating_duration_since(Instant::now());
        left.as_millis().div_ceil(1000) as u64
    }
}

/// `1:02:03` or `12:34`.
pub fn clock(seconds: u64) -> String {
    let (h, m, s) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m}:{s:02}")
    }
}

/// Which episode of `list` to carry on with, and from what second.
fn resume_at(list: &EpisodeList, stopped: &Stopped, watched: &BTreeSet<String>) -> (usize, u64) {
    let last = list.episodes.len().saturating_sub(1);
    match list
        .episodes
        .iter()
        .position(|e| e.label == stopped.episode)
    {
        Some(i) if stopped.seconds == 0 && watched.contains(&stopped.episode) => {
            ((i + 1).min(last), 0)
        }
        Some(i) => (i, stopped.seconds),
        None => (0, 0),
    }
}

impl App {
    /// Whether the episode labelled `episode` was watched to (nearly) its end.
    pub fn is_watched(&self, anime_id: &str, episode: &str) -> bool {
        self.watched
            .get(anime_id)
            .is_some_and(|w| w.contains(episode))
    }

    /// Where to carry on with a show, or `None` if it was never played.
    pub fn resume_point(&self, anime_id: &str, list: &EpisodeList) -> Option<(usize, u64)> {
        let stopped = self.watching.get(anime_id)?;
        let none = BTreeSet::new();
        let watched = self.watched.get(anime_id).unwrap_or(&none);
        Some(resume_at(list, stopped, watched))
    }

    /// Highlight the episode to carry on with on the details screen, if it shows this one.
    pub(super) fn select_resume_point(&mut self, anime_id: &str) {
        let point = match self.detail.as_ref().map(|d| (&d.anime.id, &d.episodes)) {
            Some((id, Episodes::Loaded(list))) if id == anime_id => {
                self.resume_point(anime_id, list)
            }
            _ => None,
        };
        if let (Some(d), Some((index, _))) = (self.detail.as_mut(), point) {
            d.selected = index;
        }
    }

    /// Episode lists for a show played straight from browse.
    pub(super) fn on_listed(&mut self, anime: Anime, result: Result<EpisodeList, String>) {
        self.resolving = None;
        match result {
            Ok(list) if !list.episodes.is_empty() => {
                self.saw_episodes(&anime.id, &list);
                let (index, start) = self.resume_point(&anime.id, &list).unwrap_or((0, 0));
                self.look_up(Wanted {
                    anime,
                    list,
                    index,
                    start,
                    fullscreen: false,
                });
            }
            Ok(_) => self.status = Status::error(format!("no episodes found for {}", anime.title)),
            Err(e) => self.status = Status::error(format!("couldn't get episodes: {}", short(&e))),
        }
    }

    /// Get stream links for an episode; it plays once they arrive.
    pub(super) fn look_up(&mut self, wanted: Wanted) {
        if let Some(t) = &self.resolving {
            self.status = Status::busy(format!("still looking up streams for {t}…"));
            return;
        }
        let label = format!("{} episode {}", wanted.anime.title, wanted.label());
        self.status = Status::busy(format!("looking up streams for {label}…"));
        self.resolving = Some(label);
        services::spawn_streams(self.backend.catalog(), self.bg_tx.clone(), wanted);
    }

    pub(super) async fn on_resolved(&mut self, wanted: Wanted, result: Result<Streams, String>) {
        self.resolving = None;
        let streams = match result {
            Ok(streams) if !streams.sources.is_empty() => streams,
            Ok(_) => {
                let title = &wanted.anime.title;
                self.status = Status::error(format!("no streams found for {title}"));
                return;
            }
            Err(e) => {
                self.status = Status::error(format!("couldn't get streams: {}", short(&e)));
                return;
            }
        };
        let title = format!("{} — episode {}", wanted.anime.title, wanted.label());
        // sources arrive sorted best-quality first
        let played = self
            .backend
            .player_mut()
            .play(&streams.sources[0], &title, wanted.start, wanted.fullscreen)
            .await;
        if let Err(e) = played {
            self.status = Status::error(format!("mpv failed: {}", short(&format!("{e:#}"))));
            return;
        }
        if self.view != AppView::Player {
            self.player_return = self.view;
        }
        self.view = AppView::Player;
        self.next_up = None;
        let from = match wanted.start {
            0 => String::new(),
            s => format!(" from {}", clock(s)),
        };
        self.now_playing = Some(title.clone());
        self.status = Status::info(match streams.failed.as_slice() {
            [] => format!("playing {title}{from} · {}", streams.source),
            failed => format!(
                "playing {title}{from} · {} ({} didn't work)",
                streams.source,
                failed.join(", ")
            ),
        });
        self.watching.insert(
            wanted.anime.id.clone(),
            Stopped {
                episode: wanted.label().to_string(),
                seconds: wanted.start,
            },
        );
        self.add_continue_watching(wanted.anime.clone()); // saves too
        self.playing = Some(Playing {
            wanted,
            saved: Instant::now(),
            skips_asked: false,
        });
    }

    /// Look up the opening and ending, once mpv knows how long the episode is: the times differ
    /// between cuts of the same episode.
    fn ask_for_skips(&mut self) {
        let duration = self.backend.player().progress().duration;
        let (Some(playing), Some(duration)) = (self.playing.as_mut(), duration) else {
            return;
        };
        if playing.skips_asked || duration <= 0.0 {
            return;
        }
        playing.skips_asked = true;
        services::spawn_skips(
            self.backend.catalog(),
            self.bg_tx.clone(),
            playing.wanted.anime.id.clone(),
            playing.wanted.label().to_string(),
            duration,
        );
    }

    pub(super) fn on_skips(&mut self, anime_id: &str, episode: &str, skips: Vec<Skip>) {
        // another episode may be playing by now
        if self
            .playing
            .as_ref()
            .is_some_and(|p| p.wanted.anime.id == anime_id && p.wanted.label() == episode)
        {
            self.backend.player_mut().set_skips(skips);
        }
    }

    /// Save how far mpv has got. Does nothing until mpv has said where it is.
    pub fn save_place(&mut self) {
        let progress = self.backend.player_mut().progress();
        let (Some(playing), Some(position)) = (self.playing.as_mut(), progress.position) else {
            return;
        };
        playing.saved = Instant::now();
        let id = playing.wanted.anime.id.clone();
        let episode = playing.wanted.label().to_string();
        let seconds = if progress.watched() {
            self.watched
                .entry(id.clone())
                .or_default()
                .insert(episode.clone());
            0
        } else if position < TOO_EARLY {
            0
        } else {
            position as u64
        };
        self.watching.insert(id, Stopped { episode, seconds });
        self.save_state();
    }

    /// mpv is gone (`exit`), or was stopped from here (`None`): leave the player popup.
    pub(super) fn on_playback_over(&mut self, exit: Option<Exit>) {
        self.save_place();
        self.view = self.player_return;
        self.now_playing = None;
        let Some(Playing { wanted, .. }) = self.playing.take() else {
            return;
        };
        self.select_resume_point(&wanted.anime.id);
        let progress = self.backend.player_mut().progress();
        let at = progress.position.map(|p| clock(p as u64));
        if let Some(Exit::Failed(code)) = exit {
            self.status = Status::error(format!("mpv couldn't play it (exit code {code})"));
        } else if exit.is_some() && progress.finished() {
            if wanted.index + 1 < wanted.list.episodes.len() {
                self.status = Status::info(format!("finished episode {}", wanted.label()));
                self.next_up = Some(NextUp {
                    wanted: Wanted {
                        index: wanted.index + 1,
                        start: 0,
                        fullscreen: progress.fullscreen,
                        ..wanted
                    },
                    at: Instant::now() + COUNTDOWN,
                });
            } else {
                self.status = Status::info("that was the last episode so far");
            }
        } else if let (Some(true), false, Some(at)) = (progress.ended, progress.watched(), &at) {
            self.status = Status::error(format!(
                "the stream broke off at {at} · play it again to carry on"
            ));
        } else {
            self.status = Status::info(match at {
                Some(at) if !progress.watched() => format!("stopped at {at}"),
                _ => "playback finished".to_string(),
            });
        }
    }

    /// While the countdown shows: enter plays now, anything else cancels.
    pub(super) fn on_key_next_up(&mut self, key: KeyEvent) {
        if key.code == KeyCode::Enter {
            self.play_next_up();
        } else {
            self.next_up = None;
            self.status = Status::info("next episode cancelled");
        }
    }

    fn play_next_up(&mut self) {
        if let Some(next) = self.next_up.take() {
            self.look_up(next.wanted);
        }
    }

    pub(super) fn tick_playback(&mut self) {
        if self
            .next_up
            .as_ref()
            .is_some_and(|n| n.at <= Instant::now())
        {
            self.play_next_up();
        }
        self.ask_for_skips();
        if self
            .playing
            .as_ref()
            .is_some_and(|p| p.saved.elapsed() >= SAVE_EVERY)
        {
            self.save_place();
        }
    }
}

#[cfg(test)]
mod tests;
