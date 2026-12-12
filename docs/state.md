# State

> Keep this file short and current. Overwrite stale content. No secrets.
> Last updated: 2026-12-12

## Goal

M1 — complete the VT core FFI in `crates/vt-sys` (render state, cell styles
and colors, key/mouse/paste encoders), for **tking**, a cross-platform
terminal emulator in Rust on `libghostty-vt`. Windows first, macOS/Linux later.

## Done

- [x] Approach decided: own GUI on `libghostty-vt` (ADR 0001, ADR 0002)
- [x] Repository skeleton, docs, private GitHub repo `boeing240/tking`
- [x] **M0**: toolchain + vendored core (ADR 0004)
  - `rustup` stable 1.100.1, GNU host `x86_64-pc-windows-gnu`, pinned by
    `rust-toolchain.toml`; no Visual Studio needed
  - Zig 0.17.0 at `%LOCALAPPDATA%\zig\zig-x86_64-windows-0.17.0`
  - `cargo xtask vendor` / `build-vt` / `dist` / `vendor-status`;
    pins + SHA-256 in `vendor/versions.toml`
  - `crates/vt-sys`: hand-written FFI (`ffi.rs`) + safe wrappers
    (`Terminal`, `Cell`, `RenderState`); links `ghostty-vt.lib`, stages the DLL
  - `crates/core`: `Session` (feed bytes, refresh snapshot, text, title, cursor)
  - `cargo test` green: text+color write/read and OSC 2 title tests

## In progress

- M1, nothing started yet. `vt-sys` covers terminal basics, grid cells
  (codepoint, wide, has_text), render-state rows/cells text, background color.
  Missing: style structs (`GhosttyStyle`), fg/bg per cell, cursor data,
  key/mouse/paste encoders, terminal callbacks (write_pty, bell, title_changed).

## Next step

M1: bind the input side — `ghostty_key_encoder_*`, `ghostty_mouse_encoder_*`,
`ghostty_terminal_paste` — plus per-cell style/color reads in
`RenderState::row_cells`, with tests for Ctrl+C encoding and styled cells.

## Pitfalls / notes

- Zig must be **0.17.x** and the build must pass `-Dtarget=x86_64-windows-gnu`;
  the host-native build is MSVC and its import lib does not link with the GNU
  toolchain. `-Dtarget <value>` as two args breaks Zig's flag parser: pass
  `-Dtarget=<value>`.
- Rust is GNU-ABI; the first install used `--no-modify-path`, so PATH was set
  by hand (User PATH now has `%USERPROFILE%\.cargo\bin` and the Zig dir).
- Render-state row iteration: create the iterator with
  `ghostty_render_state_row_iterator_new`, then **populate it** with
  `ghostty_render_state_get(ROW_ITERATOR, &iterator)` before `next()`.
  Row cells: `row_get(ROW_DATA_CELLS, &cells)` on the positioned row.
- Empty cells have codepoint 0; use `GHOSTTY_CELL_DATA_HAS_TEXT` to tell
  them apart from a real NUL.
- `cargo xtask` is a `.cargo/config.toml` alias (`run -p xtask --`), not the
  `cargo-xtask` crate.
- `toml` crate: 0.9 cannot parse documents that start with a comment (moved
  to `toml_parser`); use `toml = "1"` (needs Rust 1.85+).
- `gh` 2.107.0 portable at `%TEMP%\opencode\gh\bin\gh.exe` (keyring auth);
  reinstall properly before the temp dir is cleared.
- `libghostty-vt` public API is the VT core only; windows/tabs/splits/fonts/
  rendering/config application are ours.
- `docs/state.md` was written mid-session; no code changed after the M0
  commit `7046b24`.

## Files touched

- `Cargo.toml`, `Cargo.lock`, `rust-toolchain.toml`, `.cargo/config.toml`,
  `.gitignore`, `README.md`
- `vendor/versions.toml`, `vendor/README.md`
- `xtask/` (`main.rs`, `pins.rs`, `download.rs`, `vendor.rs`, `status.rs`)
- `crates/vt-sys/` (`build.rs`, `src/ffi.rs`, `src/lib.rs`)
- `crates/core/` (`src/lib.rs`, `src/session.rs`)
- `docs/state.md`, `docs/ROADMAP.md`, `docs/architecture.md`,
  `docs/decisions/0004-toolchain-vendor-and-linking.md`
