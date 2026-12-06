//! CEF client callbacks for untrusted websites and the privileged Deck.

use cef::*;
use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Weak;
use std::sync::{Arc, RwLock};
use tabs::TabId;

use crate::blocking::{self, SharedFilter};
use crate::downloads::{self, LiveDownload};
use crate::journal::Journal;
use crate::session::Preferences;
use crate::tabhost::{self, TabHost};
use crate::{deck, ipc};

fn with_host(host: &Weak<RefCell<TabHost>>, action: impl FnOnce(&mut TabHost)) {
    if let Some(host) = host.upgrade() {
        if let Ok(mut host) = host.try_borrow_mut() {
            action(&mut host);
        }
    }
}

wrap_resource_request_handler! {
    struct BlockingResourceHandler {
        filter: SharedFilter,
        prefs: Arc<RwLock<Preferences>>,
    }

    impl ResourceRequestHandler {
        // Runs on the IO thread: touches only the shared engine + counter.
        fn on_before_resource_load(
            &self,
            browser: Option<&mut Browser>,
            frame: Option<&mut Frame>,
            request: Option<&mut Request>,
            _callback: Option<&mut Callback>,
        ) -> ReturnValue {
            let Some(request) = request else {
                return ReturnValue::CONTINUE;
            };
            let url = CefString::from(&request.url()).to_string();
            let main = browser.and_then(|browser| browser.main_frame())
                .map(|frame| CefString::from(&frame.url()).to_string()).filter(|url| !url.is_empty());
            let top_level = if request.resource_type() == ResourceType::MAIN_FRAME {
                &url
            } else {
                main.as_ref().unwrap_or(&url)
            };
            if let Ok(prefs) = self.prefs.read() {
                if !prefs.blocking || (!prefs.exceptions.is_empty() &&
                    tabhost::web_origin(top_level).is_some_and(|origin| prefs.exceptions.contains(&origin))) {
                    return ReturnValue::CONTINUE;
                }
            }
            // The frame's URL is the source for first/third-party matching;
            // on the very first main-frame load it is still empty, so fall
            // back to the browser's main frame, then to the request itself.
            let source = frame
                .map(|f| CefString::from(&f.url()).to_string())
                .filter(|u| !u.is_empty())
                .or(main)
                .unwrap_or_else(|| url.clone());
            let rtype = blocking::request_type_str(request.resource_type());
            let blocked = self
                .filter
                .read()
                .map(|nf| nf.should_block(&url, &source, rtype))
                .unwrap_or(false);
            if blocked {
                blocking::bump_blocked(1);
                ReturnValue::CANCEL
            } else {
                ReturnValue::CONTINUE
            }
        }
    }
}

wrap_request_handler! {
    struct TabRequests {
        tab: Option<TabId>,
        host: Weak<RefCell<TabHost>>,
        filter: SharedFilter,
        prefs: Arc<RwLock<Preferences>>,
    }

    impl RequestHandler {
        fn resource_request_handler(
            &self, _browser: Option<&mut Browser>, _frame: Option<&mut Frame>,
            _request: Option<&mut Request>, _navigation: i32, _download: i32,
            _initiator: Option<&CefString>, _disable_default: Option<&mut i32>,
        ) -> Option<ResourceRequestHandler> {
            Some(BlockingResourceHandler::new(self.filter.clone(), self.prefs.clone()))
        }

        fn on_before_browse(
            &self, _browser: Option<&mut Browser>, _frame: Option<&mut Frame>,
            request: Option<&mut Request>, _gesture: i32, _redirect: i32,
        ) -> i32 {
            i32::from(request.is_some_and(|request|
                CefString::from(&request.url()).to_string().starts_with("nikbrowse:")))
        }

        fn on_open_urlfrom_tab(
            &self, _browser: Option<&mut Browser>, _frame: Option<&mut Frame>,
            target_url: Option<&CefString>, disposition: WindowOpenDisposition, gesture: i32,
        ) -> i32 {
            let (Some(tab), Some(url)) = (self.tab, target_url) else { return 0 };
            if gesture == 1 && matches!(disposition, WindowOpenDisposition::NEW_FOREGROUND_TAB | WindowOpenDisposition::NEW_BACKGROUND_TAB) {
                return post_open(&self.host, tab, url.to_string(), disposition);
            }
            0
        }

        fn on_render_process_terminated(
            &self, _browser: Option<&mut Browser>, _status: TerminationStatus,
            _error: i32, _message: Option<&CefString>,
        ) {
            if let Some(tab) = self.tab {
                with_host(&self.host, |host| host.on_page_error(tab, "This tab stopped responding. Reload the page to try again.".into()));
            }
        }
    }
}

wrap_task! {
    struct OpenLink {
        host: Weak<RefCell<TabHost>>,
        tab: TabId,
        url: String,
        foreground: bool,
    }

    impl Task {
        fn execute(&self) {
            with_host(&self.host, |host| host.open_link(self.tab, &self.url, self.foreground));
        }
    }
}

fn post_open(
    host: &Weak<RefCell<TabHost>>,
    tab: TabId,
    url: String,
    disposition: WindowOpenDisposition,
) -> i32 {
    if !tabhost::is_web_url(&url) {
        return 1;
    }
    let mut task = OpenLink::new(
        host.clone(),
        tab,
        url,
        disposition != WindowOpenDisposition::NEW_BACKGROUND_TAB,
    );
    post_task(ThreadId::UI, Some(&mut task));
    1
}

wrap_life_span_handler! {
    struct TabPopups {
        tab: Option<TabId>,
        host: Weak<RefCell<TabHost>>,
        filter: SharedFilter,
        prefs: Arc<RwLock<Preferences>>,
        journal: Journal,
        profile: PathBuf,
        private: bool,
    }

    impl LifeSpanHandler {
        fn on_before_popup(
            &self, _browser: Option<&mut Browser>, _frame: Option<&mut Frame>,
            _popup_id: i32, target_url: Option<&CefString>, _frame_name: Option<&CefString>,
            disposition: WindowOpenDisposition, gesture: i32, _features: Option<&PopupFeatures>,
            _window: Option<&mut WindowInfo>, client: Option<&mut Option<Client>>,
            _settings: Option<&mut BrowserSettings>, _extra: Option<&mut Option<DictionaryValue>>,
            _no_javascript_access: Option<&mut i32>,
        ) -> i32 {
            let url = target_url.map(ToString::to_string).unwrap_or_default();
            if gesture != 1 || !(url.is_empty() || url == "about:blank" || tabhost::is_web_url(&url)) {
                return 1;
            }
            if matches!(disposition, WindowOpenDisposition::NEW_FOREGROUND_TAB | WindowOpenDisposition::NEW_BACKGROUND_TAB) {
                if let Some(tab) = self.tab {
                    return post_open(&self.host, tab, url, disposition);
                }
            }
            // A user-initiated window can retain its opener for sign-in flows.
            // Its callbacks must not modify the parent tab's URL or title.
            let Some(client) = client else { return 1 };
            *client = Some(PopupClient::new(
                self.host.clone(), self.filter.clone(), self.prefs.clone(),
                self.journal.clone(), self.profile.clone(), self.private,
            ));
            0
        }
    }
}

wrap_display_handler! {
    struct TabDisplay { tab: TabId, host: Weak<RefCell<TabHost>> }
    impl DisplayHandler {
        fn on_address_change(
            &self, _browser: Option<&mut Browser>, frame: Option<&mut Frame>, url: Option<&CefString>,
        ) {
            if let (Some(frame), Some(url)) = (frame, url) {
                if frame.is_main() == 1 {
                    with_host(&self.host, |host| host.on_tab_url(self.tab, &url.to_string()));
                }
            }
        }

        fn on_title_change(&self, _browser: Option<&mut Browser>, title: Option<&CefString>) {
            if let Some(title) = title {
                with_host(&self.host, |host| host.on_tab_title(self.tab, &title.to_string()));
            }
        }
    }
}

wrap_load_handler! {
    struct TabLoad { tab: TabId, host: Weak<RefCell<TabHost>> }

    impl LoadHandler {
        fn on_loading_state_change(&self, _browser: Option<&mut Browser>, loading: i32, _back: i32, _forward: i32) {
            with_host(&self.host, |host| host.on_loading(self.tab, loading == 1));
        }

        fn on_load_end(&self, _browser: Option<&mut Browser>, frame: Option<&mut Frame>, status: i32) {
            if let Some(frame) = frame.filter(|frame| frame.is_main() == 1 && status > 0) {
                let url = CefString::from(&frame.url()).to_string();
                with_host(&self.host, |host| host.on_page_loaded(self.tab, &url));
            }
        }

        fn on_load_error(
            &self, _browser: Option<&mut Browser>, frame: Option<&mut Frame>, error: Errorcode,
            text: Option<&CefString>, failed_url: Option<&CefString>,
        ) {
            if error == Errorcode::ABORTED || !frame.is_some_and(|frame| frame.is_main() == 1) {
                return;
            }
            let text = text.map(ToString::to_string).unwrap_or_default();
            let message = if text.contains("ERR_PROXY_") || text.contains("ERR_SOCKS_") || text == "ERR_TUNNEL_CONNECTION_FAILED" {
                format!("The proxy could not reach this page ({text}). Check the proxy address and connection.")
            } else if text.contains("ERR_CERT_") || text.contains("ERR_SSL_") {
                format!("A secure connection could not be established ({text}).")
            } else {
                format!("The page could not load ({text}).")
            };
            with_host(&self.host, |host| {
                if let Some(url) = failed_url { host.on_tab_url(self.tab, &url.to_string()); }
                host.on_page_error(self.tab, message);
            });
        }
    }
}

wrap_find_handler! {
    struct TabFind { tab: TabId, host: Weak<RefCell<TabHost>> }
    impl FindHandler {
        fn on_find_result(
            &self, _browser: Option<&mut Browser>, _id: i32, count: i32, _rect: Option<&Rect>,
            active: i32, final_update: i32,
        ) {
            if final_update == 1 {
                with_host(&self.host, |host| host.find_result(self.tab, count, active));
            }
        }
    }
}

#[derive(Clone)]
enum PermissionCallback {
    Media(MediaAccessCallback, u32),
    Site(PermissionPromptCallback),
}

#[derive(Clone)]
pub struct PermissionRequest {
    pub tab: TabId,
    pub cef_id: u64,
    pub origin: String,
    pub description: String,
    callback: PermissionCallback,
}

impl PermissionRequest {
    pub fn answer(&self, allow: bool) {
        match &self.callback {
            PermissionCallback::Media(callback, permissions) if allow => {
                callback.cont(*permissions)
            }
            PermissionCallback::Media(callback, _) => callback.cancel(),
            PermissionCallback::Site(callback) => callback.cont(if allow {
                PermissionRequestResult::ACCEPT
            } else {
                PermissionRequestResult::DENY
            }),
        }
    }
}

wrap_permission_handler! {
    struct TabPermissions { tab: TabId, host: Weak<RefCell<TabHost>> }

    impl PermissionHandler {
        fn on_request_media_access_permission(
            &self, _browser: Option<&mut Browser>, _frame: Option<&mut Frame>,
            origin: Option<&CefString>, requested: u32, callback: Option<&mut MediaAccessCallback>,
        ) -> i32 {
            let Some(callback) = callback else { return 0 };
            let camera = MediaAccessPermissionTypes::DEVICE_VIDEO_CAPTURE.get_raw();
            let mic = MediaAccessPermissionTypes::DEVICE_AUDIO_CAPTURE.get_raw();
            let description = match requested {
                value if value == camera => "use your camera",
                value if value == mic => "use your microphone",
                value if value == (camera | mic) => "use your camera and microphone",
                _ => { callback.cancel(); return 1; }
            };
            submit_permission(&self.host, PermissionRequest {
                tab: self.tab, cef_id: u64::MAX, origin: origin.map(ToString::to_string).unwrap_or_default(),
                description: description.to_owned(), callback: PermissionCallback::Media(callback.clone(), requested),
            });
            1
        }

        fn on_show_permission_prompt(
            &self, _browser: Option<&mut Browser>, id: u64, origin: Option<&CefString>,
            requested: u32, callback: Option<&mut PermissionPromptCallback>,
        ) -> i32 {
            let Some(callback) = callback else { return 0 };
            let description = [
                (PermissionRequestTypes::GEOLOCATION, "see your location"),
                (PermissionRequestTypes::NOTIFICATIONS, "show notifications"),
                (PermissionRequestTypes::CLIPBOARD, "use the clipboard"),
                (PermissionRequestTypes::MULTIPLE_DOWNLOADS, "download multiple files"),
            ].iter().find_map(|(kind, label)| (requested == kind.get_raw()).then_some(*label));
            let Some(description) = description else {
                callback.cont(PermissionRequestResult::DENY);
                return 1;
            };
            submit_permission(&self.host, PermissionRequest {
                tab: self.tab, cef_id: id, origin: origin.map(ToString::to_string).unwrap_or_default(),
                description: description.to_owned(), callback: PermissionCallback::Site(callback.clone()),
            });
            1
        }

        fn on_dismiss_permission_prompt(&self, _browser: Option<&mut Browser>, id: u64, _result: PermissionRequestResult) {
            with_host(&self.host, |host| host.dismiss_permission(self.tab, id));
        }
    }
}

fn submit_permission(host: &Weak<RefCell<TabHost>>, request: PermissionRequest) {
    if tabhost::is_web_url(&request.origin) {
        if let Some(host) = host.upgrade() {
            if let Ok(mut host) = host.try_borrow_mut() {
                host.queue_permission(request);
                return;
            }
        }
    }
    request.answer(false);
}

wrap_download_handler! {
    struct TabDownloads {
        tab: Option<TabId>,
        host: Weak<RefCell<TabHost>>,
        journal: Journal,
        profile: PathBuf,
        private: bool,
    }

    impl DownloadHandler {
        fn can_download(
            &self, _browser: Option<&mut Browser>, url: Option<&CefString>, _method: Option<&CefString>,
        ) -> i32 {
            i32::from(url.is_some_and(|url| {
                let url = url.to_string();
                tabhost::is_web_url(&url) || url.starts_with("blob:") || url.starts_with("data:")
            }))
        }

        fn on_before_download(
            &self, _browser: Option<&mut Browser>, item: Option<&mut DownloadItem>,
            suggested: Option<&CefString>, callback: Option<&mut BeforeDownloadCallback>,
        ) -> i32 {
            let (Some(item), Some(callback)) = (item, callback) else { return 0 };
            let mut download = LiveDownload::from_item(item, self.tab, self.private, None);
            let name = downloads::sanitize_filename(&suggested.map(ToString::to_string).unwrap_or_default());
            let dir = downloads::download_dir(&self.profile);
            let target = self.host.upgrade().and_then(|host|
                host.try_borrow().ok().map(|host| host.download_path(&dir, &name)))
                .unwrap_or_else(|| downloads::unique_path(&dir, &name));
            download.file = target.to_string_lossy().into_owned();
            let path = CefString::from(download.file.as_str());
            if !self.private {
                self.journal.record_download(&download.url, &download.file, download.total, "started");
            }
            with_host(&self.host, |host| host.download_changed(item.id(), download));
            callback.cont(Some(&path), 0);
            1
        }

        fn on_download_updated(
            &self, _browser: Option<&mut Browser>, item: Option<&mut DownloadItem>,
            callback: Option<&mut DownloadItemCallback>,
        ) {
            let Some(item) = item else { return };
            let mut download = LiveDownload::from_item(item, self.tab, self.private, callback.cloned());
            with_host(&self.host, |host| {
                if download.file.is_empty() {
                    download.file = host.download_file(item.id()).unwrap_or_default();
                }
                if !self.private && !download.active() && !download.file.is_empty() {
                    self.journal.record_download(&download.url, &download.file, download.total, download.state);
                }
                host.download_changed(item.id(), download);
            });
        }
    }
}

const OPEN_LINK_TAB: i32 = 26_501;

wrap_context_menu_handler! {
    struct TabContextMenu { tab: TabId, host: Weak<RefCell<TabHost>> }
    impl ContextMenuHandler {
        fn on_before_context_menu(
            &self, _browser: Option<&mut Browser>, _frame: Option<&mut Frame>,
            params: Option<&mut ContextMenuParams>, model: Option<&mut MenuModel>,
        ) {
            let (Some(params), Some(model)) = (params, model) else { return };
            let link = CefString::from(&params.link_url()).to_string();
            if tabhost::is_web_url(&link) {
                model.insert_item_at(0, OPEN_LINK_TAB, Some(&CefString::from("Open link in new tab")));
            }
        }

        fn on_context_menu_command(
            &self, _browser: Option<&mut Browser>, _frame: Option<&mut Frame>,
            params: Option<&mut ContextMenuParams>, command: i32, _flags: EventFlags,
        ) -> i32 {
            if command != OPEN_LINK_TAB { return 0; }
            let Some(params) = params else { return 0 };
            let link = CefString::from(&params.link_url()).to_string();
            post_open(&self.host, self.tab, link, WindowOpenDisposition::NEW_BACKGROUND_TAB)
        }
    }
}

wrap_client! {
    pub struct BrowserClient {
        tab: TabId,
        host: Weak<RefCell<TabHost>>,
        filter: SharedFilter,
        prefs: Arc<RwLock<Preferences>>,
        journal: Journal,
        profile: PathBuf,
        private: bool,
    }

    impl Client {
        fn context_menu_handler(&self) -> Option<ContextMenuHandler> {
            Some(TabContextMenu::new(self.tab, self.host.clone()))
        }
        fn display_handler(&self) -> Option<DisplayHandler> {
            Some(TabDisplay::new(self.tab, self.host.clone()))
        }
        fn find_handler(&self) -> Option<FindHandler> {
            Some(TabFind::new(self.tab, self.host.clone()))
        }
        fn load_handler(&self) -> Option<LoadHandler> {
            Some(TabLoad::new(self.tab, self.host.clone()))
        }
        fn permission_handler(&self) -> Option<PermissionHandler> {
            Some(TabPermissions::new(self.tab, self.host.clone()))
        }
        fn request_handler(&self) -> Option<RequestHandler> {
            Some(TabRequests::new(Some(self.tab), self.host.clone(), self.filter.clone(), self.prefs.clone()))
        }
        fn life_span_handler(&self) -> Option<LifeSpanHandler> {
            Some(TabPopups::new(Some(self.tab), self.host.clone(), self.filter.clone(), self.prefs.clone(),
                self.journal.clone(), self.profile.clone(), self.private))
        }
        fn download_handler(&self) -> Option<DownloadHandler> {
            Some(TabDownloads::new(Some(self.tab), self.host.clone(), self.journal.clone(), self.profile.clone(), self.private))
        }
    }
}

wrap_client! {
    struct PopupClient {
        host: Weak<RefCell<TabHost>>,
        filter: SharedFilter,
        prefs: Arc<RwLock<Preferences>>,
        journal: Journal,
        profile: PathBuf,
        private: bool,
    }

    impl Client {
        fn request_handler(&self) -> Option<RequestHandler> {
            Some(TabRequests::new(None, self.host.clone(), self.filter.clone(), self.prefs.clone()))
        }
        fn life_span_handler(&self) -> Option<LifeSpanHandler> {
            Some(TabPopups::new(None, self.host.clone(), self.filter.clone(), self.prefs.clone(),
                self.journal.clone(), self.profile.clone(), self.private))
        }
        fn download_handler(&self) -> Option<DownloadHandler> {
            Some(TabDownloads::new(None, self.host.clone(), self.journal.clone(), self.profile.clone(), self.private))
        }
    }
}

wrap_request_handler! {
    struct DeckRequests;
    impl RequestHandler {
        fn on_before_browse(
            &self, _browser: Option<&mut Browser>, frame: Option<&mut Frame>,
            request: Option<&mut Request>, _gesture: i32, _redirect: i32,
        ) -> i32 {
            let trusted = frame.is_some_and(|frame| frame.is_main() == 1)
                && request.is_some_and(|request| CefString::from(&request.url()).to_string() == deck::URL);
            i32::from(!trusted)
        }
    }
}

wrap_drag_handler! {
    struct DeckDrag { host: Weak<RefCell<TabHost>> }
    impl DragHandler {
        fn on_draggable_regions_changed(
            &self, browser: Option<&mut Browser>, frame: Option<&mut Frame>,
            regions: Option<&[DraggableRegion]>,
        ) {
            let (Some(browser), Some(frame)) = (browser, frame) else { return };
            if deck::is_deck_frame(frame) {
                with_host(&self.host, |host| {
                    if host.owns_deck(browser) { host.set_draggable_regions(regions); }
                });
            }
        }
    }
}

wrap_client! {
    pub struct DeckClient { host: Weak<RefCell<TabHost>>, journal: Journal, profile: PathBuf }
    impl Client {
        fn request_handler(&self) -> Option<RequestHandler> { Some(DeckRequests::new()) }
        fn drag_handler(&self) -> Option<DragHandler> { Some(DeckDrag::new(self.host.clone())) }
        fn download_handler(&self) -> Option<DownloadHandler> {
            Some(TabDownloads::new(None, self.host.clone(), self.journal.clone(), self.profile.clone(), false))
        }

        fn on_process_message_received(
            &self, browser: Option<&mut Browser>, frame: Option<&mut Frame>,
            source: ProcessId, message: Option<&mut ProcessMessage>,
        ) -> i32 {
            let (Some(browser), Some(frame), Some(message), Some(host)) =
                (browser, frame, message, self.host.upgrade()) else { return 0 };
            if source != ProcessId::RENDERER || !deck::is_deck_frame(frame)
                || CefString::from(&message.name()).to_string() != ipc::MSG_INVOKE {
                return 0;
            }
            let Ok(mut host) = host.try_borrow_mut() else { return 0 };
            if !host.owns_deck(browser) { return 0; }
            let Some(args) = message.argument_list() else { return 0 };
            let id = args.int(0);
            let name = CefString::from(&args.string(1)).to_string();
            let payload = CefString::from(&args.string(2)).to_string();
            let (ok, reply_body) = match host.handle_ipc(&name, &payload) {
                Ok(data) => (1, data),
                Err(error) => (0, serde_json::json!({"error": error}).to_string()),
            };
            drop(host);
            if let Some(mut reply) = process_message_create(Some(&CefString::from(ipc::MSG_REPLY))) {
                if let Some(fields) = reply.argument_list() {
                    fields.set_size(3);
                    fields.set_int(0, id);
                    fields.set_bool(1, ok);
                    fields.set_string(2, Some(&CefString::from(reply_body.as_str())));
                }
                frame.send_process_message(ProcessId::RENDERER, Some(&mut reply));
            }
            1
        }
    }
}
