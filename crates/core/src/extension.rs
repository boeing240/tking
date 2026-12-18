//! Extension manifests, the catalog and the bridge permission table.

use std::fmt;

use crate::json::Value;
use crate::update::Version;

/// The extension API version this build implements.
pub const API_VERSION: u32 = 2;

/// What an extension may ask the host bridge to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Permission {
    TerminalRead,
    TerminalInput,
    Workspace,
    Dialogs,
    Notify,
}

impl Permission {
    pub const ALL: [Permission; 5] = [
        Permission::TerminalRead,
        Permission::TerminalInput,
        Permission::Workspace,
        Permission::Dialogs,
        Permission::Notify,
    ];

    pub fn parse(text: &str) -> Option<Permission> {
        Some(match text {
            "terminal.read" => Permission::TerminalRead,
            "terminal.input" => Permission::TerminalInput,
            "workspace" => Permission::Workspace,
            "dialogs" => Permission::Dialogs,
            "notify" => Permission::Notify,
            _ => return None,
        })
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Permission::TerminalRead => "terminal.read",
            Permission::TerminalInput => "terminal.input",
            Permission::Workspace => "workspace",
            Permission::Dialogs => "dialogs",
            Permission::Notify => "notify",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            Permission::TerminalRead => "read pane text, working directory and selection",
            Permission::TerminalInput => "type text and send keys to panes",
            Permission::Workspace => "open, focus and close panes",
            Permission::Dialogs => "show confirmation and message dialogs",
            Permission::Notify => "show desktop notifications",
        }
    }
}

impl fmt::Display for Permission {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// One pane an extension can open.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Surface {
    pub id: String,
    pub title: String,
    pub program: String,
    pub args: Vec<String>,
    pub default_keybind: Option<String>,
}

/// What a pane runs: the user's shell or one extension surface.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum SurfaceRef {
    Shell,
    Extension { id: String, surface: String },
}

impl SurfaceRef {
    /// Parse `id.surface` as stored in state and environment variables.
    pub fn parse_ext(text: &str) -> Result<SurfaceRef, String> {
        let (id, surface) = parse_surface_name(text)?;
        let Some(surface) = surface else {
            return Err(format!("`{text}` needs `<id>.<surface>`"));
        };
        Ok(SurfaceRef::Extension { id, surface })
    }

    pub fn ext_text(&self) -> Option<String> {
        match self {
            SurfaceRef::Shell => None,
            SurfaceRef::Extension { id, surface } => Some(format!("{id}.{surface}")),
        }
    }

    pub fn extension_id(&self) -> Option<&str> {
        match self {
            SurfaceRef::Shell => None,
            SurfaceRef::Extension { id, .. } => Some(id),
        }
    }

    pub fn surface_id(&self) -> Option<&str> {
        match self {
            SurfaceRef::Shell => None,
            SurfaceRef::Extension { surface, .. } => Some(surface),
        }
    }
}

/// An installed extension's `manifest.json`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Manifest {
    pub id: String,
    pub name: String,
    pub version: Version,
    pub api: u32,
    pub min_tking: Version,
    pub summary: String,
    pub author: String,
    pub homepage: Option<String>,
    pub permissions: Vec<Permission>,
    pub surfaces: Vec<Surface>,
}

impl Manifest {
    /// Whether this build can run the extension.
    pub fn compatible(&self, tking: Version) -> bool {
        self.api == API_VERSION && self.min_tking <= tking
    }

    /// The named surface, or the first one when `id` is `None`.
    pub fn surface(&self, id: Option<&str>) -> Option<&Surface> {
        match id {
            Some(id) => self.surfaces.iter().find(|surface| surface.id == id),
            None => self.surfaces.first(),
        }
    }

    pub fn allows(&self, method: &str) -> bool {
        allows(method, &self.permissions)
    }

    fn from_value(root: &Value) -> Result<Manifest, String> {
        if root.as_object().is_none() {
            return Err("manifest must be an object".to_owned());
        }
        let id = required_string(root, "id")?;
        validate_id(&id)?;
        let name = required_string(root, "name")?;
        if name.trim().is_empty() {
            return Err("`name` must not be empty".to_owned());
        }
        let version = version_field(root, "version")?;
        let api = api_field(root)?;
        let min_tking = version_field(root, "min_tking")?;
        let summary = optional_string_field(root, "summary")?.unwrap_or_default();
        let author = optional_string_field(root, "author")?.unwrap_or_default();
        let homepage = homepage_field(root)?;
        let permissions = permissions_field(root)?;
        let surfaces_value = root
            .get("surfaces")
            .ok_or_else(|| "missing `surfaces`".to_owned())?;
        let surfaces_array = surfaces_value
            .as_array()
            .ok_or_else(|| "`surfaces` must be an array".to_owned())?;
        if surfaces_array.is_empty() {
            return Err("`surfaces` must list at least one surface".to_owned());
        }
        let mut surfaces: Vec<Surface> = Vec::new();
        for (index, item) in surfaces_array.iter().enumerate() {
            let surface =
                Surface::from_value(item).map_err(|error| format!("surfaces[{index}]: {error}"))?;
            if surfaces.iter().any(|existing| existing.id == surface.id) {
                return Err(format!("duplicate surface `{}`", surface.id));
            }
            surfaces.push(surface);
        }
        Ok(Manifest {
            id,
            name,
            version,
            api,
            min_tking,
            summary,
            author,
            homepage,
            permissions,
            surfaces,
        })
    }
}

impl Surface {
    fn from_value(value: &Value) -> Result<Surface, String> {
        if value.as_object().is_none() {
            return Err("surface must be an object".to_owned());
        }
        let id = required_string(value, "id")?;
        validate_id(&id)?;
        let title = required_string(value, "title")?;
        if title.trim().is_empty() {
            return Err("`title` must not be empty".to_owned());
        }
        let program = required_string(value, "program")?;
        validate_program(&program)?;
        let args = string_array_field(value, "args")?;
        let default_keybind = optional_string_field(value, "default_keybind")?;
        if default_keybind
            .as_deref()
            .is_some_and(|keybind| keybind.trim().is_empty())
        {
            return Err("`default_keybind` must not be empty".to_owned());
        }
        Ok(Surface {
            id,
            title,
            program,
            args,
            default_keybind,
        })
    }
}

/// One extension listed in the catalog.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub id: String,
    pub name: String,
    pub version: Version,
    pub api: u32,
    pub min_tking: Version,
    pub summary: String,
    pub author: String,
    pub homepage: Option<String>,
    pub permissions: Vec<Permission>,
    pub url: String,
    pub sha256: String,
}

impl Entry {
    pub fn compatible(&self, tking: Version) -> bool {
        self.api == API_VERSION && self.min_tking <= tking
    }

    fn from_value(value: &Value) -> Result<Entry, String> {
        if value.as_object().is_none() {
            return Err("entry must be an object".to_owned());
        }
        let id = required_string(value, "id")?;
        validate_id(&id)?;
        let name = required_string(value, "name")?;
        if name.trim().is_empty() {
            return Err("`name` must not be empty".to_owned());
        }
        let version = version_field(value, "version")?;
        let api = api_field(value)?;
        let min_tking = version_field(value, "min_tking")?;
        let summary = optional_string_field(value, "summary")?.unwrap_or_default();
        let author = optional_string_field(value, "author")?.unwrap_or_default();
        let homepage = homepage_field(value)?;
        let permissions = permissions_field(value)?;
        let url = required_string(value, "url")?;
        if !valid_http_url(&url) {
            return Err(format!("`url` is not an http or https URL: `{url}`"));
        }
        let sha256 = required_string(value, "sha256")?;
        if sha256.len() != 64 || !sha256.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            return Err("`sha256` must be a 64-character hex digest".to_owned());
        }
        Ok(Entry {
            id,
            name,
            version,
            api,
            min_tking,
            summary,
            author,
            homepage,
            permissions,
            url,
            sha256: sha256.to_ascii_lowercase(),
        })
    }
}

/// The extension catalog (`extensions/index.json`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Catalog {
    pub schema: u32,
    pub extensions: Vec<Entry>,
}

impl Catalog {
    pub fn entry(&self, id: &str) -> Option<&Entry> {
        self.extensions.iter().find(|entry| entry.id == id)
    }

    /// Entries whose id, name, summary or author contains `needle`,
    /// case-insensitively.
    pub fn search(&self, needle: &str) -> Vec<&Entry> {
        let needle = needle.to_lowercase();
        self.extensions
            .iter()
            .filter(|entry| {
                entry.id.to_lowercase().contains(&needle)
                    || entry.name.to_lowercase().contains(&needle)
                    || entry.summary.to_lowercase().contains(&needle)
                    || entry.author.to_lowercase().contains(&needle)
            })
            .collect()
    }

    fn from_value(root: &Value) -> Result<Catalog, String> {
        if root.as_object().is_none() {
            return Err("catalog must be an object".to_owned());
        }
        let schema = match root.get("schema") {
            Some(value) => value
                .as_u64()
                .and_then(|schema| u32::try_from(schema).ok())
                .ok_or_else(|| "`schema` must be a non-negative integer".to_owned())?,
            None => return Err("missing `schema`".to_owned()),
        };
        if schema != 1 {
            return Err(format!("unsupported catalog schema {schema}"));
        }
        let extensions = root
            .get("extensions")
            .and_then(Value::as_array)
            .ok_or_else(|| "`extensions` must be an array".to_owned())?;
        let mut entries: Vec<Entry> = Vec::new();
        for (index, item) in extensions.iter().enumerate() {
            let entry =
                Entry::from_value(item).map_err(|error| format!("extensions[{index}]: {error}"))?;
            if entries.iter().any(|existing| existing.id == entry.id) {
                return Err(format!("duplicate extension `{}`", entry.id));
            }
            entries.push(entry);
        }
        Ok(Catalog {
            schema,
            extensions: entries,
        })
    }
}

pub fn parse_manifest(text: &str) -> Result<Manifest, String> {
    let root = Value::parse(text)?;
    Manifest::from_value(&root)
}

pub fn parse_catalog(text: &str) -> Result<Catalog, String> {
    let root = Value::parse(text)?;
    Catalog::from_value(&root)
}

/// Whether the manifest's permissions allow a bridge method.
pub fn allows(method: &str, permissions: &[Permission]) -> bool {
    match method {
        "hello" | "events.subscribe" => true,
        "context.pane" => permissions.contains(&Permission::TerminalRead),
        "pane.type" | "pane.run" | "pane.keys" => permissions.contains(&Permission::TerminalInput),
        "workspace.list" | "workspace.open" | "workspace.focus" | "workspace.close"
        | "workspace.zoom" => permissions.contains(&Permission::Workspace),
        "dialog.confirm" | "dialog.message" | "dialog.choose" => {
            permissions.contains(&Permission::Dialogs)
        }
        "notify" => permissions.contains(&Permission::Notify),
        _ => false,
    }
}

/// Whether `method` is a bridge method at all.
pub fn known_method(method: &str) -> bool {
    matches!(
        method,
        "hello"
            | "events.subscribe"
            | "context.pane"
            | "pane.type"
            | "pane.run"
            | "pane.keys"
            | "workspace.list"
            | "workspace.open"
            | "workspace.focus"
            | "workspace.close"
            | "workspace.zoom"
            | "dialog.confirm"
            | "dialog.message"
            | "dialog.choose"
            | "notify"
    )
}

/// Whether an extension or surface id matches `[a-z0-9-]+`.
pub fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
}

fn validate_id(id: &str) -> Result<(), String> {
    if valid_id(id) {
        Ok(())
    } else {
        Err(format!("`{id}` must match [a-z0-9-]+"))
    }
}

/// Whether a surface program is a relative path inside the extension folder.
pub fn validate_program(path: &str) -> Result<(), String> {
    if path.is_empty() {
        return Err("`program` must not be empty".to_owned());
    }
    if path.contains(':') || path.starts_with('/') || path.starts_with('\\') {
        return Err(format!("`program` must be a relative path: `{path}`"));
    }
    if path
        .split(['/', '\\'])
        .any(|segment| segment.is_empty() || segment == "." || segment == "..")
    {
        return Err(format!(
            "`program` must stay inside the extension folder: `{path}`"
        ));
    }
    Ok(())
}

/// Split `extension:<id>[.<surface>]` into its id and optional surface id.
pub fn parse_surface_name(text: &str) -> Result<(String, Option<String>), String> {
    let (id, surface) = match text.split_once('.') {
        Some((id, surface)) => (id, Some(surface)),
        None => (text, None),
    };
    validate_id(id)?;
    if let Some(surface) = surface {
        validate_id(surface)?;
    }
    Ok((id.to_owned(), surface.map(str::to_owned)))
}

fn valid_http_url(url: &str) -> bool {
    url.starts_with("https://") || url.starts_with("http://")
}

fn required_string(root: &Value, key: &str) -> Result<String, String> {
    match root.get(key) {
        Some(Value::String(text)) => Ok(text.clone()),
        Some(_) => Err(format!("`{key}` must be a string")),
        None => Err(format!("missing `{key}`")),
    }
}

fn optional_string_field(root: &Value, key: &str) -> Result<Option<String>, String> {
    match root.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(text)) if text.is_empty() => Ok(None),
        Some(Value::String(text)) => Ok(Some(text.clone())),
        Some(_) => Err(format!("`{key}` must be a string")),
    }
}

fn string_array_field(root: &Value, key: &str) -> Result<Vec<String>, String> {
    match root.get(key) {
        None | Some(Value::Null) => Ok(Vec::new()),
        Some(Value::Array(items)) => items
            .iter()
            .enumerate()
            .map(|(index, item)| {
                item.as_str()
                    .map(str::to_owned)
                    .ok_or_else(|| format!("`{key}[{index}]` must be a string"))
            })
            .collect(),
        Some(_) => Err(format!("`{key}` must be an array")),
    }
}

fn version_field(root: &Value, key: &str) -> Result<Version, String> {
    let text = required_string(root, key)?;
    Version::parse(&text).ok_or_else(|| format!("`{key}` is not a version: `{text}`"))
}

fn api_field(root: &Value) -> Result<u32, String> {
    let api = match root.get("api") {
        Some(value) => value
            .as_u64()
            .and_then(|api| u32::try_from(api).ok())
            .ok_or_else(|| "`api` must be a non-negative integer".to_owned())?,
        None => return Err("missing `api`".to_owned()),
    };
    if api == 0 {
        return Err("`api` must be at least 1".to_owned());
    }
    Ok(api)
}

fn homepage_field(root: &Value) -> Result<Option<String>, String> {
    let homepage = optional_string_field(root, "homepage")?;
    if let Some(homepage) = &homepage {
        if !valid_http_url(homepage) {
            return Err(format!(
                "`homepage` is not an http or https URL: `{homepage}`"
            ));
        }
    }
    Ok(homepage)
}

fn permissions_field(root: &Value) -> Result<Vec<Permission>, String> {
    let names = string_array_field(root, "permissions")?;
    let mut permissions = Vec::new();
    for name in names {
        let permission =
            Permission::parse(&name).ok_or_else(|| format!("unknown permission `{name}`"))?;
        if permissions.contains(&permission) {
            return Err(format!("duplicate permission `{name}`"));
        }
        permissions.push(permission);
    }
    Ok(permissions)
}

#[cfg(test)]
mod tests {
    use super::*;

    const MANIFEST: &str = r#"{
        "id": "agent",
        "name": "AI Agent",
        "version": "0.1.0",
        "api": 2,
        "min_tking": "0.11.0",
        "summary": "An agent in a pane",
        "author": "boeing240",
        "homepage": "https://github.com/boeing240/tking-agent",
        "permissions": ["terminal.read", "terminal.input", "workspace", "dialogs", "notify"],
        "surfaces": [
            {
                "id": "agent",
                "title": "Agent",
                "program": "bin/agent.exe",
                "args": ["--continue"],
                "default_keybind": "ctrl+shift+a"
            },
            {
                "id": "logs",
                "title": "Agent Logs",
                "program": "bin/agent.exe"
            }
        ]
    }"#;

    #[test]
    fn parses_a_full_manifest() {
        let manifest = parse_manifest(MANIFEST).expect("valid manifest");
        assert_eq!(manifest.id, "agent");
        assert_eq!(manifest.name, "AI Agent");
        assert_eq!(manifest.version, Version::parse("0.1.0").unwrap());
        assert_eq!(manifest.api, 2);
        assert_eq!(manifest.min_tking, Version::parse("0.11.0").unwrap());
        assert_eq!(manifest.summary, "An agent in a pane");
        assert_eq!(manifest.author, "boeing240");
        assert_eq!(
            manifest.homepage.as_deref(),
            Some("https://github.com/boeing240/tking-agent")
        );
        assert_eq!(manifest.permissions, Permission::ALL);
        assert_eq!(manifest.surfaces.len(), 2);
        let first = &manifest.surfaces[0];
        assert_eq!(first.id, "agent");
        assert_eq!(first.title, "Agent");
        assert_eq!(first.program, "bin/agent.exe");
        assert_eq!(first.args, vec!["--continue"]);
        assert_eq!(first.default_keybind.as_deref(), Some("ctrl+shift+a"));
        let second = &manifest.surfaces[1];
        assert!(second.args.is_empty());
        assert_eq!(second.default_keybind, None);
        assert_eq!(manifest.surface(None).map(|s| s.id.as_str()), Some("agent"));
        assert_eq!(
            manifest.surface(Some("logs")).map(|s| s.id.as_str()),
            Some("logs")
        );
        assert_eq!(manifest.surface(Some("missing")), None);
    }

    #[test]
    fn compatibility_checks_api_and_min_tking() {
        let manifest = parse_manifest(MANIFEST).expect("valid manifest");
        assert!(manifest.compatible(Version::parse("0.11.0").unwrap()));
        assert!(manifest.compatible(Version::parse("0.12.3").unwrap()));
        assert!(!manifest.compatible(Version::parse("0.10.0").unwrap()));

        let future_api = MANIFEST.replace("\"api\": 2", "\"api\": 3");
        let manifest = parse_manifest(&future_api).expect("valid manifest");
        assert!(!manifest.compatible(Version::parse("0.13.0").unwrap()));

        let old_api = MANIFEST.replace("\"api\": 2", "\"api\": 1");
        let manifest = parse_manifest(&old_api).expect("valid manifest");
        assert!(!manifest.compatible(Version::parse("0.13.0").unwrap()));
    }

    #[test]
    fn rejects_invalid_manifests() {
        let cases: [(&str, &str); 13] = [
            ("not json", "literal"),
            (
                r#"{"id":"Agent","name":"A","version":"1.0.0","api":1,"min_tking":"0.11.0","surfaces":[{"id":"a","title":"A","program":"a.exe"}]}"#,
                "[a-z0-9-]+",
            ),
            (
                r#"{"id":"a","name":"A","version":"one","api":1,"min_tking":"0.11.0","surfaces":[{"id":"a","title":"A","program":"a.exe"}]}"#,
                "version",
            ),
            (
                r#"{"id":"a","name":"A","version":"1.0.0","api":0,"min_tking":"0.11.0","surfaces":[{"id":"a","title":"A","program":"a.exe"}]}"#,
                "api",
            ),
            (
                r#"{"id":"a","name":"A","version":"1.0.0","api":1,"min_tking":"0.11.0","permissions":["root"],"surfaces":[{"id":"a","title":"A","program":"a.exe"}]}"#,
                "unknown permission",
            ),
            (
                r#"{"id":"a","name":"A","version":"1.0.0","api":1,"min_tking":"0.11.0","permissions":["notify","notify"],"surfaces":[{"id":"a","title":"A","program":"a.exe"}]}"#,
                "duplicate permission",
            ),
            (
                r#"{"id":"a","name":"A","version":"1.0.0","api":1,"min_tking":"0.11.0","surfaces":[]}"#,
                "at least one surface",
            ),
            (
                r#"{"id":"a","name":"A","version":"1.0.0","api":1,"min_tking":"0.11.0","surfaces":[{"id":"a","title":"A","program":"../a.exe"}]}"#,
                "inside the extension folder",
            ),
            (
                r#"{"id":"a","name":"A","version":"1.0.0","api":1,"min_tking":"0.11.0","surfaces":[{"id":"a","title":"A","program":"C:\\a.exe"}]}"#,
                "relative path",
            ),
            (
                r#"{"id":"a","name":"A","version":"1.0.0","api":1,"min_tking":"0.11.0","surfaces":[{"id":"a","title":"A","program":"/a.exe"}]}"#,
                "relative path",
            ),
            (
                r#"{"id":"a","name":"A","version":"1.0.0","api":1,"min_tking":"0.11.0","surfaces":[{"id":"a","title":"A","program":"a.exe"},{"id":"a","title":"B","program":"b.exe"}]}"#,
                "duplicate surface",
            ),
            (
                r#"{"id":"a","name":"A","version":"1.0.0","api":1,"min_tking":"0.11.0","homepage":"ftp://x","surfaces":[{"id":"a","title":"A","program":"a.exe"}]}"#,
                "homepage",
            ),
            (
                r#"{"id":"a","name":"A","version":"1.0.0","api":1,"min_tking":"0.11.0","surfaces":[{"id":"a","title":"A","program":"a.exe","args":"-x"}]}"#,
                "args",
            ),
        ];
        for (text, expected) in cases {
            let error = parse_manifest(text).expect_err(text);
            assert!(
                error.contains(expected),
                "`{error}` should mention `{expected}`"
            );
        }
    }

    const CATALOG: &str = r#"{
        "schema": 1,
        "extensions": [
            {
                "id": "agent",
                "name": "AI Agent",
                "version": "0.1.0",
                "api": 2,
                "min_tking": "0.11.0",
                "summary": "An agent in a pane",
                "author": "boeing240",
                "homepage": "https://github.com/boeing240/tking-agent",
                "permissions": ["terminal.read", "terminal.input"],
                "url": "https://github.com/boeing240/tking-agent/releases/download/v0.1.0/agent-0.1.0.zip",
                "sha256": "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA"
            }
        ]
    }"#;

    #[test]
    fn parses_catalog_entries_and_searches_them() {
        let catalog = parse_catalog(CATALOG).expect("valid catalog");
        assert_eq!(catalog.schema, 1);
        assert_eq!(catalog.extensions.len(), 1);
        let entry = catalog.entry("agent").expect("agent entry");
        assert_eq!(entry.version, Version::parse("0.1.0").unwrap());
        assert_eq!(
            entry.permissions,
            vec![Permission::TerminalRead, Permission::TerminalInput]
        );
        assert_eq!(
            entry.sha256,
            "a".repeat(64),
            "digest is normalised to lowercase"
        );
        assert!(entry.compatible(Version::parse("0.11.0").unwrap()));
        assert!(!entry.compatible(Version::parse("0.10.0").unwrap()));
        assert_eq!(catalog.entry("missing"), None);
        assert_eq!(catalog.search("AGENT").len(), 1);
        assert_eq!(catalog.search("pane").len(), 1);
        assert_eq!(catalog.search("nothing").len(), 0);

        let empty = parse_catalog(r#"{"schema":1,"extensions":[]}"#).expect("empty catalog");
        assert!(empty.extensions.is_empty());
    }

    #[test]
    fn rejects_invalid_catalogs() {
        let cases: [(&str, &str); 6] = [
            (r#"{"schema":2,"extensions":[]}"#, "schema"),
            (r#"{"extensions":[]}"#, "schema"),
            (r#"{"schema":1}"#, "extensions"),
            (
                r#"{"schema":1,"extensions":[{"id":"a","name":"A","version":"1.0.0","api":1,"min_tking":"0.11.0","url":"https://x/a.zip","sha256":"abc"}]}"#,
                "sha256",
            ),
            (
                r#"{"schema":1,"extensions":[{"id":"a","name":"A","version":"1.0.0","api":1,"min_tking":"0.11.0","url":"file:///a.zip","sha256":"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"}]}"#,
                "url",
            ),
            (
                r#"{"schema":1,"extensions":[
                    {"id":"a","name":"A","version":"1.0.0","api":1,"min_tking":"0.11.0","url":"https://x/a.zip","sha256":"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"},
                    {"id":"a","name":"B","version":"1.0.0","api":1,"min_tking":"0.11.0","url":"https://x/b.zip","sha256":"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"}
                ]}"#,
                "duplicate extension",
            ),
        ];
        for (text, expected) in cases {
            let error = parse_catalog(text).expect_err(text);
            assert!(
                error.contains(expected),
                "`{error}` should mention `{expected}`"
            );
        }
    }

    #[test]
    fn permission_table_maps_methods_to_permissions() {
        let all = Permission::ALL;
        assert!(allows("hello", &[]));
        assert!(allows("events.subscribe", &[]));
        assert!(allows("context.pane", &all));
        assert!(!allows("context.pane", &[Permission::Notify]));
        assert!(allows("pane.type", &[Permission::TerminalInput]));
        assert!(allows("pane.run", &[Permission::TerminalInput]));
        assert!(allows("pane.keys", &[Permission::TerminalInput]));
        assert!(!allows("pane.type", &[Permission::TerminalRead]));
        for method in [
            "workspace.list",
            "workspace.open",
            "workspace.focus",
            "workspace.close",
            "workspace.zoom",
        ] {
            assert!(allows(method, &[Permission::Workspace]), "{method}");
            assert!(!allows(method, &[]), "{method}");
        }
        for method in ["dialog.confirm", "dialog.message", "dialog.choose"] {
            assert!(allows(method, &[Permission::Dialogs]), "{method}");
            assert!(!allows(method, &[]), "{method}");
        }
        assert!(allows("notify", &[Permission::Notify]));
        assert!(!allows("notify", &[]));
        assert!(!allows("unknown.method", &all));
        assert!(!known_method("unknown.method"));
        assert!(known_method("context.pane"));
        assert!(known_method("workspace.zoom"));
    }

    #[test]
    fn parses_surface_action_names() {
        assert_eq!(parse_surface_name("agent"), Ok(("agent".to_owned(), None)));
        assert_eq!(
            parse_surface_name("agent.chat"),
            Ok(("agent".to_owned(), Some("chat".to_owned())))
        );
        for bad in [
            "",
            "Agent",
            "agent..chat",
            "agent.",
            ".chat",
            "agent.chat.x",
            "a_b",
        ] {
            assert!(
                parse_surface_name(bad).is_err(),
                "`{bad}` should be rejected"
            );
        }
    }

    #[test]
    fn permission_descriptions_cover_every_permission() {
        for permission in Permission::ALL {
            assert_eq!(Permission::parse(permission.as_str()), Some(permission));
            assert!(!permission.description().is_empty());
            assert_eq!(permission.to_string(), permission.as_str());
        }
    }

    #[test]
    fn surface_refs_parse_and_format_extension_names() {
        let reference = SurfaceRef::parse_ext("agent.chat").expect("valid ref");
        assert_eq!(
            reference,
            SurfaceRef::Extension {
                id: "agent".to_owned(),
                surface: "chat".to_owned(),
            }
        );
        assert_eq!(reference.ext_text().as_deref(), Some("agent.chat"));
        assert_eq!(reference.extension_id(), Some("agent"));
        assert_eq!(reference.surface_id(), Some("chat"));
        assert_eq!(SurfaceRef::Shell.ext_text(), None);
        assert_eq!(SurfaceRef::Shell.extension_id(), None);
        assert_eq!(SurfaceRef::Shell.surface_id(), None);
        assert!(SurfaceRef::parse_ext("agent").is_err());
        assert!(SurfaceRef::parse_ext("agent.chat.x").is_err());
        assert!(SurfaceRef::parse_ext("Agent.chat").is_err());
    }
}
