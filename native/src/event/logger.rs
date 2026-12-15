use super::{push, Event, EventKind, Level};
use log::{set_logger, set_max_level, LevelFilter, Log, Metadata, Record};

struct Queue;

impl Log for Queue {
    fn enabled(&self, metadata: &Metadata) -> bool {
        metadata.target().starts_with(env!("CARGO_CRATE_NAME"))
    }

    fn log(&self, record: &Record) {
        if !self.enabled(record.metadata()) {
            return;
        }
        let level = match record.level() {
            log::Level::Error => Level::Error,
            log::Level::Warn => Level::Warn,
            log::Level::Info => Level::Info,
            log::Level::Debug | log::Level::Trace => Level::Debug,
        };
        push(Event { browser: 0, kind: EventKind::Log, code: level as i32, value: 0, text: record.args().to_string(),
            detail: String::new() });
    }

    fn flush(&self) {}
}

pub fn install() {
    if set_logger(&Queue).is_ok() {
        set_max_level(LevelFilter::Debug);
    }
}
