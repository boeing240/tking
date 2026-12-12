//! `cargo xtask vendor-status`: what is pinned, downloaded and installed.

use std::fs;
use std::path::Path;

use crate::download;
use crate::pins::Pin;

pub fn print_status(root: &Path) -> Result<(), String> {
    let pin = Pin::load(root)?;
    let dist = root.join("vendor/dist");
    println!(
        "pin      libghostty-vt {} / zig {}.x / {}",
        pin.version, pin.zig, pin.target
    );
    println!("source   {}", pin.source_url);
    println!("         sha256 {}", pin.source_sha256);

    let checks: [(&str, std::path::PathBuf, Option<&str>); 3] = [
        (
            "tarball",
            dist.join(pin.source_tarball_name()),
            Some(pin.source_sha256.as_str()),
        ),
        (
            "deps",
            dist.join(pin.deps_tarball_name()),
            Some(pin.deps_sha256.as_str()),
        ),
        ("SHA256SUMS", dist.join("SHA256SUMS"), None),
    ];
    for (label, path, expected) in checks {
        if !path.exists() {
            println!("{label:<9}missing  {}", path.display());
            continue;
        }
        let actual = download::sha256_file(&path)?;
        let state = match expected {
            Some(expected) if actual == expected => "ok",
            Some(_) => "MISMATCH",
            None => "unpinned",
        };
        println!("{label:<9}{state:<9}{}", path.display());
    }

    let source_dir = dist.join(pin.source_dir_name());
    let unpacked = if source_dir.join("LIB_VERSION").is_file() {
        "ok"
    } else {
        "missing"
    };
    println!("unpacked {unpacked:<9}{}", source_dir.display());

    let install = root.join("vendor/build/libghostty-vt");
    let header = install.join("include/ghostty/vt.h");
    let lib = install.join("lib/ghostty-vt.lib");
    if header.is_file() {
        println!("install  ok       {}", install.display());
        if lib.is_file() {
            let size = fs::metadata(&lib).map(|m| m.len()).unwrap_or(0);
            println!("  lib    {} ({size} bytes)", lib.display());
        } else {
            println!("  lib    missing ghostty-vt.lib");
        }
    } else {
        println!("install  missing  {}", install.display());
    }

    Ok(())
}
