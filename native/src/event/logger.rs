use super::{push, Event, EventKind};
use log::{set_logger, set_max_level, Level, LevelFilter, Log, Metadata, Record};

struct Queue;

impl Log for Queue {
    fn enabled(&self, metadata: &Metadata) -> bool {
        metadata.target().starts_with(env!("CARGO_CRATE_NAME"))
    }

    fn log(&self, record: &Record) {
        if !self.enabled(record.metadata()) {
            return;
        }
        let code = match record.level() {
            Level::Error => 3,
            Level::Warn => 2,
            Level::Info => 1,
            Level::Debug | Level::Trace => 0,
        };
        push(Event { browser: 0, kind: EventKind::Log, code, value: 0, text: record.args().to_string(),
            detail: String::new() });
    }

    fn flush(&self) {}
}

pub fn install() {
    if set_logger(&Queue).is_ok() {
        set_max_level(LevelFilter::Debug);
    }
}
