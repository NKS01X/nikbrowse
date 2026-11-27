//! M1-M4 wiring: multi-tab browser window on CEF Views, sandbox ON.
//!
//! The window hosts one BrowserView per tab, driven by the `tabs` crate
//! state machine (`tabhost.rs`). Requests are filtered by the `netfilter`
//! engine through a `ResourceRequestHandler` (`client.rs`), refreshed daily
//! by `listupdater`; history/bookmarks/downloads persist as JSONL in the
//! profile dir (`journal.rs`). The initial surface is the HTML "Deck"
//! frontend (frontend/index.html) when no URL is passed.
//!
//! NOTE: written against the cef 156.6.0 API but not yet run by the author.
//! Lines marked `UNVERIFIED` are the ones most likely to need a fix.

mod blocking;
mod client;
mod downloads;
mod ipc;
mod journal;
mod profile;
mod render;
mod singleton;
mod startpage;
mod switches;
mod tabhost;

use cef::*;
use std::path::PathBuf;

// ----------------------------------------------------------- startup url ---

/// First non-flag CLI argument wins; otherwise default to the bundled
/// HTML "Deck" frontend (frontend/index.html) via a file:// URL, falling
/// back to the built-in start page when the deck cannot be located.
fn start_url() -> String {
    if let Some(arg) = std::env::args().skip(1).find(|a| !a.starts_with('-')) {
        return arg;
    }
    home_url()
}

/// The "home" surface for new tabs (Ctrl+T): the Deck, else the start page.
fn home_url() -> String {
    default_frontend_url().unwrap_or_else(startpage::data_url)
}

/// Locate the Deck frontend and return it as a file:// URL.
///
/// Search order:
///   1. `$NIKBROWSE_FRONTEND_DIR` (explicit override; used by the .deb to
///      point at /usr/share/nikbrowse/frontend)
///   2. `<exe_dir>/frontend` and `<exe_dir>/../share/nikbrowse/frontend`
///   3. `<cwd>/frontend` and `<cwd>/../frontend` (cargo run / repo root)
fn default_frontend_url() -> Option<String> {
    let index = frontend_dir()?.join("index.html");
    let canonical = index.canonicalize().unwrap_or(index);
    Some(format!("file://{}", canonical.display()))
}

/// `file://<frontend-dir>/` prefix — used by the renderer-side IPC bridge to
/// recognize Deck frames (and only those) for `window.nikbrowse` injection.
pub fn frontend_url_prefix() -> Option<String> {
    let dir = frontend_dir()?;
    let canonical = dir.canonicalize().unwrap_or(dir);
    Some(format!("file://{}/", canonical.display()))
}

/// First directory in the search order that contains an `index.html`.
fn frontend_dir() -> Option<PathBuf> {
    let mut candidates: Vec<PathBuf> = Vec::new();

    if let Some(dir) = std::env::var_os("NIKBROWSE_FRONTEND_DIR") {
        candidates.push(PathBuf::from(dir));
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            candidates.push(dir.join("frontend"));
            candidates.push(dir.join("../share/nikbrowse/frontend"));
        }
    }
    if let Ok(cwd) = std::env::current_dir() {
        candidates.push(cwd.join("frontend"));
        candidates.push(cwd.join("../frontend"));
    }

    candidates
        .into_iter()
        .find(|dir| dir.join("index.html").is_file())
}

// ---------------------------------------------------------------- app ------

wrap_app! {
    struct BrowserApp {
        profile_dir: PathBuf,
    }

    impl App {
        fn on_before_command_line_processing(
            &self,
            _process_type: Option<&CefString>,
            command_line: Option<&mut CommandLine>,
        ) {
            let Some(cl) = command_line else { return };
            for name in switches::BASE {
                assert!(!switches::is_forbidden(name), "forbidden switch in BASE: {}", name);
                cl.append_switch(Some(&CefString::from(*name)));
            }
        }

        fn browser_process_handler(&self) -> Option<BrowserProcessHandler> {
            Some(BrowserProcessCallbacks::new(self.profile_dir.clone()))
        }

        fn render_process_handler(&self) -> Option<RenderProcessHandler> {
            // Runs in renderer subprocesses (same binary via execute_process);
            // injects window.nikbrowse into Deck frames only.
            Some(render::DeckRenderHandler::new())
        }
    }
}

// ------------------------------------------------------------- browser -----

wrap_browser_process_handler! {
    struct BrowserProcessCallbacks {
        profile_dir: PathBuf,
    }

    impl BrowserProcessHandler {
        fn on_context_initialized(&self) {
            // UI thread. Boot the filter engine (cached list or starter
            // rules), start the daily refresh, then open the first tab and
            // the window around it.
            let filter = blocking::init(&self.profile_dir);
            blocking::spawn_daily_refresh(filter.clone(), &self.profile_dir);

            let host = tabhost::TabHost::new(filter, self.profile_dir.clone(), home_url());
            tabhost::install(&host);
            let url = start_url();
            host.borrow_mut().open_tab(&url);
            tabhost::spawn_maintenance_timer();

            let mut window_delegate = tabhost::MainWindowDelegate::new(host);
            window_create_top_level(Some(&mut window_delegate));
        }
    }
}

// --------------------------------------------------------------- main ------

fn main() {
    // Must be first: pins the CEF API version used by this binary.
    let _ = api_hash(sys::CEF_API_VERSION_LAST, 0);

    let args = args::Args::new();

    // The profile dir is needed by the browser process handler, so resolve
    // it before the App is created. Child processes harmlessly re-ensure it.
    let profile_dir = profile::default_profile_dir().expect("HOME not set");
    profile::ensure_profile_dir(&profile_dir).expect("cannot create profile dir (0700)");

    let mut app = BrowserApp::new(profile_dir.clone());

    // Child processes (renderer, GPU, zygote, ...) re-enter this same binary.
    let code = execute_process(
        Some(args.as_main_args()),
        Some(&mut app),
        std::ptr::null_mut(),
    );
    if code >= 0 {
        std::process::exit(code);
    }

    let path = |p: &PathBuf| CefString::from(p.to_str().expect("non-UTF-8 path"));

    let mut settings = Settings {
        // `size` must match `sizeof(cef_settings_t)` (the C struct), not the
        // Rust wrapper.  `Settings::default()` already sets this correctly, so
        // we just override the fields we care about and inherit `size` from
        // Default.
        no_sandbox: 0,          // Sandbox stays ON: never set this to 1.
        root_cache_path: path(&profile_dir),
        cache_path: path(&profile_dir),
        ..Default::default()
    };

    // Dev convenience: when CEF_PATH is set, use its resources directly.
    if let Some(cef_dir) = std::env::var_os("CEF_PATH").map(PathBuf::from) {
        settings.resources_dir_path = path(&cef_dir);
        settings.locales_dir_path = path(&cef_dir.join("locales"));
    }

    let ok = initialize(
        Some(args.as_main_args()),
        Some(&settings),
        Some(&mut app),
        std::ptr::null_mut(),
    );
    if ok != 1 {
        // Chromium hands the command line (and URL) to the already-running
        // instance and makes `initialize` return 0 here. That is expected, so
        // exit cleanly instead of panicking.
        if singleton::another_instance_running(&profile_dir) {
            eprintln!("NikBrowse is already running; the request was sent to the existing window.");
            std::process::exit(0);
        }
        eprintln!(
            "error: CEF failed to initialize (profile: {}). Run with RUST_BACKTRACE=1 or check that CEF_PATH points at a complete CEF distribution.",
            profile_dir.display()
        );
        std::process::exit(1);
    }

    run_message_loop();
    let blocked = blocking::blocked_count();
    if blocked > 0 {
        eprintln!("[netfilter] {blocked} requests blocked this session");
    }
    shutdown();
}
