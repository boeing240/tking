//! Release versions and the update manifest.
//!
//! The app asks a release endpoint for its latest tag and compares it with
//! the running version. Both halves are platform-free and unit-tested here;
//! the HTTP call lives in the platform layer.

use std::fmt;

/// A `major.minor.patch` release version.
///
/// Pre-release and build suffixes (`-beta.1`, `+abc`) are ignored when
/// parsing; only the numeric core participates in the comparison.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Version {
    pub major: u32,
    pub minor: u32,
    pub patch: u32,
}

impl Version {
    /// Parse `1.2.3`, `v1.2.3`, `1.2` or `1`. Returns `None` for anything
    /// with a non-numeric core or more than three numeric components.
    pub fn parse(text: &str) -> Option<Version> {
        let text = text.trim();
        let text = text.strip_prefix(['v', 'V']).unwrap_or(text);
        let core = text.split(['-', '+']).next()?;
        let mut parts = core.split('.');
        let major = parts.next()?.parse().ok()?;
        let minor = parts.next().unwrap_or("0").parse().ok()?;
        let patch = parts.next().unwrap_or("0").parse().ok()?;
        if parts.next().is_some() {
            return None;
        }
        Some(Version {
            major,
            minor,
            patch,
        })
    }

    /// The version this build reports.
    pub fn current() -> Version {
        Version::parse(env!("CARGO_PKG_VERSION")).expect("the crate version is a release version")
    }

    pub fn is_newer_than(&self, other: &Version) -> bool {
        self > other
    }
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.major, self.minor, self.patch)
    }
}

/// One downloadable file of a release.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Asset {
    pub name: String,
    pub url: String,
}

/// The parts of a GitHub release the updater needs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Release {
    pub tag: String,
    pub assets: Vec<Asset>,
}

impl Release {
    /// The silent installer asset matching this release's version.
    pub fn installer(&self) -> Option<&Asset> {
        let version = Version::parse(&self.tag)?;
        let name = format!("tking-setup-{version}.exe");
        self.assets.iter().find(|asset| asset.name == name)
    }

    /// The checksum list published with the release.
    pub fn checksums(&self) -> Option<&Asset> {
        self.assets.iter().find(|asset| asset.name == "SHA256SUMS")
    }
}

/// The `tag_name` of a GitHub release body, with JSON escapes decoded.
///
/// This is deliberately a scanner rather than a JSON parser: the update
/// check needs a few strings out of a fixed API response, and the alternative
/// is a dependency the project does not otherwise use.
pub fn release_tag(body: &str) -> Option<String> {
    json_string(body, "tag_name")
}

/// The release tag and assets of a GitHub release body.
pub fn parse_release(body: &str) -> Option<Release> {
    let tag = release_tag(body)?;
    Some(Release {
        tag,
        assets: release_assets(body),
    })
}

/// The SHA-256 hex digest listed for `name` in a `sha256sum` file.
pub fn checksum_for(sums: &str, name: &str) -> Option<String> {
    for line in sums.lines() {
        let mut parts = line.split_whitespace();
        let Some(hash) = parts.next() else {
            continue;
        };
        let Some(file) = parts.next() else {
            continue;
        };
        let file = file.strip_prefix('*').unwrap_or(file);
        if file == name && hash.len() == 64 && hash.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            return Some(hash.to_ascii_lowercase());
        }
    }
    None
}

fn json_string(body: &str, key: &str) -> Option<String> {
    let needle = format!("\"{key}\"");
    let rest = &body[body.find(&needle)? + needle.len()..];
    let rest = rest.trim_start().strip_prefix(':')?.trim_start();
    let rest = rest.strip_prefix('"')?;
    decode_string(rest)
}

fn decode_string(rest: &str) -> Option<String> {
    let mut out = String::new();
    let mut chars = rest.chars();
    while let Some(c) = chars.next() {
        match c {
            '"' => return Some(out),
            '\\' => match chars.next()? {
                '"' => out.push('"'),
                '\\' => out.push('\\'),
                '/' => out.push('/'),
                'b' => out.push('\u{8}'),
                'f' => out.push('\u{c}'),
                'n' => out.push('\n'),
                'r' => out.push('\r'),
                't' => out.push('\t'),
                'u' => {
                    let hex: String = chars.by_ref().take(4).collect();
                    out.push(char::from_u32(u32::from_str_radix(&hex, 16).ok()?)?);
                }
                _ => return None,
            },
            c => out.push(c),
        }
    }
    None
}

fn release_assets(body: &str) -> Vec<Asset> {
    const KEY: &str = "\"assets\"";
    let Some(index) = body.find(KEY) else {
        return Vec::new();
    };
    let rest = &body[index + KEY.len()..];
    let Some(rest) = rest.trim_start().strip_prefix(':') else {
        return Vec::new();
    };
    let Some(rest) = rest.trim_start().strip_prefix('[') else {
        return Vec::new();
    };
    let mut assets = Vec::new();
    let mut depth = 0usize;
    let mut start = None;
    let mut in_string = false;
    let mut escape = false;
    for (offset, c) in rest.char_indices() {
        if in_string {
            if escape {
                escape = false;
            } else if c == '\\' {
                escape = true;
            } else if c == '"' {
                in_string = false;
            }
            continue;
        }
        match c {
            '"' => in_string = true,
            '{' => {
                depth += 1;
                if depth == 1 {
                    start = Some(offset);
                }
            }
            '}' => {
                depth = depth.saturating_sub(1);
                if depth == 0
                    && let Some(begin) = start.take()
                {
                    let object = &rest[begin..=offset];
                    if let (Some(name), Some(url)) = (
                        json_string(object, "name"),
                        json_string(object, "browser_download_url"),
                    ) {
                        assets.push(Asset { name, url });
                    }
                }
            }
            ']' if depth == 0 => break,
            _ => {}
        }
    }
    assets
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_versions_with_optional_prefix_and_suffix() {
        assert_eq!(
            Version::parse("v1.2.3"),
            Some(Version {
                major: 1,
                minor: 2,
                patch: 3
            })
        );
        assert_eq!(Version::parse("0.2"), Version::parse("0.2.0"));
        assert_eq!(Version::parse("1"), Version::parse("1.0.0"));
        assert_eq!(Version::parse("2.0.0-beta.1"), Version::parse("2.0.0"));
        assert_eq!(Version::parse("2.0.0+build7"), Version::parse("2.0.0"));
    }

    #[test]
    fn rejects_versions_that_are_not_numeric() {
        assert_eq!(Version::parse(""), None);
        assert_eq!(Version::parse("v"), None);
        assert_eq!(Version::parse("1.2.3.4"), None);
        assert_eq!(Version::parse("latest"), None);
        assert_eq!(Version::parse("1.x"), None);
    }

    #[test]
    fn orders_components_numerically() {
        let older = Version::parse("0.9.9").unwrap();
        let newer = Version::parse("0.10.0").unwrap();
        assert!(newer.is_newer_than(&older));
        assert!(!older.is_newer_than(&newer));
        assert!(!newer.is_newer_than(&newer));
        assert!(Version::parse("1.0.0").unwrap() > Version::parse("0.99.99").unwrap());
    }

    #[test]
    fn extracts_the_release_tag() {
        let body = r#"{
            "url": "https://api.github.com/repos/x/y/releases/1",
            "tag_name": "v0.2.0",
            "name": "0.2.0"
        }"#;
        assert_eq!(release_tag(body).as_deref(), Some("v0.2.0"));
    }

    #[test]
    fn decodes_escapes_in_the_tag() {
        let body = r#"{"tag_name": "v1.0.0-\"rc\\1\""}"#;
        assert_eq!(release_tag(body).as_deref(), Some("v1.0.0-\"rc\\1\""));
    }

    #[test]
    fn a_body_without_a_tag_has_no_release() {
        assert_eq!(release_tag("{}"), None);
        assert_eq!(release_tag(r#"{"tag_name": }"#), None);
        assert_eq!(release_tag(r#"{"tag_name": "unterminated}"#), None);
    }

    #[test]
    fn parses_assets_and_picks_the_installer_and_checksums() {
        let body = r#"{
            "tag_name": "v0.10.0",
            "assets": [
                {
                    "name": "tking-0.10.0-windows.zip",
                    "browser_download_url": "https://example.com/tking.zip",
                    "uploader": {"login": "bot", "name": "a } brace"}
                },
                {
                    "name": "tking-setup-0.10.0.exe",
                    "browser_download_url": "https://example.com/tking-setup-0.10.0.exe"
                },
                {
                    "name": "SHA256SUMS",
                    "browser_download_url": "https://example.com/SHA256SUMS"
                }
            ]
        }"#;
        let release = parse_release(body).expect("a release");
        assert_eq!(release.tag, "v0.10.0");
        assert_eq!(release.assets.len(), 3);
        assert_eq!(
            release.installer().map(|asset| asset.url.as_str()),
            Some("https://example.com/tking-setup-0.10.0.exe")
        );
        assert_eq!(
            release.checksums().map(|asset| asset.url.as_str()),
            Some("https://example.com/SHA256SUMS")
        );
    }

    #[test]
    fn a_release_without_an_installer_has_none() {
        let body = r#"{"tag_name": "v0.10.0", "assets": [{"name": "tking-setup-0.9.0.exe", "browser_download_url": "https://example.com/x.exe"}]}"#;
        let release = parse_release(body).expect("a release");
        assert!(release.installer().is_none());
        assert!(release.checksums().is_none());
        assert!(parse_release("{}").is_none());
    }

    #[test]
    fn reads_the_checksum_for_an_asset() {
        let sums = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad  tking-0.10.0.zip\nBA7816BF8F01CFEA414140DE5DAE2223B00361A396177A9CB410FF61F20015AD *tking-setup-0.10.0.exe\n";
        assert_eq!(
            checksum_for(sums, "tking-setup-0.10.0.exe").as_deref(),
            Some("ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad")
        );
        assert!(checksum_for(sums, "other.exe").is_none());
        assert!(checksum_for("nothex  x.exe\n", "x.exe").is_none());
    }
}
