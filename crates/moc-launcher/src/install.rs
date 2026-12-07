//! Installing, listing and removing game versions.
//!
//! There is no index or catalogue file. A version is installed if and only if
//! `versions/<version>/<game exe>` exists, so the state on disk can never
//! disagree with a list that got out of sync: delete a folder by hand and that
//! version is uninstalled; an interrupted download simply doesn't count and is
//! fetched again.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::paths::{GAME_EXE, Root};
use crate::version;

/// A hidden sibling of the final folder that a download is extracted into first.
fn incoming_dir(root: &Root, version: &str) -> PathBuf {
    root.versions().join(format!(".incoming-{version}"))
}

/// Whether `version` is a single, harmless folder name: never a path.
pub fn is_safe_version_name(version: &str) -> bool {
    !version.is_empty()
        && version != "."
        && !version.starts_with('.')
        && !version.contains(['/', '\\', ':', '\0'])
        && !version.contains("..")
}

/// Whether a version is installed: its executable is a file.
pub fn is_installed(root: &Root, version: &str) -> bool {
    is_safe_version_name(version) && root.game_exe(version).is_file()
}

/// Every installed version, newest first (the dev slot, if installed, last).
pub fn installed_versions(root: &Root) -> Vec<String> {
    let Ok(entries) = fs::read_dir(root.versions()) else {
        return Vec::new();
    };
    let mut found: Vec<String> = entries
        .filter_map(Result::ok)
        .filter_map(|entry| entry.file_name().into_string().ok())
        .filter(|name| is_installed(root, name))
        .collect();
    found.sort_by(|a, b| {
        let (a_dev, b_dev) = (
            a == crate::paths::DEV_VERSION,
            b == crate::paths::DEV_VERSION,
        );
        a_dev.cmp(&b_dev).then_with(|| version::compare(b, a))
    });
    found
}

/// The disk space one version takes.
pub fn size_on_disk(root: &Root, version: &str) -> u64 {
    fn walk(path: &Path) -> u64 {
        let Ok(entries) = fs::read_dir(path) else {
            return 0;
        };
        entries
            .filter_map(Result::ok)
            .map(|entry| match entry.metadata() {
                Ok(m) if m.is_dir() => walk(&entry.path()),
                Ok(m) => m.len(),
                Err(_) => 0,
            })
            .sum()
    }
    walk(&root.version_dir(version))
}

/// Deletes one version's folder and nothing else. Worlds live in `saves/`, outside
/// `versions/`, and are never touched.
pub fn remove(root: &Root, version: &str) -> io::Result<()> {
    if !is_safe_version_name(version) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "not a version folder name",
        ));
    }
    let directory = root.version_dir(version);
    if directory.is_dir() {
        fs::remove_dir_all(directory)?;
    }
    Ok(())
}

/// Installs a downloaded archive as `version`.
///
/// Extraction goes to a hidden sibling directory and is renamed into place only
/// once it has succeeded and been checked. That matters because "installed" is
/// decided by looking at the disk: if the executable were written first and the
/// download then died, the version would look installed and crash on its missing
/// data folders. On any failure the hidden directory is deleted and nothing is
/// left behind.
pub fn install_archive(root: &Root, version: &str, archive: &Path) -> Result<(), String> {
    if !is_safe_version_name(version) {
        return Err(format!("`{version}` is not a usable version name"));
    }
    let incoming = incoming_dir(root, version);
    let _ = fs::remove_dir_all(&incoming);
    fs::create_dir_all(&incoming)
        .map_err(|e| format!("could not create {}: {e}", incoming.display()))?;

    let result = extract(archive, &incoming).and_then(|()| {
        if !incoming.join(GAME_EXE).is_file() {
            return Err(format!("the archive does not contain {GAME_EXE}"));
        }
        make_executable(&incoming.join(GAME_EXE));
        let target = root.version_dir(version);
        if target.exists() {
            fs::remove_dir_all(&target)
                .map_err(|e| format!("could not replace the old build: {e}"))?;
        }
        fs::rename(&incoming, &target)
            .map_err(|e| format!("could not move the build into place: {e}"))
    });
    if result.is_err() {
        let _ = fs::remove_dir_all(&incoming);
    }
    result
}

/// Unpacks a `.zip` or `.tar.gz`, chosen by the file name, into `destination`.
/// Entries that would land outside it are refused.
pub fn extract(archive: &Path, destination: &Path) -> Result<(), String> {
    let name = archive
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    let file = fs::File::open(archive).map_err(|e| format!("could not open the download: {e}"))?;
    if name.ends_with(".zip") {
        let mut zip = zip::ZipArchive::new(file)
            .map_err(|e| format!("the download is not a valid zip: {e}"))?;
        // `extract` refuses names that escape the destination and keeps file modes.
        zip.extract(destination)
            .map_err(|e| format!("could not unpack the zip: {e}"))
    } else if name.ends_with(".tar.gz") || name.ends_with(".tgz") {
        let mut tar = tar::Archive::new(flate2::read::GzDecoder::new(file));
        for entry in tar
            .entries()
            .map_err(|e| format!("the download is not a valid tar.gz: {e}"))?
        {
            let mut entry = entry.map_err(|e| format!("corrupt archive entry: {e}"))?;
            // `unpack_in` returns false, and writes nothing, for an unsafe path.
            entry
                .unpack_in(destination)
                .map_err(|e| format!("could not unpack the archive: {e}"))?;
        }
        Ok(())
    } else {
        Err(format!("don't know how to unpack `{name}`"))
    }
}

#[cfg(unix)]
fn make_executable(path: &Path) {
    use std::os::unix::fs::PermissionsExt;
    if let Ok(metadata) = fs::metadata(path) {
        let mut permissions = metadata.permissions();
        permissions.set_mode(permissions.mode() | 0o755);
        let _ = fs::set_permissions(path, permissions);
    }
}

#[cfg(not(unix))]
fn make_executable(_: &Path) {}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::io::Write;

    pub fn scratch(label: &str) -> PathBuf {
        let path = std::env::temp_dir().join(format!(
            "moc-launcher-{label}-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).unwrap();
        path
    }

    /// Builds a zip of a fake game build.
    pub fn game_zip(path: &Path, with_exe: bool) {
        let file = fs::File::create(path).unwrap();
        let mut zip = zip::ZipWriter::new(file);
        let options = zip::write::SimpleFileOptions::default();
        if with_exe {
            zip.start_file(GAME_EXE, options).unwrap();
            zip.write_all(b"exe").unwrap();
        }
        zip.start_file("assets/map/states.csv", options).unwrap();
        zip.write_all(b"key").unwrap();
        zip.finish().unwrap();
    }

    fn game_tar_gz(path: &Path) {
        let file = fs::File::create(path).unwrap();
        let encoder = flate2::write::GzEncoder::new(file, flate2::Compression::fast());
        let mut tar = tar::Builder::new(encoder);
        for (name, data) in [
            (GAME_EXE, &b"exe"[..]),
            ("assets/map/states.csv", &b"key"[..]),
        ] {
            let mut header = tar::Header::new_gnu();
            header.set_size(data.len() as u64);
            header.set_mode(0o644);
            header.set_cksum();
            tar.append_data(&mut header, name, data).unwrap();
        }
        tar.into_inner().unwrap().finish().unwrap();
    }

    #[test]
    fn a_zip_installs_complete_and_is_then_listed_as_installed() {
        let dir = scratch("zip");
        let root = Root::at(&dir);
        let archive = dir.join("game.zip");
        game_zip(&archive, true);
        install_archive(&root, "0.2.0", &archive).unwrap();

        assert!(is_installed(&root, "0.2.0"));
        assert!(
            root.version_dir("0.2.0")
                .join("assets/map/states.csv")
                .is_file()
        );
        assert!(
            !root.versions().join(".incoming-0.2.0").exists(),
            "scratch folder is gone"
        );
        assert_eq!(installed_versions(&root), ["0.2.0"]);
        assert!(size_on_disk(&root, "0.2.0") >= 6);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_tar_gz_installs_the_same_way() {
        let dir = scratch("tar");
        let root = Root::at(&dir);
        let archive = dir.join("game.tar.gz");
        game_tar_gz(&archive);
        install_archive(&root, "0.3.0", &archive).unwrap();
        assert!(is_installed(&root, "0.3.0"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_failed_install_leaves_nothing_behind_and_does_not_count_as_installed() {
        let dir = scratch("fail");
        let root = Root::at(&dir);
        let broken = dir.join("broken.zip");
        fs::write(&broken, b"this is not a zip").unwrap();
        assert!(install_archive(&root, "0.2.0", &broken).is_err());
        assert!(!root.version_dir("0.2.0").exists());
        assert!(!root.versions().join(".incoming-0.2.0").exists());
        assert!(!is_installed(&root, "0.2.0"));

        // An archive without the executable is also refused.
        let no_exe = dir.join("no-exe.zip");
        game_zip(&no_exe, false);
        assert!(
            install_archive(&root, "0.2.0", &no_exe)
                .unwrap_err()
                .contains("does not contain")
        );
        assert!(!root.version_dir("0.2.0").exists());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn reinstalling_replaces_the_old_build_whole() {
        let dir = scratch("replace");
        let root = Root::at(&dir);
        let archive = dir.join("game.zip");
        game_zip(&archive, true);
        install_archive(&root, "dev", &archive).unwrap();
        fs::write(root.version_dir("dev").join("stale-file"), b"old").unwrap();
        install_archive(&root, "dev", &archive).unwrap();
        assert!(!root.version_dir("dev").join("stale-file").exists());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn removing_a_version_never_touches_a_world() {
        let dir = scratch("remove");
        let root = Root::at(&dir);
        let archive = dir.join("game.zip");
        game_zip(&archive, true);
        install_archive(&root, "0.2.0", &archive).unwrap();
        fs::create_dir_all(root.saves()).unwrap();
        fs::write(root.saves().join("My World.mocsave"), b"world").unwrap();

        remove(&root, "0.2.0").unwrap();
        assert!(!is_installed(&root, "0.2.0"));
        assert!(
            root.saves().join("My World.mocsave").is_file(),
            "your worlds are untouched"
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_version_name_can_never_be_a_path() {
        for hostile in ["", ".", "..", "../x", "a/b", "a\\b", ".hidden", "C:x"] {
            assert!(!is_safe_version_name(hostile), "{hostile}");
        }
        let root = Root::at(std::env::temp_dir().join("moc-launcher-nope"));
        assert!(remove(&root, "../saves").is_err());
        assert!(is_safe_version_name("0.2.0") && is_safe_version_name("dev"));
    }

    #[test]
    fn deleting_the_folder_by_hand_uninstalls_it_with_no_index_to_disagree() {
        let dir = scratch("hand");
        let root = Root::at(&dir);
        let archive = dir.join("game.zip");
        game_zip(&archive, true);
        install_archive(&root, "0.2.0", &archive).unwrap();
        fs::remove_dir_all(root.version_dir("0.2.0")).unwrap();
        assert!(installed_versions(&root).is_empty());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn installed_versions_sort_newest_first_with_dev_last() {
        let dir = scratch("order");
        let root = Root::at(&dir);
        let archive = dir.join("game.zip");
        game_zip(&archive, true);
        for v in ["0.9.0", "dev", "0.10.0", "0.1.0"] {
            install_archive(&root, v, &archive).unwrap();
        }
        assert_eq!(
            installed_versions(&root),
            ["0.10.0", "0.9.0", "0.1.0", "dev"]
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_tar_entry_that_escapes_the_destination_is_not_written() {
        let dir = scratch("escape");
        let archive = dir.join("evil.tar.gz");
        {
            let file = fs::File::create(&archive).unwrap();
            let encoder = flate2::write::GzEncoder::new(file, flate2::Compression::fast());
            let mut tar = tar::Builder::new(encoder);
            let data = b"pwned";
            let mut header = tar::Header::new_gnu();
            header.set_size(data.len() as u64);
            header.set_mode(0o644);
            // Write the hostile name straight into the header, past the builder's own checks.
            let name = b"../escaped.txt";
            header.as_old_mut().name[..name.len()].copy_from_slice(name);
            header.set_cksum();
            tar.append(&header, &data[..]).unwrap();
            tar.into_inner().unwrap().finish().unwrap();
        }
        let destination = dir.join("out");
        fs::create_dir_all(&destination).unwrap();
        let _ = extract(&archive, &destination);
        assert!(!dir.join("escaped.txt").exists());
        let _ = fs::remove_dir_all(&dir);
    }
}
