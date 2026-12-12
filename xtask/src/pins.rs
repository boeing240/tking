//! Reads the pinned versions and checksums from `vendor/versions.toml`.

use std::fs;
use std::path::Path;

pub const PIN_FILE: &str = "vendor/versions.toml";

#[derive(Debug, Clone)]
pub struct Pin {
    pub version: String,
    pub zig: String,
    pub target: String,
    pub source_url: String,
    pub source_sha256: String,
    pub deps_url: String,
    pub deps_sha256: String,
}

impl Pin {
    pub fn load(root: &Path) -> Result<Pin, String> {
        let path = root.join(PIN_FILE);
        let text = fs::read_to_string(&path)
            .map_err(|e| format!("cannot read {}: {e}", path.display()))?;
        let doc: toml::Value = toml::from_str(&text)
            .map_err(|e| format!("{} is not valid TOML: {e}", path.display()))?;
        let table = doc
            .get("libghostty-vt")
            .and_then(toml::Value::as_table)
            .ok_or_else(|| format!("{} has no [libghostty-vt] table", path.display()))?;

        let field = |key: &str| -> Result<String, String> {
            table
                .get(key)
                .and_then(toml::Value::as_str)
                .map(|s| s.trim().to_owned())
                .ok_or_else(|| format!("{}: [libghostty-vt].{key} is missing", path.display()))
        };

        let pin = Pin {
            version: field("version")?,
            zig: field("zig")?,
            target: field("target")?,
            source_url: field("source_url")?,
            source_sha256: field("source_sha256")?.to_lowercase(),
            deps_url: field("deps_url")?,
            deps_sha256: field("deps_sha256")?.to_lowercase(),
        };

        for (key, value) in [
            ("source_sha256", &pin.source_sha256),
            ("deps_sha256", &pin.deps_sha256),
        ] {
            if value.len() != 64 || !value.bytes().all(|b| b.is_ascii_hexdigit()) {
                return Err(format!(
                    "{}: [libghostty-vt].{key} must be a 64-character hex SHA-256, found {:?}",
                    path.display(),
                    value
                ));
            }
        }

        Ok(pin)
    }

    /// Directory the source tarball unpacks to.
    pub fn source_dir_name(&self) -> String {
        format!("libghostty-vt-{}", self.version)
    }

    /// Directory the dependency tarball unpacks to.
    pub fn deps_dir_name(&self) -> String {
        format!("libghostty-vt-{}-deps", self.version)
    }

    pub fn source_tarball_name(&self) -> String {
        format!("{}.tar.gz", self.source_dir_name())
    }

    pub fn deps_tarball_name(&self) -> String {
        format!("{}.tar.gz", self.deps_dir_name())
    }
}
