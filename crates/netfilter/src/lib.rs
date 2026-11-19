//! NetworkFilter (implemented in M2).
//! Adblock-based request filtering using the `adblock` crate.

use adblock::{Engine, request::Request, resources::ResourceType};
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
    /// * `resource_type` - The CEF resource type (currently unused; mapped to "other")
    ///
    /// # Note
    /// `ResourceType` from `adblock::resources` covers redirect resource types, not
    /// network request types. A TODO remains to define a proper CEF→adblock type
    /// mapping (e.g. "script", "image", "stylesheet") for more precise blocking.
    pub fn should_block(&self, url: &str, _resource_type: ResourceType) -> bool {
        // TODO: map CEF resource types to adblock request type strings.
        let request = match Request::new(url, url, "other", "") {
            Ok(r) => r,
            Err(_) => return false, // Unparseable URL: allow by default to avoid false positives.
        };
        self.engine.check_network_request(&request).should_block()
    }
}
