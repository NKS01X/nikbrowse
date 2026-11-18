//! M1: single-tab browser window on CEF Views, sandbox ON.
//!
//! NOTE: written against the cef 156.6.0 API but not yet compiled by the
//! author. Lines marked `UNVERIFIED` are the ones most likely to need a fix
//! from the first compiler run.

mod profile;
mod switches;

use cef::*;
use std::path::PathBuf;

// ----------------------------------------------------------- startup url ---

/// First non-flag CLI argument, else `about:blank`.
fn start_url() -> String {
    std::env::args()
        .skip(1)
        .find(|a| !a.starts_with('-'))
        .unwrap_or_else(|| "about:blank".to_string())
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
                debug_assert!(!switches::is_forbidden(name));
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

// ------------------------------------------------- browser view delegate ---

wrap_browser_view_delegate! {
    struct BrowserViewCallbacks;

    impl ViewDelegate {}

    impl BrowserViewDelegate {}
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
    let mut view_delegate = BrowserViewCallbacks::new();
    let url = CefString::from(start_url().as_str());

    // UNVERIFIED: exact Option<&mut _> parameter types for the three Nones.
    let browser_view = browser_view_create(
        Some(&mut client),
        Some(&url),
        Some(&BrowserSettings::default()),
        None::<&mut DictionaryValue>,
        None::<&mut RequestContext>,
        Some(&mut view_delegate),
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
        size: std::mem::size_of::<Settings>(),
        // Sandbox stays ON: never set this to 1.
        no_sandbox: 0,
        root_cache_path: path(&profile_dir),
        cache_path: path(&profile_dir),
        ..Default::default() // UNVERIFIED: Settings: Default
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
    assert_eq!(ok, 1, "cef initialize failed");

    run_message_loop();
    shutdown();
}
