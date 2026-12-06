//! Owns the Deck and the native website views on the CEF UI thread.

use cef::*;
use serde_json::{json, Value};
use std::cell::RefCell;
use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::rc::{Rc, Weak};
use std::sync::{mpsc, Arc, OnceLock, RwLock};
use std::time::{Duration, Instant};
use tabs::{pressure, Action, Config, Snapshot, TabId, TabManager};

use crate::blocking::{self, SharedFilter};
use crate::client::{BrowserClient, DeckClient};
use crate::downloads::{DownloadControl, LiveDownload};
use crate::journal::{Journal, BOOKMARKS_FILE, DOWNLOADS_FILE, HISTORY_FILE};
use crate::session::{self, Preferences, SavedTab, Session, Stream};
use crate::{deck, ipc, private_proxy};

const SESSION: &str = "session.json";
const PREFERENCES: &str = "preferences.json";
const DESKTOP_ID: &str = "rustbrowser";
const APP_ICON: &[u8] = include_bytes!("../../../assets/icon.png");

fn desktop_id_property() -> CefString {
    static UTF16_ID: OnceLock<Vec<u16>> = OnceLock::new();
    let value = UTF16_ID.get_or_init(|| DESKTOP_ID.encode_utf16().collect());
    // The CEF struct binding returns borrowed strings. Keep this data valid after the callback.
    CefString::from(sys::cef_string_t {
        str_: value.as_ptr().cast_mut(),
        length: value.len(),
        dtor: None,
    })
}

const NEW_TAB: i32 = 1000;
const CLOSE_TAB: i32 = 1001;
const NEXT_TAB: i32 = 1002;
const PREV_TAB: i32 = 1003;
const ADDRESS: i32 = 1004;
const PALETTE: i32 = 1005;
const FIND: i32 = 1006;
const RELOAD: i32 = 1007;
const BOOKMARK: i32 = 1008;
const BACK: i32 = 1009;
const FORWARD: i32 = 1010;
const ZOOM_IN: i32 = 1011;
const ZOOM_OUT: i32 = 1012;
const ZOOM_RESET: i32 = 1013;
const REOPEN: i32 = 1014;
const PRIVATE_TAB: i32 = 1015;
const PRINT: i32 = 1016;
const FULLSCREEN: i32 = 1017;
const OPEN_FILE: i32 = 1018;
const TAB_INDEX: i32 = 1100;

pub fn is_web_url(url: &str) -> bool {
    url::Url::parse(url).is_ok_and(|url| matches!(url.scheme(), "http" | "https") && url.has_host())
}

pub fn web_origin(url: &str) -> Option<String> {
    if !is_web_url(url) {
        return None;
    }
    url::Url::parse(url)
        .ok()
        .map(|url| url.origin().ascii_serialization())
}

fn is_local_url(url: &str) -> bool {
    url::Url::parse(url).is_ok_and(|url| url.to_file_path().is_ok())
}

fn is_external_url(url: &str) -> bool {
    is_web_url(url) || is_local_url(url) || url == "chrome://sandbox"
}

fn external_url(arg: &str) -> Option<String> {
    if is_external_url(arg) {
        Some(arg.to_owned())
    } else {
        url::Url::from_file_path(Path::new(arg))
            .ok()
            .map(Into::into)
    }
}

fn is_tab_url(url: &str) -> bool {
    deck::is_route(url) || is_external_url(url)
}

struct Website {
    view: BrowserView,
    overlay: Option<OverlayController>,
}

enum PrivateContext {
    Starting { _context: RequestContext },
    Ready(RequestContext),
    Failed(String),
}

#[derive(Default)]
struct TabDetails {
    stream: Stream,
    private: bool,
    loading: bool,
    error: Option<String>,
}

pub struct TabHost {
    mgr: TabManager,
    details: HashMap<TabId, TabDetails>,
    closed: VecDeque<SavedTab>,
    views: HashMap<TabId, Website>,
    deck: Option<BrowserView>,
    window: Option<Window>,
    me: Weak<RefCell<TabHost>>,
    t0: Instant,
    filter: SharedFilter,
    refresh_filters: Option<mpsc::SyncSender<()>>,
    blocking_prefs: Arc<RwLock<Preferences>>,
    profile_dir: PathBuf,
    journal: Journal,
    prefs: Preferences,
    private_context: Option<PrivateContext>,
    private_generation: u64,
    private_proxy: Result<private_proxy::Settings, &'static str>,
    stage: Rect,
    stage_tab: Option<TabId>,
    live_downloads: HashMap<u32, LiveDownload>,
    pending_permissions: HashMap<u64, crate::client::PermissionRequest>,
    next_permission: u64,
}

impl TabHost {
    pub fn new(filter: SharedFilter, profile_dir: PathBuf) -> Rc<RefCell<Self>> {
        let prefs: Preferences = session::read(&profile_dir, PREFERENCES);
        let private_proxy = private_proxy::Settings::load(&profile_dir);
        let refresh_filters = blocking::spawn_refresh_worker(filter.clone(), &profile_dir)
            .inspect_err(|err| eprintln!("[listupdater] {err}"))
            .ok();
        Rc::new_cyclic(|me| {
            RefCell::new(Self {
                mgr: TabManager::new(Config::default()),
                details: HashMap::new(),
                closed: VecDeque::new(),
                views: HashMap::new(),
                deck: None,
                window: None,
                me: me.clone(),
                t0: Instant::now(),
                filter,
                refresh_filters,
                blocking_prefs: Arc::new(RwLock::new(prefs.clone())),
                journal: Journal::new(&profile_dir),
                profile_dir,
                prefs,
                private_context: None,
                private_generation: 0,
                private_proxy,
                stage: Rect::default(),
                stage_tab: None,
                live_downloads: HashMap::new(),
                pending_permissions: HashMap::new(),
                next_permission: 1,
            })
        })
    }

    fn now_ms(&self) -> u64 {
        self.t0.elapsed().as_millis() as u64
    }

    pub fn restore(&mut self, urls: &[String]) {
        if self.prefs.restore_session {
            let session: Session = session::read(&self.profile_dir, SESSION);
            let now = self.now_ms();
            let mut selected = None;
            for (index, saved) in session.tabs.into_iter().enumerate() {
                if !is_tab_url(&saved.url) {
                    continue;
                }
                let id = self.mgr.open_discarded(
                    Snapshot {
                        url: saved.url,
                        title: saved.title,
                        ..Snapshot::default()
                    },
                    now,
                );
                let _ = self.mgr.set_pinned(id, saved.pinned);
                self.details.insert(
                    id,
                    TabDetails {
                        stream: saved.stream,
                        ..TabDetails::default()
                    },
                );
                if index == session.active_index {
                    selected = Some(id);
                }
            }
            if let Some(id) = selected.or_else(|| self.mgr.order().first().copied()) {
                let _ = self.activate(id);
            }
        }
        self.open_urls(urls);
        if self.mgr.is_empty() {
            self.open_tab(deck::HOME, Stream::default(), false, true);
        }
    }

    fn open_urls(&mut self, urls: &[String]) {
        for url in urls.iter().filter_map(|value| external_url(value)) {
            self.open_tab(&url, Stream::default(), false, true);
        }
    }

    fn open_file_dialog(&self) -> Result<(), String> {
        let browser = self
            .deck
            .as_ref()
            .and_then(ImplBrowserView::browser)
            .and_then(|browser| browser.host())
            .ok_or("The file picker is unavailable.")?;
        let mut callback = OpenFile::new(self.me.clone());
        browser.run_file_dialog(
            FileDialogMode::OPEN,
            Some(&CefString::from("Open file")),
            None,
            None,
            Some(&mut callback),
        );
        Ok(())
    }

    pub fn attach_window(&mut self, window: &mut Window) {
        if let Some(mut icon) = image_create() {
            if icon.add_png(1.0, Some(APP_ICON)) == 1 {
                window.set_window_icon(Some(&mut icon));
                window.set_window_app_icon(Some(&mut icon));
            }
        }
        let mut client = DeckClient::new(
            self.me.clone(),
            self.journal.clone(),
            self.profile_dir.clone(),
        );
        let mut view_delegate = WebsiteDelegate::new();
        let deck = browser_view_create(
            Some(&mut client),
            Some(&CefString::from(deck::URL)),
            Some(&BrowserSettings::default()),
            None,
            None,
            Some(&mut view_delegate),
        )
        .expect("create Deck BrowserView");
        let mut view = View::from(&deck);
        window.set_to_fill_layout();
        window.add_child_view(Some(&mut view));
        self.deck = Some(deck);
        self.window = Some(window.clone());
        if let Some(id) = self.mgr.active() {
            self.create_view(id);
        }
        self.register_accelerators(window);
        self.update_title();
        window.show();
        view.request_focus();
    }

    pub fn owns_deck(&self, browser: &Browser) -> bool {
        self.deck
            .as_ref()
            .and_then(ImplBrowserView::browser)
            .is_some_and(|deck| deck.identifier() == browser.identifier())
    }

    pub fn set_draggable_regions(&self, regions: Option<&[DraggableRegion]>) {
        if let Some(window) = &self.window {
            window.set_draggable_regions(regions);
        }
    }

    fn active_stream(&self) -> Stream {
        self.mgr
            .active()
            .and_then(|id| self.details.get(&id))
            .map(|details| details.stream.clone())
            .unwrap_or_default()
    }

    fn saved_tab(&self, id: TabId) -> Option<SavedTab> {
        let tab = self.mgr.get(id)?;
        let details = self.details.get(&id)?;
        if details.private || !is_tab_url(&tab.snapshot.url) {
            return None;
        }
        Some(SavedTab {
            url: tab.snapshot.url.clone(),
            title: tab.snapshot.title.clone(),
            pinned: tab.pinned,
            stream: details.stream.clone(),
        })
    }

    fn session(&self) -> Session {
        let mut session = Session::default();
        for &id in self.mgr.order() {
            if let Some(tab) = self.saved_tab(id) {
                if self.mgr.active() == Some(id) {
                    session.active_index = session.tabs.len();
                }
                session.tabs.push(tab);
            }
        }
        session
    }

    fn save_session(&self) {
        if let Err(error) = session::write(&self.profile_dir, SESSION, &self.session()) {
            eprintln!("[session] save failed: {error}");
        }
    }

    fn open_tab(&mut self, url: &str, stream: Stream, private: bool, foreground: bool) -> TabId {
        let now = self.now_ms();
        let (id, actions) = if foreground {
            self.mgr.open(url, now)
        } else {
            (
                self.mgr.open_discarded(
                    Snapshot {
                        url: url.to_owned(),
                        ..Snapshot::default()
                    },
                    now,
                ),
                vec![],
            )
        };
        self.details.insert(
            id,
            TabDetails {
                stream,
                private,
                ..TabDetails::default()
            },
        );
        self.apply(actions);
        self.tabs_changed();
        id
    }

    pub fn open_link(&mut self, source: TabId, url: &str, foreground: bool) {
        if let Some(details) = self.details.get(&source) {
            self.open_tab(url, details.stream.clone(), details.private, foreground);
        }
    }

    pub fn is_private(&self, id: TabId) -> bool {
        self.details.get(&id).is_some_and(|details| details.private)
    }

    fn activate(&mut self, id: TabId) -> Result<(), String> {
        let actions = self
            .mgr
            .activate(id, self.now_ms())
            .map_err(|_| "Unknown tab")?;
        self.apply(actions);
        self.tabs_changed();
        Ok(())
    }

    fn close(&mut self, id: TabId) -> Result<(), String> {
        let saved = self.saved_tab(id);
        let stream = self.active_stream();
        let actions = self
            .mgr
            .close(id, self.now_ms())
            .map_err(|_| "Unknown tab")?;
        self.apply(actions);
        self.details.remove(&id);
        self.pending_permissions
            .retain(|_, prompt| prompt.tab != id);
        if let Some(saved) = saved {
            self.closed.push_front(saved);
            self.closed.truncate(20);
        }
        if !self.has_private_tabs() {
            self.private_context = None;
        }
        if self.mgr.is_empty() {
            self.open_tab(deck::HOME, stream, false, true);
        } else {
            self.tabs_changed();
        }
        Ok(())
    }

    fn reopen(&mut self) {
        if let Some(saved) = self.closed.pop_front() {
            let id = self.open_tab(&saved.url, saved.stream, false, true);
            let _ = self.mgr.set_pinned(id, saved.pinned);
            self.tabs_changed();
        }
    }

    fn navigate(&mut self, url: &str) -> Result<(), String> {
        if !is_tab_url(url) {
            return Err("Enter a valid web address or choose a local file.".into());
        }
        let id = self.mgr.active().ok_or("No active tab")?;
        let old_route = self
            .mgr
            .get(id)
            .is_some_and(|tab| deck::is_route(&tab.snapshot.url));
        if deck::is_route(url) {
            if old_route && !self.is_private(id) {
                let _ = self.mgr.set_url(id, url);
                self.tabs_changed();
            } else {
                let stream = self.active_stream();
                let existing = self.mgr.order().iter().copied().find(|&other| {
                    self.details.get(&other).is_some_and(|details| {
                        details.stream.orbit == stream.orbit && !details.private
                    }) && self
                        .mgr
                        .get(other)
                        .is_some_and(|tab| tab.snapshot.url == url)
                });
                if let Some(id) = existing {
                    self.activate(id)?;
                } else {
                    self.open_tab(url, stream, false, true);
                }
            }
        } else if let Some(frame) = self
            .views
            .get(&id)
            .and_then(|view| view.view.browser())
            .and_then(|browser| browser.main_frame())
        {
            frame.load_url(Some(&CefString::from(url)));
        } else {
            let _ = self.mgr.set_url(id, url);
            let _ = self.mgr.set_title(id, "");
            self.create_view(id);
            self.tabs_changed();
        }
        Ok(())
    }

    pub fn on_tab_url(&mut self, id: TabId, url: &str) {
        if !is_tab_url(url)
            || deck::is_route(url)
            || self.mgr.get(id).is_none_or(|tab| tab.snapshot.url == url)
        {
            return;
        }
        let _ = self.mgr.set_url(id, url);
        let _ = self.mgr.set_title(id, "");
        self.pending_permissions
            .retain(|_, prompt| prompt.tab != id);
        self.tabs_changed();
    }

    pub fn on_tab_title(&mut self, id: TabId, title: &str) {
        if self
            .mgr
            .get(id)
            .is_some_and(|tab| tab.snapshot.title != title)
        {
            let _ = self.mgr.set_title(id, title);
            self.tabs_changed();
        }
    }

    pub fn on_loading(&mut self, id: TabId, loading: bool) {
        if let Some(details) = self.details.get_mut(&id) {
            details.loading = loading;
            if loading {
                details.error = None;
            }
            self.emit("tabs", self.snapshot());
        }
    }

    pub fn on_page_loaded(&mut self, id: TabId, url: &str) {
        if is_web_url(url)
            && self
                .details
                .get(&id)
                .is_some_and(|details| !details.private && details.error.is_none())
        {
            let title = self
                .mgr
                .get(id)
                .map_or("", |tab| tab.snapshot.title.as_str());
            self.journal.record_history(url, title);
            self.emit("records", json!({"kind": "history"}));
        }
    }

    pub fn on_page_error(&mut self, id: TabId, message: String) {
        if let Some(details) = self.details.get_mut(&id) {
            details.error = Some(message);
            self.emit("tabs", self.snapshot());
        }
    }

    pub fn find_result(&self, id: TabId, count: i32, active: i32) {
        if self.mgr.active() == Some(id) {
            self.emit(
                "find",
                json!({"count": count.max(0), "active": active.max(0)}),
            );
        }
    }

    pub fn download_path(&self, directory: &Path, name: &str) -> PathBuf {
        crate::downloads::unique_path_where(directory, name, |path| {
            !path.exists()
                && self
                    .live_downloads
                    .values()
                    .all(|item| Path::new(&item.file) != path)
        })
    }

    pub fn download_file(&self, id: u32) -> Option<String> {
        self.live_downloads.get(&id).map(|item| item.file.clone())
    }

    pub fn download_changed(&mut self, id: u32, download: LiveDownload) {
        let tab = download.tab;
        if download.active() {
            self.live_downloads.insert(id, download);
        } else {
            self.live_downloads.remove(&id);
        }
        let active = self.live_downloads.values().any(|item| item.tab == tab);
        if let Some(tab) = tab {
            let _ = self.mgr.set_downloading(tab, active);
        }
        self.emit("records", json!({"kind": "downloads"}));
    }

    pub fn queue_permission(&mut self, prompt: crate::client::PermissionRequest) {
        let id = self.next_permission;
        self.next_permission += 1;
        self.pending_permissions.insert(id, prompt);
        self.emit("tabs", self.snapshot());
    }

    pub fn dismiss_permission(&mut self, tab: TabId, cef_id: u64) {
        self.pending_permissions
            .retain(|_, prompt| prompt.tab != tab || prompt.cef_id != cef_id);
        self.emit("tabs", self.snapshot());
    }

    fn active_browser(&self) -> Option<Browser> {
        self.views.get(&self.mgr.active()?)?.view.browser()
    }

    fn bookmark(&self, toggle: bool) -> Result<bool, String> {
        let id = self.mgr.active().ok_or("No active tab")?;
        let tab = self.mgr.get(id).ok_or("No active tab")?;
        let url = &tab.snapshot.url;
        if self.is_private(id) || !is_web_url(url) {
            return Ok(false);
        }
        let exists = self
            .journal
            .entries(BOOKMARKS_FILE)
            .iter()
            .any(|record| record["url"] == *url);
        if exists && toggle {
            self.journal
                .remove_url(BOOKMARKS_FILE, url)
                .map_err(|err| err.to_string())?;
        } else if !exists {
            self.journal.record_bookmark(url, &tab.snapshot.title);
        }
        self.emit("records", json!({"kind": "bookmarks"}));
        Ok(!exists || !toggle)
    }

    fn record_list(&self, kind: &str, limit: Option<u64>) -> Result<Value, String> {
        let file = match kind {
            "history" => HISTORY_FILE,
            "bookmarks" => BOOKMARKS_FILE,
            "downloads" => DOWNLOADS_FILE,
            _ => return Err("Unknown record type".into()),
        };
        let mut records = self.journal.entries(file);
        let mut seen = std::collections::HashSet::new();
        records.reverse();
        if kind == "bookmarks" || kind == "downloads" {
            let key = if kind == "bookmarks" { "url" } else { "file" };
            records.retain(|record| {
                record[key]
                    .as_str()
                    .is_some_and(|value| seen.insert(value.to_owned()))
            });
        }
        if kind == "downloads" {
            let active = self.mgr.active();
            let private = active.is_some_and(|id| self.is_private(id));
            if private {
                records.clear();
            }
            for item in self.live_downloads.values().filter(|item| {
                if private {
                    item.private && item.tab == active
                } else {
                    !item.private
                }
            }) {
                records.retain(|record| record["file"] != item.file);
                records.insert(0, item.json());
            }
            for record in &mut records {
                if record["state"] == "started" {
                    record["state"] = json!("interrupted");
                }
            }
        }
        if let Some(limit) = limit {
            records.truncate(limit.clamp(1, 100) as usize);
            records.reverse();
        }
        Ok(json!({"records": records}))
    }

    pub fn handle_ipc(&mut self, name: &str, payload: &str) -> Result<String, String> {
        let args: Value = serde_json::from_str(payload).map_err(|_| "Invalid command arguments")?;
        let string = |key: &str| args[key].as_str().ok_or_else(|| format!("Missing {key}"));
        let tab = || args["id"].as_u64().map(TabId).ok_or("Missing tab id");
        let flag = |key: &str| args[key].as_bool().unwrap_or(false);
        let result = match name {
            "ping" => json!({"pong": true, "version": env!("CARGO_PKG_VERSION")}),
            "stats" => {
                let website_visible = self
                    .mgr
                    .active()
                    .and_then(|id| self.views.get(&id))
                    .and_then(|view| view.overlay.as_ref())
                    .is_some_and(|overlay| overlay.is_drawn() == 1);
                json!({"blocked": blocking::blocked_count(), "tabs": self.mgr.len(),
                    "active": self.mgr.active().map(|id| id.0), "websiteVisible": website_visible})
            }
            "tab.list" => self.snapshot(),
            "tab.new" => {
                let url = args["url"].as_str().unwrap_or(deck::HOME);
                if !is_tab_url(url) {
                    return Err("Invalid tab address".into());
                }
                let mut stream = self.active_stream();
                stream.lane = "now".into();
                stream.update(args["orbit"].as_str(), args["lane"].as_str());
                let id = self.open_tab(url, stream, flag("private"), !flag("background"));
                json!({"id": id.0})
            }
            "tab.activate" => {
                self.activate(tab()?)?;
                json!({})
            }
            "tab.close" => {
                self.close(tab()?)?;
                json!({})
            }
            "file.open" => {
                self.open_file_dialog()?;
                json!({})
            }
            "tab.reopen" => {
                self.reopen();
                json!({})
            }
            "tab.navigate" => {
                self.navigate(string("url")?)?;
                json!({})
            }
            "tab.update" => {
                let id = tab()?;
                let details = self.details.get_mut(&id).ok_or("Unknown tab")?;
                details
                    .stream
                    .update(args["orbit"].as_str(), args["lane"].as_str());
                if let Some(pinned) = args["pinned"].as_bool() {
                    let _ = self.mgr.set_pinned(id, pinned);
                }
                self.tabs_changed();
                json!({})
            }
            "tab.back" | "tab.forward" | "tab.reload" | "tab.stop" | "tab.print" | "tab.zoom"
            | "tab.find" | "tab.devtools" => {
                self.page_action(name, &args)?;
                if name == "tab.devtools" {
                    if let Some(id) = self.mgr.active() {
                        let _ = self.mgr.set_devtools_open(id, true);
                    }
                }
                json!({})
            }
            "stage.bounds" => {
                let bounded = |key: &str| args[key].as_i64().unwrap_or(0).clamp(0, 16_384) as i32;
                if self.mgr.active() == Some(tab()?) {
                    self.stage_tab = self.mgr.active();
                    self.stage = Rect {
                        x: bounded("x"),
                        y: bounded("y"),
                        width: bounded("width"),
                        height: bounded("height"),
                    };
                    self.update_stage(flag("focus"));
                }
                json!({})
            }
            "bookmark.add" | "bookmark.toggle" => {
                json!({"bookmarked": self.bookmark(name == "bookmark.toggle")?})
            }
            "records.list" => self.record_list(string("kind")?, None)?,
            "records.tail" => {
                self.record_list(string("kind")?, Some(args["n"].as_u64().unwrap_or(50)))?
            }
            "records.remove" => {
                let (kind, url) = (string("kind")?, string("url")?);
                let file = match kind {
                    "bookmarks" => BOOKMARKS_FILE,
                    "history" => HISTORY_FILE,
                    _ => return Err("This record type cannot be removed".into()),
                };
                self.journal
                    .remove_url(file, url)
                    .map_err(|err| err.to_string())?;
                self.emit("records", json!({"kind": kind}));
                json!({})
            }
            "records.clear" => {
                let kind = string("kind")?;
                let file = match kind {
                    "history" => HISTORY_FILE,
                    "downloads" => DOWNLOADS_FILE,
                    _ => return Err("This record type cannot be cleared".into()),
                };
                self.journal.clear(file).map_err(|err| err.to_string())?;
                self.emit("records", json!({"kind": kind}));
                json!({})
            }
            "download.reveal" => {
                let file = string("file")?;
                let known = self
                    .journal
                    .entries(DOWNLOADS_FILE)
                    .iter()
                    .any(|record| record["file"] == file && record["state"] == "complete");
                let directory = Path::new(file)
                    .parent()
                    .filter(|directory| known && directory.is_absolute())
                    .ok_or("Unknown download folder")?;
                std::process::Command::new("xdg-open")
                    .arg(directory)
                    .spawn()
                    .map_err(|err| err.to_string())?;
                json!({})
            }
            "bookmarks.import" => {
                let imports = args["items"].as_array().ok_or("Invalid bookmark file")?;
                if imports.len() > 10_000 {
                    return Err("Import is limited to 10,000 bookmarks.".into());
                }
                let mut urls: std::collections::HashSet<String> = self
                    .journal
                    .entries(BOOKMARKS_FILE)
                    .into_iter()
                    .filter_map(|entry| entry["url"].as_str().map(str::to_owned))
                    .collect();
                let mut imported = 0;
                for item in imports {
                    if let Some(url) = item["url"].as_str().filter(|url| is_web_url(url)) {
                        if urls.insert(url.to_owned()) {
                            self.journal
                                .record_bookmark(url, item["title"].as_str().unwrap_or(url));
                            imported += 1;
                        }
                    }
                }
                self.emit("records", json!({"kind": "bookmarks"}));
                json!({"count": imported})
            }
            "blocking.refresh" => {
                if let Some(worker) = &self.refresh_filters {
                    match worker.try_send(()) {
                        Ok(()) => {}
                        Err(mpsc::TrySendError::Full(())) => {
                            return Err("A filter refresh is already queued.".into())
                        }
                        Err(mpsc::TrySendError::Disconnected(())) => {
                            return Err("Filter updates are unavailable.".into())
                        }
                    }
                } else {
                    return Err("Filter updates are unavailable.".into());
                }
                json!({})
            }
            "download.control" => {
                let id = args["id"]
                    .as_u64()
                    .and_then(|id| u32::try_from(id).ok())
                    .ok_or("Invalid download")?;
                let item = self
                    .live_downloads
                    .get(&id)
                    .filter(|item| !item.private || item.tab == self.mgr.active())
                    .ok_or("Download is no longer active")?;
                let action = DownloadControl::parse(string("action")?)?;
                let mut task = ControlDownload::new(item.clone(), action);
                post_task(ThreadId::UI, Some(&mut task));
                json!({})
            }
            "preferences.get" => json!(&self.prefs),
            "private_proxy.get" => self.private_proxy_status(),
            "private_proxy.set" => {
                if self.has_private_tabs() {
                    return Err("Close all private tabs before changing the private proxy.".into());
                }
                let enabled = args["enabled"].as_bool().ok_or("Choose a proxy mode.")?;
                let settings = private_proxy::Settings::validate(enabled, string("endpoint")?)?;
                session::write(&self.profile_dir, private_proxy::FILE, &settings)
                    .map_err(|_| "Could not save the private proxy settings.")?;
                self.private_proxy = Ok(settings);
                self.private_proxy_status()
            }
            "preferences.update" => {
                let mut prefs = self.prefs.clone();
                if let Some(value) = args["restore_session"].as_bool() {
                    prefs.restore_session = value;
                }
                if let Some(value) = args["blocking"].as_bool() {
                    prefs.blocking = value;
                }
                if let Some(value) = args["memory_saver"].as_bool() {
                    prefs.memory_saver = value;
                }
                self.update_preferences(prefs)?;
                json!(&self.prefs)
            }
            "site.blocking.toggle" => {
                let id = self.mgr.active().ok_or("No active tab")?;
                if self.is_private(id) {
                    return Err("Site exceptions are managed in regular tabs.".into());
                }
                let (_, origin) = self.active_site()?;
                let mut prefs = self.prefs.clone();
                if !prefs.exceptions.remove(&origin) {
                    prefs.exceptions.insert(origin);
                }
                self.update_preferences(prefs)?;
                if let Some(browser) = self.active_browser() {
                    browser.reload();
                }
                json!({})
            }
            "site.data.clear" => {
                let (browser, origin) = self.active_site()?;
                let host = browser.host().ok_or("Page is unavailable")?;
                let mut params =
                    dictionary_value_create().ok_or("Could not create site data request")?;
                params.set_string(
                    Some(&CefString::from("origin")),
                    Some(&CefString::from(origin.as_str())),
                );
                params.set_string(
                    Some(&CefString::from("storageTypes")),
                    Some(&CefString::from("all")),
                );
                if host.execute_dev_tools_method(
                    0,
                    Some(&CefString::from("Storage.clearDataForOrigin")),
                    Some(&mut params),
                ) == 0
                {
                    return Err("The site data request could not start.".into());
                }
                json!({})
            }
            "site.permissions.reset" => {
                let (browser, origin) = self.active_site()?;
                let context = browser
                    .host()
                    .and_then(|host| host.request_context())
                    .ok_or("Profile is unavailable")?;
                let origin = CefString::from(origin.as_str());
                for setting in [
                    ContentSettingTypes::GEOLOCATION,
                    ContentSettingTypes::NOTIFICATIONS,
                    ContentSettingTypes::MEDIASTREAM_CAMERA,
                    ContentSettingTypes::MEDIASTREAM_MIC,
                    ContentSettingTypes::CLIPBOARD_READ_WRITE,
                    ContentSettingTypes::AUTOMATIC_DOWNLOADS,
                ] {
                    context.set_content_setting(
                        Some(&origin),
                        Some(&origin),
                        setting,
                        ContentSettingValues::DEFAULT,
                    );
                }
                json!({})
            }
            "privacy.clear" => {
                let context =
                    request_context_get_global_context().ok_or("Profile is unavailable")?;
                if let Some(cookies) = context.cookie_manager(None) {
                    cookies.delete_cookies(None, None, None);
                }
                context.clear_http_cache(None);
                context.clear_certificate_exceptions(None);
                json!({})
            }
            "permission.answer" => {
                let id = args["id"].as_u64().ok_or("Missing request id")?;
                let tab = self.mgr.active().ok_or("No active tab")?;
                if !self
                    .pending_permissions
                    .get(&id)
                    .is_some_and(|request| request.tab == tab)
                {
                    return Err("Permission request expired".into());
                }
                if let Some(prompt) = self.pending_permissions.remove(&id) {
                    let mut task = AnswerPermission::new(prompt, flag("allow"));
                    post_task(ThreadId::UI, Some(&mut task));
                }
                self.emit("tabs", self.snapshot());
                json!({})
            }
            "session.export" => json!(self.session()),
            "window.minimize" | "window.toggle_maximize" | "window.fullscreen" | "window.close" => {
                if let Some(window) = &self.window {
                    match name {
                        "window.minimize" => window.minimize(),
                        "window.toggle_maximize" if window.is_maximized() == 1 => window.restore(),
                        "window.toggle_maximize" => window.maximize(),
                        "window.fullscreen" => {
                            window.set_fullscreen(i32::from(window.is_fullscreen() == 0))
                        }
                        _ => {
                            let mut task = CloseWindow::new(window.clone());
                            post_task(ThreadId::UI, Some(&mut task));
                        }
                    }
                }
                json!({})
            }
            _ => return Err("Unknown browser command".into()),
        };
        Ok(result.to_string())
    }

    fn update_preferences(&mut self, prefs: Preferences) -> Result<(), String> {
        let mut shared = self
            .blocking_prefs
            .write()
            .map_err(|_| "Could not update filter preferences")?;
        session::write(&self.profile_dir, PREFERENCES, &prefs).map_err(|err| err.to_string())?;
        *shared = prefs.clone();
        self.prefs = prefs;
        drop(shared);
        self.emit("tabs", self.snapshot());
        Ok(())
    }

    fn has_private_tabs(&self) -> bool {
        self.details.values().any(|details| details.private)
    }

    fn private_proxy_status(&self) -> Value {
        match &self.private_proxy {
            Ok(settings) => json!({"enabled": settings.enabled, "endpoint": settings.endpoint}),
            Err(error) => json!({"enabled": false, "endpoint": "", "error": error}),
        }
    }

    fn private_route(&self) -> &'static str {
        if matches!(&self.private_context, Some(PrivateContext::Failed(_))) {
            return "blocked";
        }
        match &self.private_proxy {
            Ok(settings) if settings.enabled => "proxy",
            Ok(_) => "direct",
            Err(_) => "blocked",
        }
    }

    fn active_site(&self) -> Result<(Browser, String), String> {
        let browser = self.active_browser().ok_or("Open a website first")?;
        let url = browser
            .main_frame()
            .map(|frame| CefString::from(&frame.url()).to_string())
            .ok_or("Page has no address")?;
        let origin = web_origin(&url).ok_or("This page has no site data")?;
        Ok((browser, origin))
    }

    fn page_action(&self, action: &str, args: &Value) -> Result<(), String> {
        let Some(browser) = self.active_browser() else {
            return Ok(());
        };
        let host = browser.host().ok_or("Page is unavailable")?;
        match action {
            "tab.back" => browser.go_back(),
            "tab.forward" => browser.go_forward(),
            "tab.reload" => browser.reload(),
            "tab.stop" => browser.stop_load(),
            "tab.print" => host.print(),
            "tab.devtools" => host.show_dev_tools(None, None, None, None),
            "tab.zoom" => {
                let zoom = args["factor"]
                    .as_f64()
                    .ok_or("Invalid zoom")?
                    .clamp(0.5, 2.0);
                host.set_zoom_level(zoom.ln() / 1.2_f64.ln());
            }
            "tab.find" => {
                let query = args["text"].as_str().unwrap_or("");
                if query.is_empty() {
                    host.stop_finding(1);
                } else {
                    host.find(
                        Some(&CefString::from(query)),
                        i32::from(args["backwards"] != true),
                        0,
                        i32::from(args["next"] == true),
                    );
                }
            }
            _ => return Err("Unknown page action".into()),
        }
        Ok(())
    }

    fn snapshot(&self) -> Value {
        let tabs: Vec<Value> = self.mgr.order().iter().filter_map(|&id| {
            let tab = self.mgr.get(id)?;
            let details = self.details.get(&id)?;
            let browser = self.views.get(&id).and_then(|view| view.view.browser());
            let browser_host = browser.as_ref().and_then(ImplBrowser::host);
            let zoom = browser_host.as_ref().map(|host| 1.2_f64.powf(host.zoom_level()));
            let secure = browser_host.and_then(|host| host.visible_navigation_entry())
                .filter(|entry| !details.loading && details.error.is_none()
                    && CefString::from(&entry.url()).to_string() == tab.snapshot.url)
                .and_then(|entry| entry.sslstatus()).is_some_and(|ssl| ssl.is_secure_connection() == 1
                    && ssl.content_status() == SslContentStatus::NORMAL_CONTENT);
            let blocking = web_origin(&tab.snapshot.url).map(|origin| {
                self.prefs.blocking && !self.prefs.exceptions.contains(&origin)
            });
            let pending = self.pending_permissions.iter().filter(|(_, prompt)| prompt.tab == id)
                .min_by_key(|(id, _)| *id).map(|(id, prompt)| json!({"id": id, "origin": prompt.origin, "description": prompt.description}));
            Some(json!({
                "id": id.0, "url": tab.snapshot.url, "title": tab.snapshot.title, "pinned": tab.pinned,
                "orbit": details.stream.orbit, "lane": details.stream.lane, "private": details.private,
                "privateRoute": details.private.then(|| self.private_route()),
                "viewReady": self.views.contains_key(&id),
                "loading": details.loading, "error": details.error, "zoom": zoom, "secure": secure,
                "blocking": blocking, "blockingGlobal": self.prefs.blocking,
                "canBack": browser.as_ref().is_some_and(|b| b.can_go_back() == 1),
                "canForward": browser.as_ref().is_some_and(|b| b.can_go_forward() == 1),
                "permission": pending,
            }))
        }).collect();
        json!({"tabs": tabs, "active": self.mgr.active().map(|id| id.0)})
    }

    fn tabs_changed(&mut self) {
        self.update_stage(false);
        self.update_title();
        self.save_session();
        self.emit("tabs", self.snapshot());
    }

    fn emit(&self, event: &str, payload: Value) {
        let Some(frame) = self
            .deck
            .as_ref()
            .and_then(ImplBrowserView::browser)
            .and_then(|browser| browser.main_frame())
        else {
            return;
        };
        if !deck::is_deck_frame(&frame) {
            return;
        }
        let Some(mut msg) = process_message_create(Some(&CefString::from(ipc::MSG_EVENT))) else {
            return;
        };
        if let Some(list) = msg.argument_list() {
            list.set_size(2);
            list.set_string(0, Some(&CefString::from(event)));
            list.set_string(1, Some(&CefString::from(payload.to_string().as_str())));
        }
        frame.send_process_message(ProcessId::RENDERER, Some(&mut msg));
    }

    fn maintenance(&mut self) {
        if !self.prefs.memory_saver {
            return;
        }
        for (&id, website) in &self.views {
            if let Some(browser_host) = website.view.browser().and_then(|browser| browser.host()) {
                let _ = self
                    .mgr
                    .set_devtools_open(id, browser_host.has_dev_tools() == 1);
            }
        }
        let mut actions = self.mgr.tick(self.now_ms());
        if matches!(
            pressure::read(&pressure::Thresholds::default()),
            Some(pressure::Level::High)
        ) {
            actions.extend(self.mgr.discard_for_pressure(2));
        }
        if !actions.is_empty() {
            self.apply(actions);
            self.emit("tabs", self.snapshot());
        }
    }

    fn apply(&mut self, actions: Vec<Action>) {
        for action in actions {
            match action {
                Action::CreateBrowser(id) | Action::Show(id) => self.create_view(id),
                Action::Hide(id) => self.set_visible(id, false),
                Action::DestroyBrowser(id) => self.destroy_view(id),
            }
        }
    }

    fn start_private_context(&mut self) -> PrivateContext {
        let settings = match &self.private_proxy {
            Ok(settings) => settings,
            Err(error) => return PrivateContext::Failed((*error).into()),
        };
        let context_settings = RequestContextSettings::default();
        let context = if settings.enabled {
            self.private_generation += 1;
            let mut handler = PrivateContextSetup::new(
                self.me.clone(),
                self.private_generation,
                settings.endpoint.clone(),
            );
            request_context_create_context(Some(&context_settings), Some(&mut handler))
                .map(|context| PrivateContext::Starting { _context: context })
        } else {
            request_context_create_context(Some(&context_settings), None).map(PrivateContext::Ready)
        };
        context.unwrap_or_else(|| {
            PrivateContext::Failed("Could not start a private browsing context.".into())
        })
    }

    fn finish_private_context(&mut self, generation: u64, context: Result<RequestContext, String>) {
        if self.private_generation != generation
            || !matches!(self.private_context, Some(PrivateContext::Starting { .. }))
        {
            return;
        }
        self.private_context = Some(match context {
            Ok(context) => PrivateContext::Ready(context),
            Err(error) => PrivateContext::Failed(error),
        });
        if let Some(id) = self.mgr.active().filter(|&id| self.is_private(id)) {
            self.create_view(id);
        }
        self.update_stage(false);
        self.emit("tabs", self.snapshot());
    }

    fn create_view(&mut self, id: TabId) {
        let Some(window) = self.window.clone() else {
            return;
        };
        let Some(url) = self.mgr.get(id).map(|tab| tab.snapshot.url.clone()) else {
            return;
        };
        if deck::is_route(&url) || self.views.contains_key(&id) {
            return;
        }
        let private = self.is_private(id);
        let mut context = if private {
            if self.private_context.is_none() {
                self.private_context = Some(self.start_private_context());
            }
            match &self.private_context {
                Some(PrivateContext::Ready(context)) => Some(context.clone()),
                Some(PrivateContext::Starting { .. }) => return,
                Some(PrivateContext::Failed(error)) => {
                    self.on_page_error(id, error.clone());
                    return;
                }
                None => return,
            }
        } else {
            None
        };
        let mut client = BrowserClient::new(
            id,
            self.me.clone(),
            self.filter.clone(),
            self.blocking_prefs.clone(),
            self.journal.clone(),
            self.profile_dir.clone(),
            private,
        );
        let mut delegate = WebsiteDelegate::new();
        let Some(view) = browser_view_create(
            Some(&mut client),
            Some(&CefString::from(url.as_str())),
            Some(&BrowserSettings::default()),
            None,
            context.as_mut(),
            Some(&mut delegate),
        ) else {
            self.on_page_error(id, "Could not open this website.".into());
            return;
        };
        let mut contents = View::from(&view);
        let overlay = window.add_overlay_view(Some(&mut contents), DockingMode::CUSTOM, 1);
        if overlay.is_none() {
            self.on_page_error(
                id,
                "The website view could not attach to the window.".into(),
            );
            return;
        }
        self.views.insert(id, Website { view, overlay });
        self.set_visible(id, false);
    }

    fn set_visible(&self, id: TabId, visible: bool) {
        if let Some(overlay) = self.views.get(&id).and_then(|view| view.overlay.as_ref()) {
            overlay.set_visible(i32::from(visible));
        }
    }

    fn update_stage(&self, focus: bool) {
        let Some(id) = self.mgr.active() else { return };
        let visible = self.stage_tab == Some(id) && self.stage.width > 0 && self.stage.height > 0;
        if let Some(view) = self.views.get(&id) {
            if let Some(overlay) = &view.overlay {
                if visible {
                    overlay.set_bounds(Some(&self.stage));
                }
            }
            self.set_visible(id, visible);
            if focus && visible {
                if let Some(host) = view.view.browser().and_then(|browser| browser.host()) {
                    host.set_focus(1);
                }
                View::from(&view.view).request_focus();
            }
        }
    }

    fn destroy_view(&mut self, id: TabId) {
        let Some(view) = self.views.remove(&id) else {
            return;
        };
        // Detaching and releasing the BrowserView tears down its Alloy browser.
        // Closing that browser separately can send a close notification to the window.
        if let Some(overlay) = view.overlay {
            overlay.destroy();
        }
    }

    fn update_title(&self) {
        if let Some(window) = &self.window {
            let title = self
                .mgr
                .active()
                .and_then(|id| self.mgr.get(id))
                .map(|tab| tab.snapshot.title.as_str())
                .filter(|title| !title.is_empty());
            let title = title.map_or_else(
                || "NikBrowse".to_owned(),
                |title| format!("{title} · NikBrowse"),
            );
            window.set_title(Some(&CefString::from(title.as_str())));
        }
    }

    fn register_accelerators(&self, window: &Window) {
        for (command, key, shift, ctrl, alt) in [
            (NEW_TAB, b'T'.into(), 0, 1, 0),
            (CLOSE_TAB, b'W'.into(), 0, 1, 0),
            (NEXT_TAB, 9, 0, 1, 0),
            (PREV_TAB, 9, 1, 1, 0),
            (ADDRESS, b'L'.into(), 0, 1, 0),
            (PALETTE, b'K'.into(), 0, 1, 0),
            (FIND, b'F'.into(), 0, 1, 0),
            (RELOAD, b'R'.into(), 0, 1, 0),
            (BOOKMARK, b'D'.into(), 0, 1, 0),
            (BACK, 0x25, 0, 0, 1),
            (FORWARD, 0x27, 0, 0, 1),
            (ZOOM_IN, 0xbb, 0, 1, 0),
            (ZOOM_IN, 0xbb, 1, 1, 0),
            (ZOOM_OUT, 0xbd, 0, 1, 0),
            (ZOOM_RESET, b'0'.into(), 0, 1, 0),
            (REOPEN, b'T'.into(), 1, 1, 0),
            (PRIVATE_TAB, b'N'.into(), 1, 1, 0),
            (PRINT, b'P'.into(), 0, 1, 0),
            (FULLSCREEN, 0x7a, 0, 0, 0),
            (OPEN_FILE, b'O'.into(), 0, 1, 0),
        ] {
            window.set_accelerator(command, key, shift, ctrl, alt, 1);
        }
        for index in 0..9 {
            window.set_accelerator(TAB_INDEX + index, i32::from(b'1') + index, 0, 1, 0, 1);
        }
    }

    fn accelerator(&mut self, command: i32) -> bool {
        let active = self.mgr.active();
        match command {
            NEW_TAB | PRIVATE_TAB => {
                self.open_tab(
                    deck::HOME,
                    self.active_stream(),
                    command == PRIVATE_TAB,
                    true,
                );
                self.deck_action("address");
            }
            CLOSE_TAB => {
                if let Some(id) = active {
                    let _ = self.close(id);
                }
            }
            NEXT_TAB | PREV_TAB => {
                let order = self.mgr.order();
                if let Some(index) = order.iter().position(|&id| Some(id) == active) {
                    let step = if command == NEXT_TAB {
                        1
                    } else {
                        order.len() - 1
                    };
                    let _ = self.activate(order[(index + step) % order.len()]);
                }
            }
            REOPEN => self.reopen(),
            BOOKMARK => {
                let _ = self.bookmark(true);
            }
            ADDRESS => self.deck_action("address"),
            PALETTE => self.deck_action("palette"),
            FIND => self.deck_action("find"),
            RELOAD => self.deck_action("reload"),
            PRINT => self.deck_action("print"),
            OPEN_FILE => {
                let _ = self.open_file_dialog();
            }
            FULLSCREEN => {
                if let Some(window) = &self.window {
                    window.set_fullscreen(i32::from(window.is_fullscreen() == 0));
                }
            }
            BACK => self.deck_action("back"),
            FORWARD => self.deck_action("forward"),
            ZOOM_IN => self.deck_action("zoomIn"),
            ZOOM_OUT => self.deck_action("zoomOut"),
            ZOOM_RESET => self.deck_action("zoomReset"),
            c if (TAB_INDEX..TAB_INDEX + 9).contains(&c) => {
                if let Some(&id) = self.mgr.order().get((c - TAB_INDEX) as usize) {
                    let _ = self.activate(id);
                }
            }
            _ => return false,
        }
        true
    }

    fn deck_action(&self, action: &str) {
        if matches!(action, "address" | "palette" | "find") {
            if let Some(deck) = &self.deck {
                View::from(deck).request_focus();
            }
        }
        self.emit("shortcut", json!({"action": action}));
    }
}

thread_local! {
    static CURRENT: RefCell<Option<Rc<RefCell<TabHost>>>> = const { RefCell::new(None) };
}

pub fn install(host: &Rc<RefCell<TabHost>>) {
    CURRENT.with(|current| *current.borrow_mut() = Some(host.clone()));
}

pub fn uninstall() {
    CURRENT.with(|current| current.borrow_mut().take());
}

pub fn open_external_urls(urls: &[String]) {
    CURRENT.with(|current| {
        if let Some(host) = current.borrow().as_ref() {
            let mut host = host.borrow_mut();
            host.open_urls(urls);
            if let Some(window) = &host.window {
                if window.is_minimized() == 1 {
                    window.restore();
                }
                window.activate();
            }
        }
    });
}

wrap_run_file_dialog_callback! {
    struct OpenFile { host: Weak<RefCell<TabHost>> }
    impl RunFileDialogCallback {
        fn on_file_dialog_dismissed(&self, files: Option<&mut CefStringList>) {
            let Some(files) = files else { return };
            let paths: Vec<String> = files.clone().into_iter().collect();
            if let Some(host) = self.host.upgrade() {
                if let Ok(mut host) = host.try_borrow_mut() {
                    host.open_urls(&paths);
                }
            }
        }
    }
}

wrap_task! {
    struct MaintenanceTask;
    impl Task {
        fn execute(&self) {
            CURRENT.with(|current| {
                if let Some(host) = current.borrow().as_ref() {
                    host.borrow_mut().maintenance();
                }
            });
        }
    }
}

wrap_request_context_handler! {
    struct PrivateContextSetup { host: Weak<RefCell<TabHost>>, generation: u64, server: String }
    impl RequestContextHandler {
        fn on_request_context_initialized(&self, context: Option<&mut RequestContext>) {
            let context = context.ok_or_else(|| "Could not initialize the private proxy context.".to_owned())
                .and_then(|context| private_proxy::configure(context, &self.server).map(|()| context.clone()));
            // Context initialization may run inside a TabHost operation.
            let mut task = PrivateContextReady::new(self.host.clone(), self.generation, context);
            post_task(ThreadId::UI, Some(&mut task));
        }
    }
}

wrap_task! {
    struct PrivateContextReady { host: Weak<RefCell<TabHost>>, generation: u64, context: Result<RequestContext, String> }
    impl Task {
        fn execute(&self) {
            if let Some(host) = self.host.upgrade() {
                host.borrow_mut().finish_private_context(self.generation, self.context.clone());
            }
        }
    }
}

wrap_task! {
    struct CloseWindow { window: Window }
    impl Task {
        fn execute(&self) { self.window.close(); }
    }
}

wrap_task! {
    struct ControlDownload { item: LiveDownload, action: DownloadControl }
    impl Task {
        fn execute(&self) { self.item.control(self.action); }
    }
}

wrap_task! {
    struct AnswerPermission { prompt: crate::client::PermissionRequest, allow: bool }
    impl Task {
        fn execute(&self) { self.prompt.answer(self.allow); }
    }
}

wrap_task! {
    struct FilterRefresh { success: bool }
    impl Task {
        fn execute(&self) {
            CURRENT.with(|current| {
                if let Some(host) = current.borrow().as_ref() {
                    if let Ok(host) = host.try_borrow() {
                        host.emit("filter-refresh", json!({"success": self.success}));
                    }
                }
            });
        }
    }
}

pub fn report_filter_refresh(success: bool) {
    let mut task = FilterRefresh::new(success);
    post_task(ThreadId::UI, Some(&mut task));
}

pub fn spawn_maintenance_timer() {
    let spawned = std::thread::Builder::new()
        .name("tab-maintenance".to_owned())
        .spawn(|| loop {
            std::thread::sleep(Duration::from_secs(60));
            let mut task = MaintenanceTask::new();
            if post_task(ThreadId::UI, Some(&mut task)) == 0 {
                break;
            }
        });
    if let Err(error) = spawned {
        eprintln!("[nikbrowse] could not spawn maintenance timer: {error}");
    }
}

wrap_browser_view_delegate! {
    struct WebsiteDelegate {}
    impl ViewDelegate {}
    impl BrowserViewDelegate {
        fn browser_runtime_style(&self) -> RuntimeStyle { RuntimeStyle::ALLOY }
    }
}

wrap_window_delegate! {
    pub struct MainWindowDelegate { host: Rc<RefCell<TabHost>> }
    impl ViewDelegate {}
    impl PanelDelegate {}
    impl WindowDelegate {
        fn window_runtime_style(&self) -> RuntimeStyle { RuntimeStyle::ALLOY }

        fn linux_window_properties(&self, _window: Option<&mut Window>, properties: Option<&mut LinuxWindowProperties>) -> i32 {
            let Some(properties) = properties else { return 0 };
            properties.wayland_app_id = desktop_id_property();
            properties.wm_class_class = desktop_id_property();
            properties.wm_class_name = desktop_id_property();
            1
        }

        fn on_window_created(&self, window: Option<&mut Window>) {
            if let Some(window) = window { self.host.borrow_mut().attach_window(window); }
        }

        fn on_window_destroyed(&self, _window: Option<&mut Window>) {
            quit_message_loop();
        }

        fn initial_bounds(&self, _window: Option<&mut Window>) -> Rect {
            Rect { x: 0, y: 0, width: 1280, height: 800 }
        }

        fn is_frameless(&self, _window: Option<&mut Window>) -> i32 { 1 }
        fn can_resize(&self, _window: Option<&mut Window>) -> i32 { 1 }
        fn can_maximize(&self, _window: Option<&mut Window>) -> i32 { 1 }
        fn can_minimize(&self, _window: Option<&mut Window>) -> i32 { 1 }

        fn can_close(&self, _window: Option<&mut Window>) -> i32 {
            let Ok(host) = self.host.try_borrow() else { return 0 };
            let views = host.deck.iter().chain(host.views.values().map(|website| &website.view));
            for view in views {
                if let Some(browser) = view.browser().and_then(|browser| browser.host()) {
                    if browser.try_close_browser() == 0 { return 0; }
                }
            }
            1
        }

        fn on_accelerator(&self, _window: Option<&mut Window>, command_id: i32) -> i32 {
            i32::from(self.host.borrow_mut().accelerator(command_id))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn handles_local_files_without_accepting_privileged_or_script_urls() {
        let path = "/tmp/a linked browser page.html";
        let file = external_url(path).unwrap();
        assert_eq!(file, "file:///tmp/a%20linked%20browser%20page.html");
        assert!(is_tab_url(&file));
        assert!(external_url("javascript:alert(1)").is_none());
        assert!(external_url(deck::URL).is_none());
        assert!(external_url("file://remote.example/new.html").is_none());
    }
}
