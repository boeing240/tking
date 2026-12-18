//! Extension folders, the catalog and verified zip installation.

use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use tking_core::extension::{parse_catalog, parse_manifest, valid_id};
use tking_core::{Catalog, Entry, Manifest, Version};

use crate::http;
use crate::update::sha256_file;

const CATALOG_LIMIT: usize = 1 << 20;
const ZIP_LIMIT: usize = 128 << 20;
const EXTRACTED_LIMIT: u64 = 256 << 20;
const MAX_ENTRIES: usize = 4096;

static COUNTER: AtomicU64 = AtomicU64::new(0);

fn next_id() -> u64 {
    COUNTER.fetch_add(1, Ordering::Relaxed)
}

/// An extension folder found on disk.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Installed {
    pub manifest: Manifest,
    pub dir: PathBuf,
}

/// How a catalog entry relates to what is installed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    NotInstalled,
    Installed(Version),
    UpdateAvailable(Version, Version),
    Incompatible,
}

/// `%APPDATA%\tking\extensions`.
pub fn extensions_dir() -> Option<PathBuf> {
    std::env::var_os("APPDATA").map(|dir| PathBuf::from(dir).join("tking").join("extensions"))
}

/// `%LOCALAPPDATA%\tking\extensions\tmp`.
pub fn temp_dir() -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA").map(|dir| {
        PathBuf::from(dir)
            .join("tking")
            .join("extensions")
            .join("tmp")
    })
}

/// Fetch and parse the catalog at `url`.
pub fn fetch_catalog(url: &str) -> Result<Catalog, String> {
    let body = http::fetch(url, CATALOG_LIMIT)?;
    let text = String::from_utf8(body).map_err(|_| "the catalog is not valid UTF-8".to_owned())?;
    parse_catalog(&text)
}

/// The valid extension folders under `root`, sorted by id.
pub fn scan(root: &Path) -> Vec<Installed> {
    let mut installed = Vec::new();
    let Ok(entries) = fs::read_dir(root) else {
        return installed;
    };
    for entry in entries.flatten() {
        let dir = entry.path();
        if !dir.is_dir() {
            continue;
        }
        let Some(name) = dir.file_name().and_then(|name| name.to_str()) else {
            continue;
        };
        if !valid_id(name) {
            continue;
        }
        let Ok(text) = read_text(&dir.join("manifest.json"), CATALOG_LIMIT) else {
            continue;
        };
        let Ok(manifest) = parse_manifest(&text) else {
            continue;
        };
        if manifest.id != name {
            continue;
        }
        installed.push(Installed { manifest, dir });
    }
    installed.sort_by(|a, b| a.manifest.id.cmp(&b.manifest.id));
    installed
}

/// Download the entry's archive into `temp_root` and verify its SHA-256.
pub fn download_zip(entry: &Entry, temp_root: &Path) -> Result<PathBuf, String> {
    if !valid_id(&entry.id) {
        return Err(format!("invalid extension id `{}`", entry.id));
    }
    fs::create_dir_all(temp_root)
        .map_err(|err| format!("cannot create {}: {err}", temp_root.display()))?;
    let path = temp_root.join(format!(
        "{}-{}-{}.zip",
        entry.id,
        std::process::id(),
        next_id()
    ));
    let _ = fs::remove_file(&path);
    http::download(&entry.url, &path, ZIP_LIMIT)?;
    let actual = sha256_file(&path)?;
    if actual != entry.sha256 {
        let _ = fs::remove_file(&path);
        return Err(format!("{} failed the SHA-256 check", entry.id));
    }
    Ok(path)
}

/// Extract a verified archive, validate its manifest against `entry` and move
/// the folder into `root/<id>`, replacing an older install.
pub fn install_zip(
    zip_path: &Path,
    entry: &Entry,
    root: &Path,
    temp_root: &Path,
) -> Result<Manifest, String> {
    if !valid_id(&entry.id) {
        return Err(format!("invalid extension id `{}`", entry.id));
    }
    fs::create_dir_all(temp_root)
        .map_err(|err| format!("cannot create {}: {err}", temp_root.display()))?;
    let staging = temp_root.join(format!(
        "stage-{}-{}-{}",
        entry.id,
        std::process::id(),
        next_id()
    ));
    let _ = fs::remove_dir_all(&staging);
    fs::create_dir_all(&staging)
        .map_err(|err| format!("cannot create {}: {err}", staging.display()))?;
    let result = install_staged(zip_path, entry, root, temp_root, &staging);
    let _ = fs::remove_dir_all(&staging);
    result
}

fn install_staged(
    zip_path: &Path,
    entry: &Entry,
    root: &Path,
    temp_root: &Path,
    staging: &Path,
) -> Result<Manifest, String> {
    extract_zip(zip_path, staging)?;
    let manifest = read_manifest(staging)?;
    validate_matches(&manifest, entry)?;
    let tking = Version::current();
    if !manifest.compatible(tking) {
        return Err(format!(
            "{} {} needs tking {} (API {}), this is tking {tking}",
            manifest.name, manifest.version, manifest.min_tking, manifest.api
        ));
    }
    for surface in &manifest.surfaces {
        let program = staging.join(&surface.program);
        if !program.is_file() {
            return Err(format!(
                "surface `{}` program `{}` is missing from the archive",
                surface.id, surface.program
            ));
        }
    }
    fs::create_dir_all(root).map_err(|err| format!("cannot create {}: {err}", root.display()))?;
    let target = root.join(&entry.id);
    if target.exists() {
        let backup = temp_root.join(format!(
            "old-{}-{}-{}",
            entry.id,
            std::process::id(),
            next_id()
        ));
        let _ = fs::remove_dir_all(&backup);
        move_dir(&target, &backup)?;
        if let Err(err) = move_dir(staging, &target) {
            let _ = move_dir(&backup, &target);
            return Err(err);
        }
        let _ = fs::remove_dir_all(&backup);
    } else {
        move_dir(staging, &target)?;
    }
    Ok(manifest)
}

/// Delete an installed extension folder.
pub fn remove(id: &str, root: &Path) -> Result<(), String> {
    if !valid_id(id) {
        return Err(format!("invalid extension id `{id}`"));
    }
    let dir = root.join(id);
    if !dir.is_dir() {
        return Err(format!("extension `{id}` is not installed"));
    }
    fs::remove_dir_all(&dir).map_err(|err| format!("cannot remove {}: {err}", dir.display()))
}

/// How `entry` relates to the installed folders.
pub fn status(entry: &Entry, installed: &[Installed], tking: Version) -> Status {
    if !entry.compatible(tking) {
        return Status::Incompatible;
    }
    match installed
        .iter()
        .find(|installed| installed.manifest.id == entry.id)
    {
        None => Status::NotInstalled,
        Some(current) if entry.version > current.manifest.version => {
            Status::UpdateAvailable(current.manifest.version, entry.version)
        }
        Some(current) => Status::Installed(current.manifest.version),
    }
}

fn read_manifest(dir: &Path) -> Result<Manifest, String> {
    let text = read_text(&dir.join("manifest.json"), CATALOG_LIMIT)
        .map_err(|err| format!("the archive has no usable manifest.json: {err}"))?;
    parse_manifest(&text).map_err(|err| format!("manifest.json: {err}"))
}

fn validate_matches(manifest: &Manifest, entry: &Entry) -> Result<(), String> {
    if manifest.id != entry.id {
        return Err(format!(
            "the archive contains `{}`, not `{}`",
            manifest.id, entry.id
        ));
    }
    if manifest.version != entry.version {
        return Err(format!(
            "the archive contains version {}, the catalog lists {}",
            manifest.version, entry.version
        ));
    }
    let same_permissions = manifest.permissions.len() == entry.permissions.len()
        && entry
            .permissions
            .iter()
            .all(|permission| manifest.permissions.contains(permission));
    if !same_permissions {
        return Err("the archive's permissions do not match the catalog entry".to_owned());
    }
    Ok(())
}

fn read_text(path: &Path, limit: usize) -> Result<String, String> {
    let file = File::open(path).map_err(|err| format!("cannot open {}: {err}", path.display()))?;
    let mut bytes = Vec::new();
    file.take((limit + 1) as u64)
        .read_to_end(&mut bytes)
        .map_err(|err| format!("cannot read {}: {err}", path.display()))?;
    if bytes.len() > limit {
        return Err(format!("{} is too large", path.display()));
    }
    String::from_utf8(bytes).map_err(|_| format!("{} is not valid UTF-8", path.display()))
}

fn safe_entry_path(name: &str) -> Result<PathBuf, String> {
    if name.is_empty() {
        return Err("the archive has an entry with an empty name".to_owned());
    }
    if name.contains(':') || name.starts_with('/') || name.starts_with('\\') {
        return Err(format!("archive entry `{name}` is not a relative path"));
    }
    let mut path = PathBuf::new();
    for segment in name.split(['/', '\\']) {
        if segment.is_empty() || segment == "." {
            continue;
        }
        if segment == ".." {
            return Err(format!(
                "archive entry `{name}` escapes the extension folder"
            ));
        }
        path.push(segment);
    }
    if path.as_os_str().is_empty() {
        return Err(format!("archive entry `{name}` has no file name"));
    }
    Ok(path)
}

fn extract_zip(zip_path: &Path, dest: &Path) -> Result<(), String> {
    let file =
        File::open(zip_path).map_err(|err| format!("cannot open {}: {err}", zip_path.display()))?;
    let mut archive = zip::ZipArchive::new(file)
        .map_err(|err| format!("cannot read the extension archive: {err}"))?;
    if archive.len() > MAX_ENTRIES {
        return Err("the extension archive has too many entries".to_owned());
    }
    let mut total: u64 = 0;
    for index in 0..archive.len() {
        let mut item = archive
            .by_index(index)
            .map_err(|err| format!("cannot read archive entry {index}: {err}"))?;
        let name = item.name().to_owned();
        let relative = safe_entry_path(&name)?;
        if item.unix_mode().is_some_and(is_link_mode) {
            return Err(format!("archive entry `{name}` is a link"));
        }
        let target = dest.join(&relative);
        if item.is_dir() || name.ends_with('/') || name.ends_with('\\') {
            fs::create_dir_all(&target)
                .map_err(|err| format!("cannot create {}: {err}", target.display()))?;
            continue;
        }
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent)
                .map_err(|err| format!("cannot create {}: {err}", parent.display()))?;
        }
        let mut out = File::create(&target)
            .map_err(|err| format!("cannot write {}: {err}", target.display()))?;
        let mut buffer = [0u8; 64 * 1024];
        loop {
            let read = item
                .read(&mut buffer)
                .map_err(|err| format!("cannot read archive entry `{name}`: {err}"))?;
            if read == 0 {
                break;
            }
            total += read as u64;
            if total > EXTRACTED_LIMIT {
                return Err("the extension archive is too large when extracted".to_owned());
            }
            out.write_all(&buffer[..read])
                .map_err(|err| format!("cannot write {}: {err}", target.display()))?;
        }
    }
    Ok(())
}

fn is_link_mode(mode: u32) -> bool {
    mode & 0o170000 == 0o120000
}

fn move_dir(from: &Path, to: &Path) -> Result<(), String> {
    if fs::rename(from, to).is_ok() {
        return Ok(());
    }
    copy_dir(from, to)?;
    fs::remove_dir_all(from).map_err(|err| format!("cannot remove {}: {err}", from.display()))
}

fn copy_dir(from: &Path, to: &Path) -> Result<(), String> {
    fs::create_dir_all(to).map_err(|err| format!("cannot create {}: {err}", to.display()))?;
    let entries =
        fs::read_dir(from).map_err(|err| format!("cannot read {}: {err}", from.display()))?;
    for entry in entries.flatten() {
        let source = entry.path();
        let target = to.join(entry.file_name());
        if source.is_dir() {
            copy_dir(&source, &target)?;
        } else {
            fs::copy(&source, &target).map_err(|err| {
                format!(
                    "cannot copy {} to {}: {err}",
                    source.display(),
                    target.display()
                )
            })?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tking_core::Permission;
    use tking_core::extension::parse_manifest;

    fn temp_root(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "tking-ext-test-{}-{}-{}",
            name,
            std::process::id(),
            next_id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn make_zip(path: &Path, files: &[(&str, &[u8])]) {
        let mut writer = zip::ZipWriter::new(File::create(path).unwrap());
        let options = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);
        for (name, contents) in files {
            writer.start_file(*name, options).unwrap();
            writer.write_all(contents).unwrap();
        }
        writer.finish().unwrap();
    }

    const MANIFEST: &str = r#"{
        "id": "echo",
        "name": "Echo",
        "version": "0.1.0",
        "api": 2,
        "min_tking": "0.10.0",
        "summary": "Echoes the bridge context",
        "permissions": ["terminal.read", "notify"],
        "surfaces": [
            { "id": "echo", "title": "Echo", "program": "bin/echo.cmd" }
        ]
    }"#;

    fn entry_for(zip: &Path, manifest: &Manifest) -> Entry {
        Entry {
            id: manifest.id.clone(),
            name: manifest.name.clone(),
            version: manifest.version,
            api: manifest.api,
            min_tking: manifest.min_tking,
            summary: manifest.summary.clone(),
            author: manifest.author.clone(),
            homepage: manifest.homepage.clone(),
            permissions: manifest.permissions.clone(),
            url: "http://127.0.0.1:1/echo.zip".to_owned(),
            sha256: sha256_file(zip).unwrap(),
        }
    }

    #[test]
    fn installs_a_valid_archive_and_replaces_the_old_folder() {
        let root = temp_root("install");
        let temp = root.join("tmp");
        let zip_path = root.join("echo.zip");
        make_zip(
            &zip_path,
            &[
                ("manifest.json", MANIFEST.as_bytes()),
                ("bin/echo.cmd", b"@echo off\r\n"),
                ("assets/readme.txt", b"hi"),
            ],
        );
        let manifest = parse_manifest(MANIFEST).unwrap();
        let entry = entry_for(&zip_path, &manifest);
        let installed = install_zip(&zip_path, &entry, &root.join("ext"), &temp).unwrap();
        assert_eq!(installed, manifest);
        let folder = root.join("ext").join("echo");
        assert!(folder.join("manifest.json").is_file());
        assert!(folder.join("bin").join("echo.cmd").is_file());
        assert_eq!(
            fs::read(folder.join("assets").join("readme.txt")).unwrap(),
            b"hi"
        );
        assert_eq!(scan(&root.join("ext")).len(), 1);

        let newer_manifest = MANIFEST.replace("0.1.0", "0.2.0");
        let newer = parse_manifest(&newer_manifest).unwrap();
        let zip2 = root.join("echo2.zip");
        make_zip(
            &zip2,
            &[
                ("manifest.json", newer_manifest.as_bytes()),
                ("bin/echo.cmd", b"@echo off\r\necho v2\r\n"),
            ],
        );
        let entry2 = entry_for(&zip2, &newer);
        install_zip(&zip2, &entry2, &root.join("ext"), &temp).unwrap();
        assert_eq!(
            fs::read_to_string(folder.join("bin").join("echo.cmd")).unwrap(),
            "@echo off\r\necho v2\r\n"
        );
        assert!(!folder.join("assets").exists());
        assert!(
            temp.read_dir().unwrap().next().is_none(),
            "staging is cleaned"
        );
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn rejects_archives_with_unsafe_paths() {
        let root = temp_root("unsafe");
        let temp = root.join("tmp");
        for (index, name) in [
            "../evil.txt",
            "/abs.txt",
            "C:\\evil.txt",
            "a/../../evil.txt",
        ]
        .into_iter()
        .enumerate()
        {
            let zip_path = root.join(format!("bad{index}.zip"));
            make_zip(
                &zip_path,
                &[("manifest.json", MANIFEST.as_bytes()), (name, b"x")],
            );
            let manifest = parse_manifest(MANIFEST).unwrap();
            let entry = entry_for(&zip_path, &manifest);
            let error = install_zip(&zip_path, &entry, &root.join("ext"), &temp).unwrap_err();
            assert!(
                error.contains("escapes") || error.contains("relative path"),
                "`{name}`: {error}"
            );
        }
        assert!(!root.join("evil.txt").exists());
        assert!(!root.join("ext").join("echo").exists());

        let link_zip = root.join("link.zip");
        let mut writer = zip::ZipWriter::new(File::create(&link_zip).unwrap());
        let options = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Stored);
        writer.start_file("link", options).unwrap();
        writer.write_all(b"target").unwrap();
        writer.finish().unwrap();
        extract_zip(&link_zip, &root.join("out")).unwrap();
        assert!(is_link_mode(0o120777));
        assert!(!is_link_mode(0o100644));
        assert!(!is_link_mode(0o040755));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn rejects_a_manifest_that_disagrees_with_the_catalog() {
        let root = temp_root("mismatch");
        let temp = root.join("tmp");
        let manifest = parse_manifest(MANIFEST).unwrap();
        let cases = [
            MANIFEST.replace("\"id\": \"echo\"", "\"id\": \"other\""),
            MANIFEST.replace("\"version\": \"0.1.0\"", "\"version\": \"0.2.0\""),
            MANIFEST.replace("[\"terminal.read\", \"notify\"]", "[\"terminal.read\"]"),
            MANIFEST.replace("bin/echo.cmd", "bin/missing.cmd"),
        ];
        for (index, text) in cases.into_iter().enumerate() {
            let zip_path = root.join(format!("m{index}.zip"));
            make_zip(
                &zip_path,
                &[
                    ("manifest.json", text.as_bytes()),
                    ("bin/echo.cmd", b"@echo off"),
                ],
            );
            let entry = entry_for(&zip_path, &manifest);
            let error = install_zip(&zip_path, &entry, &root.join("ext"), &temp).unwrap_err();
            assert!(!error.is_empty(), "case {index}");
            assert!(!root.join("ext").join("echo").exists(), "case {index}");
        }
        let zip_path = root.join("incompatible.zip");
        let future = MANIFEST.replace("\"min_tking\": \"0.10.0\"", "\"min_tking\": \"99.0.0\"");
        make_zip(
            &zip_path,
            &[
                ("manifest.json", future.as_bytes()),
                ("bin/echo.cmd", b"@echo off"),
            ],
        );
        let entry = entry_for(&zip_path, &manifest);
        let error = install_zip(&zip_path, &entry, &root.join("ext"), &temp).unwrap_err();
        assert!(error.contains("needs tking 99.0.0"), "{error}");
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn scan_skips_broken_and_mismatched_folders() {
        let root = temp_root("scan");
        let ext = root.join("ext");
        fs::create_dir_all(ext.join("echo")).unwrap();
        fs::write(ext.join("echo").join("manifest.json"), MANIFEST).unwrap();
        fs::create_dir_all(ext.join("broken")).unwrap();
        fs::write(ext.join("broken").join("manifest.json"), "{not json").unwrap();
        fs::create_dir_all(ext.join("other")).unwrap();
        fs::write(ext.join("other").join("manifest.json"), MANIFEST).unwrap();
        fs::create_dir_all(ext.join("NotAnId")).unwrap();
        fs::write(ext.join("NotAnId").join("manifest.json"), MANIFEST).unwrap();
        let installed = scan(&ext);
        assert_eq!(installed.len(), 1);
        assert_eq!(installed[0].manifest.id, "echo");
        assert_eq!(installed[0].dir, ext.join("echo"));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn remove_deletes_only_installed_ids() {
        let root = temp_root("remove");
        let ext = root.join("ext");
        fs::create_dir_all(ext.join("echo")).unwrap();
        fs::write(ext.join("echo").join("manifest.json"), MANIFEST).unwrap();
        remove("echo", &ext).unwrap();
        assert!(!ext.join("echo").exists());
        assert!(remove("echo", &ext).is_err());
        assert!(remove("../echo", &ext).is_err());
        assert!(remove("Echo", &ext).is_err());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn status_reports_install_state_and_compatibility() {
        let manifest = parse_manifest(MANIFEST).unwrap();
        let installed = vec![Installed {
            manifest: manifest.clone(),
            dir: PathBuf::from("x"),
        }];
        let mut entry = Entry {
            id: manifest.id.clone(),
            name: manifest.name.clone(),
            version: Version::parse("0.2.0").unwrap(),
            api: manifest.api,
            min_tking: manifest.min_tking,
            summary: manifest.summary.clone(),
            author: manifest.author.clone(),
            homepage: manifest.homepage.clone(),
            permissions: manifest.permissions.clone(),
            url: "https://example.com/echo.zip".to_owned(),
            sha256: "a".repeat(64),
        };
        let tking = Version::parse("0.11.0").unwrap();
        assert_eq!(
            status(&entry, &installed, tking),
            Status::UpdateAvailable(
                Version::parse("0.1.0").unwrap(),
                Version::parse("0.2.0").unwrap()
            )
        );
        entry.version = Version::parse("0.1.0").unwrap();
        assert_eq!(
            status(&entry, &installed, tking),
            Status::Installed(Version::parse("0.1.0").unwrap())
        );
        assert_eq!(status(&entry, &[], tking), Status::NotInstalled);
        entry.min_tking = Version::parse("99.0.0").unwrap();
        assert_eq!(status(&entry, &installed, tking), Status::Incompatible);
        assert!(entry.permissions.contains(&Permission::TerminalRead));
    }
}
