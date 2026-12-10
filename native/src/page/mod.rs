//! What the add-on runs in every page before the page's own scripts.

use crate::engine::BrowserId;
use crate::event::{push_event, EventKind};

/// Forwards the console and the cursor the page shows, which no webview reports for pages drawn off-screen.
pub const INIT_SCRIPT: &str = include_str!("init.js");

pub enum Message {
    Console { level: i32, text: String },
    Cursor(String),
}

/// Reads a message [INIT_SCRIPT] posted.
pub fn parse(body: &str) -> Option<Message> {
    let value: serde_json::Value = serde_json::from_str(body).ok()?;
    match value.get("t")?.as_str()? {
        "console" => {
            let level = match value.get("l")?.as_str()? {
                "debug" => 0,
                "warn" => 2,
                "error" => 3,
                _ => 1,
            };
            Some(Message::Console { level, text: value.get("m")?.as_str()?.to_owned() })
        }
        "cursor" => Some(Message::Cursor(value.get("c")?.as_str()?.to_owned())),
        _ => None,
    }
}

/// Hands a message of a page to the game.
pub fn dispatch(browser: BrowserId, body: &str) {
    match parse(body) {
        Some(Message::Console { level, text }) => push_event(browser, EventKind::Console, level, text, ""),
        Some(Message::Cursor(cursor)) => push_event(browser, EventKind::Cursor, 0, cursor, ""),
        None => {}
    }
}
