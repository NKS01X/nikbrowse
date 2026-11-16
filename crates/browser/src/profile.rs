//! Profile directory handling: always mode 0700, owned by the current user.

use std::fs::{self, DirBuilder};
use std::io;
use std::os::unix::fs::{DirBuilderExt, MetadataExt, PermissionsExt};
use std::path::{Path, PathBuf};

/// `$XDG_DATA_HOME/rustbrowser/profile`, falling back to `~/.local/share/...`.
pub fn default_profile_dir() -> Option<PathBuf> {
    let base = match std::env::var_os("XDG_DATA_HOME") {
        Some(v) if !v.is_empty() => PathBuf::from(v),
        _ => PathBuf::from(std::env::var_os("HOME")?).join(".local/share"),
    };
    Some(base.join("rustbrowser").join("profile"))
}

/// Create the profile dir (and parents) with mode 0700 and verify it.
/// An existing directory with looser permissions is tightened; one owned by
/// another user is rejected.
pub fn ensure_profile_dir(path: &Path) -> io::Result<()> {
    DirBuilder::new().recursive(true).mode(0o700).create(path)?;
    let meta = fs::metadata(path)?;
    if meta.uid() != unsafe_geteuid() {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "profile directory is not owned by the current user",
        ));
    }
    if meta.permissions().mode() & 0o777 != 0o700 {
        fs::set_permissions(path, fs::Permissions::from_mode(0o700))?;
    }
    Ok(())
}

fn unsafe_geteuid() -> u32 {
    // Avoid a libc dependency: /proc/self is owned by the effective uid.
    fs::metadata("/proc/self")
        .map(|m| m.uid())
        .unwrap_or(u32::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!("rb-test-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&p);
        p
    }

    #[test]
    fn creates_with_0700() {
        let p = tmp("create").join("a/b/profile");
        ensure_profile_dir(&p).unwrap();
        assert_eq!(
            fs::metadata(&p).unwrap().permissions().mode() & 0o777,
            0o700
        );
        fs::remove_dir_all(p.ancestors().nth(3).unwrap()).unwrap();
    }

    #[test]
    fn tightens_loose_existing_dir() {
        let p = tmp("loose");
        fs::create_dir_all(&p).unwrap();
        fs::set_permissions(&p, fs::Permissions::from_mode(0o755)).unwrap();
        ensure_profile_dir(&p).unwrap();
        assert_eq!(
            fs::metadata(&p).unwrap().permissions().mode() & 0o777,
            0o700
        );
        fs::remove_dir_all(&p).unwrap();
    }
}
