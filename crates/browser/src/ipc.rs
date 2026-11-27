//! Deck ↔ shell IPC: command parsing and response building.
//!
//! This module is the pure, CEF-free core of the bridge so it can be unit
//! tested without a running browser. The wire protocol (process messages) is:
//!
//! - renderer → browser: `"nb.invoke"` `[id: int, command: string, args: string(json)]`
//! - browser → renderer: `"nb.reply"`  `[id: int, ok: bool, payload: string(json)]`
//!
//! `args` is a *flat* JSON object produced by the Deck (`JSON.stringify` of a
//! plain object); `payload` is a JSON document built here with
//! `journal::json_escape`. Replies resolve the Promise returned by
//! `window.nikbrowse.invoke()` in the Deck.

use tabs::{TabId, TabManager, TabState};

use crate::journal::json_escape;

/// Process-message names (browser ↔ renderer).
pub const MSG_INVOKE: &str = "nb.invoke";
pub const MSG_REPLY: &str = "nb.reply";
/// Browser → renderer push events: `[name: string, payload: string(json)]`.
pub const MSG_EVENT: &str = "nb.event";

/// Event carrying the full tab snapshot after any tab change.
pub const EVENT_TABS: &str = "tabs";

/// A parsed bridge command.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Command {
    Ping,
    /// Session stats: blocked count, tab count, active tab.
    Stats,
    /// List all tabs (id, url, title, state).
    TabList,
    /// Open a new tab; `url` of None means the home surface.
    TabNew { url: Option<String> },
    TabActivate { id: u64 },
    TabClose { id: u64 },
    /// Bookmark the active web page.
    BookmarkAdd,
    /// Last N lines of a journal file, as raw JSON objects.
    RecordsTail { file: &'static str, limit: usize },
    WindowMinimize,
    WindowToggleMaximize,
    WindowClose,
}

/// Cap on records returned by `records.tail`.
const RECORDS_TAIL_MAX: usize = 100;

/// Parse a command name + flat JSON args into a [`Command`].
pub fn parse(name: &str, args: &str) -> Result<Command, String> {
    match name {
        "ping" => Ok(Command::Ping),
        "stats" => Ok(Command::Stats),
        "tab.list" => Ok(Command::TabList),
        "tab.new" => Ok(Command::TabNew {
            url: json_get_str(args, "url"),
        }),
        "tab.activate" => Ok(Command::TabActivate {
            id: json_get_u64(args, "id")
                .ok_or("tab.activate: missing numeric \"id\" argument")?,
        }),
        "tab.close" => Ok(Command::TabClose {
            id: json_get_u64(args, "id").ok_or("tab.close: missing numeric \"id\" argument")?,
        }),
        "bookmark.add" => Ok(Command::BookmarkAdd),
        "records.tail" => {
            let file = match json_get_str(args, "kind").as_deref() {
                Some("history") => crate::journal::HISTORY_FILE,
                Some("bookmarks") => crate::journal::BOOKMARKS_FILE,
                Some("downloads") => crate::journal::DOWNLOADS_FILE,
                other => {
                    return Err(format!(
                        "records.tail: \"kind\" must be history|bookmarks|downloads, got {other:?}"
                    ));
                }
            };
            let limit = json_get_u64(args, "n")
                .map(|n| (n as usize).clamp(1, RECORDS_TAIL_MAX))
                .unwrap_or(50);
            Ok(Command::RecordsTail { file, limit })
        }
        "window.minimize" => Ok(Command::WindowMinimize),
        "window.toggle_maximize" => Ok(Command::WindowToggleMaximize),
        "window.close" => Ok(Command::WindowClose),
        other => Err(format!("unknown command: {other:?}")),
    }
}

// --------------------------------------------------------- responses ------

/// `{"pong":true,"version":"x.y.z"}`
pub fn pong_json() -> String {
    format!(
        "{{\"pong\":true,\"version\":\"{}\"}}",
        env!("CARGO_PKG_VERSION")
    )
}

/// `{"blocked":N,"tabs":M,"active":id|null}`
pub fn stats_json(blocked: u64, mgr: &TabManager) -> String {
    let active = match mgr.active() {
        Some(id) => id.0.to_string(),
        None => "null".to_string(),
    };
    format!(
        "{{\"blocked\":{blocked},\"tabs\":{},\"active\":{active}}}",
        mgr.len()
    )
}

/// `{"tabs":[{...}],"active":id|null}` in tab order.
pub fn tab_list_json(mgr: &TabManager) -> String {
    let active = mgr.active();
    let mut tabs = String::from("[");
    let mut first = true;
    for id in mgr.order() {
        let Some(entry) = tab_entry_json(mgr, *id) else { continue };
        if !first {
            tabs.push(',');
        }
        first = false;
        tabs.push_str(&entry);
    }
    tabs.push(']');
    let active_json = match active {
        Some(id) => id.0.to_string(),
        None => "null".to_string(),
    };
    format!("{{\"tabs\":{tabs},\"active\":{active_json}}}")
}

/// One tab entry: `{"id":N,"url":"…","title":"…","state":"…","active":bool}`.
pub fn tab_entry_json(mgr: &TabManager, id: TabId) -> Option<String> {
    let tab = mgr.get(id)?;
    let state = match tab.state {
        TabState::Active => "active",
        TabState::Background => "background",
        TabState::Discarded => "discarded",
    };
    Some(format!(
        "{{\"id\":{},\"url\":\"{}\",\"title\":\"{}\",\"state\":\"{}\",\"active\":{}}}",
        id.0,
        json_escape(&tab.snapshot.url),
        json_escape(&tab.snapshot.title),
        state,
        if mgr.active() == Some(id) { "true" } else { "false" }
    ))
}

/// `{"records":[<line>,<line>,...]}` — journal lines are already JSON objects.
pub fn records_json(lines: &[String]) -> String {
    format!("{{\"records\":[{}]}}", lines.join(","))
}

/// Error payload: `{"error":"..."}`.
pub fn error_json(msg: &str) -> String {
    format!("{{\"error\":\"{}\"}}", json_escape(msg))
}

// ---------------------------------------------------- json arg parsing ----
//
// Minimal flat-object extraction, *not* a general JSON parser: it finds
// `"key"` then `:` then a string/number value, which is all the Deck sends.
// Nested objects, arrays and lookalike keys inside strings are unsupported.

/// Extract a string field: `{"url":"https://…"}` → `Some("https://…")`.
/// JSON string escapes are decoded.
pub fn json_get_str(args: &str, key: &str) -> Option<String> {
    let after = after_key(args, key)?;
    let after = after.trim_start();
    let s = after.strip_prefix('"')?;
    let mut out = String::new();
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        match c {
            '\\' => match chars.next() {
                Some('n') => out.push('\n'),
                Some('t') => out.push('\t'),
                Some('r') => out.push('\r'),
                Some('"') => out.push('"'),
                Some('\\') => out.push('\\'),
                Some('/') => out.push('/'),
                Some('u') => {
                    let hex: String = chars.by_ref().take(4).collect();
                    if let Some(ch) = u32::from_str_radix(&hex, 16).ok().and_then(char::from_u32) {
                        out.push(ch);
                    }
                }
                Some(other) => {
                    out.push('\\');
                    out.push(other);
                }
                None => return None,
            },
            '"' => return Some(out),
            c => out.push(c),
        }
    }
    None
}

/// Extract a non-negative integer field: `{"id":3}` → `Some(3)`.
pub fn json_get_u64(args: &str, key: &str) -> Option<u64> {
    let after = after_key(args, key)?.trim_start();
    let digits: String = after.chars().take_while(|c| c.is_ascii_digit()).collect();
    if digits.is_empty() {
        None
    } else {
        digits.parse().ok()
    }
}

/// Slice everything after `"key" :` in a flat object, or None.
fn after_key<'a>(args: &'a str, key: &str) -> Option<&'a str> {
    let pat = format!("\"{key}\"");
    let mut rest = args;
    while let Some(pos) = rest.find(&pat) {
        let after = &rest[pos + pat.len()..];
        let trimmed = after.trim_start();
        if let Some(v) = trimmed.strip_prefix(':') {
            return Some(v);
        }
        // Same text but not a key position (e.g. inside a value): keep looking.
        rest = &rest[pos + 1..];
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use tabs::Config;

    #[test]
    fn parse_simple_commands() {
        assert_eq!(parse("ping", "{}"), Ok(Command::Ping));
        assert_eq!(parse("stats", "{}"), Ok(Command::Stats));
        assert_eq!(parse("tab.list", "{}"), Ok(Command::TabList));
        assert_eq!(parse("window.minimize", "{}"), Ok(Command::WindowMinimize));
        assert_eq!(
            parse("window.toggle_maximize", "{}"),
            Ok(Command::WindowToggleMaximize)
        );
        assert_eq!(parse("window.close", "{}"), Ok(Command::WindowClose));
        assert!(parse("rm -rf /", "{}").is_err());
    }

    #[test]
    fn parse_tab_commands() {
        assert_eq!(
            parse("tab.new", "{}"),
            Ok(Command::TabNew { url: None })
        );
        assert_eq!(
            parse("tab.new", r#"{"url":"https://example.com/"}"#),
            Ok(Command::TabNew {
                url: Some("https://example.com/".to_string())
            })
        );
        assert_eq!(
            parse("tab.activate", r#"{"id":3}"#),
            Ok(Command::TabActivate { id: 3 })
        );
        assert_eq!(
            parse("tab.close", r#"{ "id" : 12 }"#),
            Ok(Command::TabClose { id: 12 })
        );
        assert!(parse("tab.activate", "{}").is_err());
        assert!(parse("tab.close", r#"{"id":"3"}"#).is_err()); // string ≠ number
    }

    #[test]
    fn parse_records_tail() {
        assert_eq!(
            parse("records.tail", r#"{"kind":"history"}"#),
            Ok(Command::RecordsTail {
                file: crate::journal::HISTORY_FILE,
                limit: 50
            })
        );
        assert_eq!(
            parse("records.tail", r#"{"kind":"downloads","n":5}"#),
            Ok(Command::RecordsTail {
                file: crate::journal::DOWNLOADS_FILE,
                limit: 5
            })
        );
        // Over-the-cap n is clamped.
        assert_eq!(
            parse("records.tail", r#"{"kind":"bookmarks","n":100000}"#),
            Ok(Command::RecordsTail {
                file: crate::journal::BOOKMARKS_FILE,
                limit: RECORDS_TAIL_MAX
            })
        );
        assert!(parse("records.tail", r#"{"kind":"secrets"}"#).is_err());
        assert!(parse("records.tail", "{}").is_err());
    }

    #[test]
    fn json_get_str_handles_escapes_and_missing_keys() {
        assert_eq!(json_get_str(r#"{"url":"https://a/b?q=1"}"#, "url").as_deref(),
            Some("https://a/b?q=1"));
        assert_eq!(
            json_get_str(r#"{"t":"say \"hi\" \\ done"}"#, "t").as_deref(),
            Some("say \"hi\" \\ done")
        );
        assert_eq!(json_get_str(r#"{"other":"x"}"#, "url"), None);
        assert_eq!(json_get_str(r#"{"url": 42}"#, "url"), None); // not a string
        assert_eq!(json_get_str("", "url"), None);
    }

    #[test]
    fn json_get_u64_reads_numbers_only() {
        assert_eq!(json_get_u64(r#"{"id":7}"#, "id"), Some(7));
        assert_eq!(json_get_u64(r#"{ "n" : 150 }"#, "n"), Some(150));
        assert_eq!(json_get_u64(r#"{"id":"7"}"#, "id"), None);
        assert_eq!(json_get_u64(r#"{"id":-3}"#, "id"), None); // negative: rejected
        assert_eq!(json_get_u64(r#"{}"#, "id"), None);
    }

    #[test]
    fn stats_and_tab_list_json_reflect_manager() {
        let mut mgr = TabManager::new(Config::default());
        let (a, _) = mgr.open("https://a.example/", 0);
        let (b, _) = mgr.open("https://b.example/", 1);
        mgr.set_title(a, "A").unwrap();
        mgr.set_title(b, "B \"quoted\"").unwrap();

        let stats = stats_json(42, &mgr);
        assert_eq!(
            stats,
            format!("{{\"blocked\":42,\"tabs\":2,\"active\":{}}}", b.0)
        );

        let list = tab_list_json(&mgr);
        assert!(list.contains(&format!("\"id\":{}", a.0)));
        assert!(list.contains("\"url\":\"https://a.example/\""));
        assert!(list.contains("\"title\":\"B \\\"quoted\\\"\"")); // escaped
        assert!(list.contains("\"state\":\"active\""));
        assert!(list.contains("\"state\":\"background\""));
        assert!(list.ends_with(&format!("\"active\":{}}}", b.0)));
    }

    #[test]
    fn records_json_wraps_lines() {
        let lines = vec!["{\"a\":1}".to_string(), "{\"b\":2}".to_string()];
        assert_eq!(
            records_json(&lines),
            "{\"records\":[{\"a\":1},{\"b\":2}]}"
        );
        assert_eq!(records_json(&[]), "{\"records\":[]}");
    }

    #[test]
    fn error_json_escapes() {
        assert_eq!(error_json("bad \"cmd\""), "{\"error\":\"bad \\\"cmd\\\"\"}");
    }
}
