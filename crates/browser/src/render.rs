//! Deck bridge, renderer-process side (the IPC keystone, M-followup).
//!
//! When a frame belongs to the bundled Deck frontend (its URL starts with
//! the frontend dir's `file://` prefix), `on_context_created` injects:
//!
//! - `__nikbrowseSend(cmd, argsJson, id)` — a native V8 function that ships
//!   the call to the browser process as an `nb.invoke` process message, and
//! - a small JS bootstrap that builds the ergonomic `window.nikbrowse`
//!   Promise API on top of it.
//!
//! Replies (`nb.reply`) arrive via `on_process_message_received` and are
//! dispatched back into JS by `eval`ing
//! `window.__nikbrowseReply(id, ok, <payload-json>)`. The payload is JSON we
//! built ourselves in the browser process, so embedding it unquoted is both
//! safe and gives JSON parsing for free.
//!
//! Everything here runs in the renderer process; web pages (non-Deck frames)
//! never see the bridge.

use std::os::raw::c_int;

use cef::*;

use crate::ipc;

/// Name of the raw native function the bootstrap wraps.
const SEND_FN: &str = "__nikbrowseSend";

/// JS bootstrap evaluated in the Deck's context right after `__nikbrowseSend`
/// is installed. Defines `window.nikbrowse.invoke(cmd, args) -> Promise` and
/// the `__nikbrowseReply` sink used for replies.
const BOOTSTRAP_JS: &str = r#"
(function () {
  if (window.nikbrowse) return;
  var pending = {}, nextId = 1, eventSubs = [];
  window.__nikbrowseReply = function (id, ok, payload) {
    var cb = pending[id];
    if (!cb) return;
    delete pending[id];
    if (ok) cb.resolve(payload);
    else cb.reject(new Error((payload && payload.error) || "native error"));
  };
  window.__nikbrowseEvent = function (name, payload) {
    for (var i = 0; i < eventSubs.length; i++) {
      try { eventSubs[i](name, payload); } catch (e) {}
    }
  };
  window.nikbrowse = {
    available: true,
    invoke: function (cmd, args) {
      return new Promise(function (resolve, reject) {
        var id = nextId++;
        pending[id] = { resolve: resolve, reject: reject };
        try {
          __nikbrowseSend(String(cmd), JSON.stringify(args || {}), id);
        } catch (e) {
          delete pending[id];
          reject(e);
        }
      });
    },
    onEvent: function (f) { eventSubs.push(f); }
  };
  window.dispatchEvent(new Event("nikbrowse-ready"));
})();
"#;

wrap_v8_handler! {
    struct SendHandler;

    impl V8Handler {
        // __nikbrowseSend(cmd: string, argsJson: string, id: int) → sends an
        // nb.invoke process message to the browser process. Runs on the
        // renderer's main thread; the V8 context is current here.
        fn execute(
            &self,
            _name: Option<&CefString>,
            _object: Option<&mut V8Value>,
            arguments: Option<&[Option<V8Value>]>,
            _retval: Option<&mut Option<V8Value>>,
            _exception: Option<&mut CefString>,
        ) -> c_int {
            let Some(arguments) = arguments else { return 0 };
            if arguments.len() < 3 {
                return 0;
            }
            let Some(cmd) = arguments[0]
                .as_ref()
                .filter(|v| v.is_string() == 1)
                .map(|v| CefString::from(&v.string_value()).to_string())
            else {
                return 0;
            };
            let args = arguments[1]
                .as_ref()
                .filter(|v| v.is_string() == 1)
                .map(|v| CefString::from(&v.string_value()).to_string())
                .unwrap_or_else(|| "{}".to_string());
            let id = arguments[2]
                .as_ref()
                .map(|v| v.int_value())
                .unwrap_or(0);

            let Some(context) = v8_context_get_current_context() else { return 0 };
            let Some(frame) = context.frame() else { return 0 };
            let Some(mut msg) = process_message_create(Some(&CefString::from(ipc::MSG_INVOKE)))
            else {
                return 0;
            };
            if let Some(list) = msg.argument_list() {
                list.set_size(3);
                list.set_int(0, id);
                list.set_string(1, Some(&CefString::from(cmd.as_str())));
                list.set_string(2, Some(&CefString::from(args.as_str())));
            }
            frame.send_process_message(ProcessId::BROWSER, Some(&mut msg));
            1
        }
    }
}

wrap_render_process_handler! {
    pub struct DeckRenderHandler;

    impl RenderProcessHandler {
        fn on_context_created(
            &self,
            _browser: Option<&mut Browser>,
            frame: Option<&mut Frame>,
            context: Option<&mut V8Context>,
        ) {
            let (Some(frame), Some(context)) = (frame, context) else { return };
            if frame.is_main() != 1 {
                return;
            }
            // Gate: only the bundled Deck gets the bridge — never web pages.
            // The prefix matches what `default_frontend_url` loaded (same
            // binary, same search logic; assumes paths without characters
            // that CEF would percent-encode).
            let url = CefString::from(&frame.url()).to_string();
            let Some(prefix) = crate::frontend_url_prefix() else { return };
            if !url.starts_with(&prefix) {
                return;
            }

            let Some(mut global) = context.global() else { return };
            let name = CefString::from(SEND_FN);
            let mut handler = SendHandler::new();
            let Some(mut func) = v8_value_create_function(Some(&name), Some(&mut handler))
            else {
                return;
            };
            global.set_value_bykey(Some(&name), Some(&mut func), V8Propertyattribute::default());
            context.eval(Some(&CefString::from(BOOTSTRAP_JS)), None, 0, None, None);
        }

        fn on_process_message_received(
            &self,
            _browser: Option<&mut Browser>,
            frame: Option<&mut Frame>,
            source_process: ProcessId,
            message: Option<&mut ProcessMessage>,
        ) -> c_int {
            if source_process != ProcessId::BROWSER {
                return 0;
            }
            let Some(message) = message else { return 0 };
            let name = CefString::from(&message.name()).to_string();
            let Some(list) = message.argument_list() else { return 0 };

            // Payloads are JSON built by the browser process: embed raw so
            // the eval'd expression parses them natively.
            let code = if name == ipc::MSG_REPLY {
                let id = list.int(0);
                let ok = list.bool(1) == 1;
                let payload = CefString::from(&list.string(2)).to_string();
                format!(
                    "window.__nikbrowseReply && window.__nikbrowseReply({id},{ok},{payload})"
                )
            } else if name == ipc::MSG_EVENT {
                let event = CefString::from(&list.string(0)).to_string();
                let payload = CefString::from(&list.string(1)).to_string();
                format!(
                    "window.__nikbrowseEvent && window.__nikbrowseEvent(\"{event}\",{payload})"
                )
            } else {
                return 0;
            };

            let Some(frame) = frame else { return 0 };
            let Some(context) = frame.v8_context() else { return 0 };
            context.enter();
            context.eval(Some(&CefString::from(code.as_str())), None, 0, None, None);
            context.exit();
            1
        }
    }
}
