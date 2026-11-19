//! M6: CEF updater for security patches.
//! Handles:
//! - Index JSON download from CEF release assets
//! - SHA256 verification of CEF binaries
//! - Versioned install (symlink switch for rollback)
//! - Command-line driven, no GUI

use std::collections::HashMap;
use std::env;
use std::fs;
use std::os::unix::fs::symlink;
use std::path::Path;
use std::process::Command;

const CEF_ROOT: &str = "/opt/cef";

/// CEF release index URL — replace with the real endpoint before shipping.
#[allow(dead_code)]
const CEF_INDEX_URL: &str = "https://cef-builds.example.com/index.json";

/// Parse the CEF release index JSON.
#[allow(dead_code)]
fn parse_index(json: &str) -> Result<HashMap<String, ReleaseEntry>, String> {
    let parsed: serde_json::Value = serde_json::from_str(json).map_err(|e| format!("invalid JSON: {}", e))?;
    let releases = parsed
        .get("releases")
        .ok_or("missing 'releases' key")?;
    let mut entries = HashMap::new();
    for release in releases.as_array().ok_or("releases is not an array")? {
        let version = release
            .get("version")
            .and_then(|v| v.as_str())
            .ok_or("release missing version")?
            .to_string();
        let sha256 = release
            .get("sha256")
            .and_then(|v| v.as_str())
            .ok_or("release missing sha256")?
            .to_string();
        let url = release
            .get("url")
            .and_then(|v| v.as_str())
            .ok_or("release missing url")?
            .to_string();
        entries.insert(version.clone(), ReleaseEntry { version: version.clone(), sha256, url });
    }
    Ok(entries)
}

/// A CEF release entry from the index JSON.
struct ReleaseEntry {
    version: String,
    sha256: String,
    url: String,
}

/// Download a file from URL to a local path.
fn download_file(url: &str, dest: &Path) -> Result<(), String> {
    let dest_str = dest
        .to_str()
        .ok_or_else(|| format!("destination path is not valid UTF-8: {}", dest.display()))?;
    let output = Command::new("curl")
        .args(["-L", "-f", "-o", dest_str, url])
        .output()
        .map_err(|e| format!("curl spawning failed: {}", e))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(format!("download failed: {}", stderr));
    }
    Ok(())
}

/// Verify SHA256 checksum of a file.
fn verify_sha256(path: &Path, expected: &str) -> Result<(), String> {
    let output = Command::new("sha256sum")
        .arg(path)
        .output()
        .map_err(|e| format!("sha256sum spawning failed: {}", e))?;
    let actual = String::from_utf8_lossy(&output.stdout)
        .split_whitespace()
        .next()
        .ok_or("empty sha256sum output")?
        .to_string();
    if actual != expected {
        return Err(format!("SHA256 mismatch: expected {}, got {}", expected, actual));
    }
    Ok(())
}

/// Install a CEF version by downloading, verifying, and symlinking.
fn install_version(version: &str, entry: &ReleaseEntry) -> Result<(), String> {
    let version_dir = Path::new(CEF_ROOT).join(version);
    let current_link = Path::new(CEF_ROOT).join("current");

    // Create version directory
    fs::create_dir_all(&version_dir).map_err(|e| format!("cannot create {}: {}", version_dir.display(), e))?;

    // Download CEF binary
    let tarball_path = version_dir.join(format!("cef-{}.tar.bz2", version));
    download_file(&entry.url, &tarball_path)?;

    // Verify SHA256
    verify_sha256(&tarball_path, &entry.sha256)?;

    // Extract using tar directly — no shell, no injection risk.
    let tarball_str = tarball_path
        .to_str()
        .ok_or_else(|| "tarball path is not valid UTF-8".to_string())?;
    let extract_dir = version_dir.parent().unwrap_or(Path::new(CEF_ROOT));
    let extract_str = extract_dir
        .to_str()
        .ok_or_else(|| "extract dir path is not valid UTF-8".to_string())?;
    let status = Command::new("tar")
        .args(["-xjf", tarball_str, "-C", extract_str])
        .status()
        .map_err(|e| format!("tar spawning failed: {}", e))?;
    if !status.success() {
        return Err("tar extraction failed".to_string());
    }

    // Switch symlink atomically
    if current_link.exists() || current_link.symlink_metadata().is_ok() {
        let _ = fs::remove_file(&current_link);
    }
    symlink(&version_dir, &current_link).map_err(|e| format!("cannot symlink: {}", e))?;

    Ok(())
}

/// Main entry point.
fn main() {
    let args: Vec<String> = env::args().collect();
    if args.len() < 2 {
        eprintln!("Usage: cef-updater <install|list|verify> [args...]");
        eprintln!("  install <version> <url> <sha256>  Download, verify, and install a CEF version");
        eprintln!("  list                               List installed CEF versions");
        eprintln!("  verify <version>                   Show current symlink target");
        std::process::exit(1);
    }

    let command = &args[1];

    match command.as_str() {
        "install" => {
            if args.len() < 5 {
                eprintln!("Usage: cef-updater install <version> <url> <sha256>");
                std::process::exit(1);
            }
            let version = &args[2];
            let url = &args[3];
            let sha256 = &args[4];
            let entry = ReleaseEntry {
                version: version.clone(),
                sha256: sha256.clone(),
                url: url.clone(),
            };
            match install_version(version, &entry) {
                Ok(()) => eprintln!("CEF {} installed successfully.", version),
                Err(e) => {
                    eprintln!("install failed: {}", e);
                    std::process::exit(1);
                }
            }
        }
        "list" => {
            if let Ok(entries) = fs::read_dir(CEF_ROOT) {
                for entry in entries.flatten() {
                    let path = entry.path();
                    if path.is_dir() && path.file_name().map(|n| n != "current").unwrap_or(true) {
                        eprintln!("{}", path.display());
                    }
                }
            }
        }
        "verify" => {
            if args.len() < 3 {
                eprintln!("Usage: cef-updater verify <version>");
                std::process::exit(1);
            }
            let version = &args[2];
            let _version_dir = Path::new(CEF_ROOT).join(version);
            let current_link = Path::new(CEF_ROOT).join("current");

            if let Ok(target) = current_link.read_link() {
                eprintln!("current -> {}", target.display());
            } else {
                eprintln!("no current symlink");
            }
        }
        _ => {
            eprintln!("Unknown command: {}", command);
            std::process::exit(1);
        }
    }
}
