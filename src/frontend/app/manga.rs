//! The manga side of `App`: mode switching, the manga page, the reader and the jump from a show.

use std::cell::Cell;
use std::time::{Duration, Instant};

use crossterm::event::{KeyCode, KeyEvent};
use ratatui_image::sliced::SlicedProtocol;

use super::{short, App, AppView, ROW_CONTINUE, ROW_SEASON, ROW_TRENDING};
use crate::backend::manga::{ChapterList, Number, PageRef, Pages};
use crate::backend::{Anime, Exit};
use crate::frontend::persist::{self, Bookmark};
use crate::frontend::services;
use crate::frontend::state::{SearchState, Status};
use crate::frontend::ui::carousel::CarouselState;

/// Reader page width in cells before zooming.
const DEFAULT_ZOOM: u16 = 90;
const MIN_ZOOM: u16 = 30;
const ZOOM_STEP: u16 = 10;
/// Narrowest screen, in cells, that gets two pages side by side.
const MIN_SPREAD: u16 = 100;
/// Rows moved by one `j`/`k` or wheel notch.
const SCROLL_STEP: u16 = 4;
/// Pages fetched ahead of the one being read.
const AHEAD: usize = 2;
/// How long after the last digit typing goes on with the same chapter number.
const JUMP_PAUSE: Duration = Duration::from_secs(2);

pub enum Chapters {
    Loading,
    Loaded(ChapterList),
    Failed(String),
}

/// The manga page: description and chapter grid.
pub struct MangaState {
    pub manga: Anime,
    pub chapters: Chapters,
    pub selected: usize,
    pub desc_scroll: u16,
    pub desc_max: Cell<u16>,
    pub grid_cols: Cell<usize>,
    /// The chapter number being typed, and when its last digit came.
    jump: Option<(String, Instant)>,
}

impl MangaState {
    /// The chapter number being typed, if any.
    pub fn typing(&self) -> Option<&str> {
        self.jump
            .as_ref()
            .filter(|(_, at)| at.elapsed() < JUMP_PAUSE)
            .map(|(typed, _)| typed.as_str())
    }

    /// Set the typed number and select that chapter in the current season, else the next one
    /// there is, else the last numbered one.
    fn jump_to(&mut self, typed: String) {
        let wanted = typed
            .parse::<f64>()
            .ok()
            .map(|n| (n * 1000.0).round() as i64);
        self.jump = Some((typed, Instant::now())).filter(|(typed, _)| !typed.is_empty());
        let (Some(wanted), Chapters::Loaded(list)) = (wanted, &self.chapters) else {
            return;
        };
        let season = list.chapters.get(self.selected).map(|c| c.key.season);
        let mut last = None;
        for (i, c) in list.chapters.iter().enumerate() {
            let Number::Chapter(n) = c.key.number else {
                continue;
            };
            if Some(c.key.season) == season {
                last = Some(i);
                if n >= wanted {
                    break;
                }
            }
        }
        self.selected = last.unwrap_or(self.selected);
    }

    fn count(&self) -> usize {
        match &self.chapters {
            Chapters::Loaded(list) => list.chapters.len(),
            _ => 0,
        }
    }

    fn move_by(&mut self, delta: isize) {
        let n = self.count() as isize;
        if n > 0 {
            self.selected = (self.selected as isize + delta).clamp(0, n - 1) as usize;
        }
    }
}

/// What an encoded picture was asked to be.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PageKey {
    pub page: usize,
    /// Cells per page.
    pub width: u16,
    /// Cells across the screen, the most any picture can have.
    pub full: u16,
    /// Whether the next page was asked for beside it.
    pub pair: bool,
}

/// An encoded page or pair of pages, ready to draw.
pub struct PageImage {
    pub protocol: SlicedProtocol,
    pub cols: u16,
    pub rows: u16,
    /// How many pages the picture shows.
    pub span: usize,
    pub key: PageKey,
}

/// The reader. `seq` numbers every request so late replies are dropped.
pub struct ReaderState {
    pub manga: Anime,
    pub list: ChapterList,
    /// Index into `list.chapters`.
    pub chapter: usize,
    /// Which of the chapter's sources is being read.
    pub at: usize,
    pub pages: Vec<PageRef>,
    pub page: usize,
    /// Set after turning back: the page the view has to lead up to.
    until: Option<usize>,
    pub image: Option<PageImage>,
    /// The chapter is open in mpv, for terminals that can't show images.
    pub in_mpv: bool,
    /// That window has been closed since.
    pub mpv_closed: bool,
    /// This chapter has been opened in mpv.
    mpv_opened: bool,
    pub error: Option<String>,
    pub top: u16,
    /// Furthest `top` can go, and the body size; both written by the renderer.
    pub top_max: Cell<u16>,
    pub view: Cell<(u16, u16)>,
    asked: Option<PageKey>,
    pub seq: u64,
}

/// What the show page says about its manga.
#[derive(Default)]
pub enum MangaLine {
    /// Still asking AniList or the sources.
    #[default]
    Checking,
    /// No manga: no line, and `m` does nothing.
    Absent,
    /// AniList couldn't be asked.
    Unreachable,
    /// The related manga, source work first, and what is known about the first one.
    Known { manga: Vec<Anime>, first: Chapters },
}

impl App {
    /// Rows for one mode, wherever they currently live.
    pub(super) fn rows_of(&mut self, manga: bool) -> &mut Vec<CarouselState> {
        if manga == self.manga_mode {
            &mut self.carousels
        } else {
            &mut self.shelved
        }
    }

    /// Swap anime and manga. Each keeps its own rows and cursor.
    pub(super) fn toggle_mode(&mut self) {
        self.manga_mode = !self.manga_mode;
        std::mem::swap(&mut self.carousels, &mut self.shelved);
        std::mem::swap(&mut self.active_carousel, &mut self.shelved_row);
        // results of the other mode mean nothing here
        let seq = self.search.seq + 1;
        self.search = SearchState {
            seq,
            ..Default::default()
        };
        self.hero = Default::default();
        self.status = Status::info(if self.manga_mode { "manga" } else { "anime" });
        if self.manga_mode {
            self.load_manga_rows();
            self.check_listed_manga();
        }
        self.ensure_active_visible();
        self.sync_hero();
        self.save_state();
    }

    /// Fetch the manga rows that are still empty (first visit, or an earlier failure).
    pub(super) fn load_manga_rows(&mut self) {
        for (row, sort) in [
            (ROW_TRENDING, "TRENDING_DESC"),
            (ROW_SEASON, "POPULARITY_DESC"),
        ] {
            let catalog = self.backend.catalog();
            let tx = self.bg_tx.clone();
            let slot = &mut self.rows_of(true)[row];
            if slot.items.is_empty() && !slot.loading {
                slot.loading = true;
                services::spawn_manga_list(catalog, tx, row, sort);
            }
        }
    }

    pub(super) fn on_manga_list(&mut self, row: usize, result: Result<Vec<Anime>, String>) {
        let items = result.unwrap_or_else(|e| {
            self.status = Status::error(format!("couldn't load manga: {}", short(&e)));
            Vec::new()
        });
        self.rows_of(true)[row].set_items(items);
        self.ensure_active_visible();
        self.sync_hero();
    }

    fn open_manga_with(&mut self, manga: Anime, known: Option<ChapterList>) {
        if let Some(u) = &manga.cover_image {
            self.backend.cache.prefetch(u.clone());
        }
        if !matches!(self.view, AppView::Manga | AppView::Reader) {
            self.manga_return = self.view;
        }
        self.view = AppView::Manga;
        self.manga_pick = None;
        self.manga = Some(MangaState {
            manga,
            chapters: Chapters::Loading,
            selected: 0,
            desc_scroll: 0,
            desc_max: Cell::new(0),
            grid_cols: Cell::new(1),
            jump: None,
        });
        match known {
            Some(list) => self.set_chapters(Ok(list)),
            None => self.reload_chapters(),
        }
    }

    pub(super) fn open_manga(&mut self, manga: Anime) {
        self.open_manga_with(manga, None);
    }

    fn reload_chapters(&mut self) {
        let Some(m) = self.manga.as_mut() else { return };
        m.chapters = Chapters::Loading;
        m.selected = 0;
        services::spawn_chapters(self.backend.catalog(), self.bg_tx.clone(), m.manga.clone());
    }

    /// Show a chapter list on the manga page, with the cursor where reading stopped.
    fn set_chapters(&mut self, result: Result<ChapterList, String>) {
        let Some(m) = self.manga.as_mut() else { return };
        let shown = result
            .as_ref()
            .ok()
            .map(|l| (m.manga.id.clone(), l.clone()));
        m.chapters = match result {
            Ok(list) => {
                m.selected = self
                    .reading
                    .get(&m.manga.id)
                    .and_then(|b| list.chapters.iter().position(|c| c.label() == b.chapter))
                    .unwrap_or(0);
                self.status = Status::info(match list.failed.as_slice() {
                    [] => format!("{} chapters", list.chapters.len()),
                    failed => format!(
                        "{} chapters (couldn't reach {})",
                        list.chapters.len(),
                        failed.join(", ")
                    ),
                });
                Chapters::Loaded(list)
            }
            Err(e) => {
                self.status = Status::error(short(&e));
                Chapters::Failed(short(&e))
            }
        };
        if let Some((id, list)) = shown {
            self.saw_chapters(&id, &list);
        }
    }

    pub(super) fn on_chapters(&mut self, manga_id: String, result: Result<ChapterList, String>) {
        if let Some(MangaLine::Known { manga, first }) = self.detail.as_mut().map(|d| &mut d.manga)
        {
            if manga.first().is_some_and(|m| m.id == manga_id) {
                *first = match &result {
                    Ok(list) => Chapters::Loaded(list.clone()),
                    Err(e) => Chapters::Failed(short(e)),
                };
            }
        }
        let waiting = self
            .manga
            .as_ref()
            .is_some_and(|m| m.manga.id == manga_id && matches!(m.chapters, Chapters::Loading));
        if waiting {
            self.set_chapters(result);
        }
    }

    pub(super) fn on_key_manga(&mut self, key: KeyEvent) {
        let Some(m) = self.manga.as_mut() else {
            self.view = AppView::Browse;
            return;
        };
        let cols = m.grid_cols.get().max(1) as isize;
        let typed = m.typing().map(str::to_string);
        match (key.code, typed) {
            (KeyCode::Char(c), typed) if c.is_ascii_digit() || (c == '.' && typed.is_some()) => {
                let mut typed = typed.unwrap_or_default();
                typed.push(c);
                return m.jump_to(typed);
            }
            (KeyCode::Backspace, Some(mut typed)) => {
                typed.pop();
                return m.jump_to(typed);
            }
            (KeyCode::Esc, Some(_)) => {
                m.jump = None;
                return;
            }
            _ => m.jump = None,
        }
        match key.code {
            KeyCode::Esc | KeyCode::Char('q') | KeyCode::Backspace => self.view = self.manga_return,
            KeyCode::Left | KeyCode::Char('h') => m.move_by(-1),
            KeyCode::Right | KeyCode::Char('l') => m.move_by(1),
            KeyCode::Up | KeyCode::Char('k') => m.move_by(-cols),
            KeyCode::Down | KeyCode::Char('j') => m.move_by(cols),
            KeyCode::PageUp => m.move_by(-cols * 5),
            KeyCode::PageDown => m.move_by(cols * 5),
            KeyCode::Home | KeyCode::Char('g') => m.selected = 0,
            KeyCode::End | KeyCode::Char('G') => m.selected = m.count().saturating_sub(1),
            KeyCode::Char(']') => m.desc_scroll = (m.desc_scroll + 1).min(m.desc_max.get()),
            KeyCode::Char('[') => {
                m.desc_scroll = m.desc_scroll.min(m.desc_max.get()).saturating_sub(1)
            }
            KeyCode::Char('r') if matches!(m.chapters, Chapters::Failed(_)) => {
                self.reload_chapters()
            }
            KeyCode::Char('a') => {
                let manga = m.manga.clone();
                self.toggle_listed(manga, true);
            }
            KeyCode::Enter | KeyCode::Char('p') => self.read_selected(),
            _ => {}
        }
    }

    /// Click on a chapter: select it, or read it if it already is.
    pub(super) fn click_chapter(&mut self, i: usize) {
        let Some(m) = self.manga.as_mut() else { return };
        if m.selected == i {
            self.read_selected();
        } else {
            m.selected = i;
        }
    }

    pub(super) fn scroll_chapters(&mut self, down: bool) {
        if let Some(m) = self.manga.as_mut() {
            let cols = m.grid_cols.get().max(1) as isize;
            m.move_by(if down { cols } else { -cols });
        }
    }

    fn read_selected(&mut self) {
        let Some(m) = &self.manga else { return };
        let Chapters::Loaded(list) = &m.chapters else {
            self.status = Status::error("no chapters to read yet");
            return;
        };
        let Some(chapter) = list.chapters.get(m.selected) else {
            return;
        };
        let page = self
            .reading
            .get(&m.manga.id)
            .filter(|b| b.chapter == chapter.label())
            .map_or(0, |b| b.page);
        let manga = m.manga.clone();
        self.reader = Some(ReaderState {
            manga: manga.clone(),
            list: list.clone(),
            chapter: m.selected,
            at: 0,
            pages: Vec::new(),
            page,
            until: None,
            image: None,
            in_mpv: false,
            mpv_closed: false,
            mpv_opened: false,
            error: None,
            top: 0,
            top_max: Cell::new(0),
            view: Cell::new((0, 0)),
            asked: None,
            seq: self.reader.as_ref().map_or(0, |r| r.seq),
        });
        self.view = AppView::Reader;
        self.status = Status::info("");
        self.add_continue_reading(manga);
        self.load_pages(0);
    }

    fn add_continue_reading(&mut self, manga: Anime) {
        let row = &mut self.rows_of(true)[ROW_CONTINUE];
        let mut items = std::mem::take(&mut row.items);
        items.retain(|a| a.id != manga.id);
        items.insert(0, manga);
        items.truncate(persist::MAX_CONTINUE);
        row.set_items(items);
        self.save_state();
    }

    /// Ask for the current chapter's page list, skipping the first `from` sources.
    fn load_pages(&mut self, from: usize) {
        let Some(r) = self.reader.as_mut() else {
            return;
        };
        r.seq += 1;
        r.pages.clear();
        r.image = None;
        r.in_mpv = false;
        r.mpv_closed = false;
        r.mpv_opened = false;
        r.error = None;
        r.asked = None;
        services::spawn_pages(
            self.backend.catalog(),
            self.bg_tx.clone(),
            r.seq,
            r.list.chapters[r.chapter].clone(),
            from,
        );
    }

    pub(super) fn on_pages(&mut self, seq: u64, result: Result<Pages, String>) {
        let Some(r) = self.reader.as_mut() else {
            return;
        };
        if seq != r.seq {
            return;
        }
        match result {
            Ok(got) => {
                r.at = got.at;
                if r.page == usize::MAX {
                    // turned back into this chapter: show its end
                    let end = got.pages.len();
                    let step = if self.two_pages && r.view.get().0 >= MIN_SPREAD {
                        2
                    } else {
                        1
                    };
                    r.page = end.saturating_sub(step);
                    r.until = Some(end);
                }
                r.page = r.page.min(got.pages.len() - 1);
                r.pages = got.pages;
                if self.posters.draws_images() {
                    self.sync_reader();
                } else {
                    services::spawn_page_files(
                        self.backend.catalog(),
                        self.bg_tx.clone(),
                        r.seq,
                        r.pages.clone(),
                    );
                }
            }
            Err(e) => r.error = Some(short(&e)),
        }
    }

    /// Request the page on screen if it isn't ready at the current width.
    pub(super) fn sync_reader(&mut self) {
        if self.view != AppView::Reader || !self.posters.draws_images() {
            return;
        }
        let Some(r) = self.reader.as_mut() else {
            return;
        };
        let width = r.view.get().0;
        if r.pages.is_empty() || r.error.is_some() || width == 0 {
            return;
        }
        let pair = self.two_pages && width >= MIN_SPREAD;
        let per_page = self.zoom.min(if pair { width / 2 } else { width });
        // the cover stands alone, so the pairs match the printed ones
        let partner = (pair && r.page > 0 && r.page + 1 < r.until.unwrap_or(r.pages.len()))
            .then(|| r.pages[r.page + 1].clone());
        let key = PageKey {
            page: r.page,
            width: per_page,
            full: width,
            pair: partner.is_some(),
        };
        if r.asked == Some(key) || r.image.as_ref().is_some_and(|i| i.key == key) {
            return;
        }
        r.asked = Some(key);
        r.seq += 1;
        services::spawn_page(
            self.backend.catalog(),
            self.bg_tx.clone(),
            r.seq,
            self.posters.picker(),
            r.pages[r.page].clone(),
            partner,
            key,
        );
    }

    /// The chapter is on disk: show it in mpv.
    pub(super) async fn on_page_files(
        &mut self,
        seq: u64,
        result: Result<Vec<std::path::PathBuf>, String>,
    ) {
        let Some(r) = self.reader.as_mut() else {
            return;
        };
        if seq != r.seq {
            return;
        }
        let files = match result {
            Ok(files) => files,
            Err(e) => {
                if r.at + 1 < r.list.chapters[r.chapter].sources.len() {
                    let next = r.at + 1;
                    self.load_pages(next);
                } else {
                    r.error = Some(short(&e));
                }
                return;
            }
        };
        let chapter = r.list.chapters[r.chapter].label();
        let title = format!("{} · chapter {chapter}", r.manga.title);
        match self.backend.player_mut().read(&files, r.page, &title).await {
            Ok(()) => {
                r.in_mpv = true;
                r.mpv_opened = true;
                let page = r.page;
                self.reading
                    .insert(r.manga.id.clone(), Bookmark { chapter, page });
                self.save_state();
            }
            Err(e) => r.error = Some(short(&e.to_string())),
        }
    }

    pub(super) fn on_reader_closed(&mut self, exit: Exit) {
        let Some(r) = self.reader.as_mut() else {
            return;
        };
        if !std::mem::take(&mut r.in_mpv) {
            return;
        }
        match exit {
            Exit::Finished => {
                r.mpv_closed = true;
                self.status = Status::info("mpv closed");
            }
            Exit::Failed(code) => {
                r.error = Some(format!("mpv couldn't show it (exit code {code})"))
            }
        }
    }

    pub(super) fn on_page(&mut self, seq: u64, result: Result<PageImage, String>) {
        let Some(r) = self.reader.as_mut() else {
            return;
        };
        if seq != r.seq {
            return;
        }
        r.asked = None;
        match result {
            Ok(image) => {
                // turned back further than this picture reaches: show the page after it
                if r.until.is_some_and(|u| r.page + image.span < u) {
                    r.page += image.span;
                    self.sync_reader();
                    return;
                }
                if r.image
                    .as_ref()
                    .is_none_or(|old| old.key.page != image.key.page)
                {
                    r.top = 0;
                }
                let next = r.page + image.span;
                r.image = Some(image);
                self.generation += 1;
                let chapter = r.list.chapters[r.chapter].label();
                if next >= r.pages.len() {
                    self.read
                        .entry(r.manga.id.clone())
                        .or_default()
                        .insert(chapter.clone());
                }
                self.reading.insert(
                    r.manga.id.clone(),
                    Bookmark {
                        chapter,
                        page: r.page,
                    },
                );
                for page in r.pages.iter().skip(next).take(AHEAD) {
                    services::spawn_prefetch_page(self.backend.catalog(), page.clone());
                }
                self.save_state();
            }
            Err(e) => {
                // this source can't serve the page: try the next one before giving up
                if r.at + 1 < r.list.chapters[r.chapter].sources.len() {
                    let next = r.at + 1;
                    self.load_pages(next);
                } else {
                    r.error = Some(short(&e));
                }
            }
        }
    }

    pub(super) fn on_key_reader(&mut self, key: KeyEvent) {
        if !self.posters.draws_images() {
            // pages turn in the mpv window; here the keys move between chapters
            match key.code {
                KeyCode::Esc | KeyCode::Char('q') | KeyCode::Backspace => self.leave_reader(),
                KeyCode::Char(' ') | KeyCode::Char('n') | KeyCode::Left => self.turn_chapter(true),
                KeyCode::Char('p') | KeyCode::Right => self.turn_chapter(false),
                KeyCode::Enter | KeyCode::Char('r') => self.load_pages(0),
                _ => {}
            }
            return;
        }
        let zoom = self.zoom;
        let two_pages = self.two_pages;
        let Some(r) = self.reader.as_mut() else {
            self.view = AppView::Browse;
            return;
        };
        let mut width = r.view.get().0;
        if two_pages && width >= MIN_SPREAD {
            width /= 2;
        }
        match key.code {
            KeyCode::Esc | KeyCode::Char('q') | KeyCode::Backspace => self.leave_reader(),
            KeyCode::Char('j') | KeyCode::Down => self.scroll_page(true),
            KeyCode::Char('k') | KeyCode::Up => self.scroll_page(false),
            KeyCode::Char('+') | KeyCode::Char('=') => {
                self.zoom = (zoom.min(width.max(MIN_ZOOM)) + ZOOM_STEP).min(width.max(MIN_ZOOM));
                self.sync_reader();
            }
            KeyCode::Char('-') => {
                self.zoom = zoom
                    .min(width.max(MIN_ZOOM))
                    .saturating_sub(ZOOM_STEP)
                    .max(MIN_ZOOM);
                self.sync_reader();
            }
            // arrows follow the page order of manga: left is onward
            KeyCode::Char(' ') | KeyCode::Char('n') | KeyCode::Left => self.turn(true),
            KeyCode::Char('p') | KeyCode::Right => self.turn(false),
            KeyCode::Char('r') if r.error.is_some() => self.load_pages(0),
            KeyCode::Char('i') => self.reader_line_hidden = !self.reader_line_hidden,
            KeyCode::Char('d') => {
                self.two_pages = !two_pages;
                r.until = None;
                r.top = 0;
                self.status = Status::info(if self.two_pages {
                    "two pages side by side"
                } else {
                    "one page"
                });
                self.sync_reader();
                self.save_state();
            }
            _ => {}
        }
    }

    /// Whether the chapter labelled `chapter` was read to its end.
    pub fn is_read(&self, manga_id: &str, chapter: &str) -> bool {
        self.read.get(manga_id).is_some_and(|r| r.contains(chapter))
    }

    pub(super) fn scroll_page(&mut self, down: bool) {
        self.status = Status::info("");
        if let Some(r) = self.reader.as_mut() {
            r.top = if down {
                (r.top + SCROLL_STEP).min(r.top_max.get())
            } else {
                r.top.min(r.top_max.get()).saturating_sub(SCROLL_STEP)
            };
        }
    }

    /// Next or previous page, crossing into the neighbouring chapter at either end.
    fn turn(&mut self, forward: bool) {
        self.status = Status::info("");
        let Some(r) = self.reader.as_mut() else {
            return;
        };
        if r.pages.is_empty() {
            return;
        }
        // a picture still loading counts as one page
        let span = r
            .image
            .as_ref()
            .filter(|i| i.key.page == r.page)
            .map_or(1, |i| i.span);
        let ahead = r.page + span;
        if (forward && ahead < r.pages.len()) || (!forward && r.page > 0) {
            if forward {
                r.page = ahead;
                r.until = None;
            } else {
                let step = if self.two_pages && r.view.get().0 >= MIN_SPREAD {
                    2
                } else {
                    1
                };
                r.until = Some(r.page);
                r.page = r.page.saturating_sub(step);
            }
            r.error = None;
            r.top = 0;
            self.sync_reader();
            return;
        }
        self.turn_chapter(forward);
    }

    fn turn_chapter(&mut self, forward: bool) {
        let images = self.posters.draws_images();
        let Some(r) = self.reader.as_mut() else {
            return;
        };
        let next = if forward {
            Some(r.chapter + 1).filter(|c| *c < r.list.chapters.len())
        } else {
            r.chapter.checked_sub(1)
        };
        let Some(next) = next else {
            self.status = Status::info(if forward {
                "that was the last chapter"
            } else {
                "this is the first chapter"
            });
            return;
        };
        self.backend.player_mut().kill_now();
        // mpv doesn't say which page it is on, so moving on is what counts as having read it
        if forward && r.mpv_opened {
            self.read
                .entry(r.manga.id.clone())
                .or_default()
                .insert(r.list.chapters[r.chapter].label());
        }
        self.status = Status::info("");
        r.chapter = next;
        // clamped to the real last page once the page list arrives
        // mpv opens a chapter at its start; the built-in reader backs into its end
        r.page = if forward || !images { 0 } else { usize::MAX };
        r.until = None;
        r.top = 0;
        if let Some(m) = self.manga.as_mut() {
            m.selected = next;
        }
        self.save_state();
        self.load_pages(0);
    }

    fn leave_reader(&mut self) {
        self.backend.player_mut().kill_now();
        if let Some(r) = self.reader.as_mut() {
            r.seq += 1; // drop whatever is still loading
            r.image = None;
            r.pages.clear();
            self.status = Status::info(format!("{} chapters", r.list.chapters.len()));
        }
        self.view = AppView::Manga;
    }

    /// Look up the manga of the show just opened.
    pub(super) fn check_manga(&mut self) {
        let Some(d) = self.detail.as_mut() else {
            return;
        };
        d.manga = MangaLine::Checking;
        services::spawn_related(
            self.backend.catalog(),
            self.bg_tx.clone(),
            d.anime.id.clone(),
        );
    }

    pub(super) fn on_related(&mut self, anime_id: String, result: Result<Vec<Anime>, String>) {
        let Some(d) = self.detail.as_mut().filter(|d| d.anime.id == anime_id) else {
            return;
        };
        d.manga = match result {
            Ok(manga) if manga.is_empty() => MangaLine::Absent,
            Ok(manga) => {
                services::spawn_chapters(
                    self.backend.catalog(),
                    self.bg_tx.clone(),
                    manga[0].clone(),
                );
                MangaLine::Known {
                    manga,
                    first: Chapters::Loading,
                }
            }
            Err(e) => {
                tracing::warn!("related manga: {e}");
                MangaLine::Unreachable
            }
        };
    }

    /// `m` on a show's page: open its manga, pick between several, or retry.
    pub(super) fn press_m(&mut self) {
        let Some(d) = self.detail.as_mut() else {
            return;
        };
        match &mut d.manga {
            MangaLine::Checking => self.status = Status::busy("still checking for the manga…"),
            MangaLine::Absent => {}
            MangaLine::Unreachable => self.check_manga(),
            MangaLine::Known { manga, first } => {
                if manga.len() > 1 {
                    self.manga_pick = Some(0);
                    return;
                }
                match first {
                    Chapters::Loading => {
                        let manga = manga[0].clone();
                        self.open_manga(manga);
                    }
                    Chapters::Loaded(list) if list.chapters.is_empty() => {
                        self.status = Status::info("no English chapters found")
                    }
                    Chapters::Loaded(list) => {
                        let (manga, list) = (manga[0].clone(), list.clone());
                        self.open_manga_with(manga, Some(list));
                    }
                    Chapters::Failed(_) => {
                        *first = Chapters::Loading;
                        services::spawn_chapters(
                            self.backend.catalog(),
                            self.bg_tx.clone(),
                            manga[0].clone(),
                        );
                    }
                }
            }
        }
    }

    /// Keys while the list of several manga is open.
    pub(super) fn on_key_pick(&mut self, key: KeyEvent) {
        let Some(at) = self.manga_pick else { return };
        let manga = match self.detail.as_ref().map(|d| &d.manga) {
            Some(MangaLine::Known { manga, .. }) => manga,
            _ => {
                self.manga_pick = None;
                return;
            }
        };
        match key.code {
            KeyCode::Esc | KeyCode::Char('q') | KeyCode::Char('m') => self.manga_pick = None,
            KeyCode::Up | KeyCode::Char('k') => self.manga_pick = Some(at.saturating_sub(1)),
            KeyCode::Down | KeyCode::Char('j') => {
                self.manga_pick = Some((at + 1).min(manga.len() - 1))
            }
            KeyCode::Enter => {
                if let Some(chosen) = manga.get(at).cloned() {
                    self.open_manga(chosen);
                }
            }
            _ => {}
        }
    }

    pub(super) fn default_zoom() -> u16 {
        DEFAULT_ZOOM
    }
}

#[cfg(test)]
mod tests;
