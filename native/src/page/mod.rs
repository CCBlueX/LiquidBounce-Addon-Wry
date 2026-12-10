//! What the add-on runs in every page before the page's own scripts.

use crate::engine::{BrowserId, BrowserOptions};
use crate::event::{push_event, EventKind, Level};
use serde::Deserialize;
use wry::{NewWindowResponse, WebViewBuilder};

/// Forwards the console and the cursor the page shows, which no webview reports for pages drawn off-screen.
pub const INIT_SCRIPT: &str = include_str!("init.js");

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
