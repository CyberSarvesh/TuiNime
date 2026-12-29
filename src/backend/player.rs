use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use anyhow::{Context, Result};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::Child;
use tokio::task::JoinHandle;

use super::providers::aniskip::Skip;
use super::providers::traits::StreamSource;

#[derive(Debug, PartialEq, Eq)]
pub enum Exit {
    Finished,
    /// mpv gave up with this exit code.
    Failed(i32),
}

/// How far mpv got in the episode it last played, as mpv itself reports it.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Progress {
    /// Seconds from the start; the last known value once playback is over.
    pub position: Option<f64>,
    pub duration: Option<f64>,
    /// Whether it ran to the end of the stream (`true`) or was closed. `None` while playing.
    pub ended: Option<bool>,
    pub fullscreen: bool,
}

impl Progress {
    /// Far enough to count as watched: only the ending is left.
    pub fn watched(&self) -> bool {
        matches!((self.position, self.duration), (Some(p), Some(d)) if d > 0.0 && p >= d * 0.9)
    }

    /// Played to its end. mpv also reports a dropped connection as the end of the stream, so
    /// that alone isn't enough.
    pub fn finished(&self) -> bool {
        self.ended == Some(true) && self.watched()
    }

    /// Take in one line from mpv's control channel.
    fn update(&mut self, line: &str) {
        let Ok(msg) = serde_json::from_str::<serde_json::Value>(line) else {
            return;
        };
        let data = &msg["data"];
        match (msg["event"].as_str(), msg["name"].as_str()) {
            // empty while loading and after the end: keep what was known
            (Some("property-change"), Some("time-pos")) if data.is_number() => {
                self.position = data.as_f64()
            }
            (Some("property-change"), Some("duration")) if data.is_number() => {
                self.duration = data.as_f64()
            }
            (Some("property-change"), Some("fullscreen")) => {
                self.fullscreen = data.as_bool().unwrap_or(self.fullscreen)
            }
            (Some("end-file"), _) => match msg["reason"].as_str() {
                Some("eof") => self.ended = Some(true),
                Some("redirect") => {} // the real stream follows
                _ => self.ended = Some(false),
            },
            _ => {}
        }
    }
}

/// Stop offering this close to the end of a skip.
const TOO_LATE: f64 = 3.0;

/// The skip mpv is offering right now, if any.
#[derive(Default)]
struct Offer(Option<Skip>);

impl Offer {
    /// What to tell mpv now that it is at `position`: only something when a skip starts or stops
    /// applying. TAB belongs to tuinime just for that long, whatever it does otherwise.
    fn at(&mut self, position: f64, skips: &[Skip]) -> Option<String> {
        let now = skips
            .iter()
            .find(|s| (s.start..s.end - TOO_LATE).contains(&position))
            .copied();
        if now == self.0 {
            return None;
        }
        self.0 = now;
        let commands = match now {
            Some(Skip { what, end, .. }) => vec![
                serde_json::json!([
                    "define-section",
                    SECTION,
                    format!("TAB no-osd seek {end:.3} absolute+exact"),
                    "force"
                ]),
                serde_json::json!([
                    "enable-section",
                    SECTION,
                    "allow-hide-cursor+allow-vo-dragging"
                ]),
                serde_json::json!(["show-text", format!("Tab: skip {what}"), 6000]),
            ],
            None => vec![
                serde_json::json!(["disable-section", SECTION]),
                serde_json::json!(["show-text", "", 1]),
            ],
        };
        Some(
            commands
                .iter()
                .map(|c| format!("{}\n", serde_json::json!({ "command": c })))
                .collect(),
        )
    }
}

/// Name of the group of key bindings that is on during a skip.
const SECTION: &str = "tuinime-skip";

const FOLLOW: &[u8] = br#"{"command":["observe_property",1,"time-pos"]}
{"command":["observe_property",2,"duration"]}
{"command":["observe_property",3,"fullscreen"]}
"#;

#[cfg(unix)]
async fn open_ipc(path: &Path) -> std::io::Result<tokio::net::UnixStream> {
    tokio::net::UnixStream::connect(path).await
}

#[cfg(windows)]
async fn open_ipc(
    path: &Path,
) -> std::io::Result<tokio::net::windows::named_pipe::NamedPipeClient> {
    tokio::net::windows::named_pipe::ClientOptions::new().open(path)
}

/// Keep `progress` up to date until mpv closes the channel, and offer the `skips` on the way.
async fn follow(
    path: PathBuf,
    progress: Arc<Mutex<Progress>>,
    skips: Arc<Mutex<Vec<Skip>>>,
) -> std::io::Result<()> {
    // mpv needs a moment before it listens
    let mut tries = 0;
    let mut stream = loop {
        match open_ipc(&path).await {
            Ok(stream) => break stream,
            Err(e) if tries >= 200 => return Err(e),
            Err(_) => tries += 1,
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    };
    stream.write_all(FOLLOW).await?;
    let mut lines = BufReader::new(stream).lines();
    let mut offer = Offer::default();
    while let Some(line) = lines.next_line().await? {
        if line.contains(r#""error":"#) && !line.contains(r#""error":"success""#) {
            tracing::warn!("mpv refused a command: {line}");
        }
        let now = progress.lock().ok().map(|mut p| {
            p.update(&line);
            *p
        });
        let Some((Some(position), None)) = now.map(|p| (p.position, p.ended)) else {
            continue;
        };
        let say = skips.lock().ok().and_then(|s| offer.at(position, &s));
        if let Some(say) = say {
            // mpv may be closing: its last messages still have to be read
            if let Err(e) = lines.get_mut().write_all(say.as_bytes()).await {
                tracing::debug!("couldn't offer a skip: {e}");
            }
        }
    }
    Ok(())
}

/// Thin wrapper around an `mpv` child process, followed over its IPC channel while it plays an
/// episode.
///
/// Uses `tokio::process::Command` so spawning never blocks the TUI.
/// When `mpv` is not installed the error is surfaced as status text rather
/// than panicking.
pub struct MpvPlayer {
    child: Option<Child>,
    ipc_path: Option<PathBuf>,
    /// A fresh one per episode, so a late message about the last one can't touch the next.
    progress: Arc<Mutex<Progress>>,
    /// Openings and endings of this episode; a fresh list each time, for the same reason.
    skips: Arc<Mutex<Vec<Skip>>>,
    follower: Option<JoinHandle<()>>,
    program: String,
}

/// Keys for reading manga in mpv: left is onward, as the pages run.
const READING_KEYS: &str = "\
LEFT playlist-next
RIGHT playlist-prev
SPACE playlist-next
n playlist-next
p playlist-prev
UP add video-pan-y 0.05
DOWN add video-pan-y -0.05
k add video-pan-y 0.05
j add video-pan-y -0.05
WHEEL_UP add video-pan-y 0.05
WHEEL_DOWN add video-pan-y -0.05
+ add video-zoom 0.1
= add video-zoom 0.1
- add video-zoom -0.1
ESC quit
";

impl MpvPlayer {
    pub fn new() -> Self {
        Self {
            program: "mpv".to_string(),
            child: None,
            ipc_path: None,
            progress: Arc::default(),
            skips: Arc::default(),
            follower: None,
        }
    }

    /// mpv's `--input-ipc-server` takes a Unix socket path on Unix and a named pipe on Windows.
    fn new_ipc_path() -> PathBuf {
        let name = format!("miru-mpv-{}", uuid::Uuid::new_v4());
        if cfg!(windows) {
            PathBuf::from(format!(r"\\.\pipe\{name}"))
        } else {
            std::env::temp_dir().join(format!("{name}.sock"))
        }
    }

    /// Build mpv's arguments for a source, passing along any HTTP headers the CDN needs
    /// (most stream hosts reject requests without the right `Referer`).
    fn args_for(
        source: &StreamSource,
        title: &str,
        ipc_path: &Path,
        start: u64,
        fullscreen: bool,
    ) -> Vec<String> {
        let mut args = vec![
            format!("--force-media-title={title}"),
            format!("--title=tuinime — {title}"),
            "--force-window=immediate".to_string(),
            format!("--input-ipc-server={}", ipc_path.display()),
            // the end of the episode has to close mpv for the next one to follow
            "--keep-open=no".to_string(),
            // streams can only be entered at some frames; without reading from earlier on, a jump
            // to a part that isn't loaded yet lands seconds late
            "--hr-seek-demuxer-offset=10".to_string(),
        ];
        if start > 0 {
            args.push(format!("--start={start}"));
        }
        if fullscreen {
            args.push("--fullscreen=yes".to_string());
        }
        if let Some(headers) = &source.headers {
            let mut extra = Vec::new();
            for (k, v) in headers {
                if k.eq_ignore_ascii_case("referer") {
                    args.push(format!("--referrer={v}"));
                } else if k.eq_ignore_ascii_case("user-agent") {
                    args.push(format!("--user-agent={v}"));
                } else {
                    // mpv splits this list on commas, so commas inside values must be escaped
                    extra.push(format!("{k}: {}", v.replace(',', "\\,")));
                }
            }
            if !extra.is_empty() {
                extra.sort();
                args.push(format!("--http-header-fields={}", extra.join(",")));
            }
        }
        for sub in &source.subtitles {
            args.push(format!("--sub-file={sub}"));
        }
        args.push(source.url.clone());
        args
    }

    /// Write the page list and key bindings into `dir` and build mpv's arguments for them.
    fn reading_args(
        dir: &Path,
        pages: &[PathBuf],
        start: usize,
        title: &str,
    ) -> Result<Vec<String>> {
        std::fs::create_dir_all(dir)?;
        let list = dir.join("pages.m3u");
        let lines: String = pages.iter().map(|p| format!("{}\n", p.display())).collect();
        std::fs::write(&list, lines)?;
        let keys = dir.join("input.conf");
        std::fs::write(&keys, READING_KEYS)?;
        Ok(vec![
            format!("--force-media-title={title}"),
            format!("--title=tuinime — {title}"),
            "--force-window=immediate".to_string(),
            "--window-maximized=yes".to_string(),
            "--image-display-duration=inf".to_string(),
            "--reset-on-next-file=video-pan-y".to_string(),
            format!("--input-conf={}", keys.display()),
            format!(
                "--playlist-start={}",
                start.min(pages.len().saturating_sub(1))
            ),
            format!("--playlist={}", list.display()),
        ])
    }

    /// Show downloaded manga pages in mpv. Stops any existing playback first.
    pub async fn read(&mut self, pages: &[PathBuf], start: usize, title: &str) -> Result<()> {
        self.stop().await?;
        self.progress = Arc::default();
        let dir = std::env::temp_dir().join(format!("tuinime-read-{}", std::process::id()));
        let args = Self::reading_args(&dir, pages, start, title)?;
        self.child = Some(self.spawn(args)?);
        Ok(())
    }

    /// How far the episode is, or was when it closed.
    pub fn progress(&self) -> Progress {
        self.progress.lock().map(|p| *p).unwrap_or_default()
    }

    /// Offer to skip these parts of the episode that is playing.
    pub fn set_skips(&mut self, skips: Vec<Skip>) {
        if let Ok(mut s) = self.skips.lock() {
            *s = skips;
        }
    }

    #[cfg(test)]
    pub fn skips(&self) -> Vec<Skip> {
        self.skips.lock().unwrap().clone()
    }

    #[cfg(test)]
    pub fn set_progress(&mut self, progress: Progress) {
        *self.progress.lock().unwrap() = progress;
    }

    #[cfg(test)]
    pub fn set_program(&mut self, program: &str) {
        self.program = program.to_string();
    }

    fn spawn(&self, args: Vec<String>) -> Result<Child> {
        tokio::process::Command::new(&self.program)
            .args(args)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .kill_on_drop(true)
            .spawn()
            .context("failed to spawn mpv — is it installed and on PATH? (https://mpv.io/install/)")
    }

    /// Spawn mpv to play `source` from second `start`. Stops any existing playback first.
    pub async fn play(
        &mut self,
        source: &StreamSource,
        title: &str,
        start: u64,
        fullscreen: bool,
    ) -> Result<()> {
        self.stop().await?;

        let ipc_path = Self::new_ipc_path();
        let args = Self::args_for(source, title, &ipc_path, start, fullscreen);
        self.child = Some(self.spawn(args)?);
        self.progress = Arc::default();
        self.skips = Arc::default();
        let following = follow(ipc_path.clone(), self.progress.clone(), self.skips.clone());
        self.follower = Some(tokio::spawn(async move {
            if let Err(e) = following.await {
                tracing::warn!("lost track of mpv: {e}");
            }
        }));
        self.ipc_path = Some(ipc_path);
        Ok(())
    }

    /// mpv is gone: let the follower read its last words, then drop it.
    async fn end_follower(&mut self) {
        if let Some(mut follower) = self.follower.take() {
            let wait = Duration::from_millis(300);
            if tokio::time::timeout(wait, &mut follower).await.is_err() {
                follower.abort();
            }
        }
    }

    async fn cleanup_ipc(&mut self) {
        if let Some(path) = self.ipc_path.take() {
            // named pipes on Windows vanish with the process; only Unix leaves a socket file
            if cfg!(unix) {
                let _ = tokio::fs::remove_file(path).await;
            }
        }
    }

    pub async fn stop(&mut self) -> Result<()> {
        if let Some(mut child) = self.child.take() {
            // SIGKILL on unix, TerminateProcess on windows
            let _ = child.kill().await;
            let _ = child.wait().await;
        }
        self.end_follower().await;
        self.cleanup_ipc().await;
        Ok(())
    }

    /// Kill mpv without waiting, for exit paths that skip destructors.
    pub fn kill_now(&mut self) {
        if let Some(child) = self.child.as_mut() {
            let _ = child.start_kill();
        }
    }

    /// Non-blocking poll: reap exited mpv. Reports how it ended exactly once.
    pub async fn poll(&mut self) -> Result<Option<Exit>> {
        if let Some(child) = self.child.as_mut() {
            if let Some(status) = child.try_wait()? {
                self.child = None;
                self.end_follower().await;
                self.cleanup_ipc().await;
                // mpv exits 0 after playing or quitting and 4 when interrupted; a signal
                // (no code) is also someone closing it on purpose
                let exit = match status.code() {
                    None | Some(0 | 4) => Exit::Finished,
                    Some(code) => Exit::Failed(code),
                };
                return Ok(Some(exit));
            }
        }
        Ok(None)
    }
}

impl Default for MpvPlayer {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn passes_referer_and_extra_headers_to_mpv() {
        let src = StreamSource {
            url: "https://cdn.example/ep1.m3u8".into(),
            quality: None,
            headers: Some(
                [
                    ("Referer".to_string(), "https://allanime.to".to_string()),
                    ("X-Key".to_string(), "a,b".to_string()),
                ]
                .into_iter()
                .collect(),
            ),
            is_m3u8: true,
            subtitles: vec!["https://cdn.example/en.vtt".into()],
        };
        let args = MpvPlayer::args_for(&src, "Show", Path::new("ipc"), 0, false);
        assert!(args.contains(&"--referrer=https://allanime.to".to_string()));
        assert!(args.contains(&"--http-header-fields=X-Key: a\\,b".to_string()));
        assert!(args.contains(&"--sub-file=https://cdn.example/en.vtt".to_string()));
        assert_eq!(args.last().unwrap(), "https://cdn.example/ep1.m3u8");
        assert!(!args.iter().any(|a| a.starts_with("--start")));
        let args = MpvPlayer::args_for(&src, "Show", Path::new("ipc"), 754, true);
        assert!(args.contains(&"--start=754".to_string()));
        assert!(args.contains(&"--fullscreen=yes".to_string()));
    }

    /// Lines as mpv 0.4x sends them.
    #[test]
    fn progress_follows_mpvs_messages() {
        let mut p = Progress::default();
        for line in [
            r#"{"request_id":0,"error":"success"}"#,
            r#"{"event":"property-change","id":1,"name":"time-pos"}"#,
            r#"{"event":"property-change","id":3,"name":"fullscreen","data":true}"#,
            r#"{"event":"property-change","id":2,"name":"duration","data":1400.5}"#,
            r#"{"event":"property-change","id":1,"name":"time-pos","data":700.25}"#,
            "not json",
        ] {
            p.update(line);
        }
        assert_eq!((p.position, p.duration), (Some(700.25), Some(1400.5)));
        assert!(p.fullscreen && p.ended.is_none() && !p.watched());

        // a dropped connection: the end, but nowhere near the end of the episode
        let mut dropped = p;
        dropped.update(r#"{"event":"end-file","reason":"eof","playlist_entry_id":1}"#);
        assert!(dropped.ended == Some(true) && !dropped.finished());

        p.update(r#"{"event":"property-change","id":1,"name":"time-pos","data":1399.9}"#);
        let mut closed = p;
        closed.update(r#"{"event":"end-file","reason":"quit","playlist_entry_id":1}"#);
        assert!(closed.watched() && !closed.finished());
        p.update(r#"{"event":"property-change","id":1,"name":"time-pos"}"#);
        p.update(r#"{"event":"end-file","reason":"eof","playlist_entry_id":1}"#);
        assert!(p.finished());
        assert_eq!(p.position, Some(1399.9));
    }

    #[test]
    fn offers_a_skip_once_while_it_applies() {
        let skip = |what, start, end| Skip { what, start, end };
        let skips = [skip("intro", 10.0, 100.0), skip("ending", 1300.0, 1390.0)];
        let mut offer = Offer::default();
        assert_eq!(offer.at(9.9, &skips), None);
        let on = offer.at(10.0, &skips).unwrap();
        assert!(
            on.contains("TAB no-osd seek 100.000 absolute+exact"),
            "{on}"
        );
        assert!(on.contains("Tab: skip intro") && on.contains("enable-section"));
        assert_eq!(on.lines().count(), 3);
        assert_eq!(offer.at(50.0, &skips), None, "said it already");
        let off = offer.at(97.0, &skips).unwrap();
        assert!(off.contains("disable-section") && !off.contains("Tab:"));
        assert_eq!(offer.at(100.0, &skips), None);
        // going back into it offers it again, and so does starting in the middle
        assert!(offer.at(60.0, &skips).unwrap().contains("skip intro"));
        // straight from one into the other
        let on = offer.at(1350.0, &skips).unwrap();
        assert!(on.contains("skip ending") && on.contains("seek 1390.000"));
        assert_eq!(Offer::default().at(50.0, &[]), None);
    }

    /// A stand-in for mpv: a shell running `script`.
    fn playing(script: &str) -> MpvPlayer {
        let (shell, flag) = if cfg!(windows) {
            ("cmd", "/C")
        } else {
            ("sh", "-c")
        };
        let child = tokio::process::Command::new(shell)
            .args([flag, script])
            .stdout(std::process::Stdio::null())
            .spawn()
            .unwrap();
        MpvPlayer {
            child: Some(child),
            ..MpvPlayer::new()
        }
    }

    async fn exit_of(player: &mut MpvPlayer) -> Exit {
        for _ in 0..200 {
            if let Some(exit) = player.poll().await.unwrap() {
                return exit;
            }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
        panic!("still running");
    }

    #[tokio::test]
    async fn reports_whether_playback_failed() {
        assert_eq!(exit_of(&mut playing("exit 0")).await, Exit::Finished);
        // 4 is mpv's "quit by signal or Ctrl+C", which is the user's choice
        assert_eq!(exit_of(&mut playing("exit 4")).await, Exit::Finished);
        assert_eq!(exit_of(&mut playing("exit 2")).await, Exit::Failed(2));
    }

    #[test]
    fn pages_open_in_order_with_manga_arrow_keys() {
        let dir = std::env::temp_dir().join(format!("tuinime-read-{}", uuid::Uuid::new_v4()));
        let pages = [PathBuf::from("a.page"), PathBuf::from("b.page")];
        let args = MpvPlayer::reading_args(&dir, &pages, 1, "Show · chapter 1").unwrap();
        assert!(args.contains(&"--image-display-duration=inf".to_string()));
        assert!(args.contains(&"--playlist-start=1".to_string()));
        let list = std::fs::read_to_string(dir.join("pages.m3u")).unwrap();
        assert_eq!(list, "a.page\nb.page\n");
        let keys = std::fs::read_to_string(dir.join("input.conf")).unwrap();
        assert!(keys.contains("LEFT playlist-next") && keys.contains("RIGHT playlist-prev"));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    #[ignore = "needs mpv"]
    fn real_mpv_shows_pages_from_a_list() {
        if std::process::Command::new("mpv")
            .arg("--version")
            .output()
            .is_err()
        {
            println!("mpv isn't installed: skipped");
            return;
        }
        let dir = std::env::temp_dir().join(format!("tuinime-read-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        // named like cached pages, so mpv has to tell what they are by their contents
        let pages: Vec<PathBuf> = (1..=3u32)
            .map(|n| {
                let path = dir.join(format!("{n}.page"));
                image::RgbImage::new(20 * n, 30 * n)
                    .save_with_format(&path, image::ImageFormat::Png)
                    .unwrap();
                path
            })
            .collect();
        let mut args = MpvPlayer::reading_args(&dir, &pages, 0, "test").unwrap();
        args.extend(
            [
                "--vo=null",
                "--image-display-duration=0.2",
                "--keep-open=no",
            ]
            .map(String::from),
        );
        let out = std::process::Command::new("mpv")
            .args(args)
            .output()
            .unwrap();
        let log = String::from_utf8_lossy(&out.stdout);
        println!("{log}");
        assert!(out.status.success());
        assert_eq!(log.matches("Playing: ").count(), 3);
        assert!(!log.contains("Failed to"), "{log}");
    }

    /// Ask mpv something over a second connection.
    async fn ask(path: &Path, command: serde_json::Value) -> serde_json::Value {
        let mut stream = open_ipc(path).await.unwrap();
        let line = serde_json::json!({ "command": command, "request_id": 9 });
        stream
            .write_all(format!("{line}\n").as_bytes())
            .await
            .unwrap();
        let mut lines = BufReader::new(stream).lines();
        while let Some(line) = lines.next_line().await.unwrap() {
            let v: serde_json::Value = serde_json::from_str(&line).unwrap();
            if v["request_id"] == 9 {
                assert_eq!(v["error"], "success", "{command}: {v}");
                return v["data"].clone();
            }
        }
        panic!("mpv hung up");
    }

    async fn until(player: &MpvPlayer, what: &str, ok: impl Fn(Progress) -> bool) {
        for _ in 0..200 {
            if ok(player.progress()) {
                return;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        panic!("never got {what}: {:?}", player.progress());
    }

    /// Whether TAB does the skipping right now, going by what mpv would run for it.
    async fn tab_skips(path: &Path) -> bool {
        let all = ask(path, serde_json::json!(["get_property", "input-bindings"])).await;
        let all = all.as_array().unwrap();
        all.iter().any(|b| {
            b["key"] == "TAB" && b["section"] == SECTION && b["priority"].as_i64() >= Some(0)
        })
    }

    /// `cargo test real_mpv_skips -- --ignored --nocapture`, with mpv installed. Opens a window
    /// for some seconds.
    #[tokio::test]
    #[ignore = "needs mpv"]
    async fn real_mpv_skips_with_tab() {
        let clip = StreamSource {
            url: "av://lavfi:testsrc=duration=60:rate=25:size=320x180".into(),
            quality: None,
            headers: None,
            is_m3u8: false,
            subtitles: vec![],
        };
        let mut player = MpvPlayer::new();
        player.play(&clip, "test", 0, false).await.unwrap();
        until(&player, "a position", |p| p.position.is_some()).await;
        let path = player.ipc_path.clone().unwrap();
        let tab = serde_json::json!(["keypress", "TAB"]);
        assert!(!tab_skips(&path).await);
        println!("{:?}", player.progress());

        // an ending from before 90% to the end, with the last second kept
        let skip = |what, start, end| Skip { what, start, end };
        player.set_skips(vec![skip("intro", 2.0, 20.0), skip("ending", 45.0, 59.0)]);
        until(&player, "to the intro", |p| p.position > Some(2.5)).await;
        assert!(tab_skips(&path).await);
        ask(&path, tab.clone()).await;
        until(&player, "past the intro", |p| p.position >= Some(20.0)).await;
        println!("{:?}", player.progress());
        assert!(player.progress().position < Some(22.0));
        until(&player, "further", |p| p.position > Some(20.5)).await;
        assert!(!tab_skips(&path).await);

        ask(&path, serde_json::json!(["seek", 46, "absolute+exact"])).await;
        until(&player, "to the ending", |p| p.position > Some(46.5)).await;
        assert!(tab_skips(&path).await);
        ask(&path, tab).await;
        assert_eq!(exit_of_slow(&mut player).await, Exit::Finished);
        println!("{:?}", player.progress());
        assert!(player.progress().finished());
    }

    async fn exit_of_slow(player: &mut MpvPlayer) -> Exit {
        until(player, "to the end", |p| p.ended.is_some()).await;
        exit_of(player).await
    }

    #[tokio::test]
    async fn kill_now_stops_playback() {
        let script = if cfg!(windows) {
            "ping -n 30 127.0.0.1"
        } else {
            "sleep 30"
        };
        let mut player = playing(script);
        player.kill_now();
        exit_of(&mut player).await;
    }
}
