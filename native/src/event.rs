use crate::engine::BrowserId;
use std::sync::Mutex;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(i32)]
pub enum EventKind {
    /// `code` is the level: 0 debug, 1 info, 2 warning, 3 error.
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

pub fn log(level: i32, message: impl Into<String>) {
    push_event(0, EventKind::Log, level, message, "");
}

pub fn info(message: impl Into<String>) {
    log(1, message);
}

pub fn warn(message: impl Into<String>) {
    log(2, message);
}
