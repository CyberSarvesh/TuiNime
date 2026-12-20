//! Manga: sources, the per-chapter merge and page loading. Video code is not involved.

mod library;
mod mangadex;
mod mangapill;
mod pages;
mod weebcentral;

use async_trait::async_trait;

use super::Anime;

pub use library::{ChapterList, MangaLibrary, Pages};
pub use pages::PageStore;

/// Where a chapter sits. Numbered chapters sort by number; everything else is an extra
/// that goes after them and is never matched across sources.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum Number {
    /// In thousandths, so `10.5` sorts between 10 and 11.
    Chapter(i64),
    Extra(String),
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct ChapterKey {
    /// 0 when the source doesn't number by season.
    pub season: u32,
    pub number: Number,
}

/// One chapter as a single source lists it.
#[derive(Debug, Clone, PartialEq)]
pub struct SourceChapter {
    pub key: ChapterKey,
    pub id: String,
    pub group: Option<String>,
}

/// One chapter and every source that has it, best first.
#[derive(Debug, Clone, PartialEq)]
pub struct Chapter {
    pub key: ChapterKey,
    /// `(source index, that source's chapter)`.
    pub sources: Vec<(usize, SourceChapter)>,
}

impl Chapter {
    pub fn label(&self) -> String {
        label_for(&self.key)
    }
}

pub fn label_for(key: &ChapterKey) -> String {
    let number = match &key.number {
        Number::Chapter(n) => format!("{}", *n as f64 / 1000.0),
        Number::Extra(name) => name.clone(),
    };
    if key.season > 0 {
        format!("S{}·{number}", key.season)
    } else {
        number
    }
}

/// Read a key out of a label such as `Chapter 10.5` or `S2 - Chapter 3`. The number is the one
/// after `chapter`, `ch`, `episode` or `ep`; a label without any of those is an extra.
pub fn parse_key(label: &str) -> ChapterKey {
    let lower = label
        .to_lowercase()
        .replace("ch.", "ch ")
        .replace("ep.", "ep ");
    let words: Vec<&str> = lower.split_whitespace().collect();
    let digits = |w: &str| w.parse::<u32>().ok();
    let season = words
        .iter()
        .enumerate()
        .find_map(|(i, w)| match *w {
            "season" => words.get(i + 1).and_then(|n| digits(n)),
            w => w.strip_prefix('s').and_then(digits),
        })
        .unwrap_or(0);
    let number = words
        .windows(2)
        .filter(|w| matches!(w[0], "chapter" | "ch" | "episode" | "ep"))
        .find_map(|w| w[1].parse::<f64>().ok().filter(|n| n.is_finite()))
        .map(|n| Number::Chapter((n * 1000.0).round() as i64))
        .unwrap_or_else(|| Number::Extra(label.trim().to_string()));
    ChapterKey { season, number }
}

/// Words that number something other than the chapters themselves.
const NOT_CHAPTERS: [&str; 8] = [
    "extra", "omake", "special", "bonus", "side", "volume", "vol", "vol.",
];

/// Some series have their own word for a chapter (Black Clover's "Page 12", "Mission 12").
/// When most of a source's list is one word and a number, that number is the chapter's.
fn read_own_word(list: &mut [SourceChapter]) {
    fn split(c: &SourceChapter) -> Option<(String, i64)> {
        let Number::Extra(name) = &c.key.number else {
            return None;
        };
        let (word, number) = name.split_once(' ')?;
        let number = number.parse::<f64>().ok().filter(|n| n.is_finite())?;
        Some((word.to_lowercase(), (number * 1000.0).round() as i64))
    }
    let mut counts = std::collections::HashMap::new();
    for (word, _) in list.iter().filter_map(split) {
        *counts.entry(word).or_insert(0) += 1;
    }
    let total = list.len();
    let Some(own) = counts
        .into_iter()
        .find(|(word, n)| n * 2 > total && !NOT_CHAPTERS.contains(&word.as_str()))
        .map(|(word, _)| word)
    else {
        return;
    };
    for c in list {
        if let Some((_, number)) = split(c).filter(|(word, _)| *word == own) {
            c.key.number = Number::Chapter(number);
        }
    }
}

/// Union the sources' lists by chapter. `lists` is in preference order.
///
/// When one source numbers by season and another doesn't, their numbers can't be matched,
/// so only the longest list is used.
pub fn merge(lists: Vec<(usize, Vec<SourceChapter>)>) -> Vec<Chapter> {
    let mut lists: Vec<_> = lists.into_iter().filter(|(_, l)| !l.is_empty()).collect();
    for (_, list) in &mut lists {
        read_own_word(list);
    }
    let seasonal = |l: &[SourceChapter]| l.iter().any(|c| c.key.season > 0);
    if lists.iter().any(|(_, l)| seasonal(l)) && lists.iter().any(|(_, l)| !seasonal(l)) {
        // `max_by_key` keeps the last of equals, so reverse to prefer the earlier source
        lists = lists
            .into_iter()
            .rev()
            .max_by_key(|(_, l)| l.len())
            .into_iter()
            .collect();
    }
    // extras carry their source in the map key, so two sources' extras stay apart
    let mut chapters = std::collections::BTreeMap::new();
    for (source, list) in lists {
        for chapter in list {
            let apart = matches!(chapter.key.number, Number::Extra(_)).then_some(source);
            // several groups may translate one chapter; the first listed wins
            let have: &mut Vec<(usize, SourceChapter)> =
                chapters.entry((chapter.key.clone(), apart)).or_default();
            if have.iter().all(|(s, _)| *s != source) {
                have.push((source, chapter));
            }
        }
    }
    chapters
        .into_iter()
        .map(|((key, _), sources)| Chapter { key, sources })
        .collect()
}

/// One page image and the header its host wants.
#[derive(Debug, Clone, PartialEq)]
pub struct PageRef {
    pub url: String,
    pub referer: Option<String>,
}

#[async_trait]
pub trait MangaProvider: Send + Sync {
    fn name(&self) -> &'static str;
    /// This source's id for `manga` (whose `id` is its AniList id), if it has it.
    async fn find(&self, manga: &Anime) -> anyhow::Result<Option<String>>;
    async fn chapters(&self, id: &str) -> anyhow::Result<Vec<SourceChapter>>;
    async fn pages(&self, chapter_id: &str) -> anyhow::Result<Vec<PageRef>>;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(season: u32, thousandths: i64) -> ChapterKey {
        ChapterKey {
            season,
            number: Number::Chapter(thousandths),
        }
    }

    fn list(labels: &[&str]) -> Vec<SourceChapter> {
        labels
            .iter()
            .map(|l| SourceChapter {
                key: parse_key(l),
                id: l.to_string(),
                group: None,
            })
            .collect()
    }

    fn shape(chapters: &[Chapter]) -> Vec<(String, Vec<usize>)> {
        chapters
            .iter()
            .map(|c| (c.label(), c.sources.iter().map(|s| s.0).collect()))
            .collect()
    }

    #[test]
    fn labels_give_season_and_number() {
        assert_eq!(parse_key("Chapter 147"), key(0, 147_000));
        assert_eq!(parse_key("Chapter 10.5"), key(0, 10_500));
        assert_eq!(parse_key("S2 - Chapter 3"), key(2, 3_000));
        assert_eq!(parse_key("Season 3 Episode 1"), key(3, 1_000));
        assert_eq!(parse_key("Oneshot").number, Number::Extra("Oneshot".into()));
    }

    #[test]
    fn merge_unions_by_chapter_in_reading_order() {
        let merged = merge(vec![
            (0, list(&["Chapter 10", "Chapter 2"])),
            (1, list(&["Chapter 2", "Chapter 10.5", "Oneshot"])),
        ]);
        assert_eq!(
            shape(&merged),
            [
                ("2".to_string(), vec![0, 1]),
                ("10".to_string(), vec![0]),
                ("10.5".to_string(), vec![1]),
                ("Oneshot".to_string(), vec![1]),
            ]
        );
    }

    #[test]
    fn season_numbering_is_not_mixed_with_plain_numbering() {
        let merged = merge(vec![
            (0, list(&["Chapter 1"])),
            (1, list(&["S1 - Chapter 1", "S2 - Chapter 1"])),
        ]);
        assert_eq!(
            shape(&merged),
            [("S1·1".to_string(), vec![1]), ("S2·1".to_string(), vec![1])]
        );
    }

    #[test]
    fn number_follows_the_chapter_word() {
        assert_eq!(label_for(&parse_key("Chapter 12 Part 2")), "12");
        assert_eq!(label_for(&parse_key("Vol 3 Ch.7.5")), "7.5");
        assert_eq!(label_for(&parse_key("Episode 4")), "4");
        assert_eq!(label_for(&parse_key("Side Story 3")), "Side Story 3");
    }

    #[test]
    fn extras_are_not_merged_with_chapters_or_each_other() {
        let merged = merge(vec![
            (0, list(&["Chapter 3", "Side Story 3", "Extra"])),
            (1, list(&["Chapter 3", "Extra"])),
        ]);
        assert_eq!(
            shape(&merged),
            [
                ("3".to_string(), vec![0, 1]),
                ("Extra".to_string(), vec![0]),
                ("Extra".to_string(), vec![1]),
                ("Side Story 3".to_string(), vec![0]),
            ]
        );
    }

    #[test]
    fn a_series_own_word_for_chapter_is_read_as_the_number() {
        let merged = merge(vec![
            (0, list(&["Chapter 1", "Chapter 2"])),
            (1, list(&["Page 1", "Page 2", "Page 10", "Omake 1"])),
        ]);
        assert_eq!(
            shape(&merged),
            [
                ("1".to_string(), vec![0, 1]),
                ("2".to_string(), vec![0, 1]),
                ("10".to_string(), vec![1]),
                ("Omake 1".to_string(), vec![1]),
            ]
        );
    }

    #[test]
    fn extras_and_volumes_are_not_taken_for_chapters() {
        let merged = merge(vec![(0, list(&["Volume 1", "Volume 2"]))]);
        assert_eq!(merged[0].label(), "Volume 1");
        let merged = merge(vec![(0, list(&["Extra 1"]))]);
        assert_eq!(merged[0].label(), "Extra 1");
    }

    #[test]
    fn several_unnumbered_entries_all_survive() {
        let merged = merge(vec![(0, list(&["Oneshot", "Omake", "Prologue"]))]);
        assert_eq!(merged.len(), 3);
    }
}
