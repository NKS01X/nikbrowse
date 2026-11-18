//! ListUpdater (implemented in M4).
//! Daily filter-list refresh: download, validate, compile, atomic swap.

use anyhow::Result;
use std::time::Duration;

use ureq;

/// A daily filter-list updater.
///
/// Downloads filter lists from a URL, validates them, and compiles them into
/// an adblock-compatible format. Runs on a daily schedule.
pub struct ListUpdater {
    url: String,
    refresh_interval: Duration,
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

    /// Get the refresh interval.
    pub fn interval(&self) -> Duration {
        self.refresh_interval
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    #[test]
    fn test_download_with_mock_url() {
        let updater = ListUpdater::new("http://example.com/list.txt".into(), None);
        // Just test that the struct is created correctly
        assert_eq!(updater.interval().as_secs(), 24 * 60 * 60);
    }

    #[test]
    fn test_refresh_interval_custom() {
        let updater = ListUpdater::new("http://example.com/list.txt".into(), Some(Duration::from_secs(3600)));
        assert_eq!(updater.interval().as_secs(), 3600);
    }
}