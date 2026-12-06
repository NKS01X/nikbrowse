//! Embedded browser chrome, served from an isolated CEF scheme.

use cef::wrapper::byte_read_handler::{ByteReadHandler, ByteStream};
use cef::wrapper::stream_resource_handler::StreamResourceHandler;
use cef::*;
use std::sync::{Arc, Mutex};

const SCHEME: &str = "nikbrowse";
const HOST: &str = "deck";
const ORIGIN: &str = "nikbrowse://deck";
pub const URL: &str = "nikbrowse://deck/index.html";
pub const HOME: &str = "nimrod://home";

pub fn is_route(url: &str) -> bool {
    matches!(
        url,
        HOME | "nimrod://board"
            | "nimrod://library"
            | "nimrod://timeline"
            | "nimrod://downloads"
            | "nimrod://settings"
            | "nimrod://about"
    )
}

pub fn is_deck_frame(frame: &Frame) -> bool {
    frame.is_main() == 1 && CefString::from(&frame.url()).to_string() == URL
}

pub fn register_scheme(registrar: &SchemeRegistrar) {
    let options = SchemeOptions::STANDARD.get_raw()
        | SchemeOptions::SECURE.get_raw()
        | SchemeOptions::CORS_ENABLED.get_raw()
        | SchemeOptions::DISPLAY_ISOLATED.get_raw();
    assert_eq!(
        registrar.add_custom_scheme(Some(&CefString::from(SCHEME)), options as i32),
        1
    );
}

pub fn register_factory() {
    let mut factory = DeckFactory::new();
    assert_eq!(
        register_scheme_handler_factory(
            Some(&CefString::from(SCHEME)),
            Some(&CefString::from(HOST)),
            Some(&mut factory),
        ),
        1,
    );
}

fn asset(path: &str) -> Option<(&'static str, &'static [u8])> {
    macro_rules! asset {
        ($mime:literal, $name:literal) => {
            Some(($mime, include_bytes!(concat!("../../../frontend/", $name))))
        };
    }
    match path {
        "/index.html" => asset!("text/html", "index.html"),
        "/css/styles.css" => asset!("text/css", "css/styles.css"),
        "/js/seed.js" => asset!("text/javascript", "js/seed.js"),
        "/js/store.js" => asset!("text/javascript", "js/store.js"),
        "/js/pages.js" => asset!("text/javascript", "js/pages.js"),
        "/js/palette.js" => asset!("text/javascript", "js/palette.js"),
        "/js/native.js" => asset!("text/javascript", "js/native.js"),
        "/js/app.js" => asset!("text/javascript", "js/app.js"),
        "/assets/coast.webp" => asset!("image/webp", "assets/coast.webp"),
        "/assets/fonts/atkinson-next.ttf" => asset!("font/ttf", "assets/fonts/atkinson-next.ttf"),
        "/assets/fonts/chakra-semibold.ttf" => {
            asset!("font/ttf", "assets/fonts/chakra-semibold.ttf")
        }
        _ => None,
    }
}

wrap_scheme_handler_factory! {
    struct DeckFactory;

    impl SchemeHandlerFactory {
        fn create(
            &self,
            _browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            _scheme_name: Option<&CefString>,
            request: Option<&mut Request>,
        ) -> Option<ResourceHandler> {
            let request = request?;
            if CefString::from(&request.method()).to_string() != "GET" {
                return None;
            }
            let url = CefString::from(&request.url()).to_string();
            let (mime, bytes) = asset(url.strip_prefix(ORIGIN)?)?;
            let mut reader = ByteReadHandler::new(Arc::new(Mutex::new(ByteStream::new(bytes.to_vec()))));
            let stream = stream_reader_create_for_handler(Some(&mut reader))?;
            let mut headers = CefStringMultimap::new();
            headers.append(
                "Content-Security-Policy",
                concat!(
                    "default-src 'none'; script-src 'self'; style-src 'self' 'unsafe-inline'; ",
                    "img-src 'self' data:; font-src 'self'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'"
                ),
            );
            Some(StreamResourceHandler::new(200, "OK".to_string(), mime.to_string(), Some(headers), Some(stream)))
        }
    }
}
