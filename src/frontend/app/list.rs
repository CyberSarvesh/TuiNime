//! My list: shows and manga saved with `a`, and how much came out since each was last opened.

use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use super::{App, AppView, Chapters, ROW_LIST};
use crate::backend::manga::{ChapterList, Number};
use crate::backend::{Aired, Anime, EpisodeList};
use crate::frontend::persist::Listed;
use crate::frontend::services;
use crate::frontend::state::Status;

/// How often the list is checked while tuinime stays open.
const RECHECK: Duration = Duration::from_secs(30 * 60);
/// Checking one manga asks every source, so each is left alone this long.
const MANGA_PAUSE: u64 = 6 * 60 * 60;

/// Season and number (in thousandths) of the numbered chapters.
fn numbers(list: &ChapterList) -> Vec<(u32, i64)> {
    list.chapters
        .iter()
        .filter_map(|c| match c.key.number {
            Number::Chapter(n) => Some((c.key.season, n)),
            Number::Extra(_) => None,
        })
        .collect()
}

/// Whether two chapter numbers count the same way: both by season, or neither.
fn comparable(a: (u32, i64), b: (u32, i64)) -> bool {
    (a.0 > 0) == (b.0 > 0)
}

fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

impl App {
    pub fn is_listed(&self, id: &str) -> bool {
        self.list.iter().any(|l| l.item.id == id)
    }

    /// Episodes or chapters out since a saved title was last opened.
    pub fn new_count(&self, id: &str) -> u32 {
        self.list
            .iter()
            .find(|l| l.item.id == id)
            .map_or(0, |l| l.new)
    }

    fn listed(&mut self, id: &str) -> Option<&mut Listed> {
        self.list.iter_mut().find(|l| l.item.id == id)
    }

    /// Add a title to my list, or take it off.
    pub(super) fn toggle_listed(&mut self, item: Anime, manga: bool) {
        let title = item.title.clone();
        if self.is_listed(&item.id) {
            self.list.retain(|l| l.item.id != item.id);
            self.status = Status::info(format!("took {title} off my list"));
            self.list_changed();
            return;
        }
        let known = match &self.manga {
            Some(m) if manga && m.manga.id == item.id => match &m.chapters {
                Chapters::Loaded(list) => Some(list.clone()),
                _ => None,
            },
            _ => None,
        };
        let id = item.id.clone();
        self.list.insert(
            0,
            Listed {
                item,
                manga,
                seen: None,
                out: None,
                new: 0,
                checked: 0,
            },
        );
        self.status = Status::info(format!("added {title} to my list"));
        self.list_changed();
        match known {
            Some(list) => self.saw_chapters(&id, &list),
            None if manga => self.check_listed_manga(),
            None => self.check_listed_shows(),
        }
    }

    fn list_changed(&mut self) {
        self.fill_list_rows();
        self.ensure_active_visible();
        self.sync_hero();
        self.save_state();
    }

    /// Put the saved titles in both modes' rows, the ones with something new first.
    pub(super) fn fill_list_rows(&mut self) {
        for manga in [false, true] {
            let mut listed: Vec<&Listed> = self.list.iter().filter(|l| l.manga == manga).collect();
            listed.sort_by_key(|l| l.new == 0);
            let new = listed.iter().filter(|l| l.new > 0).count();
            let items: Vec<Anime> = listed.into_iter().map(|l| l.item.clone()).collect();
            let row = &mut self.rows_of(manga)[ROW_LIST];
            row.title = match new {
                0 => "My List".to_string(),
                n => format!("My List · {n} with new"),
            };
            let same = row
                .items
                .iter()
                .map(|a| &a.id)
                .eq(items.iter().map(|a| &a.id));
            // the cursor stays on its title, or on its place if that title is gone
            let on = row.selected_item().map(|a| a.id.clone());
            let at = items.iter().position(|a| Some(&a.id) == on.as_ref());
            row.selected = at.unwrap_or(row.selected.min(items.len().saturating_sub(1)));
            row.items = items;
            if !same && manga == self.manga_mode && self.view == AppView::Browse {
                self.generation += 1; // cards moved or vanished: clear the old pictures
            }
        }
    }

    /// Check for anything new, at start and every so often.
    pub(super) fn check_list(&mut self) {
        self.list_checked = Instant::now();
        self.check_listed_shows();
        if self.manga_mode {
            self.check_listed_manga();
        }
    }

    pub(super) fn tick_list(&mut self) {
        if self.list_checked.elapsed() >= RECHECK {
            self.check_list();
        } else if self.manga_check_again && !self.checking_manga() {
            self.check_listed_manga();
        }
    }

    fn checking_manga(&self) -> bool {
        self.manga_check.as_ref().is_some_and(|c| !c.is_finished())
    }

    /// One request to AniList covers every saved show.
    fn check_listed_shows(&self) {
        let ids: Vec<i64> = self
            .list
            .iter()
            .filter(|l| !l.manga)
            .filter_map(|l| l.item.id.parse().ok())
            .collect();
        if !ids.is_empty() {
            services::spawn_aired(self.backend.catalog(), self.bg_tx.clone(), ids);
        }
    }

    /// AniList doesn't count chapters, so the sources are asked, one manga at a time.
    pub(super) fn check_listed_manga(&mut self) {
        if self.checking_manga() {
            self.manga_check_again = true;
            return;
        }
        self.manga_check_again = false;
        let now = unix_now();
        let due: Vec<Anime> = self
            .list
            .iter()
            .filter(|l| l.manga && now.saturating_sub(l.checked) >= MANGA_PAUSE)
            .map(|l| l.item.clone())
            .collect();
        if !due.is_empty() {
            self.manga_check = Some(services::spawn_listed_chapters(
                self.backend.catalog(),
                self.bg_tx.clone(),
                due,
            ));
        }
    }

    pub(super) fn on_aired(&mut self, aired: Vec<Aired>) {
        for a in aired {
            let Some(l) = self.listed(&a.id) else {
                continue; // taken off meanwhile
            };
            l.item.status = a.status.or(l.item.status.take());
            l.item.episodes = a.episodes.or(l.item.episodes);
            let Some(out) = a.out.max(l.out) else {
                continue;
            };
            l.out = Some(out);
            let (_, seen) = *l.seen.get_or_insert((0, out as i64 * 1000));
            l.new = out.saturating_sub((seen / 1000) as u32);
        }
        self.list_changed();
    }

    /// A show's episodes were listed for the user. Sources can be hours behind, so what they
    /// don't have yet stays marked as new.
    pub(super) fn saw_episodes(&mut self, id: &str, list: &EpisodeList) {
        let last = list
            .episodes
            .iter()
            .filter_map(|e| e.label.parse::<f64>().ok())
            .fold(0.0, f64::max) as u32;
        let Some(l) = self.listed(id) else { return };
        let Some(out) = l.out else { return };
        let seen = l.seen.map_or(out, |(_, n)| (n / 1000) as u32);
        // below what was seen before, the source just counts differently (or is the dub)
        let seen = if last >= seen { last.min(out) } else { out };
        l.seen = Some((0, seen as i64 * 1000));
        l.new = out - seen;
        self.list_changed();
    }

    /// A saved manga's chapters, from the check in the background.
    pub(super) fn on_listed_chapters(&mut self, id: String, list: ChapterList) {
        let numbers = numbers(&list);
        let Some(l) = self.listed(&id) else { return };
        l.checked = unix_now();
        if let Some(&last) = numbers.iter().max() {
            let seen = *l.seen.get_or_insert(last);
            if comparable(seen, last) {
                // a source that is down hides chapters, so the count never drops here
                let new = numbers.iter().filter(|n| **n > seen).count() as u32;
                l.new = l.new.max(new);
            } else if list.failed.is_empty() {
                l.seen = Some(last);
                l.new = 0;
            }
        }
        self.list_changed();
    }

    /// The manga page showed these chapters.
    pub(super) fn saw_chapters(&mut self, id: &str, list: &ChapterList) {
        let last = numbers(list).into_iter().max();
        let Some(l) = self.listed(id) else { return };
        l.checked = unix_now();
        l.new = 0;
        l.seen = match (l.seen, last) {
            (Some(seen), Some(last)) if comparable(seen, last) => Some(seen.max(last)),
            (seen, last) => last.or(seen),
        };
        self.list_changed();
    }
}

#[cfg(test)]
mod tests;
