//! Where downloads land and how file names are made safe (M8 wiring).
//!
//! Target directory: `$XDG_DOWNLOAD_DIR` if set, else `~/Downloads`, else a
//! `downloads/` fallback inside the profile dir. The suggested file name is
//! sanitized (never a path) and deduplicated with a `name (N).ext` suffix.

use std::path::{Path, PathBuf};

use cef::{
    CefString, DownloadItem, DownloadItemCallback, ImplDownloadItem, ImplDownloadItemCallback,
};
use serde_json::{json, Value};
use tabs::TabId;

/// Resolve the download directory, creating it if needed. Never fails:
/// falls back to `<profile_dir>/downloads`.
pub fn download_dir(profile_dir: &Path) -> PathBuf {
    let candidate = std::env::var_os("XDG_DOWNLOAD_DIR")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join("Downloads")));
    for dir in candidate
        .into_iter()
        .chain(std::iter::once(profile_dir.join("downloads")))
    {
        if std::fs::create_dir_all(&dir).is_ok() {
            return dir;
        }
    }
    profile_dir.to_path_buf()
}

/// Turn a server-suggested name into a safe bare file name: strips any
/// directory components (both separators), rejects empty/dot names.
pub fn sanitize_filename(suggested: &str) -> String {
    let base = suggested
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or(suggested)
        .trim();
    let cleaned: String = base.chars().filter(|ch| !ch.is_control()).collect();
    match cleaned.as_str() {
        "" | "." | ".." => "download.bin".to_string(),
        _ => cleaned,
    }
}

/// `dir/name`, or `dir/name (1).ext`, `dir/name (2).ext`, ... on collision.
pub fn unique_path(dir: &Path, name: &str) -> PathBuf {
    unique_path_where(dir, name, |path| !path.exists())
}

pub fn unique_path_where(dir: &Path, name: &str, available: impl Fn(&Path) -> bool) -> PathBuf {
    let first = dir.join(name);
    if available(&first) {
        return first;
    }
    let (stem, ext) = match name.rsplit_once('.') {
        Some((stem, ext)) if !stem.is_empty() => (stem.to_string(), format!(".{ext}")),
        _ => (name.to_string(), String::new()),
    };
    for n in 1.. {
        let candidate = dir.join(format!("{stem} ({n}){ext}"));
        if available(&candidate) {
            return candidate;
        }
    }
    unreachable!("file name search exhausted")
}

#[derive(Clone, Copy)]
pub enum DownloadControl {
    Pause,
    Resume,
    Cancel,
}

impl DownloadControl {
    pub fn parse(action: &str) -> Result<Self, String> {
        match action {
            "pause" => Ok(Self::Pause),
            "resume" => Ok(Self::Resume),
            "cancel" => Ok(Self::Cancel),
            _ => Err("Unknown download action".into()),
        }
    }
}

#[derive(Clone)]
pub struct LiveDownload {
    pub tab: Option<TabId>,
    pub private: bool,
    pub url: String,
    pub file: String,
    pub total: i64,
    pub received: i64,
    pub state: &'static str,
    pub callback: Option<DownloadItemCallback>,
    pub id: u32,
}

impl LiveDownload {
    pub fn from_item(
        item: &DownloadItem,
        tab: Option<TabId>,
        private: bool,
        callback: Option<DownloadItemCallback>,
    ) -> Self {
        let state = if item.is_complete() == 1 {
            "complete"
        } else if item.is_canceled() == 1 {
            "cancelled"
        } else if item.is_interrupted() == 1 {
            "interrupted"
        } else if item.is_paused() == 1 {
            "paused"
        } else {
            "active"
        };
        Self {
            tab,
            private,
            callback,
            state,
            id: item.id(),
            url: CefString::from(&item.url()).to_string(),
            file: CefString::from(&item.full_path()).to_string(),
            received: item.received_bytes(),
            total: item.total_bytes(),
        }
    }

    pub fn active(&self) -> bool {
        matches!(self.state, "active" | "paused")
    }

    pub fn control(&self, action: DownloadControl) {
        if let Some(callback) = &self.callback {
            match action {
                DownloadControl::Pause => callback.pause(),
                DownloadControl::Resume => callback.resume(),
                DownloadControl::Cancel => callback.cancel(),
            }
        }
    }

    pub fn json(&self) -> Value {
        json!({
            "id": self.id, "url": self.url, "file": self.file,
            "total_bytes": self.total, "received_bytes": self.received, "state": self.state,
            "controllable": self.callback.is_some() && self.active(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitize_strips_paths_and_dots() {
        assert_eq!(sanitize_filename("file.zip"), "file.zip");
        assert_eq!(sanitize_filename("../../etc/passwd"), "passwd");
        assert_eq!(sanitize_filename("..\\..\\win.ini"), "win.ini");
        assert_eq!(sanitize_filename(""), "download.bin");
        assert_eq!(sanitize_filename(".."), "download.bin");
        assert_eq!(sanitize_filename("  spaced.pdf  "), "spaced.pdf");
    }

    #[test]
    fn unique_path_deduplicates() {
        let dir = std::env::temp_dir().join(format!("rb-dl-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        let first = unique_path(&dir, "report.pdf");
        assert_eq!(first, dir.join("report.pdf"));
        std::fs::write(&first, b"x").unwrap();

        let second = unique_path(&dir, "report.pdf");
        assert_eq!(second, dir.join("report (1).pdf"));
        std::fs::write(&second, b"x").unwrap();

        let third = unique_path(&dir, "report.pdf");
        assert_eq!(third, dir.join("report (2).pdf"));

        // Files without an extension get the suffix at the end.
        std::fs::write(dir.join("archive"), b"x").unwrap();
        assert_eq!(unique_path(&dir, "archive"), dir.join("archive (1)"));

        std::fs::remove_dir_all(&dir).unwrap();
    }
}
