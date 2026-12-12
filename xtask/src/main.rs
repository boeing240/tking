//! Workspace tasks: `cargo xtask <command>`.
//!
//! Commands:
//!   vendor           download, verify and unpack libghostty-vt (source + deps)
//!   build-vt         build libghostty-vt with Zig into `vendor/build/libghostty-vt`
//!   dist             unpack the official prebuilt Windows zip into `vendor/build/libghostty-vt`
//!   vendor-status    report what is vendored, built and pinned
//!
//! Configuration lives in `vendor/versions.toml`.

mod download;
mod icon;
mod package;
mod pins;
mod sign;
mod status;
mod vendor;

use std::env;
use std::process::ExitCode;

fn main() -> ExitCode {
    let mut args = env::args().skip(1);
    let command = args.next();
    let rest: Vec<String> = args.collect();
    let root = workspace_root();

    let result = match command.as_deref() {
        Some("vendor") => vendor::vendor(&root, &rest),
        Some("build-vt") => vendor::build_vt(&root, &rest),
        Some("dist") => vendor::unpack_dist(&root, &rest),
        Some("vendor-status") => status::print_status(&root),
        Some("package") => package::package(&root, &rest),
        Some("icon") => icon::icon(&root, &rest),
        Some("setup") => package::setup(&root, &rest),
        Some("checksums") => package::checksums(&root, &rest),
        Some("release") => package::release(&root, &rest),
        Some("sign") => sign::sign(&root, &rest),
        Some("help") | Some("-h") | Some("--help") | None => {
            print_help();
            return ExitCode::SUCCESS;
        }
        Some(other) => Err(format!("unknown command `{other}`; run `cargo xtask help`")),
    };

    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("xtask: {message}");
            ExitCode::FAILURE
        }
    }
}

fn print_help() {
    println!(
        "\
tking workspace tasks

  cargo xtask vendor          download + verify + unpack libghostty-vt source and deps
  cargo xtask build-vt        build libghostty-vt with Zig (needs `cargo xtask vendor`)
  cargo xtask dist            unpack the official prebuilt Windows zip instead of building
  cargo xtask vendor-status   show what is vendored, built and pinned
  cargo xtask package         build the release binary and write dist/*.zip
  cargo xtask icon [--exe P]  replace the icon group of target/release/tking.exe
  cargo xtask setup           build dist/tking-setup-VERSION.exe from the package
  cargo xtask checksums       write dist/SHA256SUMS over the zip and setup exe
  cargo xtask release         package, setup and checksums in one go
  cargo xtask sign [--strict] <file>...
                              sign artifacts (TKING_PFX, TKING_CERT_SHA1 or
                              TKING_CERT_SUBJECT; skipped when unset)

Zig is found on PATH or in $TKING_ZIG (path to zig.exe or its directory).
Signing uses signtool.exe when available, otherwise PowerShell.
"
    );
}

/// The workspace root: the parent of the directory holding xtask's manifest.
fn workspace_root() -> std::path::PathBuf {
    let manifest = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    manifest
        .parent()
        .map(std::path::Path::to_path_buf)
        .unwrap_or(manifest)
}
