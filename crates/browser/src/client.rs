//! Per-tab CEF client: request filtering (M2), history (M9) and downloads
//! (M8) handlers. One client per tab, so records carry the right tab.
//!
//! Thread confinement: display/download callbacks run on CEF's UI thread
//! (where `TabHost` lives), request-filtering callbacks on the IO thread
//! (only touches the shared engine + atomic counter, never the TabHost).

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Weak;

use cef::*;
use tabs::TabId;

use crate::blocking::{self, SharedFilter};
use crate::downloads;
use crate::ipc;
use crate::journal::Journal;
use crate::tabhost::TabHost;

// ------------------------------------------------------------ blocking -----

wrap_request_handler! {
    struct TabRequestHandler {
        filter: SharedFilter,
    }

    impl RequestHandler {
        fn resource_request_handler(
            &self,
            _browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            _request: Option<&mut Request>,
            _is_navigation: ::std::os::raw::c_int,
            _is_download: ::std::os::raw::c_int,
            _request_initiator: Option<&CefString>,
            _disable_default_handling: Option<&mut ::std::os::raw::c_int>,
        ) -> Option<ResourceRequestHandler> {
            Some(BlockingResourceHandler::new(self.filter.clone()))
        }
    }
}

wrap_resource_request_handler! {
    struct BlockingResourceHandler {
        filter: SharedFilter,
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
            // The frame's URL is the source for first/third-party matching;
            // on the very first main-frame load it is still empty, so fall
            // back to the browser's main frame, then to the request itself.
            let source = frame
                .map(|f| CefString::from(&f.url()).to_string())
                .filter(|u| !u.is_empty())
                .or_else(|| {
                    browser
                        .and_then(|b| b.main_frame())
                        .map(|f| CefString::from(&f.url()).to_string())
                })
                .filter(|u| !u.is_empty())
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

// ------------------------------------------------------------- history -----

wrap_display_handler! {
    struct TabDisplayHandler {
        tab: TabId,
        host: Weak<RefCell<TabHost>>,
        journal: Journal,
    }

    impl DisplayHandler {
        fn on_address_change(
            &self,
            _browser: Option<&mut Browser>,
            frame: Option<&mut Frame>,
            url: Option<&CefString>,
        ) {
            if frame.as_ref().map(|f| f.is_main()).unwrap_or(0) != 1 {
                return;
            }
            let url = url.map(|u| u.to_string()).unwrap_or_default();
            if let Some(host) = self.host.upgrade() {
                host.borrow_mut().on_tab_url(self.tab, &url);
            }
        }

        fn on_title_change(&self, browser: Option<&mut Browser>, title: Option<&CefString>) {
            let title = title.map(|t| t.to_string()).unwrap_or_default();
            let url = browser
                .and_then(|b| b.main_frame())
                .map(|f| CefString::from(&f.url()).to_string())
                .unwrap_or_default();
            // History = web pages only; the Deck (file://), data: URLs and
            // chrome:// pages are chrome, not history.
            if (url.starts_with("http://") || url.starts_with("https://")) && !title.is_empty() {
                self.journal.record_history(&url, &title);
            }
            if let Some(host) = self.host.upgrade() {
                host.borrow_mut().on_tab_metadata(self.tab, &url, &title);
            }
        }
    }
}

// ------------------------------------------------------------ downloads ----

wrap_download_handler! {
    struct TabDownloadHandler {
        tab: TabId,
        host: Weak<RefCell<TabHost>>,
        journal: Journal,
        profile_dir: PathBuf,
    }

    impl DownloadHandler {
        fn on_before_download(
            &self,
            _browser: Option<&mut Browser>,
            download_item: Option<&mut DownloadItem>,
            suggested_name: Option<&CefString>,
            callback: Option<&mut BeforeDownloadCallback>,
        ) -> ::std::os::raw::c_int {
            let (Some(item), Some(callback)) = (download_item, callback) else {
                return 0;
            };
            let url = CefString::from(&item.url()).to_string();
            let name = downloads::sanitize_filename(
                &suggested_name.map(|s| s.to_string()).unwrap_or_default(),
            );
            let dir = downloads::download_dir(&self.profile_dir);
            let target = downloads::unique_path(&dir, &name);
            let target_str = target.to_string_lossy().into_owned();
            // show_dialog = 0: accept immediately at the resolved path.
            callback.cont(Some(&CefString::from(target_str.as_str())), 0);
            self.journal
                .record_download(&url, &target_str, item.total_bytes(), "started");
            if let Some(host) = self.host.upgrade() {
                host.borrow_mut().set_downloading(self.tab, true);
            }
            eprintln!("[nikbrowse] downloading {url} -> {target_str}");
            1
        }

        fn on_download_updated(
            &self,
            _browser: Option<&mut Browser>,
            download_item: Option<&mut DownloadItem>,
            _callback: Option<&mut DownloadItemCallback>,
        ) {
            let Some(item) = download_item else { return };
            let state = if item.is_complete() == 1 {
                Some("complete")
            } else if item.is_canceled() == 1 {
                Some("cancelled")
            } else if item.is_interrupted() == 1 {
                Some("interrupted")
            } else {
                None // progress tick: not journaled
            };
            let Some(state) = state else { return };
            let url = CefString::from(&item.url()).to_string();
            let file = CefString::from(&item.full_path()).to_string();
            self.journal
                .record_download(&url, &file, item.total_bytes(), state);
            if let Some(host) = self.host.upgrade() {
                host.borrow_mut().set_downloading(self.tab, false);
            }
            eprintln!("[nikbrowse] download {state}: {file}");
        }
    }
}

// -------------------------------------------------------------- client -----

wrap_client! {
    pub struct BrowserClient {
        tab: TabId,
        host: Weak<RefCell<TabHost>>,
        filter: SharedFilter,
        journal: Journal,
        profile_dir: PathBuf,
    }

    impl Client {
        fn display_handler(&self) -> Option<DisplayHandler> {
            Some(TabDisplayHandler::new(
                self.tab,
                self.host.clone(),
                self.journal.clone(),
            ))
        }

        fn request_handler(&self) -> Option<RequestHandler> {
            Some(TabRequestHandler::new(self.filter.clone()))
        }

        fn download_handler(&self) -> Option<DownloadHandler> {
            Some(TabDownloadHandler::new(
                self.tab,
                self.host.clone(),
                self.journal.clone(),
                self.profile_dir.clone(),
            ))
        }

        // Deck bridge, browser side (UI thread): `nb.invoke` from the
        // renderer → TabHost → `nb.reply` back to the calling frame.
        fn on_process_message_received(
            &self,
            _browser: Option<&mut Browser>,
            frame: Option<&mut Frame>,
            source_process: ProcessId,
            message: Option<&mut ProcessMessage>,
        ) -> ::std::os::raw::c_int {
            if source_process != ProcessId::RENDERER {
                return 0;
            }
            let Some(message) = message else { return 0 };
            if CefString::from(&message.name()).to_string() != ipc::MSG_INVOKE {
                return 0;
            }
            let Some(list) = message.argument_list() else { return 0 };
            let id = list.int(0);
            let cmd = CefString::from(&list.string(1)).to_string();
            let args = CefString::from(&list.string(2)).to_string();

            let (ok, body) = match self.host.upgrade() {
                Some(host) => match host.borrow_mut().handle_ipc(&cmd, &args) {
                    Ok(json) => (1, json),
                    Err(e) => (0, ipc::error_json(&e)),
                },
                None => (0, ipc::error_json("shell is shutting down")),
            };

            let reply_name = CefString::from(ipc::MSG_REPLY);
            if let (Some(frame), Some(mut reply)) =
                (frame, process_message_create(Some(&reply_name)))
            {
                if let Some(list) = reply.argument_list() {
                    list.set_size(3);
                    list.set_int(0, id);
                    list.set_bool(1, ok);
                    list.set_string(2, Some(&CefString::from(body.as_str())));
                }
                frame.send_process_message(ProcessId::RENDERER, Some(&mut reply));
            }
            1
        }
    }
}
