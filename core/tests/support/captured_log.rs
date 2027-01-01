//! The Log lines the code under test wrote, for a test to read.

use std::cell::RefCell;
use std::sync::Once;

thread_local! {
    static LINES: RefCell<Vec<(log::Level, String)>> = const { RefCell::new(Vec::new()) };
}

struct Capture;

impl log::Log for Capture {
    fn enabled(&self, _: &log::Metadata) -> bool {
        true
    }

    fn log(&self, record: &log::Record) {
        let line = record.args().to_string();
        LINES.with(|lines| lines.borrow_mut().push((record.level(), line)));
    }

    fn flush(&self) {}
}

/// Starts capturing this thread's Log lines, at any Log Level, forgetting
/// earlier ones.
pub fn start() {
    static INSTALL: Once = Once::new();
    INSTALL.call_once(|| {
        log::set_logger(&Capture).unwrap();
        log::set_max_level(log::LevelFilter::Trace);
    });
    LINES.with(|lines| lines.borrow_mut().clear());
}

/// The Log lines this thread wrote since [`start`], with their Log Levels.
pub fn lines() -> Vec<(log::Level, String)> {
    LINES.with(|lines| lines.borrow().clone())
}

/// Those of [`lines`] that start with one of `beginnings`.
pub fn lines_starting(beginnings: &[&str]) -> Vec<(log::Level, String)> {
    let mut lines = lines();
    lines.retain(|(_, line)| beginnings.iter().any(|start| line.starts_with(start)));
    lines
}
