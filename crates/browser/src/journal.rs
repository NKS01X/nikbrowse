//! Append-only JSONL records in the profile dir: history, bookmarks,
//! downloads. One small file each, one JSON object per line.
//!
//! The profile dir is already 0700 (see `profile.rs`), so records inherit
//! that protection. Writes are open-append-close per record: browsing rates
//! are low and this keeps the code crash-safe (at worst one torn tail line).
//!
//! The Deck frontend reads its own preview state from `localStorage`; syncing
//! these native records into the Deck UI is the IPC milestone. These files
//! are the native record of truth.

use std::fs::OpenOptions;
use std::io::Write;
use std::path::{Path, PathBuf};

pub const HISTORY_FILE: &str = "history.jsonl";
pub const BOOKMARKS_FILE: &str = "bookmarks.jsonl";
pub const DOWNLOADS_FILE: &str = "downloads.jsonl";

/// A journal rooted at the profile directory.
#[derive(Clone)]
pub struct Journal {
    dir: PathBuf,
}

impl Journal {
    pub fn new(profile_dir: &Path) -> Journal {
        Journal {
            dir: profile_dir.to_path_buf(),
        }
    }

    /// Record a page visit: `{"ts":...,"url":...,"title":...}`.
    pub fn record_history(&self, url: &str, title: &str) {
        let line = format!(
            "{{\"ts\":{},\"url\":\"{}\",\"title\":\"{}\"}}",
            now_unix(),
            json_escape(url),
            json_escape(title)
        );
        self.append(HISTORY_FILE, &line);
    }

    /// Record a bookmark: `{"ts":...,"url":...,"title":...}`.
    pub fn record_bookmark(&self, url: &str, title: &str) {
        let line = format!(
            "{{\"ts\":{},\"url\":\"{}\",\"title\":\"{}\"}}",
            now_unix(),
            json_escape(url),
            json_escape(title)
        );
        self.append(BOOKMARKS_FILE, &line);
    }

    /// Record a download state change:
    /// `{"ts":...,"url":...,"file":...,"total_bytes":...,"state":...}`.
    pub fn record_download(&self, url: &str, file: &str, total_bytes: i64, state: &str) {
        let line = format!(
            "{{\"ts\":{},\"url\":\"{}\",\"file\":\"{}\",\"total_bytes\":{},\"state\":\"{}\"}}",
            now_unix(),
            json_escape(url),
            json_escape(file),
            total_bytes,
            json_escape(state)
        );
        self.append(DOWNLOADS_FILE, &line);
    }

    /// Read the last `n` non-empty lines of a journal file, oldest first.
    /// Returns an empty vec when the file does not exist yet.
    pub fn tail(&self, file: &str, n: usize) -> Vec<String> {
        let Ok(body) = std::fs::read_to_string(self.dir.join(file)) else {
            return Vec::new();
        };
        let lines: Vec<String> = body
            .lines()
            .filter(|l| !l.trim().is_empty())
            .map(|l| l.to_string())
            .collect();
        let skip = lines.len().saturating_sub(n);
        lines[skip..].to_vec()
    }

    fn append(&self, file: &str, line: &str) {
        let path = self.dir.join(file);
        let result = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&path)
            .and_then(|mut f| writeln!(f, "{line}"));
        if let Err(e) = result {
            eprintln!("[journal] cannot append to {}: {e}", path.display());
        }
    }
}

/// Minimal JSON string escaping (no serde dependency in this crate).
pub fn json_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out
}

fn now_unix() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escapes_quotes_backslash_and_controls() {
        assert_eq!(json_escape("a\"b\\c\nd\te"), "a\\\"b\\\\c\\nd\\te");
        assert_eq!(json_escape("\u{0007}"), "\\u0007");
        assert_eq!(json_escape("plain"), "plain");
        assert_eq!(json_escape("héllo — ✓"), "héllo — ✓");
    }

    #[test]
    fn appends_one_object_per_line() {
        let dir = std::env::temp_dir().join(format!("rb-journal-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let j = Journal::new(&dir);

        j.record_history("https://example.com/", "Example \"Quoted\"");
        j.record_history("https://a.example/", "A");
        j.record_bookmark("https://b.example/", "B");
        j.record_download("https://x.example/f.zip", "/tmp/f.zip", 42, "complete");

        let history = std::fs::read_to_string(dir.join(HISTORY_FILE)).unwrap();
        assert_eq!(history.lines().count(), 2);
        assert!(history.contains("\"url\":\"https://example.com/\""));
        assert!(history.contains("\"title\":\"Example \\\"Quoted\\\"\""));

        let bookmarks = std::fs::read_to_string(dir.join(BOOKMARKS_FILE)).unwrap();
        assert_eq!(bookmarks.lines().count(), 1);

        let downloads = std::fs::read_to_string(dir.join(DOWNLOADS_FILE)).unwrap();
        assert!(downloads.contains("\"state\":\"complete\""));
        assert!(downloads.contains("\"total_bytes\":42"));

        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn tail_returns_last_n_lines_oldest_first() {
        let dir = std::env::temp_dir().join(format!("rb-journal-tail-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let j = Journal::new(&dir);

        // Missing file → empty.
        assert!(j.tail(HISTORY_FILE, 10).is_empty());

        for i in 0..5 {
            j.record_history(&format!("https://example.com/{i}"), &format!("T{i}"));
        }
        let all = j.tail(HISTORY_FILE, 10);
        assert_eq!(all.len(), 5);
        let last_two = j.tail(HISTORY_FILE, 2);
        assert_eq!(last_two.len(), 2);
        assert!(last_two[0].contains("example.com/3"));
        assert!(last_two[1].contains("example.com/4"));

        std::fs::remove_dir_all(&dir).unwrap();
    }
}
