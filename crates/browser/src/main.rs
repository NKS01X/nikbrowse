//! M1: single browser window on CEF Views, sandbox ON, hosting the
//! HTML "Deck" frontend (frontend/index.html) as its initial surface.
//!
//! NOTE: written against the cef 156.6.0 API but not yet run by the author.
//! Lines marked `UNVERIFIED` are the ones most likely to need a fix.

mod profile;
mod singleton;
mod startpage;
mod switches;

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

    for dir in candidates {
        let index = dir.join("index.html");
        if index.is_file() {
            let canonical = index.canonicalize().unwrap_or(index);
            return Some(format!("file://{}", canonical.display()));
        }
    }
    None
}

// ---------------------------------------------------------------- app ------

wrap_app! {
    struct BrowserApp;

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
            Some(BrowserProcessCallbacks::new())
        }
    }
}

// ------------------------------------------------------------- client ------

wrap_client! {
    struct BrowserClient;

    impl Client {}
}

// ------------------------------------------------------------- window ------

wrap_window_delegate! {
    struct MainWindowDelegate {
        browser_view: BrowserView,
    }

    impl ViewDelegate {}

    impl PanelDelegate {}

    impl WindowDelegate {
        fn on_window_created(&self, window: Option<&mut Window>) {
            let Some(window) = window else { return };
            window.set_to_fill_layout();
            // UNVERIFIED: BrowserView -> View conversion.
            let mut view: View = View::from(&self.browser_view);
            window.add_child_view(Some(&mut view));
            window.set_title(Some(&CefString::from("NikBrowse")));
            window.show();
            view.request_focus();
        }

        fn on_window_destroyed(&self, _window: Option<&mut Window>) {
            quit_message_loop();
        }

        fn initial_bounds(&self, _window: Option<&mut Window>) -> Rect {
            Rect { x: 0, y: 0, width: 1280, height: 800 }
        }

        fn can_close(&self, _window: Option<&mut Window>) -> ::std::os::raw::c_int {
            // Let the browser run its unload handlers before the window goes.
            if let Some(browser) = self.browser_view.browser() {
                if let Some(host) = browser.host() {
                    return host.try_close_browser();
                }
            }
            1
        }
    }
}

// ------------------------------------------------------------- browser ------

/// Create the BrowserView and the top-level window that hosts it.
/// Must run on the CEF UI thread (called from `on_context_initialized`).
fn open_main_window() {
    let mut client = BrowserClient::new();
    let url = CefString::from(start_url().as_str());

    // UNVERIFIED: exact Option<&mut _> parameter types for the three Nones.
    let browser_view = browser_view_create(
        Some(&mut client),
        Some(&url),
        Some(&BrowserSettings::default()),
        None::<&mut DictionaryValue>,
        None::<&mut RequestContext>,
        None::<&mut BrowserViewDelegate>,
    )
    .expect("browser_view_create failed");

    let mut window_delegate = MainWindowDelegate::new(browser_view);
    window_create_top_level(Some(&mut window_delegate));
}

wrap_browser_process_handler! {
    struct BrowserProcessCallbacks;

    impl BrowserProcessHandler {
        fn on_context_initialized(&self) {
            open_main_window();
        }
    }
}

// --------------------------------------------------------------- main ------

fn main() {
    // Must be first: pins the CEF API version used by this binary.
    let _ = api_hash(sys::CEF_API_VERSION_LAST, 0);

    let args = args::Args::new();
    let mut app = BrowserApp::new();

    // Child processes (renderer, GPU, zygote, ...) re-enter this same binary.
    let code = execute_process(
        Some(args.as_main_args()),
        Some(&mut app),
        std::ptr::null_mut(),
    );
    if code >= 0 {
        std::process::exit(code);
    }

    let profile_dir = profile::default_profile_dir().expect("HOME not set");
    profile::ensure_profile_dir(&profile_dir).expect("cannot create profile dir (0700)");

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
    shutdown();
}
