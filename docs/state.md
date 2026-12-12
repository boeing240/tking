# State

> Keep this file short and current. Overwrite stale content. No secrets.
> Last updated: 2026-12-12

## Goal

M0 — toolchain and vendored core for **tking**, a cross-platform terminal
emulator in Rust on `libghostty-vt`. Windows first, macOS/Linux later.

## Done

- [x] Approach decided: own GUI on `libghostty-vt` (ADR 0001, ADR 0002)
- [x] Repository skeleton and docs
- [x] GitHub repo created: `https://github.com/boeing240/tking` (private,
      `main`, pushed up to `3a96bc6`)
- [x] Core API research (read-only, not written to files yet): see
      `docs/architecture.md` and pitfalls below

## In progress

- Nothing half-done. `vendor/`, `crates/`, `xtask/` are planned but do not
  exist yet; `README.md` layout is aspirational.

## Next step

M0: install `rustup` (stable MSVC toolchain) and Zig 0.17.x, vendor
`libghostty-vt` 1.1.0 from the official tarball into `vendor/` with SHA-256
pinning in `xtask`, and make a `crates/vt-sys` smoke test link and run.

## Pitfalls / notes

- Machine has **no** `rustup`/`cargo`/`zig`; `winget` absent; Chocolatey
  `gh` install fails on a stale lock in `C:\ProgramData\chocolatey\lib`.
- `gh` 2.107.0 is a portable copy at
  `%TEMP%\opencode\gh\bin\gh.exe`; auth `boeing240` comes from the OS
  keyring. Origin is HTTPS so the `gh` token is used. Reinstall `gh`
  properly later if the temp dir is cleared.
- `libghostty-vt` 1.1.0 requires **Zig 0.17.x** exactly (minor version).
- The public library is the **VT core only** (`terminal`, `render`,
  `key`, `mouse`, `paste`, `config`, …). There is no app/surface GUI API:
  windows, tabs, splits, fonts, rendering and config application are ours.
- Windows build is GNU ABI (`x86_64-windows-gnu`); link via
  `ghostty-vt.lib` import library. Prebuilt Windows zip exists only from
  1.1.0+; the tag build path is the source tarball + `-Doptimize=ReleaseFast`.
- Render from `ghostty_render_state_*` snapshots; encode input with the
  library's key/mouse/paste encoders instead of hand-writing sequences.
- Config values come through `ghostty_config_get` (C-API subset only), not
  the full Zig config; e.g. `font-family` is a repeatable string list.

## Files touched

- `README.md`, `AGENTS.md`, `.gitignore`, `.gitattributes`
- `docs/state.md`, `docs/ROADMAP.md`, `docs/architecture.md`
- `docs/decisions/0001-approach-and-stack.md`
- `docs/decisions/0002-platform-layering.md`
