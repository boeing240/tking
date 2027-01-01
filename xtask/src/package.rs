//! Release packaging: stage the binaries, zip them, hash the artifacts.

use std::ffi::{OsStr, OsString};
use std::fs;
use std::path::Path;
use std::process::Command;

use crate::download::sha256_file;

const TARGET: &str = "x86_64-pc-windows-gnu";

pub fn version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

pub fn artifact_name() -> String {
    format!("tking-{}-{TARGET}", version())
}

pub fn package(root: &Path, args: &[String]) -> Result<(), String> {
    if !args.iter().any(|arg| arg == "--no-build") {
        run(
            root,
            "cargo",
            ["build", "--release", "--package", "tking-app"],
        )?;
    }

    let release = root.join("target").join("release");
    let exes = [release.join("tking.exe"), release.join("tking-gui.exe")];
    let dll = release.join("ghostty-vt.dll");
    for file in exes.iter().chain(std::iter::once(&dll)) {
        if !file.is_file() {
            return Err(format!(
                "{} is missing; run `cargo build --release` first",
                file.display()
            ));
        }
    }

    let name = artifact_name();
    let dist = root.join("dist");
    let stage = dist.join(&name);
    if stage.exists() {
        fs::remove_dir_all(&stage)
            .map_err(|err| format!("cannot clear {}: {err}", stage.display()))?;
    }
    fs::create_dir_all(&stage)
        .map_err(|err| format!("cannot create {}: {err}", stage.display()))?;

    for exe in &exes {
        let name = exe.file_name().expect("exe name");
        let staged = stage.join(name);
        copy(exe, &staged)?;
        crate::icon::patch_file(&staged, &root.join("assets").join("tking.ico"))?;
    }
    copy(&dll, &stage.join("ghostty-vt.dll"))?;
    copy(&root.join("README.md"), &stage.join("README.md"))?;
    let assets = stage.join("assets");
    fs::create_dir_all(&assets)
        .map_err(|err| format!("cannot create {}: {err}", assets.display()))?;
    for image in ["glass-tabs.png", "glass-split.png"] {
        copy(&root.join("assets").join(image), &assets.join(image))?;
    }

    let license = root.join("vendor").join("libghostty-vt-LICENSE.txt");
    if license.is_file() {
        copy(&license, &stage.join("LICENSE-libghostty-vt.txt"))?;
    } else {
        println!(
            "package: {} is missing; the archive carries no third-party license",
            license.display()
        );
    }

    let zip = dist.join(format!("{name}.zip"));
    if zip.exists() {
        fs::remove_file(&zip).map_err(|err| format!("cannot remove {}: {err}", zip.display()))?;
    }
    run(
        root,
        "tar",
        [
            OsString::from("-a"),
            OsString::from("-c"),
            OsString::from("-f"),
            zip.clone().into_os_string(),
            OsString::from("-C"),
            dist.clone().into_os_string(),
            OsString::from(&name),
        ],
    )?;

    println!("package: {}", zip.display());
    Ok(())
}

pub fn setup(root: &Path, _args: &[String]) -> Result<(), String> {
    let stage = root.join("dist").join(artifact_name());
    if !stage.join("tking.exe").is_file() {
        return Err("the release payload is missing; run `cargo xtask package` first".to_owned());
    }

    let status = Command::new("cargo")
        .args(["build", "--release", "--package", "tking-setup"])
        .env("TKING_SETUP_PAYLOAD", &stage)
        .current_dir(root)
        .status()
        .map_err(|err| format!("cannot run cargo: {err}"))?;
    if !status.success() {
        return Err(format!("building the installer failed with {status}"));
    }

    let built = root.join("target").join("release").join("tking-setup.exe");
    crate::icon::patch_file(&built, &root.join("assets").join("tking.ico"))?;
    let output = root
        .join("dist")
        .join(format!("tking-setup-{}.exe", version()));
    fs::copy(&built, &output).map_err(|err| format!("cannot write {}: {err}", output.display()))?;
    println!("setup: {}", output.display());
    Ok(())
}

pub fn checksums(root: &Path, _args: &[String]) -> Result<(), String> {
    let dist = root.join("dist");
    let mut lines = Vec::new();
    let entries =
        fs::read_dir(&dist).map_err(|err| format!("cannot read {}: {err}", dist.display()))?;
    for entry in entries {
        let path = entry.map_err(|err| err.to_string())?.path();
        let extension = path.extension().and_then(OsStr::to_str);
        if !matches!(extension, Some("zip" | "exe")) {
            continue;
        }
        let name = path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
        lines.push((sha256_file(&path)?, name));
    }
    lines.sort_by(|left, right| left.1.cmp(&right.1));
    let text: String = lines
        .iter()
        .map(|(hash, name)| format!("{hash}  {name}\n"))
        .collect();
    let sums = dist.join("SHA256SUMS");
    fs::write(&sums, text).map_err(|err| format!("cannot write {}: {err}", sums.display()))?;
    println!("checksums: {} ({} entries)", sums.display(), lines.len());
    Ok(())
}

pub fn release(root: &Path, args: &[String]) -> Result<(), String> {
    package(root, args)?;
    setup(root, &[])?;
    checksums(root, &[])?;
    Ok(())
}

fn copy(from: &Path, to: &Path) -> Result<(), String> {
    fs::copy(from, to)
        .map(|_| ())
        .map_err(|err| format!("cannot copy {} to {}: {err}", from.display(), to.display()))
}

fn run<I, S>(dir: &Path, program: &str, args: I) -> Result<(), String>
where
    I: IntoIterator<Item = S>,
    S: AsRef<OsStr>,
{
    let status = Command::new(program)
        .args(args)
        .current_dir(dir)
        .status()
        .map_err(|err| format!("cannot run `{program}`: {err}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("`{program}` failed with {status}"))
    }
}
