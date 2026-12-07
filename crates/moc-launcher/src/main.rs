// A release build on Windows has no console window.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

//! The March of Civilizations launcher.
//!
//! A small program that owns everything about versions: finding them on GitHub,
//! downloading them, keeping them, and starting one. The game never updates
//! itself; a version is just a folder that is downloaded once and kept, and
//! switching or rolling back means choosing a different folder to run.

mod app;
mod dev;
mod diagnostics;
mod install;
mod instances;
mod jobs;
mod net;
mod paths;
mod platform;
mod play;
mod shortcuts;
mod update;
mod version;

fn main() {
    // `--version` / `-V` prints the version and exits without opening a window.
    if std::env::args()
        .skip(1)
        .any(|a| a == "--version" || a == "-V")
    {
        println!("moc-launcher {}", env!("CARGO_PKG_VERSION"));
        return;
    }

    let root = paths::Root::platform();
    // Before anything else: a release build has no console, so a panic would vanish.
    diagnostics::install(root.log_file());
    let _ = env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info"))
        .try_init();

    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_title("March of Civilizations Launcher")
            .with_inner_size([880.0, 560.0])
            .with_min_inner_size([640.0, 420.0]),
        ..Default::default()
    };
    let log_file = root.log_file();
    let result = eframe::run_native(
        "March of Civilizations Launcher",
        options,
        Box::new(move |cc| Ok(Box::new(app::LauncherApp::new(cc, root)))),
    );
    if let Err(error) = result {
        // No graphics backend worked: say where the cause is written.
        diagnostics::log_line(&log_file, &format!("could not open a window: {error}"));
        eprintln!(
            "The launcher could not open a window: {error}\nSee {}",
            log_file.display()
        );
    }
}
