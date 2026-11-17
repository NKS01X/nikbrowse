//! M4: daily filter-list refresh. Transport is abstracted behind `Fetcher`
//! so the logic is testable offline; plug an HTTP client in at the call site.
//!
//! NOTE: written without a compiler available.

use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

pub struct ListSource {
    pub name: &'static str,
    pub url: &'static str,
}

pub const DEFAULT_LISTS: &[ListSource] = &[
    ListSource { name: "easylist.txt", url: "https://easylist.to/easylist/easylist.txt" },
    ListSource { name: "easyprivacy.txt", url: "https://easylist.to/easylist/easyprivacy.txt" },
];

pub const DEFAULT_MAX_AGE: Duration = Duration::from_secs(24 * 60 * 60);

pub trait Fetcher {
    fn fetch(&self, url: &str) -> io::Result<String>;
}

/// True when the file is missing, unreadable, or older than `max_age`.
pub fn is_stale(path: &Path, max_age: Duration) -> bool {
    let Ok(meta) = fs::metadata(path) else { return true };
    let Ok(modified) = meta.modified() else { return true };
    SystemTime::now()
        .duration_since(modified)
        .map(|age| age >= max_age)
        .unwrap_or(false)
}

/// Reject empty bodies and HTML error pages so a bad download never replaces
/// a good list.
pub fn looks_like_filter_list(body: &str) -> bool {
    let t = body.trim_start();
    !t.is_empty() && !t.starts_with('<') && t.lines().filter(|l| !l.trim().is_empty()).count() >= 2
}

/// Refresh one list if stale. Returns Ok(true) when the file was replaced.
pub fn update_list(
    fetcher: &dyn Fetcher,
    src: &ListSource,
    dir: &Path,
    max_age: Duration,
) -> io::Result<bool> {
    let dest: PathBuf = dir.join(src.name);
    if !is_stale(&dest, max_age) {
        return Ok(false);
    }
    let body = fetcher.fetch(src.url)?;
    if !looks_like_filter_list(&body) {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "downloaded list failed validation"));
    }
    fs::create_dir_all(dir)?;
    let tmp = dir.join(format!("{}.tmp", src.name));
    {
        let mut f = fs::File::create(&tmp)?;
        f.write_all(body.as_bytes())?;
        f.sync_all()?;
    }
    fs::rename(&tmp, &dest)?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Mock(String);
    impl Fetcher for Mock {
        fn fetch(&self, _url: &str) -> io::Result<String> {
            Ok(self.0.clone())
        }
    }

    const SRC: ListSource = ListSource { name: "t.txt", url: "http://x" };

    fn tmpdir(n: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!("lu-{}-{n}", std::process::id()));
        let _ = fs::remove_dir_all(&p);
        p
    }

    #[test]
    fn writes_when_missing_then_skips_when_fresh() {
        let d = tmpdir("a");
        let m = Mock("[Adblock Plus 2.0]\n||ads.example^\n".into());
        assert!(update_list(&m, &SRC, &d, DEFAULT_MAX_AGE).unwrap());
        assert!(!update_list(&m, &SRC, &d, DEFAULT_MAX_AGE).unwrap());
        fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn rejects_html_and_keeps_old_file() {
        let d = tmpdir("b");
        let good = Mock("! ok\n||a.example^\n".into());
        update_list(&good, &SRC, &d, Duration::ZERO).unwrap();
        let bad = Mock("<html>\n<body>502</body>\n".into());
        assert!(update_list(&bad, &SRC, &d, Duration::ZERO).is_err());
        assert!(fs::read_to_string(d.join("t.txt")).unwrap().contains("a.example"));
        fs::remove_dir_all(&d).unwrap();
    }
}
