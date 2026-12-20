//! All the sources together: one chapter list, and pages from whichever source can serve them.

use std::sync::Arc;

use anyhow::Result;
use futures::future::join_all;

use super::{
    mangadex::MangaDex, mangapill::MangaPill, merge, weebcentral::WeebCentral, Anime, Chapter,
    MangaProvider, PageRef,
};

/// A show's manga chapters. `Chapter::sources` indexes `names`.
#[derive(Debug, Clone, Default)]
pub struct ChapterList {
    pub chapters: Vec<Chapter>,
    pub names: Vec<&'static str>,
    /// Sources that couldn't be asked, so the list may be incomplete.
    pub failed: Vec<&'static str>,
}

/// One chapter's pages.
#[derive(Debug, Clone)]
pub struct Pages {
    pub pages: Vec<PageRef>,
    /// Which of `Chapter::sources` served them; pass `at + 1` to try the next.
    pub at: usize,
}

#[derive(Clone)]
pub struct MangaLibrary {
    sources: Arc<Vec<Box<dyn MangaProvider>>>,
}

impl MangaLibrary {
    pub fn new() -> Self {
        let client =
            crate::backend::providers::http_client(concat!("tuinime/", env!("CARGO_PKG_VERSION")));
        Self::with_sources(vec![
            Box::new(MangaDex::new(client.clone())),
            Box::new(WeebCentral::new(client.clone())),
            Box::new(MangaPill::new(client)),
        ])
    }

    /// Sources in preference order.
    pub fn with_sources(sources: Vec<Box<dyn MangaProvider>>) -> Self {
        Self {
            sources: Arc::new(sources),
        }
    }

    /// Ask every source at once. An error means nothing was found *and* a source couldn't be
    /// asked; an empty list means they all answered and none has it.
    pub async fn chapters(&self, manga: &Anime) -> Result<ChapterList> {
        let asked = join_all(self.sources.iter().map(|source| async move {
            match source.find(manga).await? {
                Some(id) => source.chapters(&id).await,
                None => Ok(Vec::new()),
            }
        }))
        .await;
        let mut lists = Vec::new();
        let mut failed = Vec::new();
        for (i, result) in asked.into_iter().enumerate() {
            match result {
                Ok(list) => lists.push((i, list)),
                Err(e) => {
                    tracing::warn!("{}: {e:#}", self.sources[i].name());
                    failed.push(self.sources[i].name());
                }
            }
        }
        let chapters = merge(lists);
        anyhow::ensure!(
            !chapters.is_empty() || failed.is_empty(),
            "couldn't reach {}",
            failed.join(", ")
        );
        Ok(ChapterList {
            chapters,
            names: self.sources.iter().map(|s| s.name()).collect(),
            failed,
        })
    }

    /// Pages of `chapter` from its first working source, skipping the first `from`.
    pub async fn pages(&self, chapter: &Chapter, from: usize) -> Result<Pages> {
        let mut why = Vec::new();
        for (at, (source, listed)) in chapter.sources.iter().enumerate().skip(from) {
            let source = &self.sources[*source];
            match source.pages(&listed.id).await {
                Ok(pages) if !pages.is_empty() => return Ok(Pages { pages, at }),
                Ok(_) => why.push(format!("{}: no pages", source.name())),
                Err(e) => why.push(format!("{}: {e:#}", source.name())),
            }
        }
        if why.is_empty() {
            why.push("no other source has this chapter".into());
        }
        anyhow::bail!("{}", why.join("; "))
    }
}

impl Default for MangaLibrary {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backend::manga::{parse_key, SourceChapter};
    use async_trait::async_trait;

    /// `None` chapters means the source is down; an empty page URL fails the page request.
    struct Fake(&'static str, Option<Vec<&'static str>>, &'static str);

    #[async_trait]
    impl MangaProvider for Fake {
        fn name(&self) -> &'static str {
            self.0
        }
        async fn find(&self, _: &Anime) -> Result<Option<String>> {
            anyhow::ensure!(self.1.is_some(), "down");
            Ok(Some("id".into()))
        }
        async fn chapters(&self, _: &str) -> Result<Vec<SourceChapter>> {
            Ok(self
                .1
                .iter()
                .flatten()
                .map(|l| SourceChapter {
                    key: parse_key(l),
                    id: l.to_string(),
                    group: None,
                })
                .collect())
        }
        async fn pages(&self, _: &str) -> Result<Vec<PageRef>> {
            anyhow::ensure!(!self.2.is_empty(), "broken");
            Ok(vec![PageRef {
                url: self.2.into(),
                referer: None,
            }])
        }
    }

    fn library(sources: Vec<Fake>) -> MangaLibrary {
        MangaLibrary::with_sources(
            sources
                .into_iter()
                .map(|s| Box::new(s) as Box<dyn MangaProvider>)
                .collect(),
        )
    }

    fn manga() -> Anime {
        crate::frontend::ui::testkit::anime("m")
    }

    #[tokio::test]
    async fn pages_fall_back_to_the_next_source() {
        let lib = library(vec![
            Fake("a", Some(vec!["Chapter 1"]), ""),
            Fake("b", Some(vec!["Chapter 1"]), "from-b"),
        ]);
        let list = lib.chapters(&manga()).await.unwrap();
        let got = lib.pages(&list.chapters[0], 0).await.unwrap();
        assert_eq!((got.pages[0].url.as_str(), got.at), ("from-b", 1));
        let e = lib.pages(&list.chapters[0], 2).await.unwrap_err();
        assert!(e.to_string().contains("no other source"));
    }

    #[tokio::test]
    async fn a_down_source_is_reported_but_does_not_hide_the_others() {
        let lib = library(vec![
            Fake("a", None, ""),
            Fake("b", Some(vec!["Chapter 1"]), "x"),
        ]);
        let list = lib.chapters(&manga()).await.unwrap();
        assert_eq!((list.chapters.len(), list.failed), (1, vec!["a"]));
    }

    #[tokio::test]
    async fn found_nothing_and_could_not_ask_are_different() {
        let none = library(vec![Fake("a", Some(vec![]), "")]);
        assert!(none.chapters(&manga()).await.unwrap().chapters.is_empty());
        let down = library(vec![Fake("a", None, ""), Fake("b", Some(vec![]), "")]);
        let e = down.chapters(&manga()).await.unwrap_err();
        assert!(e.to_string().contains("couldn't reach a"));
    }
}

#[cfg(test)]
mod live {
    use super::*;
    use crate::backend::manga::PageStore;

    /// The AniList queries the manga work added or changed.
    #[tokio::test]
    #[ignore = "needs network"]
    async fn live_manga_anilist() {
        use crate::backend::providers::traits::MetadataProvider;
        let anilist = crate::backend::AniListClient::new();
        for q in ["naruto", "gundam", "monogatari"] {
            let found = anilist.search(q, 20).await.unwrap();
            assert!(!found.is_empty(), "{q}");
            let tagged = found.iter().filter(|a| a.has_manga).count();
            println!("search {q}: {} shows, {tagged} with a manga", found.len());
        }
        for sort in ["TRENDING_DESC", "POPULARITY_DESC"] {
            let list = anilist.manga_list(sort, 20).await.unwrap();
            assert!(!list.is_empty(), "{sort}");
            println!("{sort}: {} manga, first {}", list.len(), list[0].title);
        }
        let found = anilist.manga_search("frieren", 5).await.unwrap();
        println!("manga search frieren: {}", found.len());
        assert!(!found.is_empty());
    }

    /// `cargo test live_manga -- --ignored --nocapture`
    #[tokio::test]
    #[ignore = "needs network"]
    async fn live_manga_sources() {
        let lib = MangaLibrary::new();
        let store = PageStore::with_dir(std::env::temp_dir().join("tuinime-live-pages"), 1 << 30);
        for (id, title, romaji) in [
            (
                "118586",
                "Frieren: Beyond Journey’s End",
                "Sousou no Frieren",
            ),
            ("105778", "Chainsaw Man", "Chainsaw Man"),
            ("86123", "Black Clover", "Black Clover"),
        ] {
            let manga = Anime {
                id: id.into(),
                alt_titles: vec![romaji.into()],
                ..crate::frontend::ui::testkit::anime(title)
            };
            for source in lib.sources.iter() {
                let name = source.name();
                let found = source.find(&manga).await;
                let Ok(Some(found)) = found else {
                    println!("{title} / {name}: find {found:?}");
                    continue;
                };
                let chapters = source.chapters(&found).await.unwrap_or_default();
                let Some(first) = chapters.first() else {
                    println!("{title} / {name}: no chapters");
                    continue;
                };
                let pages = source.pages(&first.id).await.unwrap_or_default();
                let image = match pages.first() {
                    Some(p) => store.fetch(p).await.map(|b| b.len()),
                    None => Ok(0),
                };
                println!(
                    "{title} / {name}: {} chapters, {} pages, first image {image:?}",
                    chapters.len(),
                    pages.len()
                );
            }
            let list = lib.chapters(&manga).await.unwrap();
            let extras: Vec<String> = list
                .chapters
                .iter()
                .filter(|c| matches!(c.key.number, crate::backend::manga::Number::Extra(_)))
                .map(|c| c.label())
                .collect();
            println!(
                "{title} unnumbered: {} {:?}",
                extras.len(),
                &extras[..extras.len().min(8)]
            );
            println!(
                "{title} merged: {} chapters, failed {:?}",
                list.chapters.len(),
                list.failed
            );
        }
    }
}
