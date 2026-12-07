//! The launcher updating itself.
//!
//! This is the one thing in the system that replaces a running executable, and it
//! is deliberately fenced in. The launcher is a small binary whose entire job is
//! managing installs; the swap happens seconds after startup with nothing else
//! running; failure leaves a working launcher; and no game install depends on it,
//! because game builds live in `versions/` and are never swapped in place.
//!
//! The manifest is read from a branch, not from release tags:
//! `{"version": "...", "assets": {"<target>": "<url>"}, "notes": "optional"}`.
//! Because it is keyed to the branch, a launcher fix never triggers a game
//! version, and the workflow writes the manifest back only after the release
//! exists, so it can never point at a download that isn't there yet.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::AtomicU64;

use serde::Deserialize;

use crate::install;
use crate::net;
use crate::paths::Root;
use crate::version;

#[derive(Debug, Clone, Deserialize)]
pub struct Manifest {
    pub version: String,
    #[serde(default)]
    pub assets: BTreeMap<String, String>,
    #[serde(default)]
    pub notes: Option<String>,
}

pub fn parse_manifest(json: &[u8]) -> Result<Manifest, String> {
    serde_json::from_slice(json).map_err(|e| format!("unreadable launcher manifest: {e}"))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Decision {
    /// Not strictly newer: silently nothing to do.
    UpToDate,
    /// Newer, with a download for this platform.
    Available {
        version: String,
        url: String,
        notes: Option<String>,
    },
    /// Newer, but not built for this platform. The correct outcome when that
    /// platform's build failed: not an error, and not an offer of a broken download.
    NoBuild { version: String },
}

/// Decides what to do with a manifest. A pure function, so every case is a test.
pub fn decide(current: &str, manifest: &Manifest, target: &str) -> Decision {
    if !version::is_newer(&manifest.version, current) {
        return Decision::UpToDate;
    }
    match manifest.assets.get(target) {
        Some(url) => Decision::Available {
            version: manifest.version.clone(),
            url: url.clone(),
            notes: manifest.notes.clone(),
        },
        None => Decision::NoBuild {
            version: manifest.version.clone(),
        },
    }
}

/// Downloads the new launcher into `launcher/staged/new/`, checks it, and swaps
/// it over the running executable. The new version takes effect at the next start.
pub fn stage_and_swap(root: &Root, url: &str, archive_name: &str) -> Result<(), String> {
    let staged = root.staged();
    let _ = fs::remove_dir_all(&staged);
    let result = (|| {
        let new = staged.join("new");
        fs::create_dir_all(&new).map_err(|e| format!("could not create {}: {e}", new.display()))?;
        let archive = staged.join(archive_name);
        let mut file =
            fs::File::create(&archive).map_err(|e| format!("could not write the download: {e}"))?;
        net::download(url, &mut file, &Arc::new(AtomicU64::new(0))).map_err(|e| e.to_string())?;
        drop(file);
        install::extract(&archive, &new)?;
        let exe = new.join(launcher_exe_name());
        if !exe.is_file() {
            return Err(format!(
                "the update does not contain {}",
                launcher_exe_name()
            ));
        }
        swap(&exe)
    })();
    let _ = fs::remove_dir_all(&staged);
    result
}

fn launcher_exe_name() -> &'static str {
    if cfg!(windows) {
        "moc-launcher.exe"
    } else {
        "moc-launcher"
    }
}

fn swap(new_exe: &Path) -> Result<(), String> {
    self_replace::self_replace(new_exe).map_err(|e| format!("could not replace the launcher: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn manifest(version: &str, targets: &[&str]) -> Manifest {
        Manifest {
            version: version.into(),
            assets: targets
                .iter()
                .map(|t| ((*t).to_owned(), format!("https://x/{t}")))
                .collect(),
            notes: Some("fixes".into()),
        }
    }

    #[test]
    fn not_strictly_newer_is_up_to_date_silently() {
        let m = manifest("0.1.0", &["x86_64-pc-windows-msvc"]);
        assert_eq!(
            decide("0.1.0", &m, "x86_64-pc-windows-msvc"),
            Decision::UpToDate
        );
        assert_eq!(
            decide("0.2.0", &m, "x86_64-pc-windows-msvc"),
            Decision::UpToDate
        );
    }

    #[test]
    fn newer_with_a_build_for_this_platform_is_offered() {
        let m = manifest(
            "0.2.0",
            &["x86_64-pc-windows-msvc", "x86_64-unknown-linux-gnu"],
        );
        assert_eq!(
            decide("0.1.0", &m, "x86_64-unknown-linux-gnu"),
            Decision::Available {
                version: "0.2.0".into(),
                url: "https://x/x86_64-unknown-linux-gnu".into(),
                notes: Some("fixes".into()),
            }
        );
    }

    #[test]
    fn newer_but_not_built_for_this_platform_is_no_build_not_an_error() {
        let m = manifest("0.2.0", &["x86_64-pc-windows-msvc"]);
        assert_eq!(
            decide("0.1.0", &m, "aarch64-apple-darwin"),
            Decision::NoBuild {
                version: "0.2.0".into()
            }
        );
    }

    #[test]
    fn the_manifest_reads_with_or_without_notes() {
        let m = parse_manifest(br#"{"version":"1.0.0","assets":{"a":"u"}}"#).unwrap();
        assert_eq!(m.notes, None);
        assert!(parse_manifest(b"<html>").is_err());
    }
}
