# Manga Support Implementation Plan

> **For agentic workers:** execute with superpowers:executing-plans, task by task.

**Goal:** Manga mode and reader with several sources, and `m` from a show to its manga.

**Architecture:** `backend/manga/` holds a `MangaProvider` trait, three sources, the per-chapter merge and a page store. The frontend swaps its browse rows by mode and adds a manga page and a reader, with their key handling in `frontend/manga.rs`.

**Spec:** `docs/superpowers/specs/2026-12-20-manga-support-design.md`

## Global Constraints

- ratatui 0.30, ratatui-image 12, crossterm 0.29.
- Plain requests only; no CAPTCHA or bot-check bypass. Identify as `tuinime/<version>`.
- English chapters. Credit MangaDex and the translation group on screen.
- No half-block pages. Page cache capped at 500 MB, separate from posters.
- Old `state.json` files still load.

## Review Focus

- A chapter numbered `10.5`, or a oneshot with no number: listed, ordered correctly, not merged into `10`.
- A source numbering by season beside one that does not: not mixed.
- All sources fail against all sources finding nothing: different messages.
- A slow page or chapter reply arriving after the reader moved on: ignored.
- A tiny window: nothing panics.

## Tasks

1. **Libraries.** Upgrade, fix API changes, Windows Terminal Sixel fallback (`widgets/poster.rs::detect_picker`). Test: `only_a_silent_windows_terminal_is_forced_to_sixel`; existing suite.
2. **Backend.** `trait MangaProvider { name; find(&Anime) -> Option<String>; chapters(id) -> Vec<SourceChapter>; pages(id) -> Vec<PageRef> }`, `merge(Vec<(usize, Vec<SourceChapter>)>) -> Vec<Chapter>`, `MangaLibrary { chapters(&Anime) -> ChapterList; pages(&Chapter, skip) -> Pages }`, MangaDex, `PageStore { fetch(&PageRef) -> Bytes }`, AniList manga queries. Tests: merge order, decimals, season disagreement, fallback to next source, all-failed against none-found, MangaDex parsing, cache cap.
3. **Frontend.** `Tab` mode, manga rows, search by mode, manga page, reader, resume. Screen tests for each, including no-image terminals, stale replies and tiny windows.
4. **Fallback sources.** WeebCentral and MangaPill, parsers tested on trimmed real markup, live checks ignored. MangaPill matches exact titles only.
5. **Jump and tags.** Manga line on a show's page, `m`, several-manga picker, `manga` tag in search. Screen tests for each state.

Each task: failing test, implement, `cargo fmt`, `cargo clippy --all-targets -- -D warnings`, `cargo test`, commit.
