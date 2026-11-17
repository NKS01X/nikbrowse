//! M2: request filtering on top of the `adblock` engine.
//!
//! NOTE: written without a compiler available. The `adblock` calls follow the
//! 0.10 API (`Engine::from_rules`, `Request::new`, `check_network_request`);
//! fix signatures on the first `cargo build` if they differ.

use adblock::lists::ParseOptions;
use adblock::request::Request;
use adblock::Engine;

/// Resource kinds as seen by the browser, mapped to adblock request types.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResourceType {
    MainFrame,
    SubFrame,
    Stylesheet,
    Script,
    Image,
    Font,
    Object,
    Xhr,
    Ping,
    Media,
    WebSocket,
    Other,
}

impl ResourceType {
    pub fn as_adblock(self) -> &'static str {
        match self {
            Self::MainFrame => "document",
            Self::SubFrame => "subdocument",
            Self::Stylesheet => "stylesheet",
            Self::Script => "script",
            Self::Image => "image",
            Self::Font => "font",
            Self::Object => "object",
            Self::Xhr => "xmlhttprequest",
            Self::Ping => "ping",
            Self::Media => "media",
            Self::WebSocket => "websocket",
            Self::Other => "other",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Verdict {
    Allow,
    Block,
    Redirect(String),
}

pub struct NetFilter {
    engine: Engine,
}

impl NetFilter {
    pub fn from_rules<I, S>(rules: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: AsRef<str>,
    {
        Self {
            engine: Engine::from_rules(rules, ParseOptions::default()),
        }
    }

    /// Decide on one request. Main-frame navigations are never blocked, and
    /// anything that fails to parse is allowed (fail open, never break pages).
    pub fn check(&self, url: &str, source_url: &str, ty: ResourceType) -> Verdict {
        if ty == ResourceType::MainFrame {
            return Verdict::Allow;
        }
        let Ok(req) = Request::new(url, source_url, ty.as_adblock()) else {
            return Verdict::Allow;
        };
        let r = self.engine.check_network_request(&req);
        if let Some(red) = r.redirect {
            Verdict::Redirect(red)
        } else if r.matched {
            Verdict::Block
        } else {
            Verdict::Allow
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn f() -> NetFilter {
        NetFilter::from_rules([
            "||ads.example.com^",
            "||tracker.example.net^$third-party",
            "@@||ads.example.com/allowed.js",
        ])
    }

    #[test]
    fn blocks_matching_request() {
        let v = f().check("https://ads.example.com/x.js", "https://site.org/", ResourceType::Script);
        assert_eq!(v, Verdict::Block);
    }

    #[test]
    fn exception_rule_allows() {
        let v = f().check("https://ads.example.com/allowed.js", "https://site.org/", ResourceType::Script);
        assert_eq!(v, Verdict::Allow);
    }

    #[test]
    fn unrelated_request_allowed() {
        let v = f().check("https://site.org/app.js", "https://site.org/", ResourceType::Script);
        assert_eq!(v, Verdict::Allow);
    }

    #[test]
    fn main_frame_never_blocked() {
        let v = f().check("https://ads.example.com/", "https://ads.example.com/", ResourceType::MainFrame);
        assert_eq!(v, Verdict::Allow);
    }

    #[test]
    fn bad_url_fails_open() {
        let v = f().check("not a url", "also not", ResourceType::Image);
        assert_eq!(v, Verdict::Allow);
    }
}
