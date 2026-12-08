//! The launcher window.

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant};

use eframe::egui;

use crate::dev::{self, DevStatus};
use crate::install;
use crate::instances::Settings;
use crate::jobs::{Done, Jobs};
use crate::net;
use crate::paths::{DEV_VERSION, Root};
use crate::platform;
use crate::play;
use crate::shortcuts;
use crate::update::Decision;
use crate::version::{self, Release};

/// How often the dev build is re-checked while the toggle is on and the launcher
/// is open. Cheap, because it is a plain file download and not an API call.
const DEV_POLL: Duration = Duration::from_secs(60);

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tab {
    Instances,
    Versions,
}

enum Listing {
    Loading,
    Loaded,
    Failed(String),
}

pub struct LauncherApp {
    root: Root,
    settings: Settings,
    dirty: bool,
    jobs: Jobs,
    results: Receiver<Done>,
    tab: Tab,
    releases: Vec<Release>,
    listing: Listing,
    installed: Vec<String>,
    installed_size: u64,
    dev_latest: Option<String>,
    dev_error: Option<String>,
    dev_checking: bool,
    dev_checked_at: Option<Instant>,
    launcher_update: Option<Decision>,
    launcher_updating: bool,
    downloads: HashMap<String, Arc<AtomicU64>>,
    game_running: bool,
    status: String,
}

impl LauncherApp {
    pub fn new(cc: &eframe::CreationContext<'_>, root: Root) -> Self {
        let (sender, results) = mpsc::channel();
        let jobs = Jobs::new(sender, cc.egui_ctx.clone());
        let (settings, changed) = Settings::load(&root.settings_file());
        let mut app = Self {
            installed: install::installed_versions(&root),
            installed_size: 0,
            root,
            settings,
            // Ids must be saved the moment they are created: an id that only exists in
            // memory would be invented afresh next launch, orphaning whatever the game
            // stored under it.
            dirty: changed,
            jobs,
            results,
            tab: Tab::Instances,
            releases: Vec::new(),
            listing: Listing::Loading,
            dev_latest: None,
            dev_error: None,
            dev_checking: false,
            dev_checked_at: None,
            launcher_update: None,
            launcher_updating: false,
            downloads: HashMap::new(),
            game_running: false,
            status: String::new(),
        };
        app.save_if_dirty();
        app.refresh_disk();
        // Two background checks in parallel, and the UI is drawn without waiting for either.
        app.jobs.list_releases();
        app.jobs.check_launcher_update();
        if app.settings.enable_dev_builds {
            app.start_dev_check();
        }
        app
    }

    fn save_if_dirty(&mut self) {
        if self.dirty {
            if let Err(error) = self.settings.save(&self.root.settings_file()) {
                log::warn!("could not save settings: {error}");
            }
            self.dirty = false;
        }
    }

    fn refresh_disk(&mut self) {
        self.installed = install::installed_versions(&self.root);
        self.installed_size = self
            .installed
            .iter()
            .map(|version| install::size_on_disk(&self.root, version))
            .sum();
    }

    fn start_dev_check(&mut self) {
        if !self.dev_checking {
            self.dev_checking = true;
            self.dev_checked_at = Some(Instant::now());
            self.jobs.check_dev();
        }
    }

    fn newest_published(&self) -> Option<String> {
        self.releases.first().map(|r| r.version.clone())
    }

    fn dev_status(&self) -> DevStatus {
        dev::status(
            self.installed.iter().any(|v| v == DEV_VERSION),
            dev::installed_commit(&self.root).as_deref(),
            self.dev_latest.as_deref(),
        )
    }

    fn drain_jobs(&mut self, ctx: &egui::Context) {
        while let Ok(done) = self.results.try_recv() {
            match done {
                Done::Releases(Ok(releases)) => {
                    self.releases = releases;
                    self.listing = Listing::Loaded;
                }
                Done::Releases(Err(error)) => {
                    // The tab still lists the versions already installed, and Play keeps working.
                    self.listing = Listing::Failed(error);
                }
                Done::DevLatest(result) => {
                    self.dev_checking = false;
                    match result {
                        Ok(latest) => {
                            self.dev_latest = latest;
                            self.dev_error = None;
                        }
                        Err(error) => self.dev_error = Some(error),
                    }
                }
                Done::LauncherUpdateCheck(Ok(decision)) => self.launcher_update = Some(decision),
                // Every failure of the self-update is non-blocking: you keep using the launcher you have.
                Done::LauncherUpdateCheck(Err(error)) => {
                    self.status = format!("Launcher update check failed: {error}");
                }
                Done::Installed { version, result } => {
                    self.downloads.remove(&version);
                    self.refresh_disk();
                    self.status = match result {
                        Ok(()) => format!("March of Civilizations {version} is ready to play."),
                        Err(error) => format!("Couldn't install {version}: {error}"),
                    };
                }
                Done::LauncherUpdated(result) => {
                    self.launcher_updating = false;
                    match result {
                        Ok(version) => {
                            self.launcher_update = None;
                            self.status = format!(
                                "Launcher updated to {version}. Restart the launcher to use it."
                            );
                        }
                        Err(error) => {
                            self.status = format!("Launcher update check failed: {error}")
                        }
                    }
                }
                Done::GameExited(result) => {
                    self.game_running = false;
                    // Back to the launcher: show the window again and try to take focus.
                    ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
                    ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
                    self.status = match result {
                        Ok(()) => "Welcome back.".to_owned(),
                        Err(error) => format!("It ended unexpectedly: {error}"),
                    };
                }
            }
        }
    }

    fn install_release(&mut self, release: &Release) {
        let progress = Arc::new(AtomicU64::new(0));
        // Starting the same download twice is ignored while one is in flight.
        if self.downloads.contains_key(&release.version) {
            return;
        }
        self.downloads
            .insert(release.version.clone(), Arc::clone(&progress));
        self.jobs.install(
            self.root.clone(),
            release.version.clone(),
            release.asset.url.clone(),
            release.asset.name.clone(),
            None,
            progress,
        );
    }

    fn install_dev(&mut self) {
        if self.downloads.contains_key(DEV_VERSION) {
            return;
        }
        let progress = Arc::new(AtomicU64::new(0));
        self.downloads
            .insert(DEV_VERSION.to_owned(), Arc::clone(&progress));
        let name = platform::game_archive_name();
        self.jobs.install(
            self.root.clone(),
            DEV_VERSION.to_owned(),
            net::dev_archive_url(&name),
            name,
            self.dev_latest.clone(),
            progress,
        );
    }

    fn press_play(&mut self, ctx: &egui::Context, index: usize) {
        let instance = self.settings.instances[index].clone();
        match play::command_for(&self.root, &instance) {
            Err(message) => self.status = message,
            Ok(command) => match play::spawn(&command) {
                Err(error) => self.status = format!("Couldn't start the game: {error}"),
                Ok(child) => {
                    // The launcher closes when the game opens and reopens when it closes: one
                    // process the whole time, with no second process left supervising.
                    self.game_running = true;
                    self.status = format!("Playing {}…", instance.name);
                    ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
                    self.jobs.wait_for(child);
                }
            },
        }
    }

    fn press_editor(&mut self, ctx: &egui::Context, version: &str) {
        match play::editor_command(&self.root, version) {
            Err(message) => self.status = message,
            Ok(command) => match play::spawn(&command) {
                Err(error) => self.status = format!("Couldn't start the map editor: {error}"),
                Ok(child) => {
                    // Like the game: the launcher steps aside while it is open, and returns
                    // when it is closed.
                    self.game_running = true;
                    self.status = format!("Map editor ({version}) open…");
                    ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
                    self.jobs.wait_for(child);
                }
            },
        }
    }

    // --- UI ----------------------------------------------------------------

    fn header(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.heading("March of Civilizations");
            ui.label(egui::RichText::new(format!("launcher {}", env!("CARGO_PKG_VERSION"))).weak());
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if shortcuts::AVAILABLE {
                    if ui.button("Add Start Menu shortcut").clicked() {
                        self.status = match shortcuts::create(false) {
                            Ok(folder) => format!("Start Menu shortcut created in {folder}."),
                            Err(error) => format!("Couldn't create the shortcut: {error}"),
                        };
                    }
                    if ui.button("Add Desktop shortcut").clicked() {
                        self.status = match shortcuts::create(true) {
                            Ok(folder) => format!("Desktop shortcut created in {folder}."),
                            Err(error) => format!("Couldn't create the shortcut: {error}"),
                        };
                    }
                }
            });
        });
        ui.horizontal(|ui| {
            ui.selectable_value(&mut self.tab, Tab::Instances, "Instances");
            ui.selectable_value(&mut self.tab, Tab::Versions, "Versions");
        });
    }

    fn banners(&mut self, ui: &mut egui::Ui) {
        // A dev update shows above *every* tab: someone who only uses the Instances tab
        // would otherwise never see it. The banner and the Versions panel use the same
        // function, so they can't disagree.
        if self.settings.enable_dev_builds && self.dev_status() == DevStatus::UpdateAvailable {
            let commit = self.dev_latest.clone().unwrap_or_default();
            let busy = self.downloads.contains_key(DEV_VERSION);
            egui::Frame::group(ui.style())
                .fill(egui::Color32::from_rgb(70, 60, 20))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(format!(
                            "A new dev build is available ({})",
                            dev::short(&commit)
                        ));
                        if ui
                            .add_enabled(!busy, egui::Button::new("Update now"))
                            .clicked()
                        {
                            self.install_dev();
                        }
                    });
                });
        }
        match self.launcher_update.clone() {
            Some(Decision::Available {
                version,
                url,
                notes,
            }) => {
                egui::Frame::group(ui.style()).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(format!("A new launcher is available ({version})."));
                        if let Some(notes) = notes {
                            ui.label(egui::RichText::new(notes).weak());
                        }
                        if ui
                            .add_enabled(
                                !self.launcher_updating,
                                egui::Button::new("Update launcher"),
                            )
                            .clicked()
                        {
                            self.launcher_updating = true;
                            self.jobs.update_launcher(
                                self.root.clone(),
                                version.clone(),
                                url.clone(),
                            );
                        }
                    });
                });
            }
            Some(Decision::NoBuild { version }) => {
                ui.label(
                    egui::RichText::new(format!(
                        "Launcher {version} is available but has no build for {}.",
                        platform::TARGET
                    ))
                    .weak(),
                );
            }
            _ => {}
        }
    }

    fn instances_tab(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let mut play_index = None;
        let mut editor_version: Option<String> = None;
        let mut delete_id = None;
        let installed = self.installed.clone();
        for (index, instance) in self.settings.instances.iter_mut().enumerate() {
            egui::Frame::group(ui.style()).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.label("Name");
                    if ui.text_edit_singleline(&mut instance.name).changed() {
                        self.dirty = true;
                    }
                    ui.label("Version");
                    // The drop-down offers only installed versions; one that isn't downloaded
                    // is shown "(… - not downloaded)" and Play is disabled.
                    let missing = !install::is_installed(&self.root, &instance.version);
                    let shown = if missing {
                        format!(
                            "{} - not downloaded",
                            if instance.version.is_empty() {
                                "(none)"
                            } else {
                                &instance.version
                            }
                        )
                    } else {
                        instance.version.clone()
                    };
                    egui::ComboBox::from_id_salt(("version", &instance.id))
                        .selected_text(shown)
                        .show_ui(ui, |ui| {
                            for version in &installed {
                                if ui
                                    .selectable_value(
                                        &mut instance.version,
                                        version.clone(),
                                        version,
                                    )
                                    .changed()
                                {
                                    self.dirty = true;
                                }
                            }
                        });
                });
                ui.horizontal(|ui| {
                    ui.label("Extra arguments");
                    if ui.text_edit_singleline(&mut instance.extra_args).changed() {
                        self.dirty = true;
                    }
                });
                ui.horizontal(|ui| {
                    let ready =
                        install::is_installed(&self.root, &instance.version) && !self.game_running;
                    let play = ui.add_enabled(ready, egui::Button::new("Play"));
                    let play = if install::is_installed(&self.root, &instance.version) {
                        play
                    } else {
                        play.on_disabled_hover_text(
                            "Install this version from the Versions tab first.",
                        )
                    };
                    if play.clicked() {
                        play_index = Some(index);
                    }
                    // The map editor that came in the same build, for the version this
                    // instance uses.
                    let has_editor = self.root.editor_exe(&instance.version).is_file()
                        && install::is_installed(&self.root, &instance.version);
                    let editor = ui.add_enabled(
                        has_editor && !self.game_running,
                        egui::Button::new("Map editor"),
                    );
                    let editor = if has_editor {
                        editor.on_hover_text(
                            "Opens this version's map editor. It edits this version's own \
                             files, so changes are lost if the version is removed or \
                             reinstalled.",
                        )
                    } else {
                        editor.on_disabled_hover_text(
                            "This version isn't installed, or has no map editor in it.",
                        )
                    };
                    if editor.clicked() {
                        editor_version = Some(instance.version.clone());
                    }
                    if ui
                        .button("Delete")
                        .on_hover_text("Removes this instance only, never a version or a world.")
                        .clicked()
                    {
                        delete_id = Some(instance.id.clone());
                    }
                });
            });
        }
        if let Some(id) = delete_id {
            if let Err(error) = self.settings.delete(&self.root, &id) {
                self.status = format!("Couldn't delete the instance folder: {error}");
            }
            self.dirty = true;
        }
        if let Some(index) = play_index {
            self.press_play(ctx, index);
        }
        if let Some(version) = editor_version {
            self.press_editor(ctx, &version);
        }
        if ui.button("New instance").clicked() {
            let newest_installed = self.installed.iter().find(|v| *v != DEV_VERSION).cloned();
            let published = self.newest_published();
            self.settings
                .add("Main", newest_installed.as_deref(), published.as_deref());
            self.dirty = true;
        }
    }

    fn versions_tab(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            if ui.button("Refresh").clicked() {
                self.listing = Listing::Loading;
                self.jobs.list_releases();
            }
            match &self.listing {
                Listing::Loading => {
                    ui.spinner();
                    ui.label("Looking for versions…");
                }
                Listing::Loaded => {}
                Listing::Failed(error) => {
                    ui.label(
                        egui::RichText::new(format!(
                            "Couldn't list versions: {error}. Installed versions still work."
                        ))
                        .color(egui::Color32::LIGHT_RED),
                    );
                }
            }
        });
        ui.separator();

        // Published versions, plus anything installed that the list doesn't mention (offline).
        let mut rows: Vec<String> = self.releases.iter().map(|r| r.version.clone()).collect();
        for version in &self.installed {
            if version != DEV_VERSION && !rows.contains(version) {
                rows.push(version.clone());
            }
        }
        rows.sort_by(|a, b| version::compare(b, a));

        let mut to_install = None;
        let mut to_remove = None;
        for version in &rows {
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new(version).strong());
                if let Some(progress) = self.downloads.get(version) {
                    ui.spinner();
                    ui.label(format!(
                        "downloading… {:.1} MB",
                        progress.load(Ordering::Relaxed) as f64 / 1_048_576.0
                    ));
                } else if self.installed.contains(version) {
                    ui.label("Installed");
                    if ui
                        .button("Remove")
                        .on_hover_text("Your worlds are untouched.")
                        .clicked()
                    {
                        to_remove = Some(version.clone());
                    }
                } else if let Some(release) = self.releases.iter().find(|r| &r.version == version) {
                    if ui.button("Install").clicked() {
                        to_install = Some(release.clone());
                    }
                }
            });
        }
        if rows.is_empty() && matches!(self.listing, Listing::Loaded) {
            ui.label(format!(
                "No versions have been published for {} yet.",
                platform::TARGET
            ));
        }
        if let Some(release) = to_install {
            self.install_release(&release);
        }
        if let Some(version) = to_remove {
            self.status = match install::remove(&self.root, &version) {
                Ok(()) => format!("Removed {version}. Your worlds are untouched."),
                Err(error) => format!("Couldn't remove {version}: {error}"),
            };
            self.refresh_disk();
        }

        ui.separator();
        let mut enabled = self.settings.enable_dev_builds;
        if ui
            .checkbox(&mut enabled, "Enable dev builds")
            .on_hover_text("The newest, untested build of the game, replaced on every change.")
            .changed()
        {
            self.settings.enable_dev_builds = enabled;
            self.dirty = true;
            if enabled {
                self.start_dev_check();
            }
        }
        if self.settings.enable_dev_builds {
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new("dev").strong());
                if let Some(progress) = self.downloads.get(DEV_VERSION) {
                    ui.spinner();
                    ui.label(format!(
                        "downloading… {:.1} MB",
                        progress.load(Ordering::Relaxed) as f64 / 1_048_576.0
                    ));
                } else {
                    match (self.dev_status(), self.dev_latest.is_some()) {
                        (DevStatus::Download, true) => {
                            if ui.button("Download").clicked() {
                                self.install_dev();
                            }
                        }
                        (DevStatus::Download, false) => {
                            ui.label("No dev build has been published yet.");
                        }
                        (DevStatus::UpToDate, _) => {
                            ui.label("Up to date");
                        }
                        (DevStatus::UpdateAvailable, _) => {
                            if ui.button("Update available").clicked() {
                                self.install_dev();
                            }
                        }
                    }
                    if self.installed.iter().any(|v| v == DEV_VERSION)
                        && ui.button("Remove").clicked()
                    {
                        let _ = install::remove(&self.root, DEV_VERSION);
                        self.refresh_disk();
                    }
                }
            });
            if let Some(error) = &self.dev_error {
                ui.label(egui::RichText::new(format!("Dev build check failed: {error}")).weak());
            }
        }
    }
}

impl eframe::App for LauncherApp {
    fn ui(&mut self, root: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = root.ctx().clone();
        self.drain_jobs(&ctx);

        // The dev build is re-checked every minute while the toggle is on and the launcher is open.
        if self.settings.enable_dev_builds
            && !self.dev_checking
            && self
                .dev_checked_at
                .is_none_or(|at| at.elapsed() >= DEV_POLL)
        {
            self.start_dev_check();
        }
        // Repaint while a download runs, so the byte count visibly moves.
        if !self.downloads.is_empty() {
            ctx.request_repaint_after(Duration::from_millis(200));
        } else if self.settings.enable_dev_builds {
            ctx.request_repaint_after(Duration::from_secs(5));
        }

        egui::Panel::bottom("status").show(root, |ui| {
            ui.horizontal(|ui| {
                ui.label(&self.status);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(
                        egui::RichText::new(format!(
                            "{} installed · {:.0} MB on disk",
                            self.installed.len(),
                            self.installed_size as f64 / 1_048_576.0
                        ))
                        .weak(),
                    );
                });
            });
        });
        egui::CentralPanel::default().show(root, |ui| {
            self.header(ui);
            self.banners(ui);
            ui.separator();
            egui::ScrollArea::vertical().show(ui, |ui| match self.tab {
                Tab::Instances => self.instances_tab(ui, &ctx),
                Tab::Versions => self.versions_tab(ui),
            });
        });
        self.save_if_dirty();
    }
}
