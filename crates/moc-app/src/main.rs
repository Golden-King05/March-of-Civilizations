// Windows: in a release build, do not attach a console, so launching the game
// from Explorer or a launcher does not flash a terminal window. Debug builds
// keep the console so `cargo run` still shows the log.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

//! March of Civilizations.
//!
//! A grand strategy game in the spirit of Victoria, built on an in-house
//! renderer rather than a general-purpose engine. This binary wires the pieces
//! together: it finds the game's data, opens the window and runs the event loop.

mod ai;
mod ai_trade;
mod app;
mod assets;
mod audio;
mod canal_marks;
mod culture_labels;
mod dig;
mod errorlog;
mod exchanges;
mod input;
mod launch;
mod pad;
mod pipeline_lines;
mod session;
mod settings;
mod ui;
mod water;
mod world;

use anyhow::{Context, Result};
use moc_core::SaveManager;
use winit::event_loop::{ControlFlow, EventLoop};

fn main() -> Result<()> {
    let options = launch::LaunchOptions::parse(std::env::args().skip(1));
    if options.print_version {
        // Before the logger, the window or the assets: the launcher and a person
        // at a terminal can both ask a build what it is without starting it.
        // On Windows a release build has no console, so this prints where there
        // is one and is otherwise harmless.
        println!("march-of-civilizations {}", moc_core::VERSION);
        return Ok(());
    }

    // Info by default; `RUST_LOG=debug` for more. wgpu and naga are noisy below
    // warn and would drown out the game's own messages.
    let logger = env_logger::Builder::from_env(
        env_logger::Env::default().default_filter_or("info,wgpu_core=warn,wgpu_hal=warn,naga=warn"),
    )
    .format_timestamp_millis()
    .build();
    // Wrapped rather than installed directly: every record still reaches the
    // terminal exactly as it did before, and errors are additionally kept
    // for the debug console's `error` and `copyerrorlog` commands — the only
    // way to see what went wrong in a release build with no visible
    // terminal.
    let max_level = logger.filter();
    log::set_boxed_logger(Box::new(errorlog::CapturingLogger::new(logger)))
        .expect("the logger is installed exactly once, here, before anything else can log");
    log::set_max_level(max_level);

    log::info!("March of Civilizations {}", moc_core::VERSION);
    if let Some(instance) = &options.instance {
        log::info!("started from launcher instance `{instance}`");
    }
    for argument in &options.unrecognised {
        log::warn!("ignoring unrecognised argument `{argument}`");
    }

    let assets = assets::find_assets_directory().context(
        "could not find the `assets` directory next to the executable or in a parent \
         directory; set MOC_ASSETS to its path",
    )?;

    let saves = SaveManager::with_platform_directory()
        .context("could not determine where to store save files")?; // no-tr: start-up error for the log

    let event_loop = EventLoop::new().context("could not create the event loop")?; // no-tr: start-up error for the log
    // Poll rather than Wait: the simulation advances every frame, and the
    // swapchain's vsync is what actually paces the loop.
    event_loop.set_control_flow(ControlFlow::Poll);

    let mut app = app::App::new(assets, saves);
    event_loop
        .run_app(&mut app)
        .context("the game exited with an error")?; // no-tr: start-up error for the log

    Ok(())
}
