//! Built-in start page, shown when no URL is passed on the command line.
//!
//! It is a self-contained HTML document delivered as a `data:` URL, so it needs
//! no scheme handler, no files on disk and no network. The only link out is a
//! plain search form that submits to DuckDuckGo.

/// Search endpoint the start page form submits to (kept in sync with the HTML
/// below by a unit test).
#[cfg(test)]
const SEARCH_ACTION: &str = "https://duckduckgo.com/";

const START_HTML: &str = r##"<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta http-equiv="Content-Security-Policy" content="default-src 'none'; style-src 'unsafe-inline'; form-action https://duckduckgo.com">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>NikBrowse</title>
<style>
  :root { color-scheme: dark; }
  html, body { height: 100%; margin: 0; }
  body {
    background: #202020;
    color: #e8e8e8;
    font-family: system-ui, -apple-system, "Segoe UI", Roboto, sans-serif;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 28px;
  }
  h1 { font-size: 44px; font-weight: 600; letter-spacing: -0.5px; margin: 0; }
  p { margin: 0; color: #9a9a9a; font-size: 15px; }
  form { width: min(620px, 86vw); }
  input {
    box-sizing: border-box;
    width: 100%;
    padding: 14px 20px;
    font-size: 17px;
    color: inherit;
    background: #2c2c2c;
    border: 1px solid #3d3d3d;
    border-radius: 999px;
    outline: none;
  }
  input:focus { border-color: #5b8def; }
</style>
</head>
<body>
  <h1>NikBrowse</h1>
  <p>Browse Fast. Browse Smart.</p>
  <form action="https://duckduckgo.com/" method="get">
    <input name="q" type="search" placeholder="Search the web" autofocus autocomplete="off">
  </form>
</body>
</html>
"##;

/// Percent-encode every byte that is not an RFC 3986 unreserved character.
fn percent_encode(input: &str) -> String {
    let mut out = String::with_capacity(input.len() * 2);
    for &b in input.as_bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char)
            }
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

/// The start page as a `data:` URL, ready to hand to CEF.
pub fn data_url() -> String {
    format!(
        "data:text/html;charset=utf-8,{}",
        percent_encode(START_HTML)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn url_has_data_scheme_and_html_mime() {
        assert!(data_url().starts_with("data:text/html;charset=utf-8,"));
    }

    #[test]
    fn payload_has_no_unescaped_special_characters() {
        let url = data_url();
        let payload = url.split_once(',').unwrap().1;
        for c in ['<', '>', '"', ' ', '#', '\n', '\''] {
            assert!(!payload.contains(c), "unescaped {c:?} in payload");
        }
    }

    #[test]
    fn percent_encode_known_values() {
        assert_eq!(percent_encode("a b"), "a%20b");
        assert_eq!(percent_encode("<#>"), "%3C%23%3E");
        assert_eq!(percent_encode("AZaz09-_.~"), "AZaz09-_.~");
        assert_eq!(percent_encode("é"), "%C3%A9");
    }

    #[test]
    fn search_form_matches_constant() {
        assert!(START_HTML.contains(&format!("action=\"{SEARCH_ACTION}\"")));
        assert!(START_HTML.contains(&format!(
            "form-action {}",
            SEARCH_ACTION.trim_end_matches('/')
        )));
    }
}
