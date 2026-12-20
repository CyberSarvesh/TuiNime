//! MangaDex, through its public API. Matched by AniList id.

use std::time::Duration;

use anyhow::{Context, Result};
use async_trait::async_trait;
use serde_json::Value;
use tokio::{sync::Mutex, time::Instant};

use super::{parse_key, Anime, ChapterKey, MangaProvider, Number, PageRef, SourceChapter};

const API: &str = "https://api.mangadex.org";
const FEED_PAGE: u64 = 500;
/// The at-home (page list) endpoint allows 40 calls a minute.
const PAGES_EVERY: Duration = Duration::from_millis(1600);

pub struct MangaDex {
    client: reqwest::Client,
    last_pages: Mutex<Option<Instant>>,
}

impl MangaDex {
    pub fn new(client: reqwest::Client) -> Self {
        Self {
            client,
            last_pages: Mutex::new(None),
        }
    }

    /// GET JSON, waiting out one `429` if the server says how long.
    async fn get(&self, path: &str, query: &[(&str, &str)]) -> Result<Value> {
        for attempt in 0..2 {
            let resp = self
                .client
                .get(format!("{API}{path}"))
                .query(query)
                .send()
                .await
                .context("MangaDex request")?;
            if resp.status() == reqwest::StatusCode::TOO_MANY_REQUESTS && attempt == 0 {
                let wait = resp
                    .headers()
                    .get("retry-after")
                    .and_then(|v| v.to_str().ok())
                    .and_then(|v| v.parse::<u64>().ok())
                    .unwrap_or(5);
                tokio::time::sleep(Duration::from_secs(wait.min(30))).await;
                continue;
            }
            anyhow::ensure!(
                resp.status().is_success(),
                "MangaDex http {}",
                resp.status()
            );
            return resp.json().await.context("MangaDex json");
        }
        anyhow::bail!("MangaDex is rate limiting")
    }
}

/// The search hit whose AniList link is `anilist_id`.
fn match_search(search: &Value, anilist_id: &str) -> Option<String> {
    search["data"]
        .as_array()?
        .iter()
        .find(|m| m["attributes"]["links"]["al"].as_str() == Some(anilist_id))
        .and_then(|m| m["id"].as_str().map(str::to_string))
}

fn parse_feed(feed: &Value) -> Result<Vec<SourceChapter>> {
    let data = feed["data"].as_array().context("MangaDex feed shape")?;
    Ok(data
        .iter()
        .filter_map(|c| {
            let a = &c["attributes"];
            let readable = a["externalUrl"].is_null()
                && a["pages"].as_u64() != Some(0)
                && a["isUnavailable"].as_bool() != Some(true);
            if !readable {
                return None;
            }
            let key = match a["chapter"].as_str() {
                Some(n) => parse_key(&format!("chapter {n}")),
                None => ChapterKey {
                    season: 0,
                    number: Number::Extra(
                        a["title"]
                            .as_str()
                            .filter(|t| !t.is_empty())
                            .unwrap_or("Oneshot")
                            .to_string(),
                    ),
                },
            };
            let group = c["relationships"]
                .as_array()
                .into_iter()
                .flatten()
                .find(|r| r["type"] == "scanlation_group")
                .and_then(|r| r["attributes"]["name"].as_str())
                .map(str::to_string);
            Some(SourceChapter {
                key,
                id: c["id"].as_str()?.to_string(),
                group,
            })
        })
        .collect())
}

fn parse_pages(at_home: &Value) -> Result<Vec<PageRef>> {
    let base = at_home["baseUrl"].as_str().context("no page server")?;
    let hash = at_home["chapter"]["hash"]
        .as_str()
        .context("no page hash")?;
    let files = at_home["chapter"]["data"].as_array().context("no pages")?;
    Ok(files
        .iter()
        .filter_map(Value::as_str)
        .map(|file| PageRef {
            url: format!("{base}/data/{hash}/{file}"),
            referer: None,
        })
        .collect())
}

#[async_trait]
impl MangaProvider for MangaDex {
    fn name(&self) -> &'static str {
        "MangaDex"
    }

    async fn find(&self, manga: &Anime) -> Result<Option<String>> {
        let titles = std::iter::once(&manga.title).chain(&manga.alt_titles);
        for title in titles.take(3) {
            let found = self
                .get(
                    "/manga",
                    &[
                        ("title", title.as_str()),
                        ("limit", "20"),
                        ("order[relevance]", "desc"),
                    ],
                )
                .await?;
            if let Some(id) = match_search(&found, &manga.id) {
                return Ok(Some(id));
            }
        }
        Ok(None)
    }

    async fn chapters(&self, id: &str) -> Result<Vec<SourceChapter>> {
        let mut all = Vec::new();
        let mut offset = 0;
        loop {
            let feed = self
                .get(
                    &format!("/manga/{id}/feed"),
                    &[
                        ("translatedLanguage[]", "en"),
                        ("order[chapter]", "asc"),
                        ("includes[]", "scanlation_group"),
                        ("includeExternalUrl", "0"),
                        ("includeEmptyPages", "0"),
                        ("includeFuturePublishAt", "0"),
                        ("limit", &FEED_PAGE.to_string()),
                        ("offset", &offset.to_string()),
                    ],
                )
                .await?;
            all.extend(parse_feed(&feed)?);
            offset += FEED_PAGE;
            // the API refuses offsets past 10 000
            if offset >= feed["total"].as_u64().unwrap_or(0).min(10_000) {
                return Ok(all);
            }
        }
    }

    async fn pages(&self, chapter_id: &str) -> Result<Vec<PageRef>> {
        {
            let mut last = self.last_pages.lock().await;
            if let Some(last) = *last {
                tokio::time::sleep_until(last + PAGES_EVERY).await;
            }
            *last = Some(Instant::now());
        }
        parse_pages(
            &self
                .get(&format!("/at-home/server/{chapter_id}"), &[])
                .await?,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn matches_by_anilist_id_not_by_title() {
        let search = json!({ "data": [
            { "id": "colored", "attributes": { "links": null } },
            { "id": "real", "attributes": { "links": { "al": "105778" } } },
        ]});
        assert_eq!(match_search(&search, "105778"), Some("real".into()));
        assert_eq!(match_search(&search, "1"), None);
    }

    #[test]
    fn feed_keeps_only_readable_chapters() {
        let chapter = |id: &str, number: Value, external: Value, pages: u32| {
            json!({ "id": id, "attributes": {
                "chapter": number, "externalUrl": external, "pages": pages,
                "isUnavailable": false, "title": null
            }, "relationships": [
                { "type": "scanlation_group", "attributes": { "name": "Group" } }
            ]})
        };
        let feed = json!({ "data": [
            chapter("a", json!("10.5"), Value::Null, 20),
            chapter("b", json!("11"), json!("https://official"), 0),
            chapter("c", Value::Null, Value::Null, 5),
        ]});
        let got = parse_feed(&feed).unwrap();
        assert_eq!(got.len(), 2);
        assert_eq!(got[0].key.number, Number::Chapter(10_500));
        assert_eq!(got[0].group.as_deref(), Some("Group"));
        assert_eq!(got[1].key.number, Number::Extra("Oneshot".into()));
    }

    #[test]
    fn page_urls_are_built_from_the_page_server() {
        let at_home =
            json!({ "baseUrl": "https://node", "chapter": { "hash": "h", "data": ["1.png"] } });
        assert_eq!(
            parse_pages(&at_home).unwrap()[0].url,
            "https://node/data/h/1.png"
        );
    }
}
