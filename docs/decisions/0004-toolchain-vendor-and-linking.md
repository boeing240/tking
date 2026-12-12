# ADR 0004: Toolchain, vendor layout and DLL linking

- Status: accepted
- Date: 2026-12-12

## Context

M0 needs a Rust toolchain and a reproducible `libghostty-vt` build. This
machine has no Visual Studio / MSVC toolchain, and the official Windows
`libghostty-vt` binaries are built for the GNU ABI (`x86_64-windows-gnu`).
`libghostty-vt` 1.1.0 requires exactly Zig 0.17.x and, when built from source,
a `-Dtarget` that matches the ABI of the linker that will consume it.

## Decision

- **Rust host toolchain is GNU**: `rustup` with host
  `x86_64-pc-windows-gnu`, pinned by `rust-toolchain.toml` (stable,
  minimal, `rustfmt` + `clippy`). No MSVC build tools are required.
- **Zig is not vendored**: `cargo xtask build-vt` finds it via `$TKING_ZIG`,
  `zig` on `PATH`, or the conventional local install, and refuses any minor
  other than the pinned `0.17`.
- **Vendor layout** (ADR for `docs/architecture.md` "Vendor strategy"):
  `vendor/versions.toml` is the only committed file under `vendor/`;
  `vendor/dist/` holds tarballs and unpacked sources, `vendor/build/libghostty-vt/`
  the install tree. Both are git-ignored and rebuilt by `cargo xtask vendor`
  + `cargo xtask build-vt` (or `cargo xtask dist` for the official zip).
- **`crates/vt-sys` links the shared library** (`ghostty-vt.lib` + DLL) by
  default; its build script copies `ghostty-vt.dll` next to the cargo output
  so `cargo test`/`cargo run` need no PATH changes. The `static` feature
  links `ghostty-vt-static.lib`.
- **Bindings are hand-written** (`ffi.rs`) against the 1.1.0 headers, with
  explicit numeric enum values; no `bindgen`/`libclang` dependency.

## Alternatives considered

- MSVC host + `x86_64-windows-gnu` target for vt-sys only: workable, but
  needs the full VS Build Tools install just to link the GNU import library,
  and mixes two ABIs in one build.
- `bindgen`: needs libclang; the subset we use is small and the ABI is
  stable from 1.0, so a hand-written layer is cheaper and versioned with the
  pin.
- Committing the built library: ~13 MB per version and hard to audit; the
  tarball + checksum is reproducible.

## Consequences

- Any machine needs Zig 0.17.x to rebuild the core; end users only need the
  DLL shipped next to the binary.
- The static archive from the source build still needs Windows system libs;
  `build.rs` lists them for the `static` feature (to be verified when we
  start shipping a single-file binary).
- Bumping `libghostty-vt` means updating `vendor/versions.toml`, re-checking
  `ffi.rs` enums and running `cargo xtask vendor && cargo xtask build-vt`.
