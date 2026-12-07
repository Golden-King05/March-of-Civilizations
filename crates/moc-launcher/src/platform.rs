//! Which build of the game and the launcher this machine runs.

/// The Rust target triple the launcher was built for. Release archives carry it
/// in their names, which is how the launcher finds the one for this machine.
pub const TARGET: &str = if cfg!(all(windows, target_arch = "x86_64")) {
    "x86_64-pc-windows-msvc"
} else if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
    "x86_64-unknown-linux-gnu"
} else if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
    "aarch64-apple-darwin"
} else {
    "unsupported"
};

/// The archive extension this platform's builds use.
pub const ARCHIVE_EXTENSION: &str = if cfg!(windows) { "zip" } else { "tar.gz" };

/// The name of the game archive for this platform, as the release workflows
/// publish it.
pub fn game_archive_name() -> String {
    format!("march-of-civilizations-{TARGET}.{ARCHIVE_EXTENSION}")
}
