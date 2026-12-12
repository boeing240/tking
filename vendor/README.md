//! How libghostty-vt is vendored, built and linked.
//!
//! Inputs are pinned in `vendor/versions.toml` (version, exact Zig minor,
//! target triple, SHA-256 of the source and dependency tarballs, taken from
//! the signed `SHA256SUMS` of the release).
//!
//! ```text
//! vendor/dist/                 tarballs + unpacked sources (git-ignored)
//! vendor/build/libghostty-vt/  install tree: include/, lib/, bin/ (git-ignored)
//! ```
//!
//! `crates/vt-sys/build.rs` looks for the install tree (override with
//! `TKING_VT_DIR`), links `ghostty-vt.lib` and copies `ghostty-vt.dll` next to
//! the test/binary output. The `static` feature links
//! `ghostty-vt-static.lib` instead (needs the from-source build).

fn main() {}
