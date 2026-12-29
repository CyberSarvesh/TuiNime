//! AniSkip — when an episode's opening and ending play, as marked by viewers.

use anyhow::{Context, Result};
use serde_json::Value;

const API: &str = "https://api.aniskip.com/v2/skip-times";
/// Anything shorter isn't worth a key press.
const SHORTEST: f64 = 5.0;
/// How far the length of the marked episode may be from this one. AniSkip itself allows about
/// 20 seconds, but with a longer or shorter cut the times are off by as much as the length is.
const SAME_CUT: f64 = 3.0;

/// A stretch of an episode that can be skipped, in seconds.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Skip {
    /// "intro" or "ending".
    pub what: &'static str,
    pub start: f64,
    pub end: f64,
}

#[derive(Clone)]
pub struct AniSkipClient {
    client: reqwest::Client,
}

impl AniSkipClient {
    pub fn new() -> Self {
        Self {
            client: super::http_client("tuinime/0.1"),
        }
    }

    /// Skips for an episode `duration` seconds long. The length matters: releases of the same
    /// episode are cut differently. Empty if nobody has marked this one.
    pub async fn skips(&self, mal_id: i64, episode: u32, duration: f64) -> Result<Vec<Skip>> {
        // `mixed-op` and `mixed-ed` have story playing under the credits, so they're left out
        let url = format!("{API}/{mal_id}/{episode}?types=op&types=ed&episodeLength={duration:.3}");
        let resp = self.client.get(url).send().await.context("AniSkip")?;
        if resp.status() == reqwest::StatusCode::NOT_FOUND {
            return Ok(Vec::new());
        }
        let body = resp.error_for_status().context("AniSkip")?.json().await;
        Ok(parse_skips(&body.context("AniSkip json")?, duration))
    }
}

impl Default for AniSkipClient {
    fn default() -> Self {
        Self::new()
    }
}

fn parse_skips(v: &Value, duration: f64) -> Vec<Skip> {
    let results = v["results"].as_array().map_or(&[][..], Vec::as_slice);
    results
        .iter()
        .filter_map(|r| {
            let what = match r["skipType"].as_str()? {
                "op" => "intro",
                "ed" => "ending",
                _ => return None,
            };
            if (r["episodeLength"].as_f64()? - duration).abs() > SAME_CUT {
                return None;
            }
            let start = r["interval"]["startTime"].as_f64()?.max(0.0);
            // landing on the very end would look like the stream breaking off
            let end = r["interval"]["endTime"].as_f64()?.min(duration - 1.0);
            (end - start >= SHORTEST).then_some(Skip { what, start, end })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn reads_openings_and_endings_that_fit_the_episode() {
        let cut = |length: f64, kind: &str, start: f64, end: f64| {
            json!({
                "skipType": kind,
                "interval": { "startTime": start, "endTime": end },
                "episodeLength": length,
            })
        };
        let mark = |kind: &str, start: f64, end: f64| cut(1442.0, kind, start, end);
        let v = json!({ "found": true, "results": [
            mark("op", 6.576, 96.576),
            mark("ed", 1360.0, 1450.0), // runs past the end
            mark("mixed-ed", 1300.0, 1390.0),
            mark("op", 96.0, 6.0),
            mark("ed", 1500.0, 1590.0),
            // marked on other cuts, so these are the wrong moments here
            cut(1433.0, "op", 47.0, 137.0),
            cut(1447.0, "op", 47.0, 137.0),
            json!({ "skipType": "op" }),
        ]});
        let skip = |what, start, end| Skip { what, start, end };
        assert_eq!(
            parse_skips(&v, 1440.0),
            [skip("intro", 6.576, 96.576), skip("ending", 1360.0, 1439.0)]
        );
        assert!(parse_skips(&json!({ "found": false, "results": [] }), 1440.0).is_empty());
        assert!(parse_skips(&json!("?"), 1440.0).is_empty());
    }
}
