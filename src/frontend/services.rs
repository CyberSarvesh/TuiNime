//! Services — background IO that `App` spawns. No widget code.
//!
//! Every network call runs on its own task and reports back through one channel, so the
//! render loop never waits on the network (it keeps drawing "searching…" etc. meanwhile).

use futures::{StreamExt, TryStreamExt};
use image::DynamicImage;
use ratatui::layout::Size;
use ratatui_image::{picker::Picker, sliced::SlicedProtocol, FilterType, Resize};
use tokio::sync::mpsc::UnboundedSender;

use crate::backend::manga::{Chapter, ChapterList, PageRef, Pages};
use crate::backend::{Aired, Anime, Catalog, EpisodeList, Skip, Streams};
use crate::frontend::app::{PageImage, PageKey, Wanted};

/// Results delivered from background tasks to `App::on_background`.
pub enum BgEvent {
    Trending(Vec<Anime>),
    Seasonal {
        label: String,
        result: Result<Vec<Anime>, String>,
    },
    Search {
        seq: u64,
        query: String,
        result: Result<Vec<Anime>, String>,
    },
    Episodes {
        anime_id: String,
        dub: bool,
        result: Result<EpisodeList, String>,
    },
    /// The episodes of a show to play right away.
    Listed {
        anime: Anime,
        result: Result<EpisodeList, String>,
    },
    /// How far the shows on my list have aired.
    Aired(Vec<Aired>),
    /// Chapters of a manga on my list, looked up in the background.
    ListedChapters {
        manga_id: String,
        list: ChapterList,
    },
    /// Streams for an episode are ready to play.
    Resolved {
        wanted: Wanted,
        result: Result<Streams, String>,
    },
    /// The opening and ending of the episode that is playing.
    Skips {
        anime_id: String,
        episode: String,
        skips: Vec<Skip>,
    },
    /// One of the manga browse rows.
    MangaList {
        row: usize,
        result: Result<Vec<Anime>, String>,
    },
    /// The manga related to a show.
    Related {
        anime_id: String,
        result: Result<Vec<Anime>, String>,
    },
    Chapters {
        manga_id: String,
        result: Result<ChapterList, String>,
    },
    ChapterPages {
        seq: u64,
        result: Result<Pages, String>,
    },
    /// A chapter's pages saved to disk, in order, for mpv to show.
    PageFiles {
        seq: u64,
        result: Result<Vec<std::path::PathBuf>, String>,
    },
    PageImage {
        seq: u64,
        result: Result<PageImage, String>,
    },
}

pub fn spawn_trending(catalog: Catalog, tx: UnboundedSender<BgEvent>) {
    tokio::spawn(async move {
        let list = catalog.trending(20).await;
        let _ = tx.send(BgEvent::Trending(list));
    });
}

pub fn spawn_seasonal(catalog: Catalog, tx: UnboundedSender<BgEvent>) {
    let (year, season) = current_season();
    tokio::spawn(async move {
        let result = catalog
            .seasonal(year, season, 20)
            .await
            .map_err(|e| format!("{e:#}"));
        let label = format!("{} {year}", season.to_lowercase());
        let _ = tx.send(BgEvent::Seasonal { label, result });
    });
}

pub fn spawn_search(
    catalog: Catalog,
    tx: UnboundedSender<BgEvent>,
    seq: u64,
    query: String,
    manga: bool,
) {
    tokio::spawn(async move {
        let result = if manga {
            catalog.manga_search(&query, 20).await
        } else {
            catalog.search(&query, 20).await
        }
        .map_err(|e| format!("{e:#}"));
        let _ = tx.send(BgEvent::Search { seq, query, result });
    });
}

/// Episode list of a show to play right away (`p` on browse).
pub fn spawn_list(catalog: Catalog, tx: UnboundedSender<BgEvent>, anime: Anime) {
    tokio::spawn(async move {
        let result = catalog.episodes(&anime).await.map_err(|e| format!("{e:#}"));
        let _ = tx.send(BgEvent::Listed { anime, result });
    });
}

/// Nothing on screen waits for these two, so a failure is only logged.
pub fn spawn_aired(catalog: Catalog, tx: UnboundedSender<BgEvent>, ids: Vec<i64>) {
    tokio::spawn(async move {
        match catalog.aired(&ids).await {
            Ok(aired) => drop(tx.send(BgEvent::Aired(aired))),
            Err(e) => tracing::warn!("couldn't check my list: {e:#}"),
        }
    });
}

pub fn spawn_listed_chapters(
    catalog: Catalog,
    tx: UnboundedSender<BgEvent>,
    manga: Vec<Anime>,
) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        for m in manga {
            match catalog.manga_chapters(&m).await {
                Ok(list) => {
                    let manga_id = m.id;
                    let _ = tx.send(BgEvent::ListedChapters { manga_id, list });
                }
                Err(e) => tracing::warn!("couldn't check {}: {e:#}", m.title),
            }
        }
    })
}

/// Episode list for the details screen.
pub fn spawn_episodes(catalog: Catalog, tx: UnboundedSender<BgEvent>, anime: Anime, dub: bool) {
    tokio::spawn(async move {
        let result = catalog.episodes(&anime).await.map_err(|e| format!("{e:#}"));
        let _ = tx.send(BgEvent::Episodes {
            anime_id: anime.id,
            dub,
            result,
        });
    });
}

/// Streams for one chosen episode.
pub fn spawn_streams(catalog: Catalog, tx: UnboundedSender<BgEvent>, wanted: Wanted) {
    tokio::spawn(async move {
        let episode = &wanted.list.episodes[wanted.index];
        let result = catalog
            .streams(&wanted.anime, wanted.list.provider, episode)
            .await
            .map_err(|e| format!("{e:#}"));
        let _ = tx.send(BgEvent::Resolved { wanted, result });
    });
}

/// Playing goes on without these, so a failure is only logged.
pub fn spawn_skips(
    catalog: Catalog,
    tx: UnboundedSender<BgEvent>,
    anime_id: String,
    episode: String,
    duration: f64,
) {
    tokio::spawn(async move {
        match catalog.skips(&anime_id, &episode, duration).await {
            Ok(skips) => {
                let _ = tx.send(BgEvent::Skips {
                    anime_id,
                    episode,
                    skips,
                });
            }
            Err(e) => tracing::warn!("no skip times: {e:#}"),
        }
    });
}

pub fn spawn_manga_list(
    catalog: Catalog,
    tx: UnboundedSender<BgEvent>,
    row: usize,
    sort: &'static str,
) {
    tokio::spawn(async move {
        let result = catalog
            .manga_list(sort, 20)
            .await
            .map_err(|e| format!("{e:#}"));
        let _ = tx.send(BgEvent::MangaList { row, result });
    });
}

pub fn spawn_related(catalog: Catalog, tx: UnboundedSender<BgEvent>, anime_id: String) {
    tokio::spawn(async move {
        let result = catalog
            .related_manga(&anime_id)
            .await
            .map_err(|e| format!("{e:#}"));
        let _ = tx.send(BgEvent::Related { anime_id, result });
    });
}

pub fn spawn_chapters(catalog: Catalog, tx: UnboundedSender<BgEvent>, manga: Anime) {
    tokio::spawn(async move {
        let result = catalog
            .manga_chapters(&manga)
            .await
            .map_err(|e| format!("{e:#}"));
        let _ = tx.send(BgEvent::Chapters {
            manga_id: manga.id,
            result,
        });
    });
}

pub fn spawn_pages(
    catalog: Catalog,
    tx: UnboundedSender<BgEvent>,
    seq: u64,
    chapter: Chapter,
    from: usize,
) {
    tokio::spawn(async move {
        let result = catalog
            .manga_pages(&chapter, from)
            .await
            .map_err(|e| format!("{e:#}"));
        let _ = tx.send(BgEvent::ChapterPages { seq, result });
    });
}

pub fn spawn_page_files(
    catalog: Catalog,
    tx: UnboundedSender<BgEvent>,
    seq: u64,
    pages: Vec<PageRef>,
) {
    tokio::spawn(async move {
        // a few at a time: kept in order, and gentle with the host
        let result = futures::stream::iter(pages)
            .map(|page| {
                let catalog = catalog.clone();
                async move { catalog.page_file(&page).await }
            })
            .buffered(4)
            .try_collect::<Vec<_>>()
            .await
            .map_err(|e| format!("{e:#}"));
        let _ = tx.send(BgEvent::PageFiles { seq, result });
    });
}

/// Fetch, decode and encode page `key.0` at `key.1` cells wide, all off the render thread.
pub fn spawn_page(
    catalog: Catalog,
    tx: UnboundedSender<BgEvent>,
    seq: u64,
    picker: Picker,
    page: PageRef,
    partner: Option<PageRef>,
    key: PageKey,
) {
    tokio::spawn(async move {
        let fetched = async {
            let first = catalog.page_bytes(&page).await?;
            // without its neighbour the page is still worth showing
            let second = match &partner {
                Some(p) => catalog.page_bytes(p).await.ok(),
                None => None,
            };
            anyhow::Ok((first, second))
        };
        let result = match fetched.await {
            Ok((first, second)) => tokio::task::spawn_blocking(move || {
                encode_page(&picker, &first, second.as_deref(), key)
            })
            .await
            .unwrap_or_else(|e| Err(e.to_string())),
            Err(e) => Err(format!("{e:#}")),
        };
        let _ = tx.send(BgEvent::PageImage { seq, result });
    });
}

pub fn spawn_prefetch_page(catalog: Catalog, page: PageRef) {
    tokio::spawn(async move {
        if let Err(e) = catalog.page_bytes(&page).await {
            tracing::debug!("page prefetch failed: {e:#}");
        }
    });
}

/// Put two pages side by side, the first on the right as manga reads. A page that is already
/// wider than tall is a printed spread and stays on its own. Returns how many pages are shown.
pub(crate) fn spread(first: DynamicImage, second: Option<DynamicImage>) -> (DynamicImage, usize) {
    let wide = |i: &DynamicImage| i.width() > i.height();
    let Some(second) = second.filter(|s| !wide(s) && !wide(&first)) else {
        return (first, 1);
    };
    let height = first.height();
    let second = second.resize(u32::MAX / 2, height, FilterType::Lanczos3);
    let mut both = image::RgbaImage::new(second.width() + first.width(), height);
    image::imageops::replace(&mut both, &second.to_rgba8(), 0, 0);
    image::imageops::replace(&mut both, &first.to_rgba8(), i64::from(second.width()), 0);
    (DynamicImage::ImageRgba8(both), 2)
}

/// A picture wider than tall (a joined pair or a printed spread) gets the room of two pages,
/// as far as the screen allows; a single page keeps its own.
pub(crate) fn columns(key: PageKey, width: u32, height: u32) -> u16 {
    if width > height {
        key.width.saturating_mul(2).min(key.full)
    } else {
        key.width
    }
}

/// Scale to `key.width` cells per page, keeping the shape.
fn encode_page(
    picker: &Picker,
    first: &[u8],
    second: Option<&[u8]>,
    key: PageKey,
) -> Result<PageImage, String> {
    let load = |b: &[u8]| image::load_from_memory(b).map_err(|e| format!("bad image: {e}"));
    let (img, span) = spread(load(first)?, second.and_then(|b| load(b).ok()));
    let font = picker.font_size();
    let cols = columns(key, img.width(), img.height());
    let pixels_high = u64::from(cols) * u64::from(font.width) * u64::from(img.height())
        / u64::from(img.width().max(1));
    let rows = (pixels_high / u64::from(font.height.max(1))).clamp(1, 2000) as u16;
    let protocol = SlicedProtocol::new_with_resize(
        picker,
        img,
        Size::new(cols, rows),
        Resize::Scale(Some(FilterType::Lanczos3)),
    )
    .map_err(|e| e.to_string())?;
    let size = protocol.size();
    Ok(PageImage {
        protocol,
        cols: size.width,
        rows: size.height,
        span,
        key,
    })
}

/// AniList season for the current UTC date.
fn current_season() -> (u16, &'static str) {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let (year, month) = year_month_from_days((secs / 86_400) as i64);
    (year, season_for_month(month))
}

/// AniList seasons: WINTER = Jan–Mar, SPRING = Apr–Jun, SUMMER = Jul–Sep, FALL = Oct–Dec.
fn season_for_month(month: u32) -> &'static str {
    match month {
        1..=3 => "WINTER",
        4..=6 => "SPRING",
        7..=9 => "SUMMER",
        _ => "FALL",
    }
}

/// Days since 1970-01-01 → (year, month). Howard Hinnant's `civil_from_days`.
fn year_month_from_days(days: i64) -> (u16, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let month = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let year = yoe + era * 400 + i64::from(month <= 2);
    (year as u16, month)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn civil_date_conversion() {
        assert_eq!(year_month_from_days(0), (1970, 1));
        // 2026-11-16 is day 20_773
        assert_eq!(year_month_from_days(20_773), (2026, 11));
        // 2024-02-29 (leap day) is day 19_782
        assert_eq!(year_month_from_days(19_782), (2024, 2));
    }

    #[test]
    fn seasons() {
        assert_eq!(season_for_month(1), "WINTER");
        assert_eq!(season_for_month(6), "SPRING");
        assert_eq!(season_for_month(9), "SUMMER");
        assert_eq!(season_for_month(11), "FALL");
    }
}
