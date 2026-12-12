//! Vendor, build and install libghostty-vt.
//!
//! Layout (all under `vendor/`, git-ignored except `versions.toml`):
//!
//! ```text
//! vendor/dist/                       tarballs and unpacked sources
//!   libghostty-vt-VERSION/           source tree (`zig build` runs here)
//!   libghostty-vt-VERSION-deps/      Zig dependency tree for `--system`
//! vendor/build/libghostty-vt/        install tree (include/, lib/, bin/)
//! ```
//!
//! `crates/vt-sys/build.rs` looks for the install tree and links against it.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::download;
use crate::pins::Pin;

pub fn vendor(root: &Path, _args: &[String]) -> Result<(), String> {
    let pin = Pin::load(root)?;
    let dist = root.join("vendor/dist");
    println!(
        "libghostty-vt {} (zig {}, target {})",
        pin.version, pin.zig, pin.target
    );

    let source_tarball = dist.join(pin.source_tarball_name());
    download::fetch_verified(&pin.source_url, Some(&pin.source_sha256), &source_tarball)?;
    let deps_tarball = dist.join(pin.deps_tarball_name());
    download::fetch_verified(&pin.deps_url, Some(&pin.deps_sha256), &deps_tarball)?;

    let source_dir = dist.join(pin.source_dir_name());
    if source_dir.join("LIB_VERSION").is_file() {
        println!("  unpacked {}", source_dir.display());
    } else {
        println!("  unpack  {}", source_dir.display());
        download::unpack(&source_tarball, &dist)?;
        if !source_dir.join("LIB_VERSION").is_file() {
            return Err(format!(
                "{} does not look like a libghostty-vt source tarball (no LIB_VERSION)",
                source_dir.display()
            ));
        }
    }

    let deps_dir = dist.join(pin.deps_dir_name());
    if deps_dir.is_dir() {
        println!("  unpacked {}", deps_dir.display());
    } else {
        println!("  unpack  {}", deps_dir.display());
        download::unpack(&deps_tarball, &dist)?;
    }

    println!("vendor: done. Next: `cargo xtask build-vt` (or `cargo xtask dist`).");
    Ok(())
}

pub fn build_vt(root: &Path, _args: &[String]) -> Result<(), String> {
    let pin = Pin::load(root)?;
    let dist = root.join("vendor/dist");
    let source_dir = dist.join(pin.source_dir_name());
    let deps_dir = dist.join(pin.deps_dir_name());
    if !source_dir.join("build.zig").is_file() {
        return Err(format!(
            "{} is missing; run `cargo xtask vendor` first",
            source_dir.display()
        ));
    }
    if !deps_dir.is_dir() {
        return Err(format!(
            "{} is missing; run `cargo xtask vendor` first",
            deps_dir.display()
        ));
    }

    let zig = find_zig(&pin)?;
    println!("zig: {}", zig.display());
    let version = Command::new(&zig)
        .arg("version")
        .output()
        .map_err(|e| format!("cannot run {}: {e}", zig.display()))?;
    let version = String::from_utf8_lossy(&version.stdout).trim().to_owned();
    if !version.starts_with(&format!("{}.", pin.zig)) {
        return Err(format!(
            "libghostty-vt {} needs Zig {}.x, found {version} at {}. \
             Set TKING_ZIG to the right zig.exe.",
            pin.version,
            pin.zig,
            zig.display()
        ));
    }

    let install_dir = root.join("vendor/build/libghostty-vt");
    if install_dir.exists() {
        fs::remove_dir_all(&install_dir)
            .map_err(|e| format!("cannot clear {}: {e}", install_dir.display()))?;
    }

    let cache = root.join("target/zig");
    fs::create_dir_all(cache.join("global"))
        .map_err(|e| format!("cannot create {}: {e}", cache.display()))?;

    println!(
        "building libghostty-vt {} -> {}",
        pin.version,
        install_dir.display()
    );
    let target_flag = format!("-Dtarget={}", pin.target);
    let status = Command::new(&zig)
        .current_dir(&source_dir)
        .env("ZIG_GLOBAL_CACHE_DIR", cache.join("global"))
        .env("ZIG_LOCAL_CACHE_DIR", cache.join("local"))
        .args(["build", "--prefix"])
        .arg(&install_dir)
        .arg("--system")
        .arg(&deps_dir)
        .args(["-Doptimize=ReleaseFast", "-Dcpu=baseline"])
        .arg(&target_flag)
        .status()
        .map_err(|e| format!("cannot run zig build: {e}"))?;
    if !status.success() {
        return Err(format!("zig build failed with {status}"));
    }

    check_install_tree(&install_dir)?;
    println!("build-vt: done -> {}", install_dir.display());
    Ok(())
}

/// Install the official prebuilt Windows archive instead of building.
///
/// The archive is not listed in `versions.toml`; its checksum comes from the
/// official `SHA256SUMS` next to the release tarballs.
pub fn unpack_dist(root: &Path, _args: &[String]) -> Result<(), String> {
    let pin = Pin::load(root)?;
    if !pin.target.contains("windows") {
        return Err(format!(
            "prebuilt archives only exist for Windows; target is {}",
            pin.target
        ));
    }

    let dist = root.join("vendor/dist");
    let sums_url = release_base(&pin.source_url).map(|b| format!("{b}/SHA256SUMS"))?;
    let sums_path = dist.join("SHA256SUMS");
    download::fetch_verified(&sums_url, None, &sums_path)?;
    let sums = fs::read_to_string(&sums_path)
        .map_err(|e| format!("cannot read {}: {e}", sums_path.display()))?;

    let zip_name = format!("ghostty-vt-{}-{}.zip", pin.version, pin.target);
    let sha = sums
        .lines()
        .find_map(|line| {
            let mut parts = line.split_whitespace();
            match (parts.next(), parts.next()) {
                (Some(hash), Some(name)) if name == zip_name => Some(hash.to_owned()),
                _ => None,
            }
        })
        .ok_or_else(|| format!("{zip_name} is not listed in {sums_url}"))?;

    let zip_url = format!("{}/{}", release_base(&pin.source_url)?, zip_name);
    let zip = dist.join(&zip_name);
    download::fetch_verified(&zip_url, Some(&sha), &zip)?;

    let staging = root.join("target/xtask/dist-staging");
    download::unpack(&zip, &staging)?;
    let inner = download::single_child_dir(&staging)?;

    let install_dir = root.join("vendor/build/libghostty-vt");
    if install_dir.exists() {
        fs::remove_dir_all(&install_dir)
            .map_err(|e| format!("cannot clear {}: {e}", install_dir.display()))?;
    }
    copy_tree(&inner, &install_dir)?;
    fs::remove_dir_all(&staging).map_err(|e| format!("cannot clear {}: {e}", staging.display()))?;

    check_install_tree(&install_dir)?;
    println!("dist: done -> {}", install_dir.display());
    Ok(())
}

/// `https://host/path/.../file.tar.gz` -> `https://host/path/...`
fn release_base(url: &str) -> Result<&str, String> {
    url.rsplit_once('/')
        .map(|(base, _)| base)
        .ok_or_else(|| format!("cannot derive release directory from {url}"))
}

fn check_install_tree(install_dir: &Path) -> Result<(), String> {
    let header = install_dir.join("include/ghostty/vt.h");
    if !header.is_file() {
        return Err(format!(
            "install tree is incomplete: {} is missing",
            header.display()
        ));
    }
    let lib = install_dir.join("lib/ghostty-vt.lib");
    if env::consts::OS == "windows" && !lib.is_file() {
        return Err(format!(
            "install tree is incomplete: {} is missing",
            lib.display()
        ));
    }
    Ok(())
}

fn copy_tree(from: &Path, to: &Path) -> Result<(), String> {
    fs::create_dir_all(to).map_err(|e| format!("cannot create {}: {e}", to.display()))?;
    for entry in fs::read_dir(from).map_err(|e| format!("cannot read {}: {e}", from.display()))? {
        let entry = entry.map_err(|e| format!("cannot read {}: {e}", from.display()))?;
        let src = entry.path();
        let dst = to.join(entry.file_name());
        if src.is_dir() {
            copy_tree(&src, &dst)?;
        } else {
            fs::copy(&src, &dst)
                .map_err(|e| format!("cannot copy {} to {}: {e}", src.display(), dst.display()))?;
        }
    }
    Ok(())
}

/// Zig from `$TKING_ZIG`, `zig` on PATH, or the conventional local install.
pub fn find_zig(pin: &Pin) -> Result<PathBuf, String> {
    if let Some(raw) = env::var_os("TKING_ZIG") {
        let path = PathBuf::from(raw);
        let path = if path.is_dir() {
            path.join(exe("zig"))
        } else {
            path
        };
        if path.is_file() {
            return Ok(path);
        }
        return Err(format!(
            "TKING_ZIG points to {}, which does not exist",
            path.display()
        ));
    }

    if let Ok(output) = Command::new("zig").arg("version").output() {
        if output.status.success() {
            return Ok(PathBuf::from("zig"));
        }
    }

    let local = PathBuf::from(env::var_os("LOCALAPPDATA").unwrap_or_default())
        .join("zig")
        .join(format!("zig-x86_64-windows-{}", pin.zig))
        .join(exe("zig"));
    if local.is_file() {
        return Ok(local);
    }

    Err(format!(
        "Zig {}.x not found: put it on PATH or set TKING_ZIG to zig.exe \
         (download: https://ziglang.org/download/{}.0/)",
        pin.zig, pin.zig
    ))
}

fn exe(name: &str) -> String {
    if env::consts::OS == "windows" {
        format!("{name}.exe")
    } else {
        name.to_owned()
    }
}
