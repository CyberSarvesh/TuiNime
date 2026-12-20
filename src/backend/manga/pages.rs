//! Page images, cached on disk apart from the posters and capped in size.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use bytes::Bytes;

use super::PageRef;

const CAP: u64 = 500 * 1024 * 1024;

#[derive(Clone)]
pub struct PageStore {
    client: reqwest::Client,
    dir: PathBuf,
    cap: u64,
}

impl PageStore {
    pub fn new() -> Self {
        let dir = dirs::cache_dir()
            .unwrap_or_else(std::env::temp_dir)
            .join("tuinime")
            .join("pages");
        Self::with_dir(dir, CAP)
    }

    pub fn with_dir(dir: PathBuf, cap: u64) -> Self {
        Self {
            client: crate::backend::providers::http_client(concat!(
                "tuinime/",
                env!("CARGO_PKG_VERSION")
            )),
            dir,
            cap,
        }
    }

    fn path_for(&self, url: &str) -> PathBuf {
        use std::hash::{DefaultHasher, Hash, Hasher};
        let mut h = DefaultHasher::new();
        url.hash(&mut h);
        self.dir.join(format!("{:016x}.page", h.finish()))
    }

    /// The page's image bytes, from disk when it has been fetched before.
    pub async fn fetch(&self, page: &PageRef) -> Result<Bytes> {
        let path = self.path_for(&page.url);
        if let Ok(data) = tokio::fs::read(&path).await {
            return Ok(data.into());
        }
        let mut request = self.client.get(&page.url);
        if let Some(referer) = &page.referer {
            request = request.header(reqwest::header::REFERER, referer);
        }
        let resp = request.send().await.context("page request")?;
        anyhow::ensure!(resp.status().is_success(), "page http {}", resp.status());
        let bytes = resp.bytes().await.context("page body")?;
        // never cache an error page served with a success status
        image::guess_format(&bytes).context("not an image")?;
        self.save(&page.url, &bytes).await;
        Ok(bytes)
    }

    /// Where the page is on disk, fetching it first if need be.
    pub async fn file(&self, page: &PageRef) -> Result<PathBuf> {
        self.fetch(page).await?;
        let path = self.path_for(&page.url);
        anyhow::ensure!(path.is_file(), "couldn't save the page");
        Ok(path)
    }

    /// Best effort: a page that can't be cached is still shown.
    async fn save(&self, url: &str, bytes: &[u8]) {
        let path = self.path_for(url);
        let part = path.with_extension(format!("part-{}", uuid::Uuid::new_v4()));
        if tokio::fs::create_dir_all(&self.dir).await.is_err()
            || tokio::fs::write(&part, bytes).await.is_err()
        {
            return;
        }
        if tokio::fs::rename(&part, &path).await.is_err() {
            let _ = tokio::fs::remove_file(&part).await;
        }
        let (dir, cap) = (self.dir.clone(), self.cap);
        let _ = tokio::task::spawn_blocking(move || prune(&dir, cap, &path)).await;
    }
}

impl Default for PageStore {
    fn default() -> Self {
        Self::new()
    }
}

/// Delete the oldest pages until the folder fits in `cap`, sparing `keep`.
fn prune(dir: &Path, cap: u64, keep: &Path) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let mut files: Vec<_> = entries
        .filter_map(|e| {
            let e = e.ok()?;
            let meta = e.metadata().ok()?;
            meta.is_file()
                .then(|| (meta.modified().ok(), meta.len(), e.path()))
        })
        .collect();
    let mut total: u64 = files.iter().map(|f| f.1).sum();
    files.sort_by_key(|f| f.0);
    for (_, len, path) in files {
        if total <= cap {
            break;
        }
        if path != keep && std::fs::remove_file(&path).is_ok() {
            total -= len;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn oldest_pages_go_when_the_cache_is_full() {
        let dir = std::env::temp_dir().join(format!("tuinime-pages-{}", uuid::Uuid::new_v4()));
        let store = PageStore::with_dir(dir.clone(), 250);
        for url in ["a", "b", "c"] {
            store.save(url, &[0; 100]).await;
            tokio::time::sleep(std::time::Duration::from_millis(30)).await;
        }
        assert!(!store.path_for("a").exists());
        assert!(store.path_for("b").exists() && store.path_for("c").exists());
        let _ = std::fs::remove_dir_all(dir);
    }
}
