# Manga support: design

Status: approved and implemented. The browse rows are limited to Japanese manga.

## Why

Go from watching a show to reading its manga without leaving tuinime, and browse manga in its own right.

## Goals

- A manga mode next to the anime mode: browse, search, chapter list, reader.
- On a show's page, say whether its manga can be read, and open it with `m`.
- Several sources with fallback, as the video side has.
- Resume reading where you stopped.

## Not in the first version

Downloads, two-page spreads, webtoon (long strip) handling, languages other than English, opening official reader links, tracking sync.

It fails if pages are unreadable, if `m` often leads to an empty list, or if anime features get worse.

## What the user sees

**Switching.** `Tab` on the browse screen toggles Anime and Manga, and the choice is remembered. Search looks in the current mode (`Tab` keeps its present meaning inside search). Manga rows: Continue Reading, Trending, Popular.

**A show's page.** A line under the title, loaded in the background like the episode grid:

| State | Line |
|---|---|
| looking | `Manga: checking…` |
| found | `Manga: 147 chapters · press m` |
| listed nowhere | `Manga: no English chapters found` |
| sources failed | `Manga: couldn't check · press m to retry` |
| no manga | no line, `m` does nothing |

If a show has several manga (story arcs, spin-offs), `m` lists them, the source work first.

**Search results** in anime mode carry a `manga` tag. It means a manga exists, not that chapters are available.

**Manga page.** Cover, description and a chapter grid. Each chapter remembers which sources have it.

**Reader.** Page scaled to a comfortable width, centred.

- `j`/`k` or wheel scroll, `+`/`-` zoom
- `Space`, `n` or `←` next page; `p` or `→` previous (arrows follow right-to-left reading)
- at the last page, next goes to the next chapter
- `Esc` back, `?` help
- status line: chapter, page, source, translation group

A failed page shows the reason and `r` to retry. The next two pages load ahead.

**Terminals without images.** The reader does not draw half-blocks. It says it needs Sixel, Kitty or iTerm2 images and names Windows Terminal. Browsing still works.

## Sources

| Order | Source | Matched by | Checked on 2026-12-20 |
|---|---|---|---|
| 1 | MangaDex (public API) | AniList ID | 8 of 8 test shows matched; many licensed titles have few or no readable chapters |
| 2 | WeebCentral (scraped) | AniList ID on the series page | Frieren: 147 chapter links, one page image fetched |
| 3 | MangaPill (scraped) | title, using the existing best-match rule | Frieren: chapters 1 to 147 listed, one page image fetched |

The two scraped sources were tried on one title only.

**Fallback works per chapter.** The chapter list is the union of all sources by chapter number. Each chapter is read from the first source in order that has it, and moves to the next if that fails.

Each source implements one trait: find the manga, list its chapters, list a chapter's pages (URL plus required headers). A source that fails is skipped and named in the status line.

## Approaches considered

**Where manga lives.** (A) a separate mode; (B) mixed into the anime screens; (C) only reachable from a show. Chosen: A plus the `m` jump from C. B crowds every screen; C can't browse manga.

**Where chapters come from.** MangaDex only is steadier but leaves popular titles empty. Chosen by the user: several sources with fallback.

**How sources combine.** (1) First source that lists the show wins, as for anime: simple, but a source with 4 scattered chapters would hide one with all of them. (2) Use whichever lists the most: still leaves gaps, and queries everything. (3) Union per chapter: most complete, but sources must number chapters alike. Proposed: 3.

## Constraints and risks

- Plain requests only. No CAPTCHA solving or bot-check bypass; a source that blocks is reported and skipped.
- MangaDex: identify the app, stay within its rate limits, honour `429`, credit MangaDex and the translation group.
- WeebCentral and MangaPill host licensed manga without permission and can change or vanish. This may also lead package repositories to reject tuinime.
- Numbering can differ between sources (seasons restarting at 1, split chapters). A source whose numbering clearly disagrees is used alone instead of merged.

## How it fits the code

- Upgrade `ratatui` 0.29 to 0.30, `ratatui-image` 3 to 12 and `crossterm` 0.28 to 0.29, as its own change.
- Keep the Windows Terminal fallback from the test viewer: when detection finds no images and `WT_SESSION` is set, use Sixel.
- A `MangaProvider` trait and aggregator beside the video ones; the video trait is unchanged.
- AniList queries take a media type and ask for relations (`SOURCE`, `ADAPTATION`, `ALTERNATIVE` to manga and one-shots).
- Pages are decoded and encoded off the render path, cached on disk separately from posters, capped at 500 MB.
- `state.json` gains the mode and reading positions, with defaults so old files still load.

## Order of work

Each step is usable and merged on its own.

1. Library upgrade; anime behaves as before.
2. Manga mode and reader with MangaDex.
3. WeebCentral and MangaPill with per-chapter fallback.
4. The `m` jump and search tags.

## Testing

Parsers and the merge rule against saved sample responses; screens against the off-screen buffer as now; live source checks as ignored tests. Readability and scrolling are checked by eye in Windows Terminal.

## Left to the builder

Layout details, spinner and error wording, cache eviction order, default zoom.
