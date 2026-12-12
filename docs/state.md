# State

_Updated: 2026-12-12_

## Goal

A cross-platform terminal emulator on Rust + `libghostty-vt`. Windows first,
then macOS and Linux, so the same tool works everywhere.

## Done

- Decisions recorded in `docs/decisions/0001-…` and `0002-…`.
- Repository skeleton: layout, docs, git repo pushed to
  `https://github.com/boeing240/tking` (private, `main`).

## In progress

- Nothing yet. Next milestone is M0 in `docs/ROADMAP.md`.

## Next step

M0: install `rustup` (MSVC target) and Zig 0.17.x, vendor `libghostty-vt`
1.1.0 into `vendor/`, make `crates/vt-sys` link and run a smoke test.

## Pitfalls

- `libghostty-vt` 1.1.0 requires **Zig 0.17.x**; do not use another minor.
- The public library exposes only the VT core (`terminal`, `render`,
  `key`, `mouse`, `paste`, …). There is no app/surface GUI API — all
  windowing, tabs, splits, fonts and rendering are ours.
- Windows uses the **GNU ABI** build (`x86_64-windows-gnu`) for libghostty-vt;
  link through the import library `ghostty-vt.lib`.
- Config keys are fetched through `ghostty_config_get`; the key set is a
  C-API subset, not the full Zig config struct.

## Files touched

- `README.md`, `AGENTS.md`, `.gitignore`
- `docs/state.md`, `docs/ROADMAP.md`, `docs/architecture.md`
- `docs/decisions/0001-approach-and-stack.md`,
  `docs/decisions/0002-platform-layering.md`
