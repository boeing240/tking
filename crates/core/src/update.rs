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

/// The `tag_name` of a GitHub release body, with JSON escapes decoded.
///
/// This is deliberately a scanner rather than a JSON parser: the update
/// check needs one string out of a fixed API response, and the alternative
/// is a dependency the project does not otherwise use.
pub fn release_tag(body: &str) -> Option<String> {
    const KEY: &str = "\"tag_name\"";
    let mut rest = &body[body.find(KEY)? + KEY.len()..];
    rest = rest.trim_start();
    rest = rest.strip_prefix(':')?;
    rest = rest.trim_start();
    rest = rest.strip_prefix('"')?;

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
}
