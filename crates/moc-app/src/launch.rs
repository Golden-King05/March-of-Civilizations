//! What the executable was asked to do on the command line.
//!
//! The game is normally started by the launcher, which passes `--instance <id>`
//! so the game knows which named configuration it was started from; a game
//! started on its own has no instance and uses the shared files directly.
//! `--version` / `-V` prints the version and exits before anything is opened,
//! which is how the launcher (and a person) can ask a build what it is.

/// The longest an instance id is allowed to be once it reaches the filesystem.
const MAX_INSTANCE_ID: usize = 64;

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct LaunchOptions {
    /// Print the version and exit.
    pub print_version: bool,
    /// The launcher instance this run belongs to, already made safe to use as a
    /// directory name.
    pub instance: Option<String>,
    /// Arguments that were not understood, kept so they can be reported.
    pub unrecognised: Vec<String>,
}

impl LaunchOptions {
    /// Reads the arguments after the program name.
    pub fn parse(args: impl IntoIterator<Item = String>) -> Self {
        let mut options = Self::default();
        let mut args = args.into_iter();
        while let Some(argument) = args.next() {
            match argument.as_str() {
                "--version" | "-V" => options.print_version = true,
                "--instance" => match args.next() {
                    Some(id) => options.instance = sanitize_instance_id(&id),
                    None => options.unrecognised.push(argument),
                },
                other => match other.strip_prefix("--instance=") {
                    Some(id) => options.instance = sanitize_instance_id(id),
                    None => options.unrecognised.push(argument),
                },
            }
        }
        options
    }
}

/// Reduces an instance id to `[A-Za-z0-9_-]`, at most 64 characters, with `..`
/// turned into `__`, so that an id typed into an editable file or onto the
/// command line can never name a path outside the instances directory.
///
/// An id that has nothing usable left is no id at all.
pub fn sanitize_instance_id(raw: &str) -> Option<String> {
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
        .take(MAX_INSTANCE_ID)
        .collect();
    (!cleaned.trim_matches('_').is_empty()).then_some(cleaned)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(args: &[&str]) -> LaunchOptions {
        LaunchOptions::parse(args.iter().map(|s| (*s).to_owned()))
    }

    #[test]
    fn no_arguments_means_a_plain_start() {
        assert_eq!(parse(&[]), LaunchOptions::default());
    }

    #[test]
    fn version_has_a_long_and_a_short_form() {
        assert!(parse(&["--version"]).print_version);
        assert!(parse(&["-V"]).print_version);
    }

    #[test]
    fn an_instance_is_read_in_both_spellings() {
        assert_eq!(
            parse(&["--instance", "abc123"]).instance.as_deref(),
            Some("abc123")
        );
        assert_eq!(
            parse(&["--instance=abc123"]).instance.as_deref(),
            Some("abc123")
        );
    }

    #[test]
    fn an_instance_id_can_never_leave_its_directory() {
        assert_eq!(
            sanitize_instance_id("../../etc").as_deref(),
            Some("______etc")
        );
        for hostile in ["../x", "a/b", "a\\b", "..", "C:\\x", "x\0y"] {
            let id = sanitize_instance_id(hostile);
            if let Some(id) = id {
                assert!(
                    id.chars()
                        .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-'),
                    "{hostile} -> {id}"
                );
                assert!(!id.contains(".."));
            }
        }
        assert_eq!(sanitize_instance_id(".."), None, "nothing usable left");
        assert_eq!(sanitize_instance_id(""), None);
        assert_eq!(sanitize_instance_id(&"a".repeat(200)).unwrap().len(), 64);
    }

    #[test]
    fn unknown_arguments_are_kept_not_fatal() {
        let options = parse(&["--render-distance", "8", "--instance"]);
        assert_eq!(
            options.unrecognised,
            vec!["--render-distance", "8", "--instance"]
        );
        assert_eq!(options.instance, None);
    }
}
