# tking

Cross-platform terminal emulator with a Rust frontend built on
[`libghostty-vt`](https://ghostty.org/docs/vt) (the terminal core extracted from
Ghostty). Windows first, with macOS and Linux planned.

## Status

M0 complete: toolchain, pinned vendoring of `libghostty-vt` 1.1.0, a
hand-written FFI layer (`crates/vt-sys`) and a minimal session
(`crates/core`) that links against the vendored library and passes tests.
No window yet. See [`docs/state.md`](docs/state.md).

## Layout

```
crates/core    platform-independent session logic (no OS APIs)
crates/vt-sys  hand-written FFI bindings to libghostty-vt + build script
crates/font    font discovery, shaping, glyph rasterization      (planned)
crates/ui      renderer and windowing abstractions               (planned)
crates/app     platform adapters and binary (Windows first)      (planned)
xtask          cargo-xtask: vendor / build-vt / dist / vendor-status
vendor         versions.toml (pins); dist/ and build/ are generated
docs           state, roadmap, architecture, decisions (ADRs)
```

## Development

Requirements:

- Rust: any recent `rustup`; `rust-toolchain.toml` pins the GNU host
  (`x86_64-pc-windows-gnu`) — no Visual Studio needed.
- Zig **0.17.x** for building `libghostty-vt` (found on `PATH`, via
  `TKING_ZIG`, or in `%LOCALAPPDATA%\zig\zig-x86_64-windows-0.17.0`).
- `curl` and `tar` (both ship with Windows 10+).

```sh
cargo xtask vendor       # download + verify + unpack libghostty-vt 1.1.0
cargo xtask build-vt     # zig build into vendor/build/libghostty-vt
cargo test               # links against the vendored library
```

`cargo xtask dist` installs the official prebuilt Windows archive instead of
building from source; `cargo xtask vendor-status` shows what is in place.

## Licensing

`tking` is an independent project. It is not affiliated with or endorsed by the
Ghostty project and does not use Ghostty branding. `libghostty-vt` is MIT
licensed; its license is redistributed with the vendored sources.
