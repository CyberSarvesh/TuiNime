use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use tokio::process::Child;

use super::providers::traits::StreamSource;

/// Thin wrapper around an `mpv` child process with optional IPC socket.
///
/// Uses `tokio::process::Command` so spawning never blocks the TUI.
/// When `mpv` is not installed the error is surfaced as status text rather
/// than panicking.
#[derive(Debug, PartialEq, Eq)]
pub enum Exit {
    Finished,
    /// mpv gave up with this exit code.
    Failed(i32),
}

pub struct MpvPlayer {
    child: Option<Child>,
    ipc_path: Option<PathBuf>,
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
    fn args_for(source: &StreamSource, title: &str, ipc_path: &std::path::Path) -> Vec<String> {
        let mut args = vec![
            format!("--force-media-title={title}"),
            format!("--title=tuinime — {title}"),
            "--force-window=immediate".to_string(),
            format!("--input-ipc-server={}", ipc_path.display()),
        ];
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
        let dir = std::env::temp_dir().join(format!("tuinime-read-{}", std::process::id()));
        let args = Self::reading_args(&dir, pages, start, title)?;
        self.child = Some(self.spawn(args)?);
        Ok(())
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

    /// Spawn mpv to play `source`. Stops any existing playback first.
    pub async fn play(&mut self, source: &StreamSource, title: &str) -> Result<()> {
        self.stop().await?;

        let ipc_path = Self::new_ipc_path();
        self.child = Some(self.spawn(Self::args_for(source, title, &ipc_path))?);
        self.ipc_path = Some(ipc_path);
        Ok(())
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

    /// Send a JSON IPC command to mpv if the socket/pipe exists (best-effort).
    #[allow(dead_code)]
    pub async fn send_ipc(&self, json_cmd: &str) -> Result<()> {
        use tokio::io::AsyncWriteExt;
        let Some(path) = &self.ipc_path else {
            return Ok(());
        };
        #[cfg(unix)]
        let mut stream = tokio::net::UnixStream::connect(path).await?;
        #[cfg(windows)]
        let mut stream = tokio::net::windows::named_pipe::ClientOptions::new().open(path)?;
        stream.write_all(json_cmd.as_bytes()).await?;
        stream.write_all(b"\n").await?;
        Ok(())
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
        let args = MpvPlayer::args_for(&src, "Show", std::path::Path::new("ipc"));
        assert!(args.contains(&"--referrer=https://allanime.to".to_string()));
        assert!(args.contains(&"--http-header-fields=X-Key: a\\,b".to_string()));
        assert!(args.contains(&"--sub-file=https://cdn.example/en.vtt".to_string()));
        assert_eq!(args.last().unwrap(), "https://cdn.example/ep1.m3u8");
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
            ipc_path: None,
            program: "mpv".to_string(),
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
