# tking

Cross-platform terminal emulator with a Rust frontend built on
[`libghostty-vt`](https://ghostty.org/docs/vt) (the terminal core extracted from
Ghostty). Windows first, with macOS and Linux planned.

## Status

Early: repository bootstrap. No runnable code yet. See
[`docs/state.md`](docs/state.md) for the current position.

## Layout

```
crates/core    platform-independent session logic (no OS APIs)
crates/vt-sys  FFI bindings to libghostty-vt + build script
crates/font    font discovery, shaping, glyph rasterization
crates/ui      renderer and windowing abstractions
crates/app     platform adapters and binary (Windows first)
xtask          cargo-xtask: build/test/vendor commands
docs           state, roadmap, architecture, decisions (ADRs)
```

## Development

Requires (not installed yet): Rust toolchain via `rustup`, Zig (for building
`libghostty-vt`), and `cargo-xtask` helpers. Setup steps land with the first
milestone.

## Licensing

`tking` is an independent project. It is not affiliated with or endorsed by the
Ghostty project and does not use Ghostty branding. `libghostty-vt` is MIT
licensed; its license is redistributed with the vendored sources.
