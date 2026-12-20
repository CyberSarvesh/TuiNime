# Contributing to TuiNime

Thanks for wanting to help. Bug reports, fixes, new sources, themes and documentation are all welcome.

## ⭐ Star the repo

If you like TuiNime, please [star it on GitHub](https://github.com/CyberSarvesh/TuiNime). Stars make the project easier for others to find, which brings more testers and contributors, and official package repositories such as homebrew-core and Scoop Extras look at popularity before they accept a project. It takes one click and needs no code.

## Reporting a bug

[Open an issue](https://github.com/CyberSarvesh/TuiNime/issues) with:

- your operating system and terminal (images depend on the terminal)
- the version, or the commit you built from
- what you did, what you expected and what happened
- the show or manga title, if a source failed

Sites that tuinime reads from change often, so say which source the error message names.

## Setting up

You need [Rust](https://rustup.rs) (stable) and, to play video, [mpv](https://mpv.io/installation/) on your `PATH`.

```bash
git clone https://github.com/CyberSarvesh/TuiNime
cd TuiNime
cargo run
```

The [Development section of the README](README.md#%EF%B8%8F-development) covers the screen tests, snapshots and the demo recorder.

## Before you open a pull request

CI runs these on Linux and Windows, so run them first:

```bash
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
```

If you changed a source or an AniList query, also run the live checks. They need a network connection, and CI does not run them:

```bash
cargo test -- --ignored
```

## Guidelines

- Keep a pull request to one change. Open an issue first if it is large.
- Add or update a test for any behaviour you change. Tests in `cargo test` must work offline.
- If you change how a screen looks, try it in a real terminal and attach a screenshot.
- Update the README when you add or change a key, a source or an install step.
- If users will notice the change, add a line under "Unreleased" in [CHANGELOG.md](CHANGELOG.md). Don't change the version number; that happens at release time ([rules](PUBLISHING.md#version-numbers)).

## Sources

- Use ordinary HTTP requests only. Don't add code that solves CAPTCHAs or gets around bot protection or other blocks. A source that refuses apps should fail cleanly so the next one is tried.
- Send the `tuinime/<version>` user agent where the source allows it, and respect its rate limits.
- Credit the source and, for manga, the translation group.

## License

By contributing, you agree that your work is released under the project's [MIT license](LICENSE).
