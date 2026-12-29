<div align="center">

<img src="docs/media/banner.png" alt="tuinime — anime and manga, in your terminal" width="100%">

### ฅ^•ﻌ•^ฅ &nbsp; anime and manga, in your terminal &nbsp; ฅ^•ﻌ•^ฅ

**Watch anime and read manga from one app. Browse, search, pick an episode or chapter, and press Enter.**<br>
A cozy, poster-first TUI for Windows, macOS and Linux. Anime plays in [mpv](https://mpv.io); manga opens right in the terminal, or in mpv if yours can't show images.

[![Rust](https://img.shields.io/badge/rust-stable-d6a762?style=flat-square&logo=rust&logoColor=white)](https://www.rust-lang.org)
[![ratatui](https://img.shields.io/badge/built%20with-ratatui-8eb8ff?style=flat-square)](https://ratatui.rs)
[![mpv](https://img.shields.io/badge/plays%20in-mpv-8ec07c?style=flat-square)](https://mpv.io)
[![platforms](https://img.shields.io/badge/linux%20·%20macOS%20·%20windows-a89984?style=flat-square)](#-quick-start)
[![license](https://img.shields.io/badge/license-MIT-d5c4a1?style=flat-square)](LICENSE)

⭐ **Like it? Star the repo** — it helps others find tuinime. Want to help out? See [CONTRIBUTING](CONTRIBUTING.md).

<br>

<img src="docs/media/demo.gif" alt="tuinime demo: browsing trending shows, searching for Frieren, opening its episode list, the help popup, and switching themes" width="100%">

<sub>Recorded from the real app with live data — trending, search and the Frieren episode list are what the services returned that day.</sub>

</div>

---

<details>
<summary><b>📖 Contents</b></summary>

- [✨ Features](#-features)
- [💻 Works with your setup](#-works-with-your-setup)
- [📸 A closer look](#-a-closer-look)
- [🚀 Quick start](#-quick-start)
- [⌨️ Keys](#️-keys)
- [📖 Manga](#-manga)
- [🧭 How it works](#-how-it-works)
- [📡 Video sources](#-video-sources)
- [⚙️ Configuration & files](#️-configuration--files)
- [🛠️ Development](#️-development)
- [🩺 Troubleshooting](#-troubleshooting)
- [💛 Credits](#-credits)

</details>

> [!NOTE]
> **Manga is not in the released `0.1.0` yet.** The installers, Homebrew and Scoop give you anime only until `0.2.0` comes out. To get manga, resume, skipping intros and the next-episode countdown now, install with [Rust](https://rustup.rs): `cargo install --locked --git https://github.com/CyberSarvesh/TuiNime tuinime`

## ✨ Features

<table>
<tr>
<td width="50%" valign="top">

### 📺 Watch anime
Pick an episode and it plays in mpv, **sub or dub**. tuinime remembers the second you stopped at, dims what you've watched, and starts the next episode by itself. <kbd>Tab</kbd> skips intros and endings.

</td>
<td width="50%" valign="top">

### 📖 Read manga
Press <kbd>Tab</kbd> for manga, or <kbd>m</kbd> on a show to open the manga it came from. Two pages side by side, zoom, read marks, and chapters merged from three sources. [More](#-manga)

</td>
</tr>
<tr>
<td width="50%" valign="top">

### 🎴 Poster-first browsing
A big hero panel for whatever you're hovering, rows of **Trending Now** and **Popular This Season** underneath, **Continue Watching** once you've played something, and **My List** for what you save with <kbd>a</kbd>, marked when a new episode or chapter is out. Real cover art in the terminal — sharp on Kitty / Sixel / iTerm2, and still there (as half-blocks) everywhere else.

</td>
<td width="50%" valign="top">

### 🔎 Search as you type
Results appear while you type, with posters, score, year and genres. Recent searches are one keypress away, and a slow old search can never overwrite a newer one.

</td>
</tr>
<tr>
<td valign="top">

### 🗂️ Real episode picker
A full details page with poster, synopsis, alternate titles and an episode grid you move through with the arrow keys. Toggle **sub ↔ dub** with <kbd>s</kbd>.

</td>
<td valign="top">

### 🛟 Sources that fall back
If one source is blocked or broken, tuinime finds the **same show and episode** on the next one and plays from there — and tells you which one it used.

</td>
</tr>
<tr>
<td valign="top">

### 🎨 Three themes, remembered
**cozy** (warm café), **midnight** (cool blue) and **paper** (light). Your theme, sub/dub choice, recent searches and continue-watching survive restarts.

</td>
<td valign="top">

### 🖱️ Keyboard *and* mouse
Vim keys, arrow keys, <kbd>?</kbd> for help anywhere. Click to select, click again to open or play; the wheel scrolls whatever list you're in.

</td>
</tr>
<tr>
<td valign="top">

### ⚡ Never freezes
Every network call runs in the background with timeouts; spinners show what's loading and errors show up in red at the bottom instead of crashing.

</td>
<td valign="top">

### 📐 Fits any window
The layout resizes with your terminal: posters keep their shape, cards stretch to fill rows, and key hints step aside on narrow windows.

</td>
</tr>
</table>

## 💻 Works with your setup

There are builds for **Windows** (x64), **macOS** (Intel and Apple silicon) and **Linux** (x64 and ARM). What you see depends on your terminal, and tuinime checks that at startup:

| Your terminal | Posters | Anime | Manga |
|---|---|---|---|
| **Shows images** (Kitty, Sixel or iTerm2 images): Windows Terminal, Kitty, WezTerm, iTerm2, foot… | full pictures | in mpv | in the terminal |
| **Doesn't show images**: macOS Terminal, Alacritty… | block art | in mpv | in an mpv window |
| **Over SSH** | same as above | no, mpv would open on the other machine | only if your terminal shows images |

Everywhere, anime needs [mpv](#mpv) installed.

Manga and resuming an episode have only been tried on Windows so far. They are built to work the same on macOS and Linux, but nobody has confirmed that yet; if something doesn't work, please [open an issue](https://github.com/CyberSarvesh/TuiNime/issues).

## 📸 A closer look

<table>
<tr>
<td width="50%"><img src="docs/media/browse.png" alt="Browse screen with hero panel and rows of shows"><p align="center"><b>Browse</b> — hero panel + rows</p></td>
<td width="50%"><img src="docs/media/details.png" alt="Details page for Frieren with a 28-episode grid"><p align="center"><b>Details</b> — synopsis + episode grid</p></td>
</tr>
<tr>
<td><img src="docs/media/search.png" alt="Live search results for 'frieren'"><p align="center"><b>Search</b> — results as you type</p></td>
<td><img src="docs/media/help.png" alt="Help popup listing every key"><p align="center"><b>Help</b> — press <kbd>?</kbd> anywhere</p></td>
</tr>
</table>

<details>
<summary><b>🎨 The three themes</b> — press <kbd>t</kbd> to cycle</summary>
<br>

| cozy | midnight | paper |
|:---:|:---:|:---:|
| <img src="docs/media/browse.png" alt="cozy theme"> | <img src="docs/media/theme-midnight.png" alt="midnight theme"> | <img src="docs/media/theme-paper.png" alt="paper theme"> |

</details>

## 🚀 Quick start

### Install

**Windows** (PowerShell):

```powershell
powershell -ExecutionPolicy Bypass -c "irm https://github.com/CyberSarvesh/TuiNime/releases/latest/download/tuinime-installer.ps1 | iex"
```

**Windows** ([Scoop](https://scoop.sh), installs mpv too):

```powershell
scoop bucket add extras
scoop bucket add tuinime https://github.com/CyberSarvesh/scoop-bucket
scoop install tuinime
```

**macOS / Linux** (Homebrew):

```bash
brew install CyberSarvesh/tap/tuinime
```

**macOS / Linux** (without Homebrew):

```bash
curl --proto '=https' --tlsv1.2 -LsSf https://github.com/CyberSarvesh/TuiNime/releases/latest/download/tuinime-installer.sh | sh
```

**Any OS** (with [Rust](https://rustup.rs)):

```bash
cargo install --locked --git https://github.com/CyberSarvesh/TuiNime tuinime
```

#### Coming soon

These don't work yet, so use one of the options above for now.

| Package manager | Status |
|---|---|
| winget (Windows) | [Submitted](https://github.com/microsoft/winget-pkgs/pull/481382), waiting for review |
| AUR (Arch Linux) | Not published yet |
| crates.io (`cargo install tuinime`, `cargo binstall`) | Not published yet |

### mpv

tuinime plays video in [mpv](https://mpv.io/installation/), and shows manga in it when the terminal has no images, so it needs to be on your `PATH`. Scoop installs it for you; the other installers don't, so install it separately:

```bash
winget install shinchiro.mpv   # Windows
brew install mpv               # macOS
sudo apt install mpv           # Debian / Ubuntu
```

### From source

With a recent stable [Rust](https://rustup.rs) toolchain, from this folder:

```bash
cargo run --release      # try it
cargo install --path .   # or install the tuinime command
```

> [!TIP]
> For crisp posters use a terminal with an image protocol — Kitty graphics, Sixel or iTerm2 (e.g. **Kitty**, **WezTerm**, **iTerm2**, **foot**). tuinime asks the terminal what it supports at startup and falls back to half-block art otherwise.

## ⌨️ Keys

<table>
<tr><th>Browse</th><th>Details</th><th>Search</th></tr>
<tr valign="top">
<td>

| key | does |
|---|---|
| <kbd>←</kbd><kbd>→</kbd> / <kbd>h</kbd><kbd>l</kbd> | move along a row |
| <kbd>↑</kbd><kbd>↓</kbd> / <kbd>k</kbd><kbd>j</kbd> | switch rows |
| <kbd>Enter</kbd> | open details |
| <kbd>p</kbd> | play, or carry on where you stopped |
| <kbd>/</kbd> | search |
| <kbd>a</kbd> | add to my list, or take off |
| <kbd>t</kbd> | next theme |
| <kbd>q</kbd> | quit |

</td>
<td>

| key | does |
|---|---|
| arrows / <kbd>hjkl</kbd> | pick an episode |
| <kbd>PgUp</kbd><kbd>PgDn</kbd> | jump |
| <kbd>g</kbd> / <kbd>G</kbd> | first / last |
| <kbd>Enter</kbd> / <kbd>p</kbd> | play it |
| <kbd>s</kbd> | sub ↔ dub |
| <kbd>a</kbd> | add to my list, or take off |
| <kbd>[</kbd> <kbd>]</kbd> | scroll synopsis |
| <kbd>r</kbd> | retry episodes |
| <kbd>Esc</kbd> | back |

</td>
<td>

| key | does |
|---|---|
| *type* | live results |
| <kbd>↑</kbd><kbd>↓</kbd> / <kbd>Tab</kbd> | pick a result |
| <kbd>Enter</kbd> | open it |
| <kbd>Esc</kbd> | clear, then leave |
| <kbd>Ctrl</kbd>+<kbd>U</kbd> | clear |
| <kbd>F1</kbd> | help |

</td>
</tr>
</table>

**Anywhere:** <kbd>?</kbd> help · <kbd>Ctrl</kbd>+<kbd>C</kbd> quit · mouse click selects, click again opens/plays · wheel scrolls. While mpv plays, <kbd>Esc</kbd> stops it.

**Where you stopped:** a show reopens on the episode you were watching (`▸`) and playing it carries on from the same second. An episode counts as watched once 90% has played, even if you skip the ending, and is dimmed in the list. Stopping within the first 30 seconds starts it over next time.

**Skip intros and endings:** when mpv says "Tab: skip intro" (or ending), <kbd>Tab</kbd> in mpv's window jumps past it. The times are marked by viewers on [AniSkip](https://github.com/aniskip), so not every episode has them and some are a few seconds off. tuinime leaves out times made for a longer or shorter cut of the episode. To look them up it sends AniSkip the show, the episode number and its length.

**Next episode:** when an episode plays to its end, the next one starts after 5 seconds. <kbd>Enter</kbd> starts it at once, any other key cancels.

**My list:** <kbd>a</kbd> saves a show or manga, and <kbd>a</kbd> again takes it off. "2 new" on a saved title means that many episodes or chapters came out since you last opened it.

- Shows are checked at start and every 30 minutes. The count follows the original airing on AniList, so stream sites and dubs can be behind; an episode the source doesn't have yet stays marked.
- Manga are checked while you browse manga, each at most every 6 hours, because every source has to be asked.
- A new season is a separate title on AniList, so save it separately.

## 📖 Manga

Press <kbd>Tab</kbd> on the browse screen to switch between anime and manga. A show's page says how many chapters of its manga can be read; press <kbd>m</kbd> to open it.

On a screen at least 100 columns wide the reader shows two pages side by side, right page first, with the cover and printed spreads on their own.

The built-in reader needs a terminal that draws images (Sixel, Kitty or iTerm2). On Windows, use **Windows Terminal**. In a terminal without images, such as macOS Terminal, chapters open in an mpv window instead: <kbd>←</kbd> next page, <kbd>→</kbd> back, <kbd>↑</kbd><kbd>↓</kbd> scroll, <kbd>+</kbd><kbd>-</kbd> zoom, and in tuinime <kbd>←</kbd><kbd>→</kbd> change chapter. This needs a desktop session, so it doesn't work over SSH.

| key | does |
|---|---|
| <kbd>0</kbd>–<kbd>9</kbd> | go to that chapter number |
| <kbd>Enter</kbd> | read the highlighted chapter |
| <kbd>a</kbd> | add to my list, or take off |
| <kbd>j</kbd> <kbd>k</kbd> / wheel | scroll the page |
| <kbd>Space</kbd> / <kbd>n</kbd> / <kbd>←</kbd> | next page (manga reads right to left) |
| <kbd>p</kbd> / <kbd>→</kbd> | previous page |
| <kbd>+</kbd> <kbd>-</kbd> | zoom |
| <kbd>d</kbd> | one page ↔ two side by side |
| <kbd>i</kbd> | hide or show the line under the page |
| <kbd>Esc</kbd> | back |

In the chapter list, chapters you have read to the end are dimmed and `▸` marks where you stopped.

Chapters are English and come from three sources, merged chapter by chapter:

| source | notes |
|---|---|
| **MangaDex** | Public API. Tried first. Many licensed titles have few or no chapters. Pages are credited to the translating group. |
| **WeebCentral** | Scraped, unofficial. Hosts licensed manga without permission and can break or disappear. |
| **MangaPill** | Same caveats as WeebCentral; matched by exact title only. |

tuinime uses ordinary requests only. If a source blocks it, that source is skipped.

## 🧭 How it works

```mermaid
flowchart LR
    U(["🧑 you"]) --> TUI["🖥️ tuinime<br/><sub>ratatui UI</sub>"]
    TUI -- "trending · season · search" --> AL[("AniList<br/>GraphQL")]
    TUI -- "episodes · links" --> AG{{"source<br/>aggregator"}}
    AG -- "1st" --> HI["hianime.at"]
    AG -. "fallback" .-> AA["AllAnime"]
    AG -. "optional" .-> CO["Consumet<br/><sub>self-hosted</sub>"]
    HI & AA & CO -- "HLS + subtitles" --> MPV(["▶ mpv"])
    TUI -. "posters" .-> CACHE[("poster<br/>cache")]
```

1. **Metadata** — titles, posters, scores and synopses come from [AniList](https://anilist.co)'s public GraphQL API.
2. **Matching** — stream sites don't know AniList IDs, so tuinime searches each source by the English title *and* the romaji/native titles, then picks the closest match (exact → prefix → substring), skipping empty listings.
3. **Episodes** — the first source that lists the show supplies the episode grid.
4. **Playback** — the chosen episode's links come from that source; if it fails, the same episode number is looked up on the next source. The best quality goes to mpv with the Referer and subtitle tracks it needs.
5. **Everything is async** — each request is a background task that reports back to the UI loop, so drawing never waits on the network.

## 📡 Video sources

| source | status | notes |
|---|---|---|
| **hianime.at** | ✅ works | Same flow as current [ani-cli](https://github.com/pystardust/ani-cli). 360p–1080p HLS, sub & dub, English subtitles. Tried first. |
| **AllAnime** | ⚠️ search only | Lists shows and episodes, but currently refuses video links to apps (`NEED_CAPTCHA`). Kept as a fallback in case that changes. |
| **Consumet** | 💤 off by default | Only used if you run your own [Consumet](https://github.com/consumet/api.consumet.org) instance and set `MIRU_CONSUMET_URL`. |

Sources are plain Rust modules under [`src/backend/providers/`](src/backend/providers) implementing one small trait — `search`, `episodes`, `streams` — so adding another is one file.

> [!NOTE]
> These are third-party sites that change without notice. tuinime uses ordinary HTTP requests only — no CAPTCHA solving, no bot-detection workarounds — so if a site starts blocking apps, that source simply reports it and the next one is tried.

## ⚙️ Configuration & files

| what | where |
|---|---|
| Settings & history (theme, sub/dub, recent searches, continue watching, my list, where you stopped) | `<config dir>/tuinime/state.json` — e.g. `%APPDATA%\tuinime\state.json` on Windows |
| Log file (nothing is ever printed over the UI) | `<cache dir>/tuinime/tuinime.log` |
| Poster cache | `<cache dir>/tuinime/posters/` |

| environment variable | effect |
|---|---|
| `RUST_LOG=debug` | more detail in the log file (default `warn`) |
| `MIRU_CONSUMET_URL=http://localhost:3000` | enable the Consumet source against your own instance |

## 🛠️ Development

```bash
cargo test                    # 54 offline tests: screens, keys, mouse, parsing, fallback
cargo test -- --ignored       # live checks against AniList, hianime.at and AllAnime
cargo clippy --all-targets    # kept at zero warnings
```

The screen tests render the whole app into an off-screen buffer, so layouts are checked at many window sizes without a terminal. Set `TUINIME_SNAPSHOTS=1` and add `-- --nocapture` to print them.

<details>
<summary><b>🎬 Re-recording the demo GIF</b></summary>
<br>

The GIF and screenshots above are generated from the real app, not mocked up:

```bash
cargo test record_demo -- --ignored    # scripted tour with live data → target/demo/frames.json
python docs/tools/render_demo.py       # frames → docs/media/demo.gif + screenshots
```

The renderer needs Pillow and ffmpeg, and uses the Cascadia Mono / Segoe UI Symbol / Yu Gothic fonts that ship with Windows.

</details>

<details>
<summary><b>🗂️ Project layout</b></summary>
<br>

```text
src/
├── main.rs                  terminal setup, event loop, log file
├── backend/                 everything that talks to the network
│   ├── cache.rs             poster download + disk cache
│   ├── player.rs            mpv process (Referer, subtitles, playback position)
│   └── providers/
│       ├── anilist.rs       metadata: trending, seasonal, search
│       ├── aniskip.rs       when intros and endings play
│       ├── aggregator.rs    title matching + cross-source fallback
│       ├── hianime.rs       hianime.at source
│       ├── allanime.rs      AllAnime source
│       └── scraper.rs       Consumet source (self-hosted)
└── frontend/                everything you see
    ├── app.rs               state machine + key/mouse handling
    ├── services.rs          background tasks → BgEvent
    ├── persist.rs           state.json
    ├── theme.rs             cozy · midnight · paper
    ├── screens/             browse · details · search · help · player
    ├── ui/                  header/footer, hero, carousels, demo recorder
    └── widgets/             posters, scrollbar, metadata lines
```

</details>

## 🩺 Troubleshooting

<details>
<summary><b>“failed to spawn mpv”</b></summary>

mpv isn't on your `PATH`. Install it (see [Quick start](#-quick-start)) and check that `mpv --version` works in the same terminal.
</details>

<details>
<summary><b>“no source could play …”</b></summary>

Every enabled source failed for that episode; the message lists each source and why. Usually a site is down or blocking apps for a while — try again later, or try the other language with <kbd>s</kbd>. Run `cargo test -- --ignored` to see which sources currently work.
</details>

<details>
<summary><b>Posters look blocky</b></summary>

Your terminal didn't report an image protocol at startup, so tuinime draws posters with half-block characters. Terminals with Kitty graphics, Sixel or iTerm2 images (Kitty, WezTerm, iTerm2, foot…) show full-resolution art.
</details>

<details>
<summary><b>Trending takes a while to appear</b></summary>

AniList occasionally answers slowly; the rows show a spinner meanwhile and fill in on their own. Requests time out after 20 seconds, after which a small offline list is shown.
</details>

## 💛 Credits

- [**ani-cli**](https://github.com/pystardust/ani-cli) — the source flows here follow its scraping logic
- [**AniList**](https://anilist.co) — metadata and cover art
- [**AniSkip**](https://github.com/aniskip) — when intros and endings play
- [**ratatui**](https://ratatui.rs) & [**ratatui-image**](https://github.com/benjajaja/ratatui-image) — the TUI and terminal graphics
- [**mpv**](https://mpv.io) — the player that does the real work

> [!IMPORTANT]
> tuinime doesn't host or upload any video or manga; it only reads what public sites already serve. Respect copyright and the laws where you live, and support official releases when you can.

<div align="center">
<br>
<sub>made with ♡ and too much tea · MIT licensed</sub>
<br><br>
</div>
