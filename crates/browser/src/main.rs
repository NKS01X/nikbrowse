//! Native CEF window, profile, and browser-process entry point.

mod blocking;
mod client;
mod deck;
mod downloads;
mod ipc;
mod journal;
mod profile;
mod render;
mod session;
mod singleton;
mod switches;
mod tabhost;

use cef::*;
use std::path::PathBuf;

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

        fn on_register_custom_schemes(&self, registrar: Option<&mut SchemeRegistrar>) {
            if let Some(registrar) = registrar {
                deck::register_scheme(registrar);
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
            deck::register_factory();
            let filter = blocking::init(&self.profile_dir);

            let host = tabhost::TabHost::new(filter, self.profile_dir.clone());
            tabhost::install(&host);
            let urls: Vec<String> = std::env::args().skip(1)
                .filter(|arg| tabhost::is_web_url(arg) || arg == "chrome://sandbox")
                .collect();
            host.borrow_mut().restore(&urls);
            tabhost::spawn_maintenance_timer();

            let mut window_delegate = tabhost::MainWindowDelegate::new(host);
            window_create_top_level(Some(&mut window_delegate));
        }

        fn on_already_running_app_relaunch(
            &self,
            command_line: Option<&mut CommandLine>,
            _current_directory: Option<&CefString>,
        ) -> i32 {
            let mut args = CefStringList::new();
            if let Some(command_line) = command_line {
                command_line.arguments(Some(&mut args));
            }
            let urls: Vec<String> = args.into_iter().collect();
            tabhost::open_external_urls(&urls);
            1
        }
    }
}

// --------------------------------------------------------------- main ------

fn main() {
    // Must be first: pins the CEF API version used by this binary.
    let _ = api_hash(sys::CEF_API_VERSION_LAST, 0);

    let arguments: Vec<_> = std::env::args_os().skip(1).collect();
    let subprocess = arguments.iter().any(|arg| {
        arg.to_str()
            .is_some_and(|value| value.starts_with("--type="))
    });
    if !subprocess {
        if let Some(option) = arguments
            .iter()
            .filter_map(|arg| arg.to_str())
            .find(|arg| arg.starts_with("--") && switches::is_forbidden(arg))
        {
            let name = option.split('=').next().unwrap_or(option);
            eprintln!("NikBrowse does not support the security-disabling option {name}");
            std::process::exit(2);
        }
    }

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
        no_sandbox: 0, // Sandbox stays ON: never set this to 1.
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
    tabhost::uninstall();
    shutdown();
}
