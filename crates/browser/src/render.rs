//! Renderer-side Promise bridge for the dedicated Deck document.

use std::os::raw::c_int;

use cef::*;

use crate::{deck, ipc};

/// Name of the raw native function the bootstrap wraps.
const SEND_FN: &str = "__nikbrowseSend";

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
            if !deck::is_deck_frame(&frame) { return 0; }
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
            if !deck::is_deck_frame(frame) {
                return;
            }

            let Some(global) = context.global() else { return };
            let name = CefString::from(SEND_FN);
            let mut handler = SendHandler::new();
            let Some(mut func) = v8_value_create_function(Some(&name), Some(&mut handler))
            else {
                return;
            };
            global.set_value_bykey(Some(&name), Some(&mut func), V8Propertyattribute::default());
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

            let (callback_name, values) = if name == ipc::MSG_REPLY {
                ("__nikbrowseReply", vec![
                    v8_value_create_int(list.int(0)),
                    v8_value_create_bool(list.bool(1)),
                    v8_value_create_string(Some(&CefString::from(&list.string(2)))),
                ])
            } else if name == ipc::MSG_EVENT {
                ("__nikbrowseEvent", vec![
                    v8_value_create_string(Some(&CefString::from(&list.string(0)))),
                    v8_value_create_string(Some(&CefString::from(&list.string(1)))),
                ])
            } else {
                return 0;
            };
            let Some(frame) = frame else { return 0 };
            if !deck::is_deck_frame(frame) { return 0; }
            let Some(mut context) = frame.v8_context() else { return 0 };
            context.enter();
            if let Some(mut global) = context.global() {
                if let Some(callback) = global.value_bykey(Some(&CefString::from(callback_name))) {
                    callback.execute_function_with_context(Some(&mut context), Some(&mut global), Some(&values));
                }
            }
            context.exit();
            1
        }
    }
}
