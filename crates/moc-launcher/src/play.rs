//! Pressing Play.

use std::path::PathBuf;
use std::process::{Child, Command};

use crate::install;
use crate::instances::{Instance, safe_id};
use crate::paths::Root;

/// What to run: the version's executable, the arguments in order, and the
/// working directory.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlayCommand {
    pub exe: PathBuf,
    pub args: Vec<String>,
    /// The version's own folder, so anything the game writes relative to its
    /// working directory (a crash log, a screenshot) stays with the build that
    /// produced it, and the game finds `assets/` beside its executable.
    pub cwd: PathBuf,
}

/// Builds the command for an instance, or says why it can't be started.
///
/// Arguments go in this order: `--instance <id>`, then the extra arguments.
pub fn command_for(root: &Root, instance: &Instance) -> Result<PlayCommand, String> {
    if !install::is_installed(root, &instance.version) {
        return Err(format!(
            "Version {} isn't downloaded yet - install it from the Versions tab.",
            if instance.version.is_empty() {
                "(none)"
            } else {
                &instance.version
            }
        ));
    }
    let mut args = Vec::new();
    if let Some(id) = safe_id(&instance.id).filter(|id| *id == instance.id) {
        args.push("--instance".to_owned());
        args.push(id);
    }
    args.extend(instance.extra_args.split_whitespace().map(str::to_owned));
    Ok(PlayCommand {
        exe: root.game_exe(&instance.version),
        args,
        cwd: root.version_dir(&instance.version),
    })
}

/// Builds the command that opens a version's map editor, or says why it can't be.
///
/// The editor is shipped beside the game in every build, and finds the `assets/` folder
/// beside it, so it is started in the version's own folder like the game is. It edits
/// that version's own content, which is not shared with any other version.
pub fn editor_command(root: &Root, version: &str) -> Result<PlayCommand, String> {
    if !install::is_installed(root, version) {
        return Err(format!(
            "Version {} isn't downloaded yet - install it from the Versions tab.",
            if version.is_empty() {
                "(none)"
            } else {
                version
            }
        ));
    }
    if !root.editor_exe(version).is_file() {
        return Err(format!(
            "Version {version} has no map editor in it. Older builds were published without one."
        ));
    }
    Ok(PlayCommand {
        exe: root.editor_exe(version),
        args: Vec::new(),
        cwd: root.version_dir(version),
    })
}

/// Starts the game and returns its handle. A crash never takes the launcher down:
/// the caller only waits on the child.
pub fn spawn(command: &PlayCommand) -> std::io::Result<Child> {
    Command::new(&command.exe)
        .args(&command.args)
        .current_dir(&command.cwd)
        .spawn()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::install::tests::{game_zip, scratch};

    fn instance(id: &str, version: &str, extra: &str) -> Instance {
        Instance {
            id: id.into(),
            name: "Main".into(),
            version: version.into(),
            extra_args: extra.into(),
        }
    }

    #[test]
    fn nothing_starts_if_the_build_is_not_on_disk() {
        let dir = scratch("play-missing");
        let root = Root::at(&dir);
        let error = command_for(&root, &instance("abc", "0.2.0", "")).unwrap_err();
        assert!(error.contains("0.2.0") && error.contains("Versions tab"));
        assert!(command_for(&root, &instance("abc", "", "")).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_command_is_instance_first_then_extra_arguments_in_the_versions_own_folder() {
        let dir = scratch("play-command");
        let root = Root::at(&dir);
        let archive = dir.join("g.zip");
        game_zip(&archive, true);
        install::install_archive(&root, "0.2.0", &archive).unwrap();

        let command = command_for(&root, &instance("abc123", "0.2.0", "  --foo   bar ")).unwrap();
        assert_eq!(command.args, ["--instance", "abc123", "--foo", "bar"]);
        assert_eq!(command.cwd, root.version_dir("0.2.0"));
        assert_eq!(command.exe, root.game_exe("0.2.0"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_map_editor_opens_from_the_versions_own_folder() {
        let dir = scratch("play-editor");
        let root = Root::at(&dir);
        let archive = dir.join("g.zip");
        game_zip(&archive, true);
        install::install_archive(&root, "0.2.0", &archive).unwrap();

        // A build without an editor in it says so, and does not try.
        let error = editor_command(&root, "0.2.0").unwrap_err();
        assert!(error.contains("no map editor"), "{error}");

        // Once there is one beside the game, it is started in the version's folder.
        std::fs::write(root.editor_exe("0.2.0"), b"editor").unwrap();
        let command = editor_command(&root, "0.2.0").unwrap();
        assert_eq!(command.exe, root.editor_exe("0.2.0"));
        assert_eq!(command.cwd, root.version_dir("0.2.0"));
        assert!(command.args.is_empty());

        // Nothing is started for a version that is not on disk.
        let missing = editor_command(&root, "9.9.9").unwrap_err();
        assert!(missing.contains("Versions tab"));
        assert!(editor_command(&root, "").is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_hostile_id_is_never_passed_to_the_game() {
        let dir = scratch("play-hostile");
        let root = Root::at(&dir);
        let archive = dir.join("g.zip");
        game_zip(&archive, true);
        install::install_archive(&root, "0.2.0", &archive).unwrap();
        let command = command_for(&root, &instance("../../x", "0.2.0", "")).unwrap();
        assert!(!command.args.iter().any(|a| a.contains("..")));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
