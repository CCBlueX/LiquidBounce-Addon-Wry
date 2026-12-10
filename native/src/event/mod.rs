mod logger;

use crate::engine::BrowserId;
pub use logger::install as install_logger;
use serde::Deserialize;
use std::sync::Mutex;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Deserialize)]
#[serde(rename_all = "lowercase")]
#[repr(i32)]
pub enum Level {
    Debug = 0,
    #[serde(alias = "log")]
    Info = 1,
    Warn = 2,
    Error = 3,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(i32)]
pub enum EventKind {
    /// `code` is the [Level].
    Log = 0,
    /// `text` is the URL.
    Loading = 1,
    /// `code` is the HTTP status, `text` the URL.
    Loaded = 2,
    /// `code` is the error code, `text` the URL, `detail` the description.
    Failed = 3,
    /// `text` is the new URL.
    Url = 4,
    /// A message of the page's console, `code` the level as for [EventKind::Log].
    Console = 5,
    /// `text` is the CSS cursor the page shows.
    Cursor = 6,
    /// A GPU buffer handed out before is gone, `value` is its id.
    BufferGone = 7,
}

#[derive(Debug)]
pub struct Event {
    pub browser: BrowserId,
    pub kind: EventKind,
    pub code: i32,
    pub value: i64,
    pub text: String,
    pub detail: String,
}

static EVENTS: Mutex<Vec<Event>> = Mutex::new(Vec::new());

pub fn push_event(browser: BrowserId, kind: EventKind, code: i32, text: impl Into<String>, detail: impl Into<String>) {
    push(Event { browser, kind, code, value: 0, text: text.into(), detail: detail.into() });
}

pub fn push(event: Event) {
    EVENTS.lock().unwrap().push(event);
}

pub fn take_events() -> Vec<Event> {
    std::mem::take(&mut *EVENTS.lock().unwrap())
}

