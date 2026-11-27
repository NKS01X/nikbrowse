//! Where downloads land and how file names are made safe (M8 wiring).
//!
//! Target directory: `$XDG_DOWNLOAD_DIR` if set, else `~/Downloads`, else a
//! `downloads/` fallback inside the profile dir. The suggested file name is
//! sanitized (never a path) and deduplicated with a `name (N).ext` suffix.

use std::path::{Path, PathBuf};

/// Resolve the download directory, creating it if needed. Never fails:
/// falls back to `<profile_dir>/downloads`.
pub fn download_dir(profile_dir: &Path) -> PathBuf {
    let candidate = std::env::var_os("XDG_DOWNLOAD_DIR")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join("Downloads")));
    for dir in candidate.into_iter().chain(std::iter::once(profile_dir.join("downloads"))) {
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
    match base {
        "" | "." | ".." => "download.bin".to_string(),
        b => b.to_string(),
    }
}

/// `dir/name`, or `dir/name (1).ext`, `dir/name (2).ext`, ... on collision.
pub fn unique_path(dir: &Path, name: &str) -> PathBuf {
    let first = dir.join(name);
    if !first.exists() {
        return first;
    }
    let (stem, ext) = match name.rsplit_once('.') {
        Some((stem, ext)) if !stem.is_empty() => (stem.to_string(), format!(".{ext}")),
        _ => (name.to_string(), String::new()),
    };
    for n in 1..10_000u32 {
        let candidate = dir.join(format!("{stem} ({n}){ext}"));
        if !candidate.exists() {
            return candidate;
        }
    }
    // Practically unreachable; last resort keeps the download functional.
    dir.join(format!("{stem}-{}{}", std::process::id(), ext))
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
