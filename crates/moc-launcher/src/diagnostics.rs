//! Making a crash visible.
//!
//! A release build on Windows has no console, so a panic would otherwise vanish.
//! A panic hook writes it to `launcher/launcher.log`, along with the startup line.

use std::fs::OpenOptions;
use std::io::Write;
use std::path::PathBuf;

/// Appends a line to the log, ignoring any failure: diagnostics must never be
/// what takes the launcher down.
pub fn log_line(path: &PathBuf, line: &str) {
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(path) {
        let _ = writeln!(file, "{line}");
    }
}

/// Starts the log and installs the panic hook.
pub fn install(path: PathBuf) {
    log_line(
        &path,
        &format!("--- moc-launcher {} starting", env!("CARGO_PKG_VERSION")),
    );
    let default = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        log_line(&path, &format!("PANIC: {info}"));
        default(info);
    }));
}
