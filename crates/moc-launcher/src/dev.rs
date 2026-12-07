//! The rolling dev build.
//!
//! Every push to `main` is published as one fixed release tagged `dev`, replaced
//! each time, with a `dev-manifest.json` of `{"commit": "<full 40-char sha>"}`.
//! A release's name or date cannot reliably say "same commit as what's on disk";
//! the sha can. It is off by default: an untested build should not be one click
//! away for someone who didn't ask for it.

use std::fs;

use serde::Deserialize;

use crate::paths::Root;

#[derive(Deserialize)]
struct Manifest {
    commit: String,
}

/// Reads the commit out of a dev manifest.
pub fn parse_manifest(json: &[u8]) -> Result<String, String> {
    let manifest: Manifest =
        serde_json::from_slice(json).map_err(|e| format!("unreadable dev manifest: {e}"))?;
    let commit = manifest.commit.trim().to_owned();
    if commit.is_empty() {
        return Err("the dev manifest names no commit".to_owned());
    }
    Ok(commit)
}

/// The first characters of a commit, for showing in the UI.
pub fn short(commit: &str) -> &str {
    &commit[..commit.len().min(7)]
}

/// The commit the installed dev build was made from, if the launcher recorded it.
pub fn installed_commit(root: &Root) -> Option<String> {
    fs::read_to_string(root.dev_commit_file())
        .ok()
        .map(|text| text.trim().to_owned())
        .filter(|text| !text.is_empty())
}

/// Records the commit just installed. The commit isn't knowable from the archive,
/// and the game executable carries no version string for it.
pub fn record_commit(root: &Root, commit: &str) -> std::io::Result<()> {
    fs::write(root.dev_commit_file(), commit)
}

/// What the dev panel and the banner say, from one function so they can't disagree.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DevStatus {
    /// Nothing installed.
    Download,
    /// Installed, and the same commit as the latest.
    UpToDate,
    /// Installed and different, or the installed commit was never recorded (a
    /// failed record keeps offering an update until a later install records it).
    UpdateAvailable,
}

pub fn status(installed: bool, installed_commit: Option<&str>, latest: Option<&str>) -> DevStatus {
    if !installed {
        return DevStatus::Download;
    }
    match (installed_commit, latest) {
        (Some(have), Some(latest)) if have == latest => DevStatus::UpToDate,
        (_, Some(_)) => DevStatus::UpdateAvailable,
        // The latest isn't known (offline, or none published): nothing to offer.
        (_, None) => DevStatus::UpToDate,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_manifest_gives_the_commit() {
        let sha = "0123456789abcdef0123456789abcdef01234567";
        let json = format!(r#"{{"commit": "{sha}"}}"#);
        assert_eq!(parse_manifest(json.as_bytes()).unwrap(), sha);
        assert_eq!(short(sha), "0123456");
        assert!(parse_manifest(b"{}").is_err());
        assert!(parse_manifest(br#"{"commit": " "}"#).is_err());
    }

    #[test]
    fn download_up_to_date_or_update_available() {
        assert_eq!(status(false, None, Some("a")), DevStatus::Download);
        assert_eq!(status(true, Some("a"), Some("a")), DevStatus::UpToDate);
        assert_eq!(
            status(true, Some("a"), Some("b")),
            DevStatus::UpdateAvailable
        );
        // Never recorded: keep offering the update until a later install records it.
        assert_eq!(status(true, None, Some("b")), DevStatus::UpdateAvailable);
        // Unknown latest (offline, or never published): nothing to offer.
        assert_eq!(status(true, Some("a"), None), DevStatus::UpToDate);
    }

    #[test]
    fn the_installed_commit_survives_a_round_trip_through_the_marker_file() {
        let dir = crate::install::tests::scratch("dev");
        let root = Root::at(&dir);
        assert_eq!(installed_commit(&root), None);
        fs::create_dir_all(root.version_dir("dev")).unwrap();
        record_commit(&root, "abc123").unwrap();
        assert_eq!(installed_commit(&root).as_deref(), Some("abc123"));
        let _ = fs::remove_dir_all(&dir);
    }
}
