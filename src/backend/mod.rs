//! Backend — all scraping, caching, playback. Frontend only sees this interface.
pub mod cache;
pub mod manga;
pub mod player;
pub mod providers;

pub use cache::ImageCache;
use manga::{Chapter, ChapterList, MangaLibrary, PageRef, PageStore, Pages};
pub use player::{Exit, MpvPlayer};
pub use providers::aggregator::{EpisodeList, ProviderAggregator, Streams};
pub use providers::allanime::AllAnimeProvider;
pub use providers::anilist::{Aired, AniListClient};
pub use providers::aniskip::{AniSkipClient, Skip};
pub use providers::hianime::HiAnimeProvider;
pub use providers::scraper::ScraperProvider;
pub use providers::traits::{Anime, Episode};

use std::sync::Arc;

use anyhow::Result;

/// Clean interface that frontend consumes. No scraper details leak.
pub struct MiruBackend {
    pub cache: ImageCache,
    pub player: MpvPlayer,
    catalog: Catalog,
}

/// Cheap-to-clone handle for the network side (metadata + stream resolution), so the UI can
/// run searches/resolves on background tasks instead of blocking the render loop.
#[derive(Clone)]
pub struct Catalog {
    cache: ImageCache,
    aggregator: Arc<ProviderAggregator<AniListClient>>,
    anilist: AniListClient,
    aniskip: AniSkipClient,
    manga: MangaLibrary,
    pages: PageStore,
}

impl MiruBackend {
    pub fn new() -> Self {
        let cache = ImageCache::new().unwrap_or_else(|e| {
            tracing::warn!("cache init failed: {e}; temp fallback");
            ImageCache::new_temp()
        });
        let mut aggregator = ProviderAggregator::new(AniListClient::new());
        // tried in this order: hianime.at (what ani-cli uses today), then AllAnime
        aggregator.add_provider(HiAnimeProvider::new());
        aggregator.add_provider(AllAnimeProvider::new());
        // The public Consumet instance is dead; only use one the user runs themselves.
        if std::env::var_os("MIRU_CONSUMET_URL").is_some() {
            aggregator.add_provider(ScraperProvider::new());
        }
        let catalog = Catalog {
            cache: cache.clone(),
            aggregator: Arc::new(aggregator),
            anilist: AniListClient::new(),
            aniskip: AniSkipClient::new(),
            manga: MangaLibrary::new(),
            pages: PageStore::new(),
        };
        Self {
            cache,
            player: MpvPlayer::new(),
            catalog,
        }
    }

    pub fn catalog(&self) -> Catalog {
        self.catalog.clone()
    }

    pub fn player(&self) -> &MpvPlayer {
        &self.player
    }

    pub fn player_mut(&mut self) -> &mut MpvPlayer {
        &mut self.player
    }
}

impl Catalog {
    fn warm(&self, list: &[Anime]) {
        let urls: Vec<String> = list.iter().filter_map(|a| a.cover_image.clone()).collect();
        self.cache.prefetch_many(urls);
    }

    // --- metadata (AniList) with fallback so UI never shows "nothing here yet" ---
    pub async fn trending(&self, limit: u8) -> Vec<Anime> {
        match self.aggregator.trending(limit).await {
            Ok(list) if !list.is_empty() => {
                self.warm(&list);
                list
            }
            Ok(_) | Err(_) => {
                tracing::warn!("trending offline, using fallback");
                fallback_anime()
            }
        }
    }

    pub async fn seasonal(&self, year: u16, season: &str, limit: u8) -> Result<Vec<Anime>> {
        let list = self.aggregator.seasonal(year, season, limit).await?;
        self.warm(&list);
        Ok(list)
    }

    pub async fn search(&self, q: &str, limit: u8) -> Result<Vec<Anime>> {
        let res = self.aggregator.search(q, limit).await?;
        self.warm(&res);
        Ok(res)
    }

    pub async fn episodes(&self, anime: &Anime) -> Result<EpisodeList> {
        self.aggregator.episodes_for(anime).await
    }

    /// Links for `episode`, trying other sources if `provider` (which listed it) can't.
    pub async fn streams(
        &self,
        anime: &Anime,
        provider: usize,
        episode: &Episode,
    ) -> Result<Streams> {
        self.aggregator
            .streams_with_fallback(anime, provider, episode)
            .await
    }

    /// How many episodes of these shows (AniList ids) are out.
    pub async fn aired(&self, ids: &[i64]) -> Result<Vec<Aired>> {
        self.anilist.aired(ids).await
    }

    /// The opening and ending of an episode that turned out to be `duration` seconds long.
    pub async fn skips(&self, anime_id: &str, episode: &str, duration: f64) -> Result<Vec<Skip>> {
        // a recap ("12.5") has no times of its own, and neither has a show AniList doesn't know
        let (Ok(id), Ok(episode)) = (anime_id.parse(), episode.parse()) else {
            return Ok(Vec::new());
        };
        match self.anilist.mal_id(id).await? {
            Some(mal_id) => self.aniskip.skips(mal_id, episode, duration).await,
            None => Ok(Vec::new()),
        }
    }

    // --- manga ---
    pub async fn manga_list(&self, sort: &str, limit: u8) -> Result<Vec<Anime>> {
        let list = self.anilist.manga_list(sort, limit).await?;
        self.warm(&list);
        Ok(list)
    }

    pub async fn manga_search(&self, q: &str, limit: u8) -> Result<Vec<Anime>> {
        let list = self.anilist.manga_search(q, limit).await?;
        self.warm(&list);
        Ok(list)
    }

    pub async fn related_manga(&self, anime_id: &str) -> Result<Vec<Anime>> {
        let list = self.anilist.related_manga(anime_id).await?;
        self.warm(&list);
        Ok(list)
    }

    pub async fn manga_chapters(&self, manga: &Anime) -> Result<ChapterList> {
        self.manga.chapters(manga).await
    }

    pub async fn manga_pages(&self, chapter: &Chapter, from: usize) -> Result<Pages> {
        self.manga.pages(chapter, from).await
    }

    pub async fn page_bytes(&self, page: &PageRef) -> Result<bytes::Bytes> {
        self.pages.fetch(page).await
    }

    pub async fn page_file(&self, page: &PageRef) -> Result<std::path::PathBuf> {
        self.pages.file(page).await
    }

    /// Subtitled (`false`) or dubbed (`true`) listings from now on.
    pub fn set_dub(&self, dub: bool) {
        self.aggregator.set_dub(dub);
    }
}

impl Default for MiruBackend {
    fn default() -> Self {
        Self::new()
    }
}

fn fallback_anime() -> Vec<Anime> {
    vec![
        Anime { id: "21".into(), title: "One Piece".into(), description: Some("Gold Roger was known as the Pirate King...".into()), cover_image: Some("https://s4.anilist.co/file/anilistcdn/media/anime/cover/medium/bx21-ELSYx3y2QNT0.jpg".into()), banner_image: None, score: Some(87), year: Some(1999), episodes: None, status: Some("FINISHED".into()), genres: vec!["Adventure".into()], alt_titles: vec![], has_manga: false },
        Anime { id: "20".into(), title: "Naruto".into(), description: Some("Naruto Uzumaki wants to be Hokage...".into()), cover_image: None, banner_image: None, score: Some(79), year: Some(2002), episodes: Some(220), status: None, genres: vec![], alt_titles: vec![], has_manga: false },
        Anime { id: "16498".into(), title: "Attack on Titan".into(), description: None, cover_image: None, banner_image: None, score: Some(84), year: Some(2013), episodes: Some(25), status: None, genres: vec![], alt_titles: vec![], has_manga: false },
        Anime { id: "11061".into(), title: "Hunter x Hunter (2011)".into(), description: None, cover_image: None, banner_image: None, score: Some(89), year: Some(2011), episodes: Some(148), status: None, genres: vec![], alt_titles: vec![], has_manga: false },
        Anime { id: "1535".into(), title: "Death Note".into(), description: None, cover_image: None, banner_image: None, score: Some(84), year: Some(2006), episodes: Some(37), status: None, genres: vec![], alt_titles: vec![], has_manga: false },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `cargo test live_skips -- --ignored --nocapture`
    #[tokio::test]
    #[ignore = "needs network"]
    async fn live_skips() {
        let catalog = MiruBackend::new().catalog();
        // Attack on Titan 1: other cuts of it have the intro 80 seconds earlier
        let skips = catalog.skips("16498", "1", 1440.0).await.unwrap();
        println!("{skips:?}");
        assert!(skips.iter().any(|s| s.what == "intro" && s.start > 100.0));
        // as long as hianime.at's, which none of the marked ones are
        let skips = catalog.skips("16498", "1", 1556.45).await.unwrap();
        assert!(skips.is_empty(), "{skips:?}");
        let none = catalog.skips("16498", "999", 1440.0).await.unwrap();
        assert!(none.is_empty());
        assert!(catalog
            .skips("16498", "1.5", 1440.0)
            .await
            .unwrap()
            .is_empty());
    }

    #[test]
    fn offline_list_has_each_show_once_under_its_anilist_id() {
        let list = fallback_anime();
        let ids: Vec<&str> = list.iter().map(|a| a.id.as_str()).collect();
        assert_eq!(ids, ["21", "20", "16498", "11061", "1535"]);
        assert!(list.iter().all(|a| !a.title.contains("(Continue)")));
    }
}
