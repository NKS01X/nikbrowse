//! Shared adblock engine for the request-interception path (M2 wiring).
//!
//! The engine lives behind an `Arc<RwLock<..>>`: CEF's IO thread reads it on
//! every resource load, the `listupdater` thread swaps it after a refresh.
//! `adblock::Engine` is statically asserted `Send + Sync` upstream, so this
//! is sound.
//!
//! Boot order: last cached list from the profile dir (instant, offline) ->
//! otherwise a tiny built-in starter set. The background refresh replaces
//! either with the full downloaded list.

use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{mpsc, Arc, RwLock};

use cef::ResourceType;
use listupdater::ListUpdater;
use netfilter::Netfilter;

/// Engine shared between the CEF IO thread and the updater thread.
pub type SharedFilter = Arc<RwLock<Netfilter>>;

/// Default filter list. Override with `NIKBROWSE_FILTER_URL`.
pub const DEFAULT_LIST_URL: &str = "https://easylist.to/easylist/easylist.txt";

/// Bootstrap rules used only until the first successful download lands in the
/// cache. Kept tiny on purpose: well-known ad/tracker hosts, ABP syntax.
const STARTER_RULES: &str = "\
[Adblock Plus 2.0]
! NikBrowse bootstrap set - replaced by the cached/downloaded list.
||doubleclick.net^
||googlesyndication.com^
||google-analytics.com^
||googletagmanager.com^
||facebook.net^
||amazon-adsystem.com^
||scorecardresearch.com^
||ads.twitter.com^
||adnxs.com^
";

static BLOCKED: AtomicU64 = AtomicU64::new(0);

/// Total requests blocked since startup (all tabs).
pub fn blocked_count() -> u64 {
    BLOCKED.load(Ordering::Relaxed)
}

/// Add `n` to the blocked-request counter.
pub fn bump_blocked(n: u64) {
    BLOCKED.fetch_add(n, Ordering::Relaxed);
}

/// The list URL: `$NIKBROWSE_FILTER_URL` or [`DEFAULT_LIST_URL`].
pub fn list_url() -> String {
    std::env::var("NIKBROWSE_FILTER_URL")
        .ok()
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| DEFAULT_LIST_URL.to_string())
}

/// Cache file for the downloaded list inside the profile dir.
pub fn cache_path(profile_dir: &Path) -> std::path::PathBuf {
    profile_dir.join("filters").join("easylist.txt")
}

/// Build the shared engine: cached list if present, else starter rules.
pub fn init(profile_dir: &Path) -> SharedFilter {
    let updater = ListUpdater::with_cache(list_url(), None, cache_path(profile_dir));
    let nf = updater.load_cached().unwrap_or_else(|e| {
        eprintln!("[netfilter] no cached list ({e:#}); using built-in starter rules");
        Netfilter::new(STARTER_RULES).expect("compiling the built-in starter rules cannot fail")
    });
    Arc::new(RwLock::new(nf))
}

/// Refresh automatically and accept an explicit request from browser settings.
pub fn spawn_refresh_worker(
    shared: SharedFilter,
    profile_dir: &Path,
) -> std::io::Result<mpsc::SyncSender<()>> {
    let updater = ListUpdater::with_cache(list_url(), None, cache_path(profile_dir));
    let (sender, receiver) = mpsc::sync_channel(1);
    std::thread::Builder::new()
        .name("listupdater".into())
        .spawn(move || {
            let mut refresh = updater.cache_is_stale();
            loop {
                if refresh {
                    match updater.refresh_to_cache() {
                        Ok(fresh) => {
                            if let Ok(mut current) = shared.write() {
                                *current = fresh;
                            }
                            crate::tabhost::report_filter_refresh(true);
                        }
                        Err(error) => {
                            eprintln!("[listupdater] refresh failed: {error:#}");
                            crate::tabhost::report_filter_refresh(false);
                        }
                    }
                }
                refresh = match receiver.recv_timeout(updater.interval()) {
                    Ok(()) => true,
                    Err(mpsc::RecvTimeoutError::Timeout) => updater.cache_is_stale(),
                    Err(mpsc::RecvTimeoutError::Disconnected) => break,
                };
            }
        })?;
    Ok(sender)
}

/// Map a CEF resource type onto an adblock request-type string.
///
/// adblock understands: document, subdocument, script, image, stylesheet,
/// object, xmlhttprequest, media, font, ping, websocket, other, ...
pub fn request_type_str(rt: ResourceType) -> &'static str {
    if rt == ResourceType::MAIN_FRAME {
        "document"
    } else if rt == ResourceType::SUB_FRAME {
        "subdocument"
    } else if rt == ResourceType::STYLESHEET {
        "stylesheet"
    } else if rt == ResourceType::SCRIPT {
        "script"
    } else if rt == ResourceType::IMAGE || rt == ResourceType::FAVICON {
        "image"
    } else if rt == ResourceType::FONT_RESOURCE {
        "font"
    } else if rt == ResourceType::OBJECT || rt == ResourceType::PLUGIN_RESOURCE {
        "object"
    } else if rt == ResourceType::MEDIA {
        "media"
    } else if rt == ResourceType::XHR {
        "xmlhttprequest"
    } else if rt == ResourceType::PING {
        "ping"
    } else if rt == ResourceType::WORKER
        || rt == ResourceType::SHARED_WORKER
        || rt == ResourceType::SERVICE_WORKER
    {
        "script"
    } else {
        // SUB_RESOURCE, PREFETCH, CSP_REPORT, NAVIGATION_PRELOAD_*, unknown.
        "other"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_important_resource_types() {
        assert_eq!(request_type_str(ResourceType::MAIN_FRAME), "document");
        assert_eq!(request_type_str(ResourceType::SUB_FRAME), "subdocument");
        assert_eq!(request_type_str(ResourceType::SCRIPT), "script");
        assert_eq!(request_type_str(ResourceType::STYLESHEET), "stylesheet");
        assert_eq!(request_type_str(ResourceType::IMAGE), "image");
        assert_eq!(request_type_str(ResourceType::FAVICON), "image");
        assert_eq!(request_type_str(ResourceType::FONT_RESOURCE), "font");
        assert_eq!(request_type_str(ResourceType::XHR), "xmlhttprequest");
        assert_eq!(request_type_str(ResourceType::MEDIA), "media");
        assert_eq!(request_type_str(ResourceType::PING), "ping");
        assert_eq!(request_type_str(ResourceType::WORKER), "script");
        assert_eq!(request_type_str(ResourceType::SERVICE_WORKER), "script");
    }

    #[test]
    fn unknown_types_fall_back_to_other() {
        assert_eq!(request_type_str(ResourceType::PREFETCH), "other");
        assert_eq!(request_type_str(ResourceType::CSP_REPORT), "other");
        assert_eq!(request_type_str(ResourceType::SUB_RESOURCE), "other");
    }

    #[test]
    fn starter_rules_are_valid_and_block() {
        let nf = Netfilter::new(STARTER_RULES).unwrap();
        assert!(nf.should_block(
            "https://ad.doubleclick.net/x.js",
            "https://example.com/",
            "script"
        ));
        assert!(!nf.should_block("https://example.com/x.js", "https://example.com/", "script"));
    }

    #[test]
    fn counter_counts() {
        let before = blocked_count();
        bump_blocked(3);
        assert_eq!(blocked_count(), before + 3);
    }
}
