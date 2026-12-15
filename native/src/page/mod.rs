//! What the add-on runs in every page before the page's own scripts.

use crate::engine::{self, BrowserId, BrowserOptions, Error};
use base64::engine::general_purpose::STANDARD;
use base64::Engine as _;
use crate::event::{push_event, EventKind, Level};
use serde::Deserialize;
use serde_json::{json, Value};
use std::fs;
use std::path::PathBuf;
use std::time::UNIX_EPOCH;
use wry::{NewWindowResponse, WebViewBuilder};

/// Forwards the console and the cursor the page shows, which no webview reports for pages drawn off-screen.
pub const INIT_SCRIPT: &str = include_str!("init.js");

const DROP_SCRIPT: &str = include_str!("drop.js");

#[derive(Debug, Deserialize, PartialEq)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum Message {
    Console { level: Level, text: String },
    Cursor { cursor: String },
}

pub fn configure<'a>(builder: WebViewBuilder<'a>, browser: BrowserId, options: &BrowserOptions) -> WebViewBuilder<'a> {
    builder
        .with_transparent(true)
        .with_incognito(options.incognito)
        .with_hotkeys_zoom(false)
        .with_initialization_script(INIT_SCRIPT)
        .with_ipc_handler(move |request| dispatch(browser, request.body()))
        .with_new_window_req_handler(|_, _| NewWindowResponse::Deny)
}

/// Hands a message of a page to the game.
pub fn dispatch(browser: BrowserId, body: &str) {
    match serde_json::from_str(body) {
        Ok(Message::Console { level, text }) => push_event(browser, EventKind::Console, level as i32, text, ""),
        Ok(Message::Cursor { cursor }) => push_event(browser, EventKind::Cursor, 0, cursor, ""),
        Err(_) => {}
    }
}

pub fn drop_script(x: f64, y: f64, files: &[PathBuf]) -> engine::Result<String> {
    let files = files.iter().map(|path| {
        let failed = |source| Error::Path { path: path.clone(), source };
        let data = fs::read(path).map_err(failed)?;
        let modified = fs::metadata(path).and_then(|metadata| metadata.modified()).map_err(failed)?;
        Ok(json!({
            "name": path.file_name().map(|name| name.to_string_lossy()).unwrap_or_default(),
            "data": STANDARD.encode(data),
            "lastModified": modified.duration_since(UNIX_EPOCH).unwrap_or_default().as_millis() as u64,
        }))
    }).collect::<engine::Result<Vec<Value>>>()?;
    Ok(format!("({DROP_SCRIPT})({x}, {y}, {})", Value::from(files)))
}
