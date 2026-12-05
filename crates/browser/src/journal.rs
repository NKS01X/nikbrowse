//! Profile records stored as JSON Lines, with atomic replacement for deletions.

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

    pub fn entries(&self, file: &str) -> Vec<serde_json::Value> {
        let path = self.dir.join(file);
        let Ok(file) = std::fs::File::open(path) else {
            return Vec::new();
        };
        use std::io::BufRead;
        std::io::BufReader::new(file)
            .lines()
            .map_while(Result::ok)
            .filter_map(|line| serde_json::from_str::<serde_json::Value>(&line).ok())
            .filter(serde_json::Value::is_object)
            .collect()
    }

    pub fn remove_url(&self, file: &str, url: &str) -> std::io::Result<()> {
        let records: Vec<_> = self
            .entries(file)
            .into_iter()
            .filter(|entry| entry["url"] != url)
            .collect();
        let dest = self.dir.join(file);
        let temp = dest.with_extension("jsonl.tmp");
        let mut output = std::fs::File::create(&temp)?;
        for record in records {
            serde_json::to_writer(&mut output, &record)?;
            writeln!(output)?;
        }
        output.sync_all()?;
        std::fs::rename(temp, dest)
    }

    pub fn clear(&self, file: &str) -> std::io::Result<()> {
        match std::fs::remove_file(self.dir.join(file)) {
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(()),
            result => result,
        }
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
    fn removes_matching_urls_and_ignores_a_torn_line() {
        let dir = std::env::temp_dir().join(format!("rb-journal-delete-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let journal = Journal::new(&dir);
        journal.record_history("https://example.com/a", "A");
        journal.record_history("https://example.com/b", "B");
        let mut file = OpenOptions::new()
            .append(true)
            .open(dir.join(HISTORY_FILE))
            .unwrap();
        writeln!(file, "{{torn").unwrap();
        assert_eq!(journal.entries(HISTORY_FILE).len(), 2);
        journal
            .remove_url(HISTORY_FILE, "https://example.com/a")
            .unwrap();
        assert_eq!(journal.entries(HISTORY_FILE)[0]["title"], "B");
        journal.clear(HISTORY_FILE).unwrap();
        assert!(journal.entries(HISTORY_FILE).is_empty());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
