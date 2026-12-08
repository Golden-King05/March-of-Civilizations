//! Where everything lives on disk.
//!
//! One per-user directory holds every path the launcher uses, and it is the same
//! directory the game keeps its saves in, so adopting the launcher never strands
//! an existing world. The launcher repeats the game's rule rather than depending
//! on the game crates; a test holds the two together.
//!
//! ```text
//! <root>/
//! ├── saves/              every world, shared by ALL instances and versions
//! ├── versions/
//! │   ├── 0.2.0/          one complete, extracted game build per version
//! │   └── dev/            the rolling dev build (one slot)
//! │       └── .dev-commit launcher bookkeeping: which commit this is
//! ├── instances/<id>/     what one instance keeps for itself
//! └── launcher/
//!     ├── settings.json   the instance list and the dev-builds toggle
//!     ├── launcher.log    startup and crash log
//!     └── staged/         scratch space for downloads and launcher updates
//! ```
//!
//! Every path stays inside the one root, so tests can point the whole launcher at
//! a scratch directory and "uninstall" is one folder. `saves/` sits outside
//! `versions/`, so deleting a version can never take a world with it.

#[cfg(test)]
use std::path::Path;
use std::path::PathBuf;

/// The game executable inside a version folder.
pub const GAME_EXE: &str = if cfg!(windows) {
    "march-of-civilizations.exe"
} else {
    "march-of-civilizations"
};

/// The map editor's executable inside a version folder, shipped beside the game.
pub const EDITOR_EXE: &str = if cfg!(windows) {
    "map-editor.exe"
} else {
    "map-editor"
};

/// The name of the rolling dev build's slot under `versions/`.
pub const DEV_VERSION: &str = "dev";

#[derive(Debug, Clone)]
pub struct Root(PathBuf);

impl Root {
    /// The platform's per-user data directory: the one the game uses.
    pub fn platform() -> Self {
        // `MOC_LAUNCHER_ROOT` points the whole launcher at another directory: a portable
        // install, or a scratch directory for trying it out without touching real data.
        if let Some(path) = std::env::var_os("MOC_LAUNCHER_ROOT") {
            return Self::at(path);
        }
        let directory = directories::ProjectDirs::from("", "", "MarchOfCivilizations")
            .map(|dirs| dirs.data_dir().to_owned())
            // No home directory at all: keep it beside the program, like a portable install.
            .unwrap_or_else(|| PathBuf::from(".marchofcivilizations"));
        Self(directory)
    }

    /// An explicit root, for tests and portable setups.
    pub fn at(path: impl Into<PathBuf>) -> Self {
        Self(path.into())
    }

    #[cfg(test)]
    pub fn path(&self) -> &Path {
        &self.0
    }

    /// Where worlds live. The launcher never writes there; it exists to state, and
    /// test, that worlds sit outside everything the launcher manages.
    #[cfg(test)]
    pub fn saves(&self) -> PathBuf {
        self.0.join("saves")
    }

    pub fn versions(&self) -> PathBuf {
        self.0.join("versions")
    }

    pub fn version_dir(&self, version: &str) -> PathBuf {
        self.versions().join(version)
    }

    pub fn game_exe(&self, version: &str) -> PathBuf {
        self.version_dir(version).join(GAME_EXE)
    }

    pub fn editor_exe(&self, version: &str) -> PathBuf {
        self.version_dir(version).join(EDITOR_EXE)
    }

    /// Where the launcher records which commit the dev build was made from.
    pub fn dev_commit_file(&self) -> PathBuf {
        self.version_dir(DEV_VERSION).join(".dev-commit")
    }

    pub fn instances(&self) -> PathBuf {
        self.0.join("instances")
    }

    pub fn instance_dir(&self, id: &str) -> PathBuf {
        self.instances().join(id)
    }

    pub fn launcher_dir(&self) -> PathBuf {
        self.0.join("launcher")
    }

    pub fn settings_file(&self) -> PathBuf {
        self.launcher_dir().join("settings.json")
    }

    pub fn log_file(&self) -> PathBuf {
        self.launcher_dir().join("launcher.log")
    }

    pub fn staged(&self) -> PathBuf {
        self.launcher_dir().join("staged")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_path_is_inside_the_one_root() {
        let root = Root::at("/data/moc");
        for path in [
            root.saves(),
            root.versions(),
            root.version_dir("0.2.0"),
            root.game_exe("0.2.0"),
            root.editor_exe("0.2.0"),
            root.dev_commit_file(),
            root.instances(),
            root.instance_dir("abc"),
            root.launcher_dir(),
            root.settings_file(),
            root.log_file(),
            root.staged(),
        ] {
            assert!(path.starts_with("/data/moc"), "{}", path.display());
        }
    }

    #[test]
    fn saves_sit_outside_versions_so_deleting_a_version_cannot_take_a_world() {
        let root = Root::at("/data/moc");
        assert!(!root.saves().starts_with(root.versions()));
        assert!(!root.version_dir("0.2.0").starts_with(root.saves()));
    }

    #[test]
    fn the_launcher_and_the_game_agree_on_where_the_saves_are() {
        let game = moc_core::SaveManager::with_platform_directory().expect("a save directory");
        assert_eq!(Root::platform().saves(), game.directory());
        assert_eq!(
            Some(Root::platform().path().to_owned()),
            moc_core::data_root()
        );
    }
}
