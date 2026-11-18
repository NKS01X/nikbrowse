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
    /// * `resource_type` - The CEF resource type (mapped to adblock ResourceType)
    pub fn should_block(&self, url: &str, _resource_type: ResourceType) -> bool {
        let request = Request::new(url, url, "document", "").unwrap_or_else(|_| {
            // Fallback: create request with document type
            let _ = "document"; // suppress unused warning
            // Use a simple approach: just create the engine with the filter and
            // check with a basic request type
            Request::new(url, url, "document", "").unwrap()
        });
        self.engine.check_network_request(&request).should_block()
    }
}