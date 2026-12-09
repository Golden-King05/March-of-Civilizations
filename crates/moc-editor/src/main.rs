//! Map Editor: a standalone content-authoring tool for March of
//! Civilizations' province map.
//!
//! Not part of the game itself. It paints `provinces.png` and edits
//! `provinces.csv` / `population.csv` directly, with a colour-conflict check
//! so two provinces never end up sharing an identity by accident — the
//! single easiest mistake to make hand-editing this content, since a
//! province's colour *is* its identity (see `moc-map::bitmap`).

// A release build is launched by double-clicking, not from a terminal, so a
// console window popping up alongside the actual window would be pure
// clutter with nothing useful in it. Left on in debug builds, where `cargo
// run` already has a terminal attached and `log`'s output is worth seeing.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod basemap;
mod content;
mod guides;
mod peoples;
mod states_view;
mod subs_view;
mod tiles;

use std::path::{Path, PathBuf};

/// Walks up from the executable and the working directory looking for an
/// `assets` directory, the same search `moc-app::assets` does, so the editor
/// finds a checkout or a shipped build without being told where it is.
fn find_map_directory() -> Option<PathBuf> {
    let start_points = [
        std::env::current_exe()
            .ok()
            .and_then(|path| path.parent().map(Path::to_path_buf)),
        std::env::current_dir().ok(),
    ];
    start_points
        .into_iter()
        .flatten()
        .find_map(|start| search_upward(&start))
        .map(|assets| assets.join("map"))
}

fn search_upward(start: &Path) -> Option<PathBuf> {
    start
        .ancestors()
        .take(8)
        .map(|directory| directory.join("assets"))
        .find(|candidate| candidate.is_dir())
}

fn main() -> eframe::Result<()> {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).init();

    let map_dir = find_map_directory();
    if map_dir.is_none() {
        log::warn!("no `assets` directory found nearby; use \"Open assets/map folder…\" instead");
    }

    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_title("March of Civilizations — Map Editor")
            .with_inner_size([1500.0, 900.0])
            .with_min_inner_size([900.0, 600.0]),
        ..Default::default()
    };

    eframe::run_native(
        "map-editor",
        options,
        Box::new(move |cc| Ok(Box::new(app::EditorApp::new(cc, map_dir)))),
    )
}
