# Changelog

What changed for people using TuiNime. Version numbers follow the rules in [PUBLISHING.md](PUBLISHING.md#version-numbers).

## Unreleased

Planned as 0.2.0.

### Added

- My list: save shows and manga with <kbd>a</kbd>, and see how many episodes or chapters came out since you last opened them.
- Shows remember the episode and the second you stopped at, and carry on from there. Watched episodes are dimmed.
- Skip intros and endings with <kbd>Tab</kbd> in mpv, when [AniSkip](https://github.com/aniskip) has times for that episode.
- The next episode starts by itself after a 5 second countdown you can cancel.
- Manga mode: browse and search manga, switched with <kbd>Tab</kbd>.
- A show's page says how many chapters of its manga can be read; <kbd>m</kbd> opens it.
- A built-in reader with scrolling, zoom, two pages side by side and resume.
- Pages fill the screen above a single line, which <kbd>i</kbd> hides.
- The chapter list dims chapters you have read, marks where you stopped, and goes to a chapter number you type.
- Terminals without image support open chapters in mpv.
- Chapters from MangaDex, WeebCentral and MangaPill, merged chapter by chapter.
- Install with Scoop on Windows.

### Changed

- <kbd>p</kbd> on browse carries on with a show you have started instead of playing episode 1.
- Browse shows much bigger posters without boxes around them. Rows that don't fit are named at the bottom.
- The details and manga pages have a bigger cover with the year, score and genres under it, and the episode or chapter box is only as tall as it needs to be.

### Fixed

- Jumping to a part of an episode that isn't loaded yet no longer lands up to 3 seconds late.
- Every row on browse shows posters; with three rows, some showed only text.
- mpv no longer keeps playing after tuinime is closed with <kbd>Ctrl</kbd>+<kbd>C</kbd>.
- A video that mpv can't play is reported as an error instead of "playback finished".
- A search with no results asks AniList once instead of repeating.
- The offline list no longer shows a made-up "One Piece (Continue)" entry.

## 0.1.0 - 2026-11-16

First release: browse trending and seasonal anime, search, pick an episode and play it in mpv, with posters, themes and sub or dub.
