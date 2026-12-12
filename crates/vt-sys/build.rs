//! Locates the vendored libghostty-vt install tree and emits link flags.
//!
//! The tree is produced by `cargo xtask build-vt` or `cargo xtask dist` at
//! `vendor/build/libghostty-vt` (override with `TKING_VT_DIR`). It contains
//! `include/`, `lib/` and, for the DLL build, `bin/ghostty-vt.dll`.

use std::env;
use std::path::{Path, PathBuf};

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-env-changed=TKING_VT_DIR");

    let manifest = PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let root = manifest
        .ancestors()
        .nth(2)
        .expect("crates/vt-sys lives two levels below the workspace root")
        .to_path_buf();
    let install = env::var_os("TKING_VT_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| root.join("vendor/build/libghostty-vt"));

    let header = install.join("include/ghostty/vt.h");
    if !header.is_file() {
        fail(&format!(
            "libghostty-vt is not vendored yet: {} is missing.\n\
             Run `cargo xtask vendor && cargo xtask build-vt` (or `cargo xtask dist` \
             for the official prebuilt Windows archive).",
            header.display()
        ));
    }

    let os = env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    let lib_dir = install.join("lib");
    let static_link = env::var_os("CARGO_FEATURE_STATIC").is_some();

    println!("cargo:rustc-link-search=native={}", lib_dir.display());

    if os == "windows" {
        if static_link {
            let archive = lib_dir.join("ghostty-vt-static.lib");
            if !archive.is_file() {
                fail(&format!(
                    "feature `static` needs {}, which the DLL install tree does not have; \
                     build libghostty-vt from source with `cargo xtask build-vt`",
                    archive.display()
                ));
            }
            // The GNU host links with a MinGW driver, which only understands
            // `lib<name>.a` / `<name>.a`, not MSVC `.lib` names. Provide an
            // archive under the name the linker looks for.
            let alias = lib_dir.join("libghostty-vt-static.a");
            let stale = std::fs::metadata(&alias)
                .map(|m| m.modified().ok())
                .ok()
                .flatten();
            let source = std::fs::metadata(&archive).and_then(|m| m.modified()).ok();
            if stale.is_none() || stale != source {
                std::fs::copy(&archive, &alias).unwrap_or_else(|e| {
                    fail(&format!(
                        "cannot copy {} to {}: {e}",
                        archive.display(),
                        alias.display()
                    ))
                });
            }
            println!("cargo:rustc-link-lib=static=ghostty-vt-static");
            // Zig's static archive still refers to Windows system libraries.
            for lib in [
                "kernel32", "ntdll", "user32", "advapi32", "bcrypt", "ole32", "shell32", "ws2_32",
                "dbghelp",
            ] {
                println!("cargo:rustc-link-lib=dylib={lib}");
            }
        } else {
            let dll = install.join("bin/ghostty-vt.dll");
            if !dll.is_file() {
                fail(&format!(
                    "{} is missing; the DLL import library needs it next to the test \
                     binaries at run time. Re-run `cargo xtask build-vt` or \
                     `cargo xtask dist`.",
                    dll.display()
                ));
            }
            println!("cargo:rustc-link-lib=dylib=ghostty-vt");
            copy_dll(&dll);
        }
    } else if static_link {
        println!("cargo:rustc-link-lib=static=ghostty-vt-static");
        for lib in ["c", "pthread", "dl", "m"] {
            println!("cargo:rustc-link-lib=dylib={lib}");
        }
    } else {
        println!("cargo:rustc-link-lib=dylib=ghostty-vt");
        // The shared object lives next to the import stub on non-Windows.
        println!("cargo:rustc-link-arg=-Wl,-rpath,{}", lib_dir.display());
    }
}

/// Keep a fresh copy of the DLL next to the linked binary (and the cargo test
/// executables) so `cargo run` and `cargo test` work without PATH changes.
fn copy_dll(dll: &Path) {
    let Ok(out_dir) = env::var("OUT_DIR") else {
        return;
    };
    // OUT_DIR is target/<profile>/build/<pkg>-<hash>/out.
    let mut dir = PathBuf::from(out_dir);
    let mut target_dir = None;
    while dir.pop() {
        if dir.file_name().is_some_and(|name| name == "build") {
            if let Some(profile) = dir.parent() {
                target_dir = profile.parent().map(Path::to_path_buf);
            }
            break;
        }
    }
    let Some(target_dir) = target_dir else {
        return;
    };
    for dest_dir in [target_dir.join("debug"), target_dir.join("debug/deps")] {
        if dest_dir.is_dir() {
            let _ = std::fs::copy(dll, dest_dir.join("ghostty-vt.dll"));
        }
    }
}

fn fail(message: &str) -> ! {
    eprintln!("\nerror: tking-vt-sys: {message}\n");
    std::process::exit(1);
}
