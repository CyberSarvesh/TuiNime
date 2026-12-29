use anyhow::{Context, Result};
use async_trait::async_trait;
use serde::Deserialize;
use serde_json::json;

use super::traits::{Anime, MetadataProvider};

const ANILIST_API: &str = "https://graphql.anilist.co";

#[derive(Clone)]
pub struct AniListClient {
    client: reqwest::Client,
}

impl AniListClient {
    pub fn new() -> Self {
        Self {
            client: super::http_client("tuinime/0.1"),
        }
    }

    async fn query(&self, query: &str, variables: serde_json::Value) -> Result<serde_json::Value> {
        let resp = self
            .client
            .post(ANILIST_API)
            .json(&json!({ "query": query, "variables": variables }))
            .send()
            .await
            .context("AniList request")?;

        if !resp.status().is_success() {
            let status = resp.status();
            let body = resp.text().await.unwrap_or_default();
            anyhow::bail!("AniList http {status}: {body:.500}");
        }

        let v: serde_json::Value = resp.json().await.context("AniList json")?;
        if let Some(errors) = v.get("errors") {
            anyhow::bail!("AniList GraphQL errors: {errors}");
        }
        Ok(v)
    }

    fn map_media(m: &AnilistMedia) -> Anime {
        let title = m
            .title
            .english
            .clone()
            .or(m.title.romaji.clone())
            .or(m.title.native.clone())
            .unwrap_or_else(|| "Untitled".to_string());
        Anime {
            id: m.id.to_string(),
            title: title.clone(),
            description: m.description.clone().map(|d| strip_html(&d)),
            cover_image: m
                .cover_image
                .extra_large
                .clone()
                .or(m.cover_image.large.clone()),
            banner_image: m.banner_image.clone(),
            score: m.average_score.map(|s| s.clamp(0, 100) as u8),
            year: m.season_year,
            episodes: m.episodes,
            status: m.status.clone(),
            genres: m.genres.clone().unwrap_or_default(),
            has_manga: m
                .relations
                .as_ref()
                .is_some_and(|r| r.manga().next().is_some()),
            alt_titles: [&m.title.romaji, &m.title.english, &m.title.native]
                .into_iter()
                .flatten()
                .filter(|t| **t != title)
                .cloned()
                .collect(),
        }
    }
}

#[async_trait]
impl MetadataProvider for AniListClient {
    async fn trending(&self, limit: u8) -> Result<Vec<Anime>> {
        let q = r#"
            query ($perPage: Int) {
                Page(perPage: $perPage) {
                    media(sort: TRENDING_DESC, type: ANIME, isAdult: false) {
                        id
                        title { romaji english native }
                        description
                        coverImage { extraLarge large }
                        bannerImage
                        averageScore
                        seasonYear
                        episodes
                        status
                        genres
                    }
                }
            }
        "#;
        let v = self.query(q, json!({ "perPage": limit })).await?;
        let media: Vec<AnilistMedia> =
            serde_json::from_value(v["data"]["Page"]["media"].clone()).context("parse trending")?;
        Ok(media.iter().map(Self::map_media).collect())
    }

    async fn seasonal(&self, year: u16, season: &str, limit: u8) -> Result<Vec<Anime>> {
        let q = r#"
            query ($perPage: Int, $season: MediaSeason, $year: Int) {
                Page(perPage: $perPage) {
                    media(season: $season, seasonYear: $year, type: ANIME, sort: POPULARITY_DESC, isAdult: false) {
                        id
                        title { romaji english native }
                        description
                        coverImage { extraLarge large }
                        bannerImage
                        averageScore
                        seasonYear
                        episodes
                        status
                        genres
                    }
                }
            }
        "#;
        let v = self
            .query(
                q,
                json!({ "perPage": limit, "season": season.to_uppercase(), "year": year }),
            )
            .await?;
        let media: Vec<AnilistMedia> =
            serde_json::from_value(v["data"]["Page"]["media"].clone()).context("parse seasonal")?;
        Ok(media.iter().map(Self::map_media).collect())
    }

    async fn search(&self, query: &str, limit: u8) -> Result<Vec<Anime>> {
        let q = r#"
            query ($search: String, $perPage: Int) {
                Page(perPage: $perPage) {
                    media(search: $search, type: ANIME, isAdult: false) {
                        id
                        title { romaji english native }
                        description
                        coverImage { extraLarge large }
                        bannerImage
                        averageScore
                        seasonYear
                        episodes
                        status
                        genres
                        relations { edges { node { type format } } }
                    }
                }
            }
        "#;
        let v = self
            .query(q, json!({ "search": query, "perPage": limit }))
            .await?;
        let media: Vec<AnilistMedia> =
            serde_json::from_value(v["data"]["Page"]["media"].clone()).context("parse search")?;
        Ok(media.iter().map(Self::map_media).collect())
    }
}

impl Default for AniListClient {
    fn default() -> Self {
        Self::new()
    }
}

// --- My list ---

/// How far a show has aired.
#[derive(Debug, Clone, PartialEq)]
pub struct Aired {
    pub id: String,
    /// Episodes out so far, when AniList can tell.
    pub out: Option<u32>,
    pub status: Option<String>,
    /// Episodes planned in all.
    pub episodes: Option<u32>,
}

/// Most ids AniList takes in one page.
const PAGE: usize = 50;

impl AniListClient {
    pub async fn aired(&self, ids: &[i64]) -> Result<Vec<Aired>> {
        let q = "query ($ids: [Int], $perPage: Int) { Page(perPage: $perPage) { \
                 media(id_in: $ids, type: ANIME) \
                 { id status episodes nextAiringEpisode { episode } } } }";
        let mut all = Vec::new();
        for ids in ids.chunks(PAGE) {
            let v = self
                .query(q, json!({ "ids": ids, "perPage": PAGE }))
                .await?;
            let media = v["data"]["Page"]["media"].as_array();
            all.extend(media.context("parse aired")?.iter().filter_map(parse_aired));
        }
        Ok(all)
    }
}

// --- Skipping intros ---

impl AniListClient {
    /// MyAnimeList's id for a show, which is what AniSkip files its times under.
    pub async fn mal_id(&self, anime_id: i64) -> Result<Option<i64>> {
        let q = "query ($id: Int) { Media(id: $id, type: ANIME) { idMal } }";
        let v = self.query(q, json!({ "id": anime_id })).await?;
        Ok(v["data"]["Media"]["idMal"].as_i64())
    }
}

fn parse_aired(m: &serde_json::Value) -> Option<Aired> {
    let number = |v: &serde_json::Value| v.as_u64().and_then(|n| u32::try_from(n).ok());
    let status = m["status"].as_str();
    let episodes = number(&m["episodes"]);
    let out = match (number(&m["nextAiringEpisode"]["episode"]), status) {
        (Some(next), _) => Some(next.saturating_sub(1)),
        (None, Some("FINISHED")) => episodes,
        (None, Some("NOT_YET_RELEASED")) => Some(0),
        // on a break without a date: `episodes` is what's planned, not what's out
        _ => None,
    };
    Some(Aired {
        id: m["id"].as_i64()?.to_string(),
        out,
        status: status.map(str::to_string),
        episodes,
    })
}

// --- Manga ---

const MANGA_FIELDS: &str = "id type format title { romaji english native } description \
     coverImage { extraLarge large } bannerImage averageScore seasonYear status genres";

impl AniListClient {
    /// `sort` is an AniList `MediaSort`, such as `TRENDING_DESC`.
    pub async fn manga_list(&self, sort: &str, limit: u8) -> Result<Vec<Anime>> {
        let q = format!(
            "query ($perPage: Int, $sort: [MediaSort]) {{ Page(perPage: $perPage) {{ \
             media(sort: $sort, type: MANGA, format_in: [MANGA, ONE_SHOT], countryOfOrigin: \"JP\", isAdult: false) \
             {{ {MANGA_FIELDS} }} }} }}"
        );
        self.manga_page(&q, json!({ "perPage": limit, "sort": [sort] }))
            .await
    }

    pub async fn manga_search(&self, query: &str, limit: u8) -> Result<Vec<Anime>> {
        let q = format!(
            "query ($search: String, $perPage: Int) {{ Page(perPage: $perPage) {{ \
             media(search: $search, type: MANGA, format_in: [MANGA, ONE_SHOT], isAdult: false) \
             {{ {MANGA_FIELDS} }} }} }}"
        );
        self.manga_page(&q, json!({ "search": query, "perPage": limit }))
            .await
    }

    async fn manga_page(&self, query: &str, variables: serde_json::Value) -> Result<Vec<Anime>> {
        let v = self.query(query, variables).await?;
        let media: Vec<AnilistMedia> =
            serde_json::from_value(v["data"]["Page"]["media"].clone()).context("parse manga")?;
        Ok(media.iter().map(Self::map_media).collect())
    }

    /// The manga AniList relates to a show, the source work first.
    pub async fn related_manga(&self, anime_id: &str) -> Result<Vec<Anime>> {
        // ids AniList doesn't know (tests, stray state) have nothing related
        let Ok(id) = anime_id.parse::<i64>() else {
            return Ok(Vec::new());
        };
        let q = format!(
            "query ($id: Int) {{ Media(id: $id, type: ANIME) {{ relations {{ edges {{ \
             relationType node {{ {MANGA_FIELDS} }} }} }} }} }}"
        );
        let v = self.query(&q, json!({ "id": id })).await?;
        parse_related(&v["data"]["Media"]["relations"])
    }
}

fn parse_related(relations: &serde_json::Value) -> Result<Vec<Anime>> {
    let edges = relations["edges"].as_array().context("parse relations")?;
    let mut found = Vec::new();
    for edge in edges {
        let node = &edge["node"];
        if !is_manga(node["type"].as_str(), node["format"].as_str()) {
            continue;
        }
        let media: AnilistMedia =
            serde_json::from_value(node.clone()).context("parse related manga")?;
        let rank = match edge["relationType"].as_str() {
            Some("SOURCE") => 0,
            Some("ADAPTATION") => 1,
            Some("ALTERNATIVE") => 2,
            _ => 3,
        };
        found.push((rank, AniListClient::map_media(&media)));
    }
    found.sort_by_key(|(rank, _)| *rank);
    Ok(found.into_iter().map(|(_, m)| m).collect())
}

/// A comic, not a light novel (which AniList also files under `MANGA`).
fn is_manga(kind: Option<&str>, format: Option<&str>) -> bool {
    kind == Some("MANGA") && matches!(format, Some("MANGA" | "ONE_SHOT"))
}

#[derive(Debug, Deserialize)]
struct Relations {
    edges: Vec<RelationEdge>,
}

impl Relations {
    fn manga(&self) -> impl Iterator<Item = &RelationEdge> {
        self.edges
            .iter()
            .filter(|e| is_manga(e.node.kind.as_deref(), e.node.format.as_deref()))
    }
}

#[derive(Debug, Deserialize)]
struct RelationEdge {
    node: RelationNode,
}

#[derive(Debug, Deserialize)]
struct RelationNode {
    #[serde(rename = "type")]
    kind: Option<String>,
    format: Option<String>,
}

// --- AniList response shapes ---

#[derive(Debug, Deserialize)]
struct AnilistMedia {
    id: i64,
    title: AnilistTitle,
    description: Option<String>,
    #[serde(rename = "coverImage")]
    cover_image: AnilistCover,
    #[serde(rename = "bannerImage")]
    banner_image: Option<String>,
    #[serde(rename = "averageScore")]
    average_score: Option<i32>,
    #[serde(rename = "seasonYear")]
    season_year: Option<u16>,
    episodes: Option<u32>,
    status: Option<String>,
    genres: Option<Vec<String>>,
    relations: Option<Relations>,
}

#[derive(Debug, Deserialize)]
struct AnilistTitle {
    romaji: Option<String>,
    english: Option<String>,
    native: Option<String>,
}

#[derive(Debug, Deserialize)]
struct AnilistCover {
    #[serde(rename = "extraLarge")]
    extra_large: Option<String>,
    large: Option<String>,
}

fn strip_html(s: &str) -> String {
    // Cheap tag strip. `<br>` tags become newlines (they must be handled while stripping:
    // once tags are removed there is nothing left to replace).
    let mut out = String::with_capacity(s.len());
    let mut tag: Option<String> = None;
    for c in s.chars() {
        match (&mut tag, c) {
            (None, '<') => tag = Some(String::new()),
            (Some(t), '>') => {
                let name = t.trim_start_matches('/').trim().to_ascii_lowercase();
                if name == "br" || name.starts_with("br ") || name.starts_with("br/") {
                    out.push('\n');
                }
                tag = None;
            }
            (Some(t), c) => t.push(c),
            (None, c) => out.push(c),
        }
    }
    // Decode a few common entities (`&amp;` last so `&amp;lt;` stays literal)
    out.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#039;", "'")
        .replace("&amp;", "&")
}

#[cfg(test)]
mod tests {
    use super::{parse_aired, parse_related, strip_html};
    use serde_json::json;

    #[test]
    fn related_manga_puts_the_source_first_and_skips_novels() {
        let node = |id: u32, format: &str| {
            json!({
                "id": id, "type": "MANGA", "format": format,
                "title": { "english": format!("m{id}") }, "coverImage": {}
            })
        };
        let relations = json!({ "edges": [
            { "relationType": "SPIN_OFF", "node": node(1, "MANGA") },
            { "relationType": "SOURCE", "node": node(2, "NOVEL") },
            { "relationType": "ALTERNATIVE", "node": node(3, "MANGA") },
            { "relationType": "ADAPTATION", "node": node(4, "ONE_SHOT") },
            { "relationType": "SEQUEL", "node": { "id": 5, "type": "ANIME", "format": "TV",
                "title": {}, "coverImage": {} } },
        ]});
        let ids: Vec<String> = parse_related(&relations)
            .unwrap()
            .into_iter()
            .map(|m| m.id)
            .collect();
        assert_eq!(ids, ["4", "3", "1"]);
    }

    #[test]
    fn aired_counts_what_is_out_not_what_is_planned() {
        let out = |status: &str, episodes: Option<u32>, next: Option<u32>| {
            let next = next.map(|n| json!({ "episode": n }));
            let m = json!({ "id": 1, "status": status, "episodes": episodes,
                "nextAiringEpisode": next });
            parse_aired(&m).unwrap().out
        };
        assert_eq!(out("RELEASING", Some(24), Some(8)), Some(7));
        assert_eq!(out("FINISHED", Some(24), None), Some(24));
        assert_eq!(out("NOT_YET_RELEASED", Some(12), None), Some(0));
        assert_eq!(out("RELEASING", Some(24), None), None);
        assert_eq!(out("HIATUS", Some(24), None), None);
    }

    /// `cargo test live_aired -- --ignored --nocapture`
    #[tokio::test]
    #[ignore = "needs network"]
    async fn live_aired() {
        // more than one page of ids
        let mut ids: Vec<i64> = (1..=60).collect();
        ids.extend([21, 154587]);
        let got = super::AniListClient::new().aired(&ids).await.unwrap();
        println!("{} of {} ids", got.len(), ids.len());
        let find = |id: &str| got.iter().find(|a| a.id == id).unwrap();
        println!("{:?}", find("21"));
        assert!(find("21").out.unwrap() > 1100);
        assert_eq!(find("154587").out, Some(28));
    }

    #[test]
    fn br_tags_become_newlines() {
        assert_eq!(strip_html("a<br>b<br/>c<BR />d"), "a\nb\nc\nd");
    }

    #[test]
    fn strips_tags_and_decodes_entities() {
        assert_eq!(
            strip_html("<i>Tom &amp; Jerry</i> &quot;hi&quot;"),
            "Tom & Jerry \"hi\""
        );
    }
}
