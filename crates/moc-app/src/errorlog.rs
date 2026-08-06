//! Captures error-level log records for the debug console's `error` and
//! `copyerrorlog` commands.
//!
//! A release build launched from a shortcut has no visible terminal, so a
//! `log::error!` call — a save that failed to write, a window that failed to
//! open — would otherwise vanish with nothing to show for it. This wraps the
//! normal logger rather than replacing it: every record still reaches the
//! terminal exactly as it always has, and errors are additionally kept here
//! for the console to show or copy.

use std::sync::Mutex;

use log::{Log, Metadata, Record};

/// How many error lines to keep. Bounded so a runaway error loop cannot grow
/// this without limit; a debugging aid only needs the newest errors, not a
/// save's worth of history.
const CAPACITY: usize = 200;

static ERRORS: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// Wraps another logger, capturing everything at [`log::Level::Error`]
/// before forwarding the record on unchanged.
pub struct CapturingLogger {
    inner: Box<dyn Log>,
}

impl CapturingLogger {
    pub fn new(inner: impl Log + 'static) -> Self {
        Self {
            inner: Box::new(inner),
        }
    }
}

impl Log for CapturingLogger {
    fn enabled(&self, metadata: &Metadata<'_>) -> bool {
        self.inner.enabled(metadata)
    }

    fn log(&self, record: &Record<'_>) {
        if record.level() == log::Level::Error {
            record_error(format!("[{}] {}", record.target(), record.args()));
        }
        self.inner.log(record);
    }

    fn flush(&self) {
        self.inner.flush();
    }
}

/// Records one already-formatted line directly, bypassing the `log` crate.
///
/// `pub(crate)` purely so other modules' tests can seed a known, uniquely
/// marked entry to assert against — this global buffer is shared by the
/// whole process, so a test can never assume it starts empty, only that
/// whatever it just recorded is somewhere in the snapshot.
pub(crate) fn record_error(line: String) {
    let mut errors = ERRORS.lock().unwrap_or_else(|poison| poison.into_inner());
    if errors.len() >= CAPACITY {
        errors.remove(0);
    }
    errors.push(line);
}

/// Every error captured so far, oldest first.
pub fn snapshot() -> Vec<String> {
    ERRORS
        .lock()
        .unwrap_or_else(|poison| poison.into_inner())
        .clone()
}

#[cfg(test)]
mod tests {
    use super::*;

    // These tests share the one process-wide `ERRORS` buffer, so each starts
    // by recording a line with a unique marker and only ever asserts on
    // lines carrying that marker — asserting on the buffer's exact contents
    // would make the tests order-dependent and flaky under parallel `cargo
    // test`.

    #[test]
    fn a_logged_error_is_captured_with_its_target_and_message() {
        record_error("[a::unique::target::one] something specific broke".to_owned());
        let found = snapshot()
            .into_iter()
            .find(|line| line.contains("a::unique::target::one"))
            .expect("the recorded line should be in the snapshot");
        assert!(found.contains("something specific broke"));
    }

    #[test]
    fn the_buffer_drops_the_oldest_line_once_full() {
        // Fill it with enough of this test's own marker to guarantee a
        // wraparound regardless of what other tests have already recorded.
        for i in 0..CAPACITY + 5 {
            record_error(format!("[wraparound::marker] line {i}"));
        }
        let lines: Vec<_> = snapshot()
            .into_iter()
            .filter(|line| line.contains("wraparound::marker"))
            .collect();
        assert!(lines.len() <= CAPACITY, "buffer grew past its capacity");
        // The earliest lines from this test must have been evicted.
        assert!(!lines.iter().any(|line| line.contains("line 0")));
        assert!(
            lines
                .iter()
                .any(|line| line.contains(&format!("line {}", CAPACITY + 4)))
        );
    }
}
