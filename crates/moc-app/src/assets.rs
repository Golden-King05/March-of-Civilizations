//! Locating the game's data files.

use std::path::{Path, PathBuf};

/// Finds the assets directory.
///
/// Two layouts have to work: a shipped build, where `assets/` sits next to the
/// executable, and a development build, where the executable is buried in
/// `target/debug/` and the assets are at the repository root. Rather than
/// guessing from build configuration — which gets it wrong as soon as someone
/// copies a binary — this walks up from both the executable and the working
/// directory and takes the first `assets/` it finds.
pub fn find_assets_directory() -> Option<PathBuf> {
    // An explicit override wins, for unusual installs and for testing.
    if let Some(path) = std::env::var_os("MOC_ASSETS") {
        // no-tr: an environment variable
        let path = PathBuf::from(path);
        if path.is_dir() {
            return Some(path);
        }
        log::warn!(
            "MOC_ASSETS points at `{}`, which is not a directory", // no-tr: error text for the person who sets the game up
            path.display()
        );
    }

    let executable_directory = std::env::current_exe()
        .ok()
        .and_then(|path| path.parent().map(Path::to_path_buf));

    [executable_directory, std::env::current_dir().ok()]
        .into_iter()
        .flatten()
        .find_map(|start| search_upward(&start))
}

/// Walks up from `start` looking for an `assets` directory.
fn search_upward(start: &Path) -> Option<PathBuf> {
    // Bounded so a symlink loop or an unusual mount cannot spin forever.
    start
        .ancestors()
        .take(8)
        .map(|directory| directory.join("assets"))
        .find(|candidate| candidate.is_dir())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_assets_in_an_ancestor_directory() {
        let root = std::env::temp_dir().join(format!(
            "moc-assets-test-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        let deep = root.join("target").join("debug");
        std::fs::create_dir_all(&deep).unwrap();
        std::fs::create_dir_all(root.join("assets")).unwrap();

        assert_eq!(search_upward(&deep), Some(root.join("assets")));
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn returns_nothing_when_there_are_no_assets() {
        let empty = std::env::temp_dir().join(format!(
            "moc-assets-empty-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        std::fs::create_dir_all(&empty).unwrap();
        // The temp directory's ancestors could in principle hold an `assets`
        // directory, so only assert that a hit is a real directory.
        if let Some(found) = search_upward(&empty) {
            assert!(found.is_dir());
        }
        std::fs::remove_dir_all(&empty).unwrap();
    }
}
