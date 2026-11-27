//! Detecting that another NikBrowse instance already owns the profile.
//!
//! CEF/Chromium keeps a `SingletonLock` symlink in the profile directory while
//! a browser process is alive. When a second process starts on the same
//! profile, Chromium forwards the command line (and URL) to the first one and
//! `cef::initialize` returns 0 in the second. That is normal behaviour, not a
//! failure, so `main` must not panic on it.
//!
//! Stale locks left by a crashed process are cleaned up by Chromium itself
//! before it gives up, so a lock that is still present after a failed
//! `initialize` means a live instance.

use std::path::{Path, PathBuf};

/// Location of Chromium's singleton lock inside `profile_dir`.
pub fn lock_path(profile_dir: &Path) -> PathBuf {
    profile_dir.join("SingletonLock")
}

/// True when `profile_dir` currently holds a singleton lock.
///
/// The lock is a (usually dangling) symlink, so `symlink_metadata` is used:
/// `exists()` would follow the link and report false.
pub fn another_instance_running(profile_dir: &Path) -> bool {
    std::fs::symlink_metadata(lock_path(profile_dir)).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::os::unix::fs::symlink;

    fn tmp(name: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!("rb-singleton-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&p);
        fs::create_dir_all(&p).unwrap();
        p
    }

    #[test]
    fn no_lock_means_not_running() {
        let dir = tmp("none");
        assert!(!another_instance_running(&dir));
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn dangling_symlink_counts_as_running() {
        let dir = tmp("lock");
        symlink("somehost-12345", lock_path(&dir)).unwrap();
        assert!(another_instance_running(&dir));
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn lock_path_is_inside_profile() {
        assert_eq!(
            lock_path(Path::new("/p")),
            PathBuf::from("/p/SingletonLock")
        );
    }
}
