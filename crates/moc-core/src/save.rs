//! Save file format and on-disk save management.
//!
//! # Format
//!
//! A save is a small uncompressed header followed by the compressed state:
//!
//! ```text
//! offset  size  contents
//! 0       8     magic  b"MOCSAVE\x1a"
//! 8       4     u32 LE  format version
//! 12      4     u32 LE  metadata length N
//! 16      N     metadata, JSON, uncompressed
//! 16+N    ...   game state, JSON, gzip-compressed
//! ```
//!
//! Keeping the metadata uncompressed and up front is what lets the load screen
//! list dozens of saves — with dates, scenarios and play length — by reading a
//! few hundred bytes from each file instead of inflating full game states.
//!
//! JSON is used for the body because at this stage a readable, diffable save is
//! worth far more than a compact one, and gzip removes most of the size cost.
//! [`FORMAT_VERSION`] exists so that switching the body to a binary encoding
//! later is a version bump with a migration path, not a break.

use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use flate2::Compression;
use flate2::read::GzDecoder;
use flate2::write::GzEncoder;
use serde::{Deserialize, Serialize};

use crate::country::CountryTag;
use crate::date::Date;
use crate::scenario::ScenarioId;
use crate::state::GameState;

/// Identifies our files and rejects anything else before parsing begins.
const MAGIC: &[u8; 8] = b"MOCSAVE\x1a";

/// Current save format version. Bump on any incompatible layout change, and when
/// the change is one an older save can be carried across, add a migration.
pub const FORMAT_VERSION: u32 = 3;

/// The oldest format this build can still carry forward. Anything older is
/// refused, and everything from here up to [`FORMAT_VERSION`] is migrated.
pub const OLDEST_READABLE_FORMAT: u32 = 2;

/// One step of carrying a save forward: it rewrites the body of a save written
/// at format `n` into the body of format `n + 1`. Most bumps need none, because
/// every new field has a default; they exist for the changes that do not.
pub type Migration = fn(&mut serde_json::Value);

/// `MIGRATIONS[i]` brings a body at format `OLDEST_READABLE_FORMAT + i` up to the
/// next one.
const MIGRATIONS: &[Migration] = &[drop_overlay_ownership];

/// Format 2 to 3: province ownership became one dynamic table in the game.
///
/// Format 2 recorded who owned what as a sparse overlay on the map's own borders
/// (`province_owners` as an object, plus `country_owner` redirects). An overlay
/// means nothing without the map it sat on, and a save file has no map, so it
/// cannot be carried across here: both are dropped, and the game seeds the table
/// from the map's borders when it finds it empty. A format-2 save therefore
/// resumes with the map's original borders, and loses any annexes it had made.
fn drop_overlay_ownership(body: &mut serde_json::Value) {
    if let Some(object) = body.as_object_mut() {
        object.remove("province_owners");
        object.remove("country_owner");
    }
}

/// Extension used for save files on disk.
pub const SAVE_EXTENSION: &str = "mocsave";

/// Refuses to allocate for a metadata length that a corrupt or hostile file
/// claims. Real metadata is well under a kilobyte.
const MAX_METADATA_BYTES: u32 = 1 << 20;

#[derive(Debug, thiserror::Error)]
pub enum SaveError {
    #[error("save i/o failed for `{path}`: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("`{0}` is not a March of Civilizations save file")]
    BadMagic(PathBuf),
    #[error(
        "`{path}` was written by save format version {found}, but this build reads version {expected}"
    )]
    UnsupportedVersion {
        path: PathBuf,
        found: u32,
        expected: u32,
    },
    #[error("`{path}` is truncated or corrupt")]
    Corrupt { path: PathBuf },
    #[error("could not decode `{path}`: {source}")]
    Decode {
        path: PathBuf,
        #[source]
        source: serde_json::Error,
    },
    #[error("could not encode save: {0}")]
    Encode(#[source] serde_json::Error),
    #[error("`{0}` is not usable as a save name")]
    InvalidName(String),
    #[error("could not determine a location for save files on this system")]
    NoSaveDirectory,
}

type Result<T> = std::result::Result<T, SaveError>;

/// The header of a save: enough to describe it in a list without loading it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SaveMetadata {
    /// Version of the game that wrote the file, for diagnosing old saves.
    pub game_version: String,
    /// Player-facing name of the save.
    pub name: String,
    pub scenario: ScenarioId,
    /// In-game date at the moment of saving.
    pub date: Date,
    pub player_tag: Option<CountryTag>,
    /// Player country's name, denormalised so the list needs no state load.
    pub player_name: Option<String>,
    pub days_elapsed: u64,
    /// Wall-clock save time, as seconds since the Unix epoch.
    pub saved_at: u64,
}

impl SaveMetadata {
    fn describe(name: &str, state: &GameState) -> Self {
        Self {
            game_version: env!("CARGO_PKG_VERSION").to_owned(),
            name: name.to_owned(),
            scenario: state.scenario,
            date: state.date,
            player_tag: state.player,
            player_name: state.player_country().map(|c| c.name.clone()),
            days_elapsed: state.days_elapsed,
            saved_at: SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_secs())
                .unwrap_or(0),
        }
    }
}

/// How a save's format compares with the build reading it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SaveCompat {
    /// Written by this build's format.
    Current,
    /// Written by an older format; it is carried forward on load and rewritten
    /// at once, so the file on disk never claims to be older than it is.
    Older,
    /// Written by a newer game. Loading it here would save it back in the older
    /// format and silently drop what the newer game stored, so it is refused;
    /// the list still shows it, greyed out, so it never looks like it vanished.
    Newer,
}

impl SaveCompat {
    fn of(format: u32, current: u32) -> Self {
        match format.cmp(&current) {
            std::cmp::Ordering::Equal => Self::Current,
            std::cmp::Ordering::Less => Self::Older,
            std::cmp::Ordering::Greater => Self::Newer,
        }
    }
}

/// A save file on disk, as shown in the load game list.
#[derive(Debug, Clone)]
pub struct SaveSlot {
    pub path: PathBuf,
    pub metadata: SaveMetadata,
    /// The format the file was written in.
    pub format: u32,
    pub compat: SaveCompat,
}

/// Encodes a full save — header and compressed body — into a byte buffer.
pub fn encode(name: &str, state: &GameState) -> Result<Vec<u8>> {
    encode_parts(FORMAT_VERSION, &SaveMetadata::describe(name, state), state)
}

/// Encodes a save from an already-built header, at a given format number.
fn encode_parts(format: u32, metadata: &SaveMetadata, state: &GameState) -> Result<Vec<u8>> {
    let name = metadata.name.as_str();
    let metadata_json = serde_json::to_vec(&metadata).map_err(SaveError::Encode)?;
    let state_json = serde_json::to_vec(state).map_err(SaveError::Encode)?;

    let mut encoder = GzEncoder::new(Vec::new(), Compression::default());
    encoder
        .write_all(&state_json)
        .and_then(|()| encoder.finish())
        .map(|compressed| {
            let mut out = Vec::with_capacity(16 + metadata_json.len() + compressed.len());
            out.extend_from_slice(MAGIC);
            out.extend_from_slice(&format.to_le_bytes());
            out.extend_from_slice(&(metadata_json.len() as u32).to_le_bytes());
            out.extend_from_slice(&metadata_json);
            out.extend_from_slice(&compressed);
            out
        })
        .map_err(|source| SaveError::Io {
            path: PathBuf::from(name),
            source,
        })
}

/// Reads just the metadata header, without inflating the game state.
pub fn decode_metadata(bytes: &[u8], path: &Path) -> Result<SaveMetadata> {
    let (_, metadata, _) = split_header(bytes, path)?;
    Ok(metadata)
}

/// A decoded save, and whether it had to be carried forward from an older format.
#[derive(Debug)]
struct Decoded {
    metadata: SaveMetadata,
    state: GameState,
    migrated: bool,
}

/// Decodes a full save into its metadata and game state, carrying an older
/// save forward and refusing a newer one.
pub fn decode(bytes: &[u8], path: &Path) -> Result<(SaveMetadata, GameState)> {
    let decoded = decode_with(
        bytes,
        path,
        FORMAT_VERSION,
        OLDEST_READABLE_FORMAT,
        MIGRATIONS,
    )?;
    Ok((decoded.metadata, decoded.state))
}

/// [`decode`] with the format rules passed in, so migration can be tested
/// without waiting for the real format to change.
fn decode_with(
    bytes: &[u8],
    path: &Path,
    current: u32,
    oldest: u32,
    migrations: &[Migration],
) -> Result<Decoded> {
    let (format, metadata, body) = split_header(bytes, path)?;
    if format > current || format < oldest {
        return Err(SaveError::UnsupportedVersion {
            path: path.to_owned(),
            found: format,
            expected: current,
        });
    }

    let mut state_json = Vec::new();
    GzDecoder::new(body)
        .read_to_end(&mut state_json)
        .map_err(|_| SaveError::Corrupt {
            path: path.to_owned(),
        })?;

    let decode_error = |source| SaveError::Decode {
        path: path.to_owned(),
        source,
    };
    if format == current {
        let state = serde_json::from_slice(&state_json).map_err(decode_error)?;
        return Ok(Decoded {
            metadata,
            state,
            migrated: false,
        });
    }

    // One step per format number, in order, so each migration only ever has to
    // know about the format just before it.
    let mut value: serde_json::Value = serde_json::from_slice(&state_json).map_err(decode_error)?;
    for step in (format - oldest)..(current - oldest) {
        if let Some(migrate) = migrations.get(step as usize) {
            migrate(&mut value);
        }
    }
    let state = serde_json::from_value(value).map_err(decode_error)?;
    Ok(Decoded {
        metadata,
        state,
        migrated: true,
    })
}

/// Validates the fixed header and splits metadata from the compressed body. The
/// format number is returned for the caller to judge: whether a version can be
/// read is a different question from whether the header can be.
fn split_header<'a>(bytes: &'a [u8], path: &Path) -> Result<(u32, SaveMetadata, &'a [u8])> {
    if bytes.len() < 16 {
        return Err(SaveError::Corrupt {
            path: path.to_owned(),
        });
    }
    if &bytes[..8] != MAGIC {
        return Err(SaveError::BadMagic(path.to_owned()));
    }

    let version = u32::from_le_bytes(bytes[8..12].try_into().expect("4 bytes"));

    let metadata_len = u32::from_le_bytes(bytes[12..16].try_into().expect("4 bytes"));
    // Check the claimed length before slicing, so a corrupt file is an error
    // rather than a panic or a huge allocation.
    if metadata_len > MAX_METADATA_BYTES || bytes.len() < 16 + metadata_len as usize {
        return Err(SaveError::Corrupt {
            path: path.to_owned(),
        });
    }

    let split = 16 + metadata_len as usize;
    let metadata =
        serde_json::from_slice(&bytes[16..split]).map_err(|source| SaveError::Decode {
            path: path.to_owned(),
            source,
        })?;
    Ok((version, metadata, &bytes[split..]))
}

/// Turns a player-supplied save name into a safe file stem.
///
/// Rejecting rather than rewriting path separators matters: a name like
/// `../../autoexec` must never be silently turned into a write outside the
/// save directory.
pub fn sanitize_name(name: &str) -> Result<String> {
    let trimmed = name.trim();
    if trimmed.is_empty() || trimmed.len() > 96 {
        return Err(SaveError::InvalidName(name.to_owned()));
    }
    // Reject anything that could escape the save directory or upset a
    // filesystem: separators, drive colons, wildcards and control characters.
    let forbidden = |c: char| {
        matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') || c.is_control()
    };
    if trimmed.contains(forbidden) || trimmed.starts_with('.') {
        return Err(SaveError::InvalidName(name.to_owned()));
    }
    Ok(trimmed.to_owned())
}

/// The one per-user directory everything the game keeps lives under: `saves/`
/// (every world, shared by every version and instance), and, when the launcher
/// is used, `versions/`, `instances/` and `launcher/` beside it. On Windows that
/// is `%APPDATA%\MarchOfCivilizations\data`, on Linux `$XDG_DATA_HOME` or
/// `~/.local/share/MarchOfCivilizations`.
///
/// The launcher computes the same path on its own (it must not depend on the
/// game crates), and a test there holds the two together, so adopting the
/// launcher never strands an existing world.
pub fn data_root() -> Option<PathBuf> {
    directories::ProjectDirs::from("", "", "MarchOfCivilizations")
        .map(|dirs| dirs.data_dir().to_owned())
}

/// Owns the save directory and the operations the UI performs on it.
#[derive(Debug, Clone)]
pub struct SaveManager {
    directory: PathBuf,
}

impl SaveManager {
    /// Uses the platform's standard per-user data directory: `saves` inside
    /// [`data_root`].
    pub fn with_platform_directory() -> Result<Self> {
        let root = data_root().ok_or(SaveError::NoSaveDirectory)?;
        Ok(Self::new(root.join("saves")))
    }

    /// Uses an explicit directory. Useful for portable installs and tests.
    pub fn new(directory: impl Into<PathBuf>) -> Self {
        Self {
            directory: directory.into(),
        }
    }

    pub fn directory(&self) -> &Path {
        &self.directory
    }

    fn ensure_directory(&self) -> Result<()> {
        fs::create_dir_all(&self.directory).map_err(|source| SaveError::Io {
            path: self.directory.clone(),
            source,
        })
    }

    pub fn path_for(&self, name: &str) -> Result<PathBuf> {
        let stem = sanitize_name(name)?;
        Ok(self.directory.join(format!("{stem}.{SAVE_EXTENSION}")))
    }

    /// Writes a save, replacing any existing file with the same name.
    ///
    /// The bytes go to a temporary file that is then renamed into place, so an
    /// interrupted save — a crash, a power loss — cannot leave a half-written
    /// file where a valid one used to be.
    pub fn save(&self, name: &str, state: &GameState) -> Result<PathBuf> {
        self.ensure_directory()?;
        let path = self.path_for(name)?;
        let bytes = encode(name, state)?;

        let temporary = path.with_extension(format!("{SAVE_EXTENSION}.tmp"));
        fs::write(&temporary, &bytes).map_err(|source| SaveError::Io {
            path: temporary.clone(),
            source,
        })?;
        fs::rename(&temporary, &path).map_err(|source| SaveError::Io {
            path: path.clone(),
            source,
        })?;
        Ok(path)
    }

    pub fn load(&self, path: &Path) -> Result<(SaveMetadata, GameState)> {
        self.load_with(path, FORMAT_VERSION, OLDEST_READABLE_FORMAT, MIGRATIONS)
    }

    /// [`load`](Self::load) with the format rules passed in.
    ///
    /// A save carried forward from an older format is written back to disk
    /// straight away, not at the next save: otherwise it could be played for an
    /// hour, crash, and still be an old-format file the next build must migrate
    /// again.
    fn load_with(
        &self,
        path: &Path,
        current: u32,
        oldest: u32,
        migrations: &[Migration],
    ) -> Result<(SaveMetadata, GameState)> {
        let bytes = fs::read(path).map_err(|source| SaveError::Io {
            path: path.to_owned(),
            source,
        })?;
        let decoded = decode_with(&bytes, path, current, oldest, migrations)?;
        if decoded.migrated {
            let mut metadata = decoded.metadata.clone();
            metadata.game_version = env!("CARGO_PKG_VERSION").to_owned();
            let rewritten = encode_parts(current, &metadata, &decoded.state)?;
            let temporary = path.with_extension(format!("{SAVE_EXTENSION}.tmp"));
            fs::write(&temporary, &rewritten)
                .and_then(|()| fs::rename(&temporary, path))
                .map_err(|source| SaveError::Io {
                    path: path.to_owned(),
                    source,
                })?;
            log::info!("migrated `{}` to save format {current}", path.display());
        }
        Ok((decoded.metadata, decoded.state))
    }

    pub fn delete(&self, path: &Path) -> Result<()> {
        fs::remove_file(path).map_err(|source| SaveError::Io {
            path: path.to_owned(),
            source,
        })
    }

    /// Lists every readable save, newest first.
    ///
    /// Files that fail to parse are logged and skipped rather than failing the
    /// whole listing — one corrupt save must not make the load screen unusable.
    pub fn list(&self) -> Vec<SaveSlot> {
        let Ok(entries) = fs::read_dir(&self.directory) else {
            // A missing directory simply means no saves yet.
            return Vec::new();
        };

        let mut slots: Vec<SaveSlot> = entries
            .filter_map(std::result::Result::ok)
            .map(|entry| entry.path())
            .filter(|path| path.extension().is_some_and(|ext| ext == SAVE_EXTENSION))
            .filter_map(|path| match self.read_metadata(&path) {
                Ok((format, metadata)) => Some(SaveSlot {
                    path,
                    metadata,
                    format,
                    compat: SaveCompat::of(format, FORMAT_VERSION),
                }),
                Err(error) => {
                    log::warn!("skipping unreadable save: {error}");
                    None
                }
            })
            .collect();

        slots.sort_by(|a, b| b.metadata.saved_at.cmp(&a.metadata.saved_at));
        slots
    }

    /// Reads a save's format number and metadata without inflating its game state.
    fn read_metadata(&self, path: &Path) -> Result<(u32, SaveMetadata)> {
        let mut file = fs::File::open(path).map_err(|source| SaveError::Io {
            path: path.to_owned(),
            source,
        })?;
        // The header is 16 bytes plus the metadata JSON; this cap reads enough
        // for any realistic header while never pulling in a whole save body.
        let mut head = vec![0u8; 16 + MAX_METADATA_BYTES.min(8192) as usize];
        let read = read_up_to(&mut file, &mut head).map_err(|source| SaveError::Io {
            path: path.to_owned(),
            source,
        })?;
        head.truncate(read);
        let (format, metadata, _) = split_header(&head, path)?;
        Ok((format, metadata))
    }
}

/// Fills `buffer` with up to its length in bytes, tolerating short reads.
fn read_up_to(reader: &mut impl Read, buffer: &mut [u8]) -> std::io::Result<usize> {
    let mut filled = 0;
    while filled < buffer.len() {
        match reader.read(&mut buffer[filled..]) {
            Ok(0) => break,
            Ok(n) => filled += n,
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(error) => return Err(error),
        }
    }
    Ok(filled)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clock::Speed;
    use crate::country::Country;
    use crate::economy::Catalogue;
    use crate::tech::TechTree;

    fn sample_state() -> GameState {
        let mut state = GameState::new(ScenarioId::ModernDay2016);
        let tag = CountryTag::new("USA").unwrap();
        let mut country = Country::new(tag, "United States of America");
        country.population = 321_000_000;
        country.treasury = crate::money::Money(1_234);
        state.insert_country(country);
        state.insert_country(Country::new(CountryTag::new("FRA").unwrap(), "France"));
        state.player = Some(tag);
        state.clock.set_speed(Speed::Speed3);
        state.update(1.0, &TechTree::default(), &Catalogue::default());
        state
    }

    fn temp_dir(label: &str) -> PathBuf {
        let path = std::env::temp_dir().join(format!(
            "moc-save-test-{label}-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        let _ = fs::remove_dir_all(&path);
        path
    }

    #[test]
    fn state_survives_an_encode_decode_roundtrip_unchanged() {
        let state = sample_state();
        let bytes = encode("Test Save", &state).unwrap();
        let (metadata, restored) = decode(&bytes, Path::new("test")).unwrap();

        assert_eq!(restored, state, "decoded state must equal the original");
        assert_eq!(metadata.name, "Test Save");
        assert_eq!(metadata.scenario, ScenarioId::ModernDay2016);
        assert_eq!(metadata.date, state.date);
        assert_eq!(
            metadata.player_name.as_deref(),
            Some("United States of America")
        );
    }

    #[test]
    fn metadata_reads_without_inflating_the_body() {
        let state = sample_state();
        let bytes = encode("Header Only", &state).unwrap();
        // Truncating the compressed body must not prevent reading the header,
        // which is exactly what the load screen relies on.
        let header_only = &bytes[..bytes.len().min(600)];
        let metadata = decode_metadata(header_only, Path::new("test")).unwrap();
        assert_eq!(metadata.name, "Header Only");
        assert_eq!(metadata.days_elapsed, state.days_elapsed);
    }

    #[test]
    fn rejects_files_that_are_not_saves() {
        let error = decode(b"this is not a save file at all", Path::new("x")).unwrap_err();
        assert!(matches!(error, SaveError::BadMagic(_)), "got {error:?}");
    }

    #[test]
    fn rejects_a_future_format_version() {
        let mut bytes = encode("Versioned", &sample_state()).unwrap();
        bytes[8..12].copy_from_slice(&(FORMAT_VERSION + 1).to_le_bytes());
        let error = decode(&bytes, Path::new("x")).unwrap_err();
        assert!(
            matches!(error, SaveError::UnsupportedVersion { found, .. } if found == FORMAT_VERSION + 1),
            "got {error:?}"
        );
    }

    #[test]
    fn a_save_from_a_newer_game_is_listed_but_refused() {
        let directory = temp_dir("newer");
        let manager = SaveManager::new(&directory);
        let path = manager.save("From The Future", &sample_state()).unwrap();
        manager.save("Fine", &sample_state()).unwrap();

        let mut bytes = fs::read(&path).unwrap();
        bytes[8..12].copy_from_slice(&(FORMAT_VERSION + 1).to_le_bytes());
        fs::write(&path, &bytes).unwrap();

        let slots = manager.list();
        assert_eq!(
            slots.len(),
            2,
            "the newer save must not vanish from the list"
        );
        let newer = slots
            .iter()
            .find(|s| s.metadata.name == "From The Future")
            .unwrap();
        assert_eq!(newer.compat, SaveCompat::Newer);
        assert_eq!(newer.format, FORMAT_VERSION + 1);
        let fine = slots.iter().find(|s| s.metadata.name == "Fine").unwrap();
        assert_eq!(fine.compat, SaveCompat::Current);

        assert!(matches!(
            manager.load(&path).unwrap_err(),
            SaveError::UnsupportedVersion { .. }
        ));
        // Refusing must not touch the file.
        assert_eq!(fs::read(&path).unwrap(), bytes);
        let _ = fs::remove_dir_all(&directory);
    }

    fn set_days_to_999(value: &mut serde_json::Value) {
        value["days_elapsed"] = serde_json::json!(999);
    }

    #[test]
    fn an_older_save_is_carried_forward_and_rewritten_at_once() {
        let directory = temp_dir("older");
        let manager = SaveManager::new(&directory);
        let path = manager.save("Old Campaign", &sample_state()).unwrap();
        assert_eq!(manager.list()[0].compat, SaveCompat::Current);

        // Pretend the game has since moved to format 3, with one migration.
        let migrations: &[Migration] = &[set_days_to_999];
        let (metadata, state) = manager
            .load_with(&path, FORMAT_VERSION + 1, FORMAT_VERSION, migrations)
            .unwrap();
        assert_eq!(state.days_elapsed, 999, "the migration ran");
        assert_eq!(metadata.name, "Old Campaign");

        // The file on disk is now in the new format, with no temporary left behind.
        let bytes = fs::read(&path).unwrap();
        assert_eq!(
            u32::from_le_bytes(bytes[8..12].try_into().unwrap()),
            FORMAT_VERSION + 1
        );
        assert!(
            !path
                .with_extension(format!("{SAVE_EXTENSION}.tmp"))
                .exists()
        );
        let again = decode_with(
            &bytes,
            &path,
            FORMAT_VERSION + 1,
            FORMAT_VERSION,
            migrations,
        )
        .unwrap();
        assert!(!again.migrated, "already current, so not migrated twice");
        assert_eq!(again.state.days_elapsed, 999);
        let _ = fs::remove_dir_all(&directory);
    }

    #[test]
    fn a_format_older_than_the_oldest_readable_is_refused() {
        let bytes = encode("Ancient", &sample_state()).unwrap();
        let error = decode_with(
            &bytes,
            Path::new("x"),
            FORMAT_VERSION + 2,
            FORMAT_VERSION + 1,
            &[],
        )
        .unwrap_err();
        assert!(
            matches!(error, SaveError::UnsupportedVersion { .. }),
            "got {error:?}"
        );
    }

    #[test]
    fn corrupt_files_error_instead_of_panicking() {
        let good = encode("Corrupt", &sample_state()).unwrap();

        // Truncated below the fixed header.
        assert!(matches!(
            decode(&good[..10], Path::new("x")).unwrap_err(),
            SaveError::Corrupt { .. }
        ));

        // A metadata length far larger than the file.
        let mut lying = good.clone();
        lying[12..16].copy_from_slice(&u32::MAX.to_le_bytes());
        assert!(matches!(
            decode(&lying, Path::new("x")).unwrap_err(),
            SaveError::Corrupt { .. }
        ));

        // A mangled compressed body.
        let mut damaged = good.clone();
        let last = damaged.len() - 1;
        damaged[last] ^= 0xff;
        damaged.truncate(last);
        assert!(decode(&damaged, Path::new("x")).is_err());
    }

    #[test]
    fn save_names_cannot_escape_the_save_directory() {
        for hostile in [
            "../../etc/passwd",
            "..\\windows\\system32",
            "saves/nested",
            ".hidden",
            "with:colon",
            "",
            "   ",
        ] {
            assert!(
                sanitize_name(hostile).is_err(),
                "`{hostile}` should be rejected"
            );
        }
        assert_eq!(
            sanitize_name("  My Campaign 1836 ").unwrap(),
            "My Campaign 1836"
        );
    }

    #[test]
    fn saves_roundtrip_through_the_filesystem() {
        let directory = temp_dir("roundtrip");
        let manager = SaveManager::new(&directory);
        let state = sample_state();

        let path = manager.save("Autumn Campaign", &state).unwrap();
        assert!(path.exists());
        assert_eq!(path.extension().unwrap(), SAVE_EXTENSION);

        let (metadata, restored) = manager.load(&path).unwrap();
        assert_eq!(restored, state);
        assert_eq!(metadata.name, "Autumn Campaign");

        // No temporary file may be left behind by a successful save.
        let leftovers: Vec<_> = fs::read_dir(&directory)
            .unwrap()
            .filter_map(std::result::Result::ok)
            .filter(|e| e.path().to_string_lossy().ends_with(".tmp"))
            .collect();
        assert!(leftovers.is_empty(), "temporary files left behind");

        fs::remove_dir_all(&directory).unwrap();
    }

    #[test]
    fn a_state_with_capitals_buildings_and_sites_saves_and_loads() {
        // Every real campaign has these: the world seeds a seat for every
        // holding the moment it loads, and a player builds from the first week.
        // JSON cannot use a struct as a map key, so a save that stored them as
        // plain maps failed on the very first real game while every test,
        // which used an empty state, passed.
        let directory = temp_dir("capitals");
        let manager = SaveManager::new(&directory);
        let mut state = sample_state();
        let holding = crate::industry::Holding {
            state: 3,
            owner: crate::country::CountryTag::new("USA").unwrap(),
        };
        state.state_capitals.insert(holding, 42);
        state.capital_holdings.insert(holding);
        state.industry.place(
            crate::industry::Plot {
                state: 3,
                province: 42,
                owner: holding.owner,
            },
            crate::economy::Building::Field,
            2,
        );
        state
            .construction
            .begin(holding, 42, crate::economy::Building::Field, 100.0);

        let path = manager.save("Capitals", &state).unwrap();
        let (_, restored) = manager.load(&path).unwrap();
        assert_eq!(restored, state);

        fs::remove_dir_all(&directory).unwrap();
    }

    #[test]
    fn listing_skips_corrupt_files_and_orders_newest_first() {
        let directory = temp_dir("listing");
        let manager = SaveManager::new(&directory);
        let mut state = sample_state();

        manager.save("Older", &state).unwrap();
        // Force a later timestamp so ordering is unambiguous.
        std::thread::sleep(std::time::Duration::from_millis(1100));
        state.update(5.0, &TechTree::default(), &Catalogue::default());
        manager.save("Newer", &state).unwrap();

        // A file with the right extension but garbage contents must not break
        // the listing.
        fs::write(
            directory.join(format!("broken.{SAVE_EXTENSION}")),
            b"not a save",
        )
        .unwrap();
        // A non-save file in the directory must be ignored entirely.
        fs::write(directory.join("notes.txt"), b"ignore me").unwrap();

        let slots = manager.list();
        let names: Vec<_> = slots.iter().map(|s| s.metadata.name.as_str()).collect();
        assert_eq!(names, ["Newer", "Older"]);

        fs::remove_dir_all(&directory).unwrap();
    }

    #[test]
    fn saving_twice_overwrites_rather_than_duplicating() {
        let directory = temp_dir("overwrite");
        let manager = SaveManager::new(&directory);
        let mut state = sample_state();

        manager.save("Slot", &state).unwrap();
        state.update(30.0, &TechTree::default(), &Catalogue::default());
        let path = manager.save("Slot", &state).unwrap();

        assert_eq!(manager.list().len(), 1);
        let (_, restored) = manager.load(&path).unwrap();
        assert_eq!(restored.date, state.date);

        fs::remove_dir_all(&directory).unwrap();
    }

    #[test]
    fn listing_an_absent_directory_is_empty_not_an_error() {
        let manager = SaveManager::new(temp_dir("missing"));
        assert!(manager.list().is_empty());
    }

    #[test]
    fn delete_removes_the_file() {
        let directory = temp_dir("delete");
        let manager = SaveManager::new(&directory);
        let path = manager.save("Doomed", &sample_state()).unwrap();
        assert_eq!(manager.list().len(), 1);
        manager.delete(&path).unwrap();
        assert!(manager.list().is_empty());
        fs::remove_dir_all(&directory).unwrap();
    }

    #[test]
    fn compression_meaningfully_shrinks_the_body() {
        // Many similar countries are highly compressible; if this ever stops
        // holding, the format is not doing its job.
        let mut state = GameState::new(ScenarioId::GrandCampaign1836);
        for i in 0..500u32 {
            let text = format!("C{i:02}");
            let tag = CountryTag::new(&text[..3]).unwrap_or(CountryTag::new("XXX").unwrap());
            state.insert_country(Country::new(tag, format!("Country number {i}")));
        }
        let raw = serde_json::to_vec(&state).unwrap().len();
        let encoded = encode("Big", &state).unwrap().len();
        assert!(encoded < raw, "encoded {encoded} should be under raw {raw}");
    }

    #[test]
    fn a_format_2_ownership_overlay_is_dropped_and_the_save_still_loads() {
        // A format-2 body, with ownership as a sparse overlay on the map.
        let state = GameState::new(ScenarioId::ModernDay2016);
        let mut body = serde_json::to_value(&state).unwrap();
        body["province_owners"] = serde_json::json!({ "7": "USA" });
        body["country_owner"] = serde_json::json!({ "SOM": "USA" });
        // Unmigrated, the overlay is not a table and cannot be read as one.
        assert!(serde_json::from_value::<GameState>(body.clone()).is_err());

        drop_overlay_ownership(&mut body);
        let restored: GameState = serde_json::from_value(body).unwrap();
        // Nothing carried across: the game seeds the table from the map when it
        // finds it empty.
        assert!(restored.province_owners.is_empty());
        assert_eq!(restored.scenario, state.scenario);
    }
}
