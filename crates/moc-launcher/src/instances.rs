//! Instances: named, editable launch configurations.
//!
//! An instance says which installed version to run and any extra command-line
//! arguments. Worlds are not owned by an instance (every instance reads and
//! writes the same `saves/`); the instance's own folder holds only what that
//! instance keeps for itself.
//!
//! Name and version both change (rename it; update its game version), so neither
//! can mean "the same instance". Each instance therefore has a permanent hidden
//! `id`, which the game is started with as `--instance <id>`.

use std::collections::HashSet;
use std::fs;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::paths::Root;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Instance {
    /// Permanent hidden identity, independent of name and version.
    #[serde(default)]
    pub id: String,
    /// Editable label.
    pub name: String,
    /// Which folder under `versions/` to run. May name a version that isn't
    /// downloaded; then Play is disabled with an explanation.
    #[serde(default)]
    pub version: String,
    /// Free text, split on whitespace and appended: an escape hatch for flags the
    /// launcher doesn't model.
    #[serde(default)]
    pub extra_args: String,
}

/// Everything the launcher remembers: the instance list and the dev-builds toggle.
/// Every field has a default, so a file written by an older launcher still loads.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Settings {
    #[serde(default)]
    pub enable_dev_builds: bool,
    #[serde(default)]
    pub instances: Vec<Instance>,
}

static COUNTER: AtomicU64 = AtomicU64::new(0);

/// A new id: from the clock plus a counter, letters and digits only.
pub fn new_id() -> String {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let count = COUNTER.fetch_add(1, Ordering::Relaxed);
    format!("i{now:x}{count:x}")
}

/// The same reduction the game applies to an id from the command line: letters,
/// digits, `_` and `-`, at most 64, `..` becomes `__`. The id reaches the
/// filesystem from an editable file and from the command line, so both ends
/// reduce it and neither trusts the other to have done so.
pub fn safe_id(raw: &str) -> Option<String> {
    let cleaned: String = raw
        .replace("..", "__")
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
                c
            } else {
                '_'
            }
        })
        .take(64)
        .collect();
    (!cleaned.trim_matches('_').is_empty()).then_some(cleaned)
}

impl Settings {
    /// Loads the settings. A missing or corrupt file simply loads as empty: it is
    /// pure configuration that takes seconds to recreate, so the launcher starts
    /// instead of refusing. Returns whether the file needs saving (ids were
    /// assigned or repaired).
    pub fn load(path: &Path) -> (Self, bool) {
        let mut settings: Settings = fs::read(path)
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default();
        let changed = settings.assign_ids();
        (settings, changed)
    }

    /// Gives every instance a usable, unique id. Two entries sharing an id (a
    /// hand-copied entry) are split: the first keeps it and the other gets a new
    /// one, otherwise they would share controls.
    fn assign_ids(&mut self) -> bool {
        let mut seen = HashSet::new();
        let mut changed = false;
        for instance in &mut self.instances {
            let usable = safe_id(&instance.id).filter(|id| *id == instance.id);
            match usable {
                Some(id) if seen.insert(id.clone()) => {}
                _ => {
                    instance.id = new_id();
                    seen.insert(instance.id.clone());
                    changed = true;
                }
            }
        }
        changed
    }

    /// Writes the settings: to a temporary file, then renamed into place.
    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let temporary = path.with_extension("json.tmp");
        fs::write(
            &temporary,
            serde_json::to_vec_pretty(self).map_err(std::io::Error::other)?,
        )?;
        fs::rename(&temporary, path)
    }

    /// Adds an instance. A duplicate name gets a counter (`Main (2)`) rather than
    /// being refused. The version defaults to the newest *installed* one, else the
    /// newest published one, else `unknown`.
    pub fn add(
        &mut self,
        name: &str,
        installed_newest: Option<&str>,
        published_newest: Option<&str>,
    ) -> &Instance {
        let id = new_id();
        let name = self.unique_name(name);
        let version = installed_newest
            .or(published_newest)
            .unwrap_or("unknown")
            .to_owned();
        self.instances.push(Instance {
            id,
            name,
            version,
            extra_args: String::new(),
        });
        self.instances.last().expect("just pushed")
    }

    /// `base`, or `base (2)`, `base (3)`… so that no two instances share a name.
    pub fn unique_name(&self, base: &str) -> String {
        let base = base.trim();
        let base = if base.is_empty() { "Instance" } else { base };
        let taken: HashSet<&str> = self.instances.iter().map(|i| i.name.as_str()).collect();
        if !taken.contains(base) {
            return base.to_owned();
        }
        (2..)
            .map(|n| format!("{base} ({n})"))
            .find(|candidate| !taken.contains(candidate.as_str()))
            .expect("an unused number exists")
    }

    /// Removes the entry and its `instances/<id>/` folder. Never a version or a
    /// world: only what that instance kept for itself.
    pub fn delete(&mut self, root: &Root, id: &str) -> std::io::Result<()> {
        self.instances.retain(|instance| instance.id != id);
        if let Some(safe) = safe_id(id).filter(|safe| safe == id) {
            let directory = root.instance_dir(&safe);
            if directory.is_dir() {
                fs::remove_dir_all(directory)?;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::install::tests::scratch;

    #[test]
    fn a_missing_or_corrupt_file_loads_as_empty() {
        let dir = scratch("settings-missing");
        let (settings, changed) = Settings::load(&dir.join("nope.json"));
        assert_eq!(settings, Settings::default());
        assert!(!changed);

        let broken = dir.join("broken.json");
        fs::write(&broken, b"{ not json").unwrap();
        assert_eq!(Settings::load(&broken).0, Settings::default());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_file_from_an_older_launcher_still_loads_with_defaults() {
        let dir = scratch("settings-old");
        let path = dir.join("settings.json");
        fs::write(&path, br#"{"instances":[{"name":"Main"}]}"#).unwrap();
        let (settings, changed) = Settings::load(&path);
        assert_eq!(settings.instances.len(), 1);
        assert!(!settings.enable_dev_builds);
        assert!(settings.instances[0].version.is_empty());
        assert!(
            changed,
            "an instance with no id gets one, and the file is saved"
        );
        assert!(!settings.instances[0].id.is_empty());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn two_entries_sharing_an_id_are_split() {
        let mut settings = Settings {
            enable_dev_builds: false,
            instances: vec![
                Instance {
                    id: "same".into(),
                    name: "A".into(),
                    version: String::new(),
                    extra_args: String::new(),
                },
                Instance {
                    id: "same".into(),
                    name: "B".into(),
                    version: String::new(),
                    extra_args: String::new(),
                },
            ],
        };
        assert!(settings.assign_ids());
        assert_eq!(settings.instances[0].id, "same", "the first keeps it");
        assert_ne!(settings.instances[1].id, "same");
    }

    #[test]
    fn a_hostile_id_in_the_file_is_replaced_before_it_can_reach_the_filesystem() {
        let mut settings = Settings {
            enable_dev_builds: false,
            instances: vec![Instance {
                id: "../../saves".into(),
                name: "X".into(),
                version: String::new(),
                extra_args: String::new(),
            }],
        };
        assert!(settings.assign_ids());
        assert!(
            settings.instances[0]
                .id
                .chars()
                .all(|c| c.is_ascii_alphanumeric())
        );
    }

    #[test]
    fn settings_round_trip_through_the_file() {
        let dir = scratch("settings-roundtrip");
        let path = dir.join("launcher/settings.json");
        let mut settings = Settings::default();
        settings.enable_dev_builds = true;
        settings.add("Main", Some("0.2.0"), Some("0.3.0"));
        settings.save(&path).unwrap();
        let (loaded, changed) = Settings::load(&path);
        assert_eq!(loaded, settings);
        assert!(!changed);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_duplicate_name_gets_a_counter_instead_of_being_refused() {
        let mut settings = Settings::default();
        settings.add("Main", None, None);
        settings.add("Main", None, None);
        settings.add("Main", None, None);
        let names: Vec<_> = settings.instances.iter().map(|i| i.name.as_str()).collect();
        assert_eq!(names, ["Main", "Main (2)", "Main (3)"]);
        assert_eq!(settings.unique_name("  "), "Instance");
    }

    #[test]
    fn a_new_instance_prefers_the_newest_installed_then_the_newest_published_then_unknown() {
        let mut settings = Settings::default();
        assert_eq!(
            settings.add("a", Some("0.1.0"), Some("0.2.0")).version,
            "0.1.0"
        );
        assert_eq!(settings.add("b", None, Some("0.2.0")).version, "0.2.0");
        assert_eq!(settings.add("c", None, None).version, "unknown");
    }

    #[test]
    fn ids_are_unique_and_filesystem_safe() {
        let ids: HashSet<String> = (0..1000).map(|_| new_id()).collect();
        assert_eq!(ids.len(), 1000);
        assert!(
            ids.iter()
                .all(|id| safe_id(id).as_deref() == Some(id.as_str()))
        );
    }

    #[test]
    fn the_launcher_and_the_game_reduce_ids_the_same_way() {
        for raw in [
            "abc123",
            "../../etc",
            "a b",
            "..",
            "",
            "x".repeat(100).as_str(),
            "ünï",
        ] {
            assert_eq!(safe_id(raw), game_side(raw), "{raw:?}");
        }
        // The game's own rule, repeated here as the specification both must meet.
        fn game_side(raw: &str) -> Option<String> {
            let cleaned: String = raw
                .replace("..", "__")
                .chars()
                .map(|c| {
                    if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
                        c
                    } else {
                        '_'
                    }
                })
                .take(64)
                .collect();
            (!cleaned.trim_matches('_').is_empty()).then_some(cleaned)
        }
    }

    #[test]
    fn deleting_an_instance_removes_its_folder_only() {
        let dir = scratch("instance-delete");
        let root = Root::at(&dir);
        let mut settings = Settings::default();
        let id = settings.add("Main", None, None).id.clone();
        fs::create_dir_all(root.instance_dir(&id)).unwrap();
        fs::write(root.instance_dir(&id).join("keys"), b"x").unwrap();
        fs::create_dir_all(root.saves()).unwrap();
        fs::write(root.saves().join("w.mocsave"), b"w").unwrap();
        fs::create_dir_all(root.version_dir("0.1.0")).unwrap();

        settings.delete(&root, &id).unwrap();
        assert!(settings.instances.is_empty());
        assert!(!root.instance_dir(&id).exists());
        assert!(root.saves().join("w.mocsave").exists());
        assert!(root.version_dir("0.1.0").exists());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_hostile_id_cannot_delete_outside_instances() {
        let dir = scratch("instance-hostile");
        let root = Root::at(&dir);
        fs::create_dir_all(root.saves()).unwrap();
        fs::write(root.saves().join("w.mocsave"), b"w").unwrap();
        let mut settings = Settings::default();
        settings.delete(&root, "../saves").unwrap();
        settings.delete(&root, "..").unwrap();
        assert!(root.saves().join("w.mocsave").exists());
        let _ = fs::remove_dir_all(&dir);
    }
}
