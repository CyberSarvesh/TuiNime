//! Settings and history kept between runs, in `<config dir>/tuinime/state.json`.

use std::{
    collections::{BTreeSet, HashMap},
    path::{Path, PathBuf},
};

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

use crate::backend::Anime;
use crate::frontend::theme::ThemeKind;

/// Most shows kept in "Continue Watching".
pub const MAX_CONTINUE: usize = 20;

/// Everything saved. Every field has a default, so older or partial files still load.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Saved {
    pub theme: ThemeKind,
    pub dub: bool,
    pub recent_searches: Vec<String>,
    pub continue_watching: Vec<Anime>,
    /// Where watching stopped, by anime id.
    pub watching: HashMap<String, Stopped>,
    /// Episodes watched to the end, by anime id.
    pub watched: HashMap<String, BTreeSet<String>>,
    /// My list, newest first.
    pub list: Vec<Listed>,
    /// Browsing manga rather than anime.
    pub manga_mode: bool,
    pub continue_reading: Vec<Anime>,
    /// Where reading stopped, by manga id.
    pub reading: HashMap<String, Bookmark>,
    /// Chapters read to the end, by manga id.
    pub read: HashMap<String, BTreeSet<String>>,
    /// The reader was switched from two pages to one.
    pub single_page: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Bookmark {
    pub chapter: String,
    pub page: usize,
}

/// A title on my list.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Listed {
    pub item: Anime,
    #[serde(default)]
    pub manga: bool,
    /// The last episode or chapter there was when it was opened: season (0 without seasons) and
    /// number in thousandths. `None` until the first check.
    #[serde(default)]
    pub seen: Option<(u32, i64)>,
    /// Episodes aired so far (shows only).
    #[serde(default)]
    pub out: Option<u32>,
    /// How many came out since.
    #[serde(default)]
    pub new: u32,
    /// When its chapters were last looked up, in Unix seconds (manga only).
    #[serde(default)]
    pub checked: u64,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Stopped {
    /// The source's own episode label, e.g. "12.5".
    pub episode: String,
    /// 0 when it was watched to the end or barely started.
    pub seconds: u64,
}

/// `<config dir>/tuinime/state.json` (e.g. `%APPDATA%\tuinime\state.json` on Windows).
pub fn default_path() -> Option<PathBuf> {
    dirs::config_dir().map(|d| d.join("tuinime").join("state.json"))
}

/// Read saved state; a missing or unreadable file gives the defaults.
pub fn load(path: &Path) -> Saved {
    match std::fs::read_to_string(path) {
        Ok(text) => serde_json::from_str(&text).unwrap_or_else(|e| {
            tracing::warn!("ignoring unreadable {}: {e}", path.display());
            Saved::default()
        }),
        Err(_) => Saved::default(),
    }
}

/// Write state via a temp file + rename, so a crash mid-write can't leave a broken file.
pub fn save(path: &Path, saved: &Saved) -> Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).with_context(|| format!("create {}", dir.display()))?;
    }
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, serde_json::to_vec_pretty(saved)?)
        .with_context(|| format!("write {}", tmp.display()))?;
    std::fs::rename(&tmp, path).with_context(|| format!("replace {}", path.display()))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::frontend::ui::testkit::anime;

    fn temp_path() -> PathBuf {
        std::env::temp_dir()
            .join(format!("tuinime-test-{}", uuid::Uuid::new_v4()))
            .join("state.json")
    }

    #[test]
    fn round_trips() {
        let path = temp_path();
        let saved = Saved {
            theme: ThemeKind::Paper,
            dub: true,
            recent_searches: vec!["frieren".into()],
            continue_watching: vec![anime("Frieren")],
            watching: [(
                "2".to_string(),
                Stopped {
                    episode: "12.5".into(),
                    seconds: 754,
                },
            )]
            .into(),
            watched: [("2".to_string(), ["12".to_string()].into())].into(),
            list: vec![Listed {
                item: anime("Frieren"),
                manga: true,
                seen: Some((1, 10500)),
                out: Some(12),
                new: 2,
                checked: 7,
            }],
            manga_mode: true,
            continue_reading: vec![anime("Frieren manga")],
            reading: [(
                "1".to_string(),
                Bookmark {
                    chapter: "10.5".into(),
                    page: 3,
                },
            )]
            .into(),
            read: [("1".to_string(), ["9".to_string()].into())].into(),
            single_page: true,
        };
        save(&path, &saved).unwrap();
        assert_eq!(load(&path), saved);
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn missing_partial_or_broken_files_fall_back_to_defaults() {
        let path = temp_path();
        assert_eq!(load(&path), Saved::default());
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, r#"{"dub": true}"#).unwrap();
        assert_eq!(
            load(&path),
            Saved {
                dub: true,
                ..Saved::default()
            }
        );
        std::fs::write(&path, "not json {").unwrap();
        assert_eq!(load(&path), Saved::default());
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }
}
