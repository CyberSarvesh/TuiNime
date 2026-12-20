//! MangaPill (scraped). No AniList ids, so only an exact title match counts.

use anyhow::{Context, Result};
use async_trait::async_trait;
use scraper::{Html, Selector};

use super::{parse_key, Anime, MangaProvider, PageRef, SourceChapter};

const SITE: &str = "https://mangapill.com";

pub struct MangaPill {
    client: reqwest::Client,
}

impl MangaPill {
    pub fn new(client: reqwest::Client) -> Self {
        Self { client }
    }

    async fn get(&self, path: &str, query: &[(&str, &str)]) -> Result<String> {
        let resp = self
            .client
            .get(format!("{SITE}{path}"))
            .query(query)
            .send()
            .await
            .context("MangaPill request")?;
        anyhow::ensure!(
            resp.status().is_success(),
            "MangaPill http {}",
            resp.status()
        );
        Ok(resp.text().await?)
    }
}

fn selector(css: &str) -> Selector {
    Selector::parse(css).expect("valid selector")
}

fn normalize(title: &str) -> String {
    title
        .chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

/// The path of the result whose title, or other title, is one of `names`.
fn match_search(html: &str, names: &[&str]) -> Option<String> {
    let wanted: Vec<String> = names
        .iter()
        .map(|n| normalize(n))
        .filter(|n| !n.is_empty())
        .collect();
    let line = selector("div");
    Html::parse_document(html)
        .select(&selector("a[href^='/manga/']"))
        .find(|a| {
            a.select(&line)
                .any(|d| wanted.contains(&normalize(&d.text().collect::<String>())))
        })
        .and_then(|a| a.attr("href").map(str::to_string))
}

fn parse_chapters(html: &str) -> Vec<SourceChapter> {
    Html::parse_document(html)
        .select(&selector("a[href^='/chapters/']"))
        .filter_map(|a| {
            let text: String = a.text().collect();
            Some(SourceChapter {
                key: parse_key(&text),
                id: a.attr("href")?.to_string(),
                group: None,
            })
        })
        .collect()
}

fn parse_pages(html: &str) -> Vec<PageRef> {
    Html::parse_document(html)
        .select(&selector("img.js-page"))
        .filter_map(|img| img.attr("data-src"))
        .map(|url| PageRef {
            url: url.to_string(),
            referer: Some(format!("{SITE}/")),
        })
        .collect()
}

#[async_trait]
impl MangaProvider for MangaPill {
    fn name(&self) -> &'static str {
        "MangaPill"
    }

    async fn find(&self, manga: &Anime) -> Result<Option<String>> {
        let names: Vec<&str> = std::iter::once(&manga.title)
            .chain(&manga.alt_titles)
            .map(String::as_str)
            .collect();
        for title in names.iter().take(2) {
            let html = self.get("/search", &[("q", title)]).await?;
            if let Some(path) = match_search(&html, &names) {
                return Ok(Some(path));
            }
        }
        Ok(None)
    }

    async fn chapters(&self, id: &str) -> Result<Vec<SourceChapter>> {
        Ok(parse_chapters(&self.get(id, &[]).await?))
    }

    async fn pages(&self, chapter_id: &str) -> Result<Vec<PageRef>> {
        Ok(parse_pages(&self.get(chapter_id, &[]).await?))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backend::manga::Number;

    const SEARCH: &str = r#"<div><a href="/manga/9/frieren-doujin" class="mb-2">
        <div>Sousou no Frieren Anthology</div></a></div>
        <div><a href="/manga/5035/sousou-no-frieren" class="relative block"><figure></figure></a>
        <a href="/manga/5035/sousou-no-frieren" class="mb-2"><div>Sousou no Frieren</div>
        <div>Frieren - Beyond Journey&#39;s End</div></a></div>"#;

    #[test]
    fn only_an_exact_title_matches() {
        let hit = Some("/manga/5035/sousou-no-frieren".to_string());
        assert_eq!(match_search(SEARCH, &["Sousou no Frieren"]), hit);
        assert_eq!(
            match_search(SEARCH, &["Frieren: Beyond Journey's End"]),
            hit
        );
        assert_eq!(match_search(SEARCH, &["Frieren"]), None);
    }

    #[test]
    fn chapters_and_pages_come_from_the_markup() {
        let list = r#"<a href="/chapters/5035-10147000/sousou-no-frieren-chapter-147" title="t">Chapter 147</a>"#;
        let got = parse_chapters(list);
        assert_eq!(got[0].key.number, Number::Chapter(147_000));
        assert_eq!(
            got[0].id,
            "/chapters/5035-10147000/sousou-no-frieren-chapter-147"
        );

        let reader =
            r#"<img class="js-page" data-src="https://cdn/1.jpeg" alt="p"><img data-src="x">"#;
        let pages = parse_pages(reader);
        assert_eq!(pages.len(), 1);
        assert_eq!(pages[0].url, "https://cdn/1.jpeg");
    }
}
