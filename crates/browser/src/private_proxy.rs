//! Preference and network configuration for proxied private browsing.

use cef::{CefString, ImplPreferenceManager, JsonParserOptions, PreferenceManager, RequestContext};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::fs;
use std::io::ErrorKind;
use std::net::Ipv4Addr;
use std::path::Path;
use url::{Host, Url};

pub const FILE: &str = "private-proxy.json";

#[derive(Default, Deserialize, Serialize)]
pub struct Settings {
    pub enabled: bool,
    pub endpoint: String,
}

impl Settings {
    pub fn load(profile: &Path) -> Result<Self, &'static str> {
        let bytes = match fs::read(profile.join(FILE)) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(Self::default()),
            Err(_) => return Err("Private proxy settings could not be read. Save them again to start a private session."),
        };
        let saved: Self = serde_json::from_slice(&bytes).map_err(|_| {
            "Private proxy settings are unreadable. Save them again to start a private session."
        })?;
        Self::validate(saved.enabled, &saved.endpoint)
    }

    pub fn validate(enabled: bool, endpoint: &str) -> Result<Self, &'static str> {
        let endpoint = endpoint.trim();
        let endpoint = if !enabled && endpoint.is_empty() {
            String::new()
        } else {
            proxy_server(endpoint)?
        };
        Ok(Self { enabled, endpoint })
    }
}

fn proxy_server(endpoint: &str) -> Result<String, &'static str> {
    let help = "Enter an HTTPS proxy or a local SOCKS5 proxy with a port.";
    if endpoint.len() > 512 {
        return Err(help);
    }
    let url = Url::parse(endpoint).map_err(|_| help)?;
    if !url.username().is_empty() || url.password().is_some() {
        return Err("Use a proxy address without a username or password.");
    }
    if !matches!(url.path(), "" | "/") || url.query().is_some() || url.fragment().is_some() {
        return Err("Enter the proxy address and port only.");
    }
    let host = url.host().ok_or(help)?;
    let port = match url.scheme() {
        "https" => {
            if let Host::Domain(domain) = host {
                // Chromium treats punctuation such as semicolons and commas as proxy rule separators.
                if !domain.trim_end_matches('.').split('.').all(valid_dns_label) {
                    return Err(help);
                }
            }
            url.port().unwrap_or(443)
        }
        "socks5" => {
            let loopback = match host {
                Host::Ipv4(ip) => ip.is_loopback(),
                Host::Ipv6(ip) => ip.is_loopback(),
                Host::Domain(s) => s.parse::<Ipv4Addr>().is_ok_and(|ip| ip.is_loopback()),
            };
            if !loopback {
                return Err("Use a local SOCKS5 address such as 127.0.0.1 or [::1].");
            }
            url.port().ok_or(help)?
        }
        _ => return Err(help),
    };
    if port == 0 {
        return Err(help);
    }
    Ok(format!("{}://{host}:{port}", url.scheme()))
}

fn valid_dns_label(label: &str) -> bool {
    !label.is_empty()
        && label.len() <= 63
        && !label.starts_with('-')
        && !label.ends_with('-')
        && label
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
}

/// The caller waits for the context's initialization callback before opening any web view.
pub fn configure(context: &RequestContext, server: &str) -> Result<(), String> {
    let preferences = PreferenceManager::from(context);
    let options = [
        (
            "webrtc.ip_handling_policy",
            json!("disable_non_proxied_udp"),
        ),
        ("net.network_prediction_options", json!(2)),
        (
            "proxy",
            json!({
                "mode": "fixed_servers",
                "server": server,
                "bypass_list": "<-loopback>",
            }),
        ),
    ];
    for (name, value) in options {
        set_preference(&preferences, name, value)?;
    }
    Ok(())
}

fn set_preference(preferences: &PreferenceManager, name: &str, value: Value) -> Result<(), String> {
    let key = CefString::from(name);
    let mut value =
        cef::parse_json_buffer(Some(value.to_string().as_bytes()), JsonParserOptions::RFC)
            .ok_or_else(|| format!("Could not prepare the private proxy preference {name}."))?;
    // A default Rust CefString passes a null pointer, but this CEF API requires writable output.
    let mut error = CefString::from("Preference rejected");
    if preferences.set_preference(Some(&key), Some(&mut value), Some(&mut error)) != 1 {
        return Err(format!("Private proxy setup failed for {name}. ({error})"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_https_and_local_socks5() {
        for (input, output) in [
            ("https://relay.example/", "https://relay.example:443"),
            ("https://relay.example:8443", "https://relay.example:8443"),
            ("socks5://127.0.0.1:9050", "socks5://127.0.0.1:9050"),
            ("socks5://[::1]:9150", "socks5://[::1]:9150"),
        ] {
            assert_eq!(proxy_server(input), Ok(output.into()));
        }
    }

    #[test]
    fn rejects_insecure_proxy_rules_and_credentials() {
        for endpoint in [
            "",
            "direct://",
            "http://relay.example:8080",
            "socks5://relay.example:9050",
            "socks5://127.0.0.1",
            "socks5://127.0.0.1:0",
            "https://relay.example/path",
            "https://alice:secret@relay.example",
            "https://relay.example?direct",
            "https://relay.example;direct",
            "https://relay.example,direct",
        ] {
            assert!(proxy_server(endpoint).is_err(), "Accepted {endpoint}");
        }
        assert!(Settings::validate(false, "").is_ok());
        assert!(Settings::validate(true, "").is_err());
    }
}
