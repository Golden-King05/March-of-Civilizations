//! Background work.
//!
//! Every network operation runs on its own thread and reports back through one
//! channel. Each frame the UI drains it and updates state; nothing in the UI ever
//! blocks. Downloads report bytes through a shared atomic counter, and the UI is
//! told to repaint while one runs so the count visibly moves.

use std::fs;
use std::sync::Arc;
use std::sync::atomic::AtomicU64;
use std::sync::mpsc::Sender;

use crate::dev;
use crate::install;
use crate::net;
use crate::paths::{DEV_VERSION, Root};
use crate::platform;
use crate::update;
use crate::version::{self, Release};

/// What a finished job reports.
pub enum Done {
    Releases(Result<Vec<Release>, String>),
    DevLatest(Result<Option<String>, String>),
    LauncherUpdateCheck(Result<update::Decision, String>),
    Installed {
        version: String,
        result: Result<(), String>,
    },
    LauncherUpdated(Result<String, String>),
    GameExited(Result<(), String>),
}

#[derive(Clone)]
pub struct Jobs {
    sender: Sender<Done>,
    context: eframe::egui::Context,
}

impl Jobs {
    pub fn new(sender: Sender<Done>, context: eframe::egui::Context) -> Self {
        Self { sender, context }
    }

    fn spawn(&self, work: impl FnOnce() -> Done + Send + 'static) {
        let sender = self.sender.clone();
        let context = self.context.clone();
        std::thread::spawn(move || {
            let result = work();
            let _ = sender.send(result);
            context.request_repaint();
        });
    }

    pub fn list_releases(&self) {
        self.spawn(|| {
            Done::Releases(
                net::get_bytes(&net::releases_url())
                    .map_err(|e| e.to_string())
                    .and_then(|bytes| version::parse_releases(&bytes, platform::TARGET)),
            )
        });
    }

    /// The dev check: a plain file download. A 404 means "no dev build has been
    /// published yet", which is not an error.
    pub fn check_dev(&self) {
        self.spawn(|| {
            Done::DevLatest(match net::get_bytes(&net::dev_manifest_url()) {
                Ok(bytes) => dev::parse_manifest(&bytes).map(Some),
                Err(net::NetError::NotFound) => Ok(None),
                Err(other) => Err(other.to_string()),
            })
        });
    }

    pub fn check_launcher_update(&self) {
        self.spawn(|| {
            Done::LauncherUpdateCheck(match net::get_bytes(&net::launcher_manifest_url()) {
                // No manifest yet means no launcher update has ever been published.
                Err(net::NetError::NotFound) => Ok(update::Decision::UpToDate),
                Err(other) => Err(other.to_string()),
                Ok(bytes) => update::parse_manifest(&bytes).map(|manifest| {
                    update::decide(env!("CARGO_PKG_VERSION"), &manifest, platform::TARGET)
                }),
            })
        });
    }

    /// Downloads and installs a game version. `dev_commit` is recorded afterwards
    /// when this is the dev build.
    pub fn install(
        &self,
        root: Root,
        version: String,
        url: String,
        archive_name: String,
        dev_commit: Option<String>,
        progress: Arc<AtomicU64>,
    ) {
        self.context.request_repaint();
        self.spawn(move || {
            let result = (|| {
                let staged = root.staged();
                fs::create_dir_all(&staged)
                    .map_err(|e| format!("could not create {}: {e}", staged.display()))?;
                // Keeps its own extension: the extractor picks zip vs tar.gz from the name.
                let archive = staged.join(format!("{version}-{archive_name}"));
                let mut file = fs::File::create(&archive)
                    .map_err(|e| format!("could not write the download: {e}"))?;
                let downloaded =
                    net::download(&url, &mut file, &progress).map_err(|e| e.to_string());
                drop(file);
                let installed =
                    downloaded.and_then(|()| install::install_archive(&root, &version, &archive));
                let _ = fs::remove_file(&archive);
                installed?;
                if version == DEV_VERSION {
                    if let Some(commit) = dev_commit {
                        // If recording fails the build is still playable; the launcher just
                        // keeps offering an update until a later install records it.
                        let _ = dev::record_commit(&root, &commit);
                    }
                }
                Ok(())
            })();
            Done::Installed { version, result }
        });
    }

    pub fn update_launcher(&self, root: Root, version: String, url: String) {
        self.spawn(move || {
            let name = format!(
                "moc-launcher-{}.{}",
                platform::TARGET,
                platform::ARCHIVE_EXTENSION
            );
            Done::LauncherUpdated(update::stage_and_swap(&root, &url, &name).map(|()| version))
        });
    }

    /// Waits for the game to exit on a thread of its own, then tells the UI.
    pub fn wait_for(&self, mut child: std::process::Child) {
        self.spawn(move || Done::GameExited(child.wait().map(|_| ()).map_err(|e| e.to_string())));
    }
}
