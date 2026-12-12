//! Capture log lines in tests.
//!
//! [`capture`] installs a process-wide logger the first time it's called and
//! starts recording the current thread's lines. Each test only sees its own
//! thread's lines, so tests running in parallel never mix.

use std::cell::RefCell;
use std::sync::Once;

use log::{Level, LevelFilter, Log, Metadata, Record};

thread_local! {
    /// `None` while this thread isn't capturing.
    static LINES: RefCell<Option<Vec<(Level, String)>>> = const { RefCell::new(None) };
}

struct CaptureLogger;

impl Log for CaptureLogger {
    fn enabled(&self, _: &Metadata) -> bool {
        true
    }

    fn log(&self, record: &Record) {
        // Ignore lines logged while the thread is being torn down.
        let _ = LINES.try_with(|lines| {
            if let Some(lines) = lines.borrow_mut().as_mut() {
                lines.push((record.level(), record.args().to_string()));
            }
        });
    }

    fn flush(&self) {}
}

static LOGGER: CaptureLogger = CaptureLogger;
static INSTALL: Once = Once::new();

/// Start capturing this thread's log lines, from every level.
///
/// Panics if another logger was installed in this process first.
pub fn capture() -> Capture {
    INSTALL.call_once(|| {
        log::set_logger(&LOGGER).expect("another logger is already installed");
        log::set_max_level(LevelFilter::Trace);
    });
    LINES.with(|lines| *lines.borrow_mut() = Some(Vec::new()));
    Capture {
        _not_send: std::marker::PhantomData,
    }
}

/// This thread's captured lines. Dropping it stops capturing.
pub struct Capture {
    // Capturing is per thread: keep the guard on the thread that made it.
    _not_send: std::marker::PhantomData<*const ()>,
}

impl Capture {
    /// The lines captured since [`capture`], in order, with their level.
    pub fn records(&self) -> Vec<(Level, String)> {
        LINES.with(|lines| lines.borrow().clone().unwrap_or_default())
    }

    /// Whether a line at exactly `level` contains `needle`.
    pub fn contains(&self, level: Level, needle: &str) -> bool {
        LINES.with(|lines| {
            lines
                .borrow()
                .iter()
                .flatten()
                .any(|(l, msg)| *l == level && msg.contains(needle))
        })
    }
}

impl Drop for Capture {
    fn drop(&mut self) {
        let _ = LINES.try_with(|lines| *lines.borrow_mut() = None);
    }
}
