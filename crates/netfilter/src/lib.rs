//! NetworkFilter (implemented in M2).
//! Adblock-based request filtering using the `adblock` crate.

use adblock::{Engine, request::Request};
use anyhow::Result;

/// Compiled adblock filter engine.
pub struct Netfilter {
    engine: Engine,
}

impl Netfilter {
    /// Create a new Netfilter from adblock filter lists.
    ///
    /// # Arguments
    /// * `lists` - Adblock filter list text (e.g. EasyList, EasyPrivacy)
    pub fn new(lists: &str) -> Result<Self> {
        let mut filter_set = adblock::lists::FilterSet::new(false);
        filter_set.add_filter_list(lists.to_string(), adblock::lists::ParseOptions::default());
        let engine = Engine::new_with_filter_set(filter_set);
        Ok(Netfilter { engine })
    }

    /// Check if a network request should be blocked.
    ///
    /// # Arguments
    /// * `url` - The full URL of the request
    /// * `source_url` - The URL of the page/frame that initiated the request
    ///   (used for first-party vs third-party matching)
    /// * `request_type` - adblock request type string: "document", "script",
    ///   "image", "stylesheet", "font", "media", "object", "xmlhttprequest",
    ///   "subdocument", "ping", "other", ... The caller maps CEF resource
    ///   types onto these (see `browser::blocking::request_type_str`).
    ///
    /// # Note
    /// An unparseable URL is allowed (returns `false`) to avoid false
    /// positives breaking pages.
    pub fn should_block(&self, url: &str, source_url: &str, request_type: &str) -> bool {
        let request = match Request::new(url, source_url, request_type, "") {
            Ok(r) => r,
            Err(_) => return false, // Unparseable URL: allow by default to avoid false positives.
        };
        self.engine.check_network_request(&request).should_block()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RULES: &str = "[Adblock Plus 2.0]\n||doubleclick.net^\n||tracker.example/pixel.gif\n";

    #[test]
    fn blocks_matching_rule() {
        let nf = Netfilter::new(RULES).unwrap();
        assert!(nf.should_block(
            "https://ad.doubleclick.net/serve.js",
            "https://example.com/",
            "script"
        ));
    }

    #[test]
    fn allows_unrelated_request() {
        let nf = Netfilter::new(RULES).unwrap();
        assert!(!nf.should_block(
            "https://example.com/app.js",
            "https://example.com/",
            "script"
        ));
    }

    #[test]
    fn unparseable_url_is_allowed() {
        let nf = Netfilter::new(RULES).unwrap();
        assert!(!nf.should_block("not a url", "", "other"));
    }

    #[test]
    fn request_type_is_used_not_hardcoded() {
        // A rule restricted to scripts must not block the same URL as an image.
        let nf = Netfilter::new("||cdn.example/lib.js$script\n").unwrap();
        assert!(nf.should_block(
            "https://cdn.example/lib.js",
            "https://example.com/",
            "script"
        ));
        assert!(!nf.should_block(
            "https://cdn.example/lib.js",
            "https://example.com/",
            "image"
        ));
    }
}
