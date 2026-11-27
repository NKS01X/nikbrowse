//! TabHost: the `tabs::TabManager` state machine wired to real CEF
//! BrowserViews (M3 wiring). One BrowserView per live tab; switching a tab is
//! `set_visible` + `was_hidden`; discarding destroys the view and keeps only
//! the snapshot; activating a discarded tab recreates its view.
//!
//! Everything here runs on the CEF UI thread. The 60 s maintenance tick
//! (idle-timeout discards + memory-pressure discards) is posted to the UI
//! thread from a timer thread that holds no state.

use std::cell::RefCell;
use std::collections::HashMap;
use std::os::raw::c_int;
use std::path::PathBuf;
use std::rc::{Rc, Weak};
use std::time::{Duration, Instant};

use cef::*;
use tabs::{Action, Config, TabId, TabManager, pressure};

use crate::blocking::SharedFilter;
use crate::client::BrowserClient;
use crate::journal::Journal;

// Window accelerator command ids (app-defined; kept clear of CEF's own).
const CMD_NEW_TAB: c_int = 1001;
const CMD_CLOSE_TAB: c_int = 1002;
const CMD_NEXT_TAB: c_int = 1003;
const CMD_PREV_TAB: c_int = 1004;
const CMD_BOOKMARK: c_int = 1005;
const CMD_TAB_INDEX_BASE: c_int = 1100; // 1100..1109 = Ctrl+1..9

// Chromium VKEY codes used by Window::set_accelerator.
const VKEY_TAB: c_int = 0x09;

/// How many tabs a memory-pressure event discards at most per tick.
const PRESSURE_DISCARD_MAX: usize = 2;

/// Owns the tab state machine and every live BrowserView.
pub struct TabHost {
    mgr: TabManager,
    views: HashMap<TabId, BrowserView>,
    window: Option<Window>,
    me: Weak<RefCell<TabHost>>,
    t0: Instant,
    filter: SharedFilter,
    profile_dir: PathBuf,
    journal: Journal,
    home_url: String,
    /// `file://<frontend-dir>/` — identifies Deck frames for event push.
    frontend_prefix: Option<String>,
}

impl TabHost {
    /// Create the host and its self-weak handle (needed by per-tab clients).
    pub fn new(
        filter: SharedFilter,
        profile_dir: PathBuf,
        home_url: String,
    ) -> Rc<RefCell<TabHost>> {
        let journal = Journal::new(&profile_dir);
        let host = Rc::new(RefCell::new(TabHost {
            mgr: TabManager::new(Config::default()),
            views: HashMap::new(),
            window: None,
            me: Weak::new(),
            t0: Instant::now(),
            filter,
            profile_dir,
            journal,
            home_url,
            frontend_prefix: crate::frontend_url_prefix(),
        }));
        host.borrow_mut().me = Rc::downgrade(&host);
        host
    }

    fn now_ms(&self) -> u64 {
        self.t0.elapsed().as_millis() as u64
    }

    /// Open a new tab on `url` and make it active; returns the new tab id.
    pub fn open_tab(&mut self, url: &str) -> TabId {
        let now = self.now_ms();
        let (id, actions) = self.mgr.open(url, now);
        self.apply(actions);
        id
    }

    /// Attach the freshly created top-level window (called once).
    pub fn attach_window(&mut self, window: &mut Window) {
        window.set_to_fill_layout();
        if let Some(id) = self.mgr.active() {
            if let Some(view) = self.views.get(&id) {
                let mut v: View = View::from(view);
                window.add_child_view(Some(&mut v));
            }
        }
        self.window = Some(window.clone());
        self.register_accelerators(window);
        self.update_window_title();
        window.show();
        if let Some(id) = self.mgr.active() {
            if let Some(view) = self.views.get(&id) {
                let v: View = View::from(view);
                v.request_focus();
            }
        }
    }

    /// Snapshot update from the display handler (url/title, window title).
    pub fn on_tab_metadata(&mut self, id: TabId, url: &str, title: &str) {
        if !url.is_empty() {
            let _ = self.mgr.set_url(id, url);
        }
        if !title.is_empty() {
            let _ = self.mgr.set_title(id, title);
        }
        if self.mgr.active() == Some(id) {
            self.update_window_title();
        }
        self.broadcast_tabs();
    }

    /// URL update for the snapshot (navigations without a title yet).
    pub fn on_tab_url(&mut self, id: TabId, url: &str) {
        if !url.is_empty() {
            let _ = self.mgr.set_url(id, url);
            self.broadcast_tabs();
        }
    }

    /// Downloading state feeds the discard exemptions.
    pub fn set_downloading(&mut self, id: TabId, v: bool) {
        let _ = self.mgr.set_downloading(id, v);
    }

    /// Ctrl+D / `bookmark.add`: bookmark the active web page to
    /// `bookmarks.jsonl`. Returns false for non-web pages.
    pub fn bookmark_active(&mut self) -> bool {
        let Some(id) = self.mgr.active() else { return false };
        let Some(tab) = self.mgr.get(id) else { return false };
        let (url, title) = (tab.snapshot.url.clone(), tab.snapshot.title.clone());
        if url.starts_with("http://") || url.starts_with("https://") {
            self.journal.record_bookmark(&url, &title);
            eprintln!("[nikbrowse] bookmarked: {title} ({url})");
            true
        } else {
            false
        }
    }

    // ------------------------------------------------------------- ipc -----

    /// Dispatch one Deck bridge command. Runs on the UI thread (CEF delivers
    /// process messages there). Returns the JSON reply payload.
    pub fn handle_ipc(&mut self, name: &str, args: &str) -> Result<String, String> {
        use crate::ipc::Command;
        match crate::ipc::parse(name, args)? {
            Command::Ping => Ok(crate::ipc::pong_json()),
            Command::Stats => Ok(crate::ipc::stats_json(
                crate::blocking::blocked_count(),
                &self.mgr,
            )),
            Command::TabList => Ok(crate::ipc::tab_list_json(&self.mgr)),
            Command::TabNew { url } => {
                // Only web URLs are accepted from the bridge; anything else
                // (or nothing) opens the home surface.
                let url = url
                    .filter(|u| u.starts_with("http://") || u.starts_with("https://"))
                    .unwrap_or_else(|| self.home_url.clone());
                let id = self.open_tab(&url);
                Ok(format!("{{\"id\":{}}}", id.0))
            }
            Command::TabActivate { id } => {
                let now = self.now_ms();
                let actions = self
                    .mgr
                    .activate(TabId(id), now)
                    .map_err(|e| format!("tab.activate: {e:?}"))?;
                self.apply(actions);
                Ok("{}".to_string())
            }
            Command::TabClose { id } => {
                let now = self.now_ms();
                let actions = self
                    .mgr
                    .close(TabId(id), now)
                    .map_err(|e| format!("tab.close: {e:?}"))?;
                self.apply(actions);
                if self.mgr.is_empty() {
                    if let Some(window) = self.window.as_ref() {
                        window.close();
                    }
                }
                Ok("{}".to_string())
            }
            Command::BookmarkAdd => {
                let bookmarked = self.bookmark_active();
                Ok(format!("{{\"bookmarked\":{bookmarked}}}"))
            }
            Command::RecordsTail { file, limit } => {
                let lines = self.journal.tail(file, limit);
                Ok(crate::ipc::records_json(&lines))
            }
            Command::WindowMinimize => {
                if let Some(window) = self.window.as_ref() {
                    window.minimize();
                }
                Ok("{}".to_string())
            }
            Command::WindowToggleMaximize => {
                if let Some(window) = self.window.as_ref() {
                    if window.is_maximized() == 1 {
                        window.restore();
                    } else {
                        window.maximize();
                    }
                }
                Ok("{}".to_string())
            }
            Command::WindowClose => {
                if let Some(window) = self.window.as_ref() {
                    window.close();
                }
                Ok("{}".to_string())
            }
        }
    }

    /// Idle-timeout discards + memory-pressure discards. Runs on the UI
    /// thread, posted by the maintenance timer.
    pub fn maintenance(&mut self) {
        let now = self.now_ms();
        let mut actions = self.mgr.tick(now);
        if matches!(
            pressure::read(&pressure::Thresholds::default()),
            Some(pressure::Level::High)
        ) {
            actions.extend(self.mgr.discard_for_pressure(PRESSURE_DISCARD_MAX));
        }
        self.apply(actions);
    }

    // -------------------------------------------------------- internals ----

    fn register_accelerators(&self, window: &Window) {
        // (command, key, shift, ctrl) — high priority so the shell owns tab
        // management keys even when web content has focus.
        window.set_accelerator(CMD_NEW_TAB, b'T' as c_int, 0, 1, 0, 1);
        window.set_accelerator(CMD_CLOSE_TAB, b'W' as c_int, 0, 1, 0, 1);
        window.set_accelerator(CMD_NEXT_TAB, VKEY_TAB, 0, 1, 0, 1);
        window.set_accelerator(CMD_PREV_TAB, VKEY_TAB, 1, 1, 0, 1);
        for i in 0..9 {
            window.set_accelerator(CMD_TAB_INDEX_BASE + i, b'1' as c_int + i, 0, 1, 0, 1);
        }
        // Normal priority: the Deck page handles Ctrl+D itself (its preview
        // store); on web pages it falls through to the native bookmark journal.
        window.set_accelerator(CMD_BOOKMARK, b'D' as c_int, 0, 1, 0, 0);
    }

    fn apply(&mut self, actions: Vec<Action>) {
        let changed = !actions.is_empty();
        for action in actions {
            match action {
                Action::CreateBrowser(id) => self.create_view(id),
                Action::Hide(id) => self.set_view_hidden(id, true),
                Action::Show(id) => {
                    self.set_view_hidden(id, false);
                    self.update_window_title();
                }
                Action::DestroyBrowser(id) => self.destroy_view(id),
            }
        }
        if changed {
            self.broadcast_tabs();
        }
    }

    /// Push the full tab snapshot to every Deck frame (`nb.event` "tabs").
    /// Small and infrequent (tab lifecycle + title/url changes only).
    fn broadcast_tabs(&self) {
        let Some(prefix) = self.frontend_prefix.as_deref() else { return };
        let payload = crate::ipc::tab_list_json(&self.mgr);
        let msg_name = CefString::from(crate::ipc::MSG_EVENT);
        let event_name = CefString::from(crate::ipc::EVENT_TABS);
        let payload_cef = CefString::from(payload.as_str());
        for view in self.views.values() {
            let Some(frame) = view.browser().and_then(|b| b.main_frame()) else {
                continue;
            };
            let url = CefString::from(&frame.url()).to_string();
            if !url.starts_with(prefix) {
                continue;
            }
            let Some(mut msg) = process_message_create(Some(&msg_name)) else {
                continue;
            };
            if let Some(list) = msg.argument_list() {
                list.set_size(2);
                list.set_string(0, Some(&event_name));
                list.set_string(1, Some(&payload_cef));
            }
            frame.send_process_message(ProcessId::RENDERER, Some(&mut msg));
        }
    }

    fn create_view(&mut self, id: TabId) {
        let Some(tab) = self.mgr.get(id) else { return };
        let url = CefString::from(tab.snapshot.url.as_str());
        let is_active = self.mgr.active() == Some(id);

        let mut client = BrowserClient::new(
            id,
            self.me.clone(),
            self.filter.clone(),
            self.journal.clone(),
            self.profile_dir.clone(),
        );
        // UNVERIFIED: same None parameters as the original single-tab code.
        let view = browser_view_create(
            Some(&mut client),
            Some(&url),
            Some(&BrowserSettings::default()),
            None::<&mut DictionaryValue>,
            None::<&mut RequestContext>,
            None::<&mut BrowserViewDelegate>,
        )
        .expect("browser_view_create failed");

        if let Some(window) = self.window.as_ref() {
            let mut v: View = View::from(&view);
            window.add_child_view(Some(&mut v));
            v.set_visible(if is_active { 1 } else { 0 });
        }
        if !is_active {
            if let Some(host) = view.browser().and_then(|b| b.host()) {
                host.was_hidden(1);
            }
        }
        self.views.insert(id, view);
    }

    fn set_view_hidden(&mut self, id: TabId, hidden: bool) {
        let Some(view) = self.views.get(&id) else { return };
        let v: View = View::from(view);
        v.set_visible(if hidden { 0 } else { 1 });
        if let Some(host) = view.browser().and_then(|b| b.host()) {
            host.was_hidden(if hidden { 1 } else { 0 });
        }
        if !hidden {
            v.request_focus();
        }
    }

    fn destroy_view(&mut self, id: TabId) {
        let Some(view) = self.views.remove(&id) else { return };
        if let Some(window) = self.window.as_ref() {
            let mut v: View = View::from(&view);
            window.remove_child_view(Some(&mut v));
        }
        if let Some(host) = view.browser().and_then(|b| b.host()) {
            host.close_browser(1); // force: snapshot already kept by TabManager
        }
    }

    fn update_window_title(&self) {
        let Some(window) = self.window.as_ref() else { return };
        let title = self
            .mgr
            .active()
            .and_then(|id| self.mgr.get(id))
            .map(|t| t.snapshot.title.clone())
            .filter(|t| !t.is_empty());
        let text = match title {
            Some(t) => format!("{t} — NikBrowse"),
            None => "NikBrowse".to_string(),
        };
        window.set_title(Some(&CefString::from(text.as_str())));
    }
}

// --------------------------------------------------------- accelerators ----

/// Dispatch a window accelerator. Returns true when handled.
pub fn handle_accelerator(this: &Rc<RefCell<TabHost>>, command_id: c_int) -> bool {
    match command_id {
        CMD_NEW_TAB => {
            let url = this.borrow().home_url.clone();
            this.borrow_mut().open_tab(&url);
            true
        }
        CMD_CLOSE_TAB => close_active(this),
        CMD_NEXT_TAB => cycle(this, 1),
        CMD_PREV_TAB => cycle(this, -1),
        CMD_BOOKMARK => {
            this.borrow_mut().bookmark_active();
            true
        }
        c if (CMD_TAB_INDEX_BASE..CMD_TAB_INDEX_BASE + 9).contains(&c) => {
            activate_index(this, (c - CMD_TAB_INDEX_BASE) as usize)
        }
        _ => false,
    }
}

fn close_active(this: &Rc<RefCell<TabHost>>) -> bool {
    let mut host = this.borrow_mut();
    let Some(id) = host.mgr.active() else { return false };
    let now = host.now_ms();
    if let Ok(actions) = host.mgr.close(id, now) {
        host.apply(actions);
    }
    if host.mgr.is_empty() {
        if let Some(window) = host.window.as_ref() {
            window.close();
        }
    }
    true
}

fn cycle(this: &Rc<RefCell<TabHost>>, dir: i64) -> bool {
    let mut host = this.borrow_mut();
    let order = host.mgr.order().to_vec();
    let Some(active) = host.mgr.active() else { return false };
    if order.len() < 2 {
        return false;
    }
    let idx = order.iter().position(|t| *t == active).unwrap_or(0) as i64;
    let next = order[(idx + dir).rem_euclid(order.len() as i64) as usize];
    let now = host.now_ms();
    if let Ok(actions) = host.mgr.activate(next, now) {
        host.apply(actions);
    }
    true
}

fn activate_index(this: &Rc<RefCell<TabHost>>, i: usize) -> bool {
    let mut host = this.borrow_mut();
    let Some(&id) = host.mgr.order().get(i) else { return false };
    let now = host.now_ms();
    if let Ok(actions) = host.mgr.activate(id, now) {
        host.apply(actions);
    }
    true
}

// --------------------------------------------------------- maintenance -----

thread_local! {
    /// The one and only TabHost, reachable from tasks posted to the UI
    /// thread. Set once during startup (which runs on the UI thread).
    static CURRENT: RefCell<Option<Rc<RefCell<TabHost>>>> = RefCell::new(None);
}

/// Make the host reachable from UI-thread tasks. Call on the UI thread.
pub fn install(this: &Rc<RefCell<TabHost>>) {
    CURRENT.with(|c| *c.borrow_mut() = Some(this.clone()));
}

wrap_task! {
    struct MaintenanceTask;

    impl Task {
        fn execute(&self) {
            CURRENT.with(|c| {
                if let Some(host) = c.borrow().as_ref() {
                    host.borrow_mut().maintenance();
                }
            });
        }
    }
}

/// Timer thread: wakes the UI thread every 60 s for idle/pressure discards.
/// Captures nothing — the task finds the TabHost through the thread-local.
pub fn spawn_maintenance_timer() {
    let spawned = std::thread::Builder::new()
        .name("tab-maintenance".to_string())
        .spawn(|| loop {
            std::thread::sleep(Duration::from_secs(60));
            let mut task = MaintenanceTask::new();
            if post_task(ThreadId::UI, Some(&mut task)) == 0 {
                break; // message loop is gone: shutting down
            }
        });
    if let Err(e) = spawned {
        eprintln!("[nikbrowse] could not spawn maintenance timer: {e}");
    }
}

// ------------------------------------------------------------- window ------

wrap_window_delegate! {
    pub struct MainWindowDelegate {
        host: Rc<RefCell<TabHost>>,
    }

    impl ViewDelegate {}

    impl PanelDelegate {}

    impl WindowDelegate {
        fn on_window_created(&self, window: Option<&mut Window>) {
            let Some(window) = window else { return };
            self.host.borrow_mut().attach_window(window);
        }

        fn on_window_destroyed(&self, _window: Option<&mut Window>) {
            quit_message_loop();
        }

        fn initial_bounds(&self, _window: Option<&mut Window>) -> Rect {
            Rect { x: 0, y: 0, width: 1280, height: 800 }
        }

        fn can_close(&self, _window: Option<&mut Window>) -> c_int {
            // Let every tab run its unload handlers before the window goes.
            let host = self.host.borrow();
            for view in host.views.values() {
                if let Some(bh) = view.browser().and_then(|b| b.host()) {
                    if bh.try_close_browser() == 0 {
                        return 0;
                    }
                }
            }
            1
        }

        fn on_accelerator(&self, _window: Option<&mut Window>, command_id: c_int) -> c_int {
            if handle_accelerator(&self.host, command_id) { 1 } else { 0 }
        }
    }
}
