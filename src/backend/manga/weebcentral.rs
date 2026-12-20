//! WeebCentral (scraped). Its series pages link to AniList, so matching is exact.

use anyhow::{Context, Result};
use async_trait::async_trait;
use scraper::{Html, Selector};

use super::{parse_key, Anime, MangaProvider, PageRef, SourceChapter};

const SITE: &str = "https://weebcentral.com";

pub struct WeebCentral {
    client: reqwest::Client,
}

impl WeebCentral {
    pub fn new(client: reqwest::Client) -> Self {
        Self { client }
    }

    async fn get(&self, url: &str, query: &[(&str, &str)]) -> Result<String> {
        let resp = self
            .client
            .get(url)
            .query(query)
            .send()
            .await
            .context("WeebCentral request")?;
        anyhow::ensure!(
            resp.status().is_success(),
            "WeebCentral http {}",
            resp.status()
        );
        Ok(resp.text().await?)
    }
}

fn selector(css: &str) -> Selector {
    Selector::parse(css).expect("valid selector")
}

/// The id segment after `marker` in a link such as `…/series/ID/slug`.
fn id_after<'a>(href: &'a str, marker: &str) -> Option<&'a str> {
    let rest = &href[href.find(marker)? + marker.len()..];
    rest.split(['/', '?']).next().filter(|id| !id.is_empty())
}

fn parse_search(html: &str) -> Vec<String> {
    let mut ids: Vec<String> = Vec::new();
    for a in Html::parse_document(html).select(&selector("a[href]")) {
        if let Some(id) = a.attr("href").and_then(|h| id_after(h, "/series/")) {
            if !ids.iter().any(|seen| seen == id) {
                ids.push(id.to_string());
            }
        }
    }
    ids
}

/// Whether a series page links to AniList manga `id`.
fn links_to(html: &str, id: &str) -> bool {
    let marker = format!("anilist.co/manga/{id}");
    html.match_indices(&marker)
        .any(|(at, _)| !html[at + marker.len()..].starts_with(|c: char| c.is_ascii_digit()))
}

fn parse_chapters(html: &str) -> Vec<SourceChapter> {
    let label = selector("span.grow > span");
    Html::parse_fragment(html)
        .select(&selector("a[href*='/chapters/']"))
        .filter_map(|a| {
            let id = id_after(a.attr("href")?, "/chapters/")?;
            let text: String = a.select(&label).next()?.text().collect();
            Some(SourceChapter {
                key: parse_key(&text),
                id: id.to_string(),
                group: None,
            })
        })
        .collect()
}

fn parse_pages(html: &str) -> Vec<PageRef> {
    Html::parse_fragment(html)
        .select(&selector("img[alt^='Page ']"))
        .filter_map(|img| img.attr("src"))
        .map(|url| PageRef {
            url: url.to_string(),
            referer: Some(format!("{SITE}/")),
        })
        .collect()
}

#[async_trait]
impl MangaProvider for WeebCentral {
    fn name(&self) -> &'static str {
        "WeebCentral"
    }

    async fn find(&self, manga: &Anime) -> Result<Option<String>> {
        let mut checked: Vec<String> = Vec::new();
        let titles = std::iter::once(&manga.title).chain(&manga.alt_titles);
        for title in titles.take(2) {
            let html = self
                .get(
                    &format!("{SITE}/search/data"),
                    &[
                        ("text", title.as_str()),
                        ("display_mode", "Full Display"),
                        ("limit", "8"),
                        ("offset", "0"),
                    ],
                )
                .await?;
            for id in parse_search(&html).into_iter().take(4) {
                if checked.contains(&id) {
                    continue;
                }
                let page = self.get(&format!("{SITE}/series/{id}"), &[]).await?;
                if links_to(&page, &manga.id) {
                    return Ok(Some(id));
                }
                checked.push(id);
            }
        }
        Ok(None)
    }

    async fn chapters(&self, id: &str) -> Result<Vec<SourceChapter>> {
        let html = self
            .get(&format!("{SITE}/series/{id}/full-chapter-list"), &[])
            .await?;
        Ok(parse_chapters(&html))
    }

    async fn pages(&self, chapter_id: &str) -> Result<Vec<PageRef>> {
        let html = self
            .get(
                &format!("{SITE}/chapters/{chapter_id}/images"),
                &[
                    ("is_prev", "False"),
                    ("current_page", "1"),
                    ("reading_style", "long_strip"),
                ],
            )
            .await?;
        Ok(parse_pages(&html))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backend::manga::Number;

    #[test]
    fn search_results_are_listed_once() {
        let html = r#"<a href="https://weebcentral.com/series/01J76/Sousou-no-Frieren"></a>
            <a href="https://weebcentral.com/series/01J76/Sousou-no-Frieren">again</a>
            <a href="/about">no</a>"#;
        assert_eq!(parse_search(html), ["01J76"]);
    }

    #[test]
    fn anilist_link_must_match_the_whole_id() {
        let page = r#"<a href="https://anilist.co/manga/118586">AniList</a>"#;
        assert!(links_to(page, "118586"));
        assert!(!links_to(page, "11858"));
    }

    #[test]
    fn chapters_and_pages_come_from_the_markup() {
        let list = r#"<a href="/chapters/01K7" class="x"><span class="me-2"><img src="i.svg"></span>
            <span class="grow flex"><span class="">Chapter 147</span><span><span>Last Read</span></span></span>
            <time>2025</time></a>"#;
        let got = parse_chapters(list);
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].id, "01K7");
        assert_eq!(got[0].key.number, Number::Chapter(147_000));

        let reader = r#"<img src="https://cdn/0147-001.png" alt="Page 1">
            <img src="/static/logo.png" alt="logo">"#;
        let pages = parse_pages(reader);
        assert_eq!(pages.len(), 1);
        assert_eq!(
            pages[0].referer.as_deref(),
            Some("https://weebcentral.com/")
        );
    }
}
