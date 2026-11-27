//! ListUpdater (implemented in M4).
//! Daily filter-list refresh: download, validate, compile, atomic swap.
//!
//! Caching: when constructed with [`ListUpdater::with_cache`], refreshed lists
//! are written to disk (atomically, tmp + rename) so the browser can boot its
//! filter engine from the last good download instead of the network.

use anyhow::{Context, Result, bail};
use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};
use std::time::Duration;

/// A daily filter-list updater.
///
/// Downloads filter lists from a URL, validates them, and compiles them into
/// an adblock-compatible format. Runs on a daily schedule.
pub struct ListUpdater {
    url: String,
    refresh_interval: Duration,
    /// Where the last downloaded list is stored. `None` disables caching.
    cache_path: Option<PathBuf>,
}

impl ListUpdater {
    /// Create a new ListUpdater that downloads filters from the given URL.
    ///
    /// # Arguments
    /// * `url` - URL to download the filter list from
    /// * `refresh_interval` - How often to refresh, default is 24 hours
    pub fn new(url: String, refresh_interval: Option<Duration>) -> Self {
        ListUpdater {
            url,
            refresh_interval: refresh_interval.unwrap_or_else(|| Duration::from_secs(24 * 60 * 60)),
            cache_path: None,
        }
    }

    /// Like [`ListUpdater::new`], but refreshed lists are cached at `cache_path`
    /// and [`ListUpdater::load_cached`] can boot from them.
    pub fn with_cache(
        url: String,
        refresh_interval: Option<Duration>,
        cache_path: PathBuf,
    ) -> Self {
        ListUpdater {
            url,
            refresh_interval: refresh_interval.unwrap_or_else(|| Duration::from_secs(24 * 60 * 60)),
            cache_path: Some(cache_path),
        }
    }

    /// Download the filter list from the configured URL.
    pub fn download(&self) -> Result<String> {
        let resp = ureq::get(&self.url).call()?;
        let body = resp.into_string()?;
        Ok(body)
    }

    /// Refresh the filter list by downloading and parsing it.
    ///
    /// Returns the compiled engine ready for use with netfilter.
    pub fn refresh(&self) -> Result<netfilter::Netfilter> {
        let body = self.download()?;
        let netfilter = netfilter::Netfilter::new(&body)?;
        Ok(netfilter)
    }

    /// Download, validate, persist to the cache (atomically) and compile.
    ///
    /// Falls back to nothing: on any failure the previously cached file is
    /// left untouched, so a bad download never bricks the existing rules.
    pub fn refresh_to_cache(&self) -> Result<netfilter::Netfilter> {
        let body = self.download()?;
        validate_list(&body)?;
        if let Some(path) = &self.cache_path {
            write_atomic(path, &body)
                .with_context(|| format!("cannot write filter cache {}", path.display()))?;
        }
        Ok(netfilter::Netfilter::new(&body)?)
    }

    /// Compile the engine from the on-disk cache (no network).
    pub fn load_cached(&self) -> Result<netfilter::Netfilter> {
        let path = self
            .cache_path
            .as_ref()
            .context("no cache path configured")?;
        let body = std::fs::read_to_string(path)
            .with_context(|| format!("cannot read filter cache {}", path.display()))?;
        Ok(netfilter::Netfilter::new(&body)?)
    }

    /// True when the cache is missing or older than the refresh interval.
    pub fn cache_is_stale(&self) -> bool {
        let Some(path) = &self.cache_path else { return true };
        let Ok(meta) = std::fs::metadata(path) else { return true };
        let Ok(mtime) = meta.modified() else { return true };
        match mtime.elapsed() {
            Ok(age) => age >= self.refresh_interval,
            Err(_) => true, // mtime in the future or unsupported: refresh anyway
        }
    }

    /// Path of the on-disk cache, if any.
    pub fn cache_path(&self) -> Option<&Path> {
        self.cache_path.as_deref()
    }

    /// Spawn a background thread that keeps the shared engine fresh:
    /// refreshes immediately when the cache is stale, then once per interval.
    ///
    /// The engine is swapped atomically via the `RwLock`; request threads see
    /// either the old or the new engine, never a half-built one.
    pub fn spawn_daily(self, shared: Arc<RwLock<netfilter::Netfilter>>) -> std::io::Result<()> {
        let poll = self.refresh_interval.max(Duration::from_secs(60));
        std::thread::Builder::new()
            .name("listupdater".to_string())
            .spawn(move || loop {
                if self.cache_is_stale() {
                    match self.refresh_to_cache() {
                        Ok(fresh) => {
                            if let Ok(mut guard) = shared.write() {
                                *guard = fresh;
                                eprintln!("[listupdater] filter list refreshed from {}", self.url);
                            }
                        }
                        Err(e) => eprintln!("[listupdater] refresh failed (keeping old rules): {e:#}"),
                    }
                }
                std::thread::sleep(poll);
            })?;
        Ok(())
    }

    /// Get the refresh interval.
    pub fn interval(&self) -> Duration {
        self.refresh_interval
    }
}

/// A downloaded list must look like an adblock filter list: an `[Adblock Plus`
/// header or at least one `||`/`@@` rule. Guards against HTML error pages and
/// empty bodies being cached over a good list.
fn validate_list(body: &str) -> Result<()> {
    let trimmed = body.trim_start();
    if trimmed.starts_with("[Adblock") {
        return Ok(());
    }
    if body
        .lines()
        .any(|l| l.starts_with("||") || l.starts_with("@@"))
    {
        return Ok(());
    }
    bail!("downloaded content does not look like a filter list (no header or rules)")
}

/// Write `contents` to `path` atomically: write a sibling temp file, then
/// rename over the target. Parent directories are created with mode 0700.
fn write_atomic(path: &Path, contents: &str) -> Result<()> {
    use std::os::unix::fs::DirBuilderExt;
    if let Some(parent) = path.parent() {
        std::fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(parent)?;
    }
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, contents)?;
    std::fs::rename(&tmp, path)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_download_with_mock_url() {
        let updater = ListUpdater::new("http://example.com/list.txt".into(), None);
        // Just test that the struct is created correctly
        assert_eq!(updater.interval().as_secs(), 24 * 60 * 60);
    }

    #[test]
    fn test_refresh_interval_custom() {
        let updater = ListUpdater::new(
            "http://example.com/list.txt".into(),
            Some(Duration::from_secs(3600)),
        );
        assert_eq!(updater.interval().as_secs(), 3600);
    }

    #[test]
    fn validate_accepts_header() {
        assert!(validate_list("[Adblock Plus 2.0]\n! comment\n").is_ok());
    }

    #[test]
    fn validate_accepts_bare_rules() {
        assert!(validate_list("||doubleclick.net^\n").is_ok());
        assert!(validate_list("@@||example.com/ok\n").is_ok());
    }

    #[test]
    fn validate_rejects_html_error_page() {
        assert!(validate_list("<html><body>404 Not Found</body></html>").is_err());
        assert!(validate_list("").is_err());
    }

    fn tmp(name: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!(
            "rb-listupdater-{}-{name}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&p);
        p
    }

    #[test]
    fn write_atomic_roundtrip_and_staleness() {
        let dir = tmp("cache");
        let cache = dir.join("filters").join("easylist.txt");

        // Missing cache is stale.
        let up = ListUpdater::with_cache("http://example.com/x".into(), None, cache.clone());
        assert!(up.cache_is_stale());

        // Fresh cache is not stale.
        write_atomic(&cache, "[Adblock Plus 2.0]\n||doubleclick.net^\n").unwrap();
        assert!(!up.cache_is_stale());
        assert!(cache.is_file());
        assert!(!cache.with_extension("tmp").exists());

        // Zero interval is always stale.
        let eager = ListUpdater::with_cache(
            "http://example.com/x".into(),
            Some(Duration::ZERO),
            cache.clone(),
        );
        assert!(eager.cache_is_stale());

        // Cached body compiles into an engine that blocks.
        let nf = up.load_cached().unwrap();
        assert!(nf.should_block(
            "https://ad.doubleclick.net/x.js",
            "https://example.com/",
            "script"
        ));

        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn without_cache_load_cached_errors() {
        let up = ListUpdater::new("http://example.com/x".into(), None);
        assert!(up.load_cached().is_err());
        assert!(up.cache_is_stale());
    }
}
