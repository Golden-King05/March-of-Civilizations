//! Version strings: which release tags are game versions, and how they sort.

use std::cmp::Ordering;

use serde::Deserialize;

/// The version a release tag stands for: the tag with a leading `v` removed. That
/// string is also the folder the version installs into.
///
/// Only game releases count, and a game version always starts with a digit
/// (`2.0.0`). The repository also publishes `launcher-v1.2.1` and `dev`; both
/// would otherwise slip in, because their assets also carry the platform name.
/// The test is "starts with a digit", not a list of other tags, so a future tag
/// prefix is excluded automatically.
pub fn game_version_of_tag(tag: &str) -> Option<String> {
    let version = tag.strip_prefix('v').unwrap_or(tag);
    version
        .starts_with(|c: char| c.is_ascii_digit())
        .then(|| version.to_owned())
}

/// Orders versions numerically part by part, so `1.10.0` sorts above `1.9.0`. A
/// leading `v` is ignored, a missing part counts as 0 (`1.2` equals `1.2.0`), and
/// text that is not a number falls back to text comparison so odd names sort
/// deterministically instead of panicking.
pub fn compare(a: &str, b: &str) -> Ordering {
    let a = parts(a);
    let b = parts(b);
    for index in 0..a.len().max(b.len()) {
        let zero = Part::Number(0);
        let ordering = a
            .get(index)
            .unwrap_or(&zero)
            .cmp_with(b.get(index).unwrap_or(&zero));
        if ordering != Ordering::Equal {
            return ordering;
        }
    }
    Ordering::Equal
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Part {
    Number(u64),
    Text(String),
}

impl Part {
    fn cmp_with(&self, other: &Part) -> Ordering {
        match (self, other) {
            (Part::Number(a), Part::Number(b)) => a.cmp(b),
            (a, b) => a.text().cmp(&b.text()),
        }
    }

    fn text(&self) -> String {
        match self {
            Part::Number(n) => n.to_string(),
            Part::Text(t) => t.clone(),
        }
    }
}

fn parts(version: &str) -> Vec<Part> {
    version
        .strip_prefix('v')
        .unwrap_or(version)
        .split('.')
        .map(|part| {
            part.parse::<u64>()
                .map_or_else(|_| Part::Text(part.to_owned()), Part::Number)
        })
        .collect()
}

/// Whether `candidate` is strictly newer than `current`.
pub fn is_newer(candidate: &str, current: &str) -> bool {
    compare(candidate, current) == Ordering::Greater
}

/// One downloadable file of a release.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Asset {
    pub name: String,
    pub url: String,
}

/// A published game version that has a build for this platform.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Release {
    pub version: String,
    pub asset: Asset,
}

#[derive(Deserialize)]
struct ApiRelease {
    tag_name: String,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    assets: Vec<ApiAsset>,
}

#[derive(Deserialize)]
struct ApiAsset {
    name: String,
    browser_download_url: String,
}

/// Reads GitHub's release list and keeps the game versions that have a build for
/// `target`, newest first.
///
/// A release with no asset whose name contains the target triple is dropped: the
/// installer (`…Setup.exe`) contains none, so it is never mistaken for a game
/// build, and a platform nobody built for simply sees no versions.
pub fn parse_releases(json: &[u8], target: &str) -> Result<Vec<Release>, String> {
    let list: Vec<ApiRelease> =
        serde_json::from_slice(json).map_err(|e| format!("unreadable release list: {e}"))?;
    let mut releases: Vec<Release> = list
        .into_iter()
        .filter(|release| !release.draft)
        .filter_map(|release| {
            let version = game_version_of_tag(&release.tag_name)?;
            let asset = release
                .assets
                .into_iter()
                .find(|asset| asset.name.contains(target))?;
            Some(Release {
                version,
                asset: Asset {
                    name: asset.name,
                    url: asset.browser_download_url,
                },
            })
        })
        .collect();
    releases.sort_by(|a, b| compare(&b.version, &a.version));
    Ok(releases)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_game_tags_are_game_versions() {
        assert_eq!(game_version_of_tag("v2.0.0").as_deref(), Some("2.0.0"));
        assert_eq!(game_version_of_tag("0.1.0").as_deref(), Some("0.1.0"));
        assert_eq!(game_version_of_tag("launcher-v1.2.1"), None);
        assert_eq!(game_version_of_tag("dev"), None);
        assert_eq!(game_version_of_tag("nightly-2026"), None);
        assert_eq!(game_version_of_tag("v"), None);
    }

    #[test]
    fn versions_sort_numerically_not_alphabetically() {
        assert_eq!(compare("1.10.0", "1.9.0"), Ordering::Greater);
        assert_eq!(compare("v2.0.0", "2.0.0"), Ordering::Equal);
        assert_eq!(compare("1.2", "1.2.0"), Ordering::Equal);
        assert_eq!(compare("1.2", "1.2.1"), Ordering::Less);
        assert!(is_newer("0.2.0", "0.1.9"));
        assert!(!is_newer("0.1.0", "0.1.0"));
    }

    #[test]
    fn odd_version_text_sorts_deterministically_without_panicking() {
        let mut names = vec!["1.0.0-beta", "dev", "1.0.0", "x.y"];
        names.sort_by(|a, b| compare(a, b));
        let again = {
            let mut copy = names.clone();
            copy.reverse();
            copy.sort_by(|a, b| compare(a, b));
            copy
        };
        assert_eq!(names, again);
    }

    fn release_list() -> &'static str {
        r#"[
          {"tag_name":"dev","draft":false,"assets":[{"name":"march-of-civilizations-x86_64-pc-windows-msvc.zip","browser_download_url":"https://x/dev.zip"}]},
          {"tag_name":"launcher-v0.1.0","assets":[{"name":"moc-launcher-x86_64-pc-windows-msvc.zip","browser_download_url":"https://x/l.zip"}]},
          {"tag_name":"v0.9.0","assets":[{"name":"march-of-civilizations-x86_64-pc-windows-msvc.zip","browser_download_url":"https://x/0.9.zip"}]},
          {"tag_name":"v0.10.0","assets":[{"name":"march-of-civilizations-x86_64-pc-windows-msvc.zip","browser_download_url":"https://x/0.10.zip"},{"name":"MarchOfCivilizationsSetup.exe","browser_download_url":"https://x/setup.exe"}]},
          {"tag_name":"v0.8.0","assets":[{"name":"march-of-civilizations-x86_64-unknown-linux-gnu.tar.gz","browser_download_url":"https://x/0.8.tgz"}]},
          {"tag_name":"v0.7.0","draft":true,"assets":[{"name":"march-of-civilizations-x86_64-pc-windows-msvc.zip","browser_download_url":"https://x/0.7.zip"}]},
          {"tag_name":"v0.6.0","assets":[{"name":"MarchOfCivilizationsSetup.exe","browser_download_url":"https://x/setup.exe"}]}
        ]"#
    }

    #[test]
    fn the_release_list_keeps_game_versions_built_for_this_platform_newest_first() {
        let releases = parse_releases(release_list().as_bytes(), "x86_64-pc-windows-msvc").unwrap();
        let versions: Vec<_> = releases.iter().map(|r| r.version.as_str()).collect();
        assert_eq!(versions, ["0.10.0", "0.9.0"]);
        assert_eq!(releases[0].asset.url, "https://x/0.10.zip");

        let linux = parse_releases(release_list().as_bytes(), "x86_64-unknown-linux-gnu").unwrap();
        assert_eq!(linux.len(), 1);
        assert_eq!(linux[0].version, "0.8.0");

        let nothing = parse_releases(release_list().as_bytes(), "unsupported").unwrap();
        assert!(
            nothing.is_empty(),
            "a platform with no builds sees no versions"
        );
    }

    #[test]
    fn a_garbled_release_list_is_an_error_not_a_panic() {
        assert!(parse_releases(b"<html>rate limited</html>", "x").is_err());
    }
}
