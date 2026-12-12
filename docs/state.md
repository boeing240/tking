# State

> Keep this file short and current. Overwrite stale content. No secrets.
> Last updated: 2026-12-12

## Goal

M1 — complete the VT core FFI in `crates/vt-sys` for **tking**, a
cross-platform terminal emulator in Rust on `libghostty-vt`. Windows first,
macOS/Linux later. Input and render are done; terminal callbacks are the last
piece.

## Done

- [x] Approach decided: own GUI on `libghostty-vt` (ADR 0001, ADR 0002)
- [x] Repository skeleton, docs, private GitHub repo `boeing240/tking`
- [x] **M0**: toolchain + vendored core (ADR 0004)
- [x] **M1 input** (commit `3a62929`): `key.rs` (KeyEncoder/KeyEvent) and
      `mouse.rs` (MouseEncoder/MouseEvent); `paste()` on `Terminal`.
  - Ctrl+C → `\x03`, Ctrl+A, Enter, Esc, Backspace, Tab, arrows
  - application-cursor-keys, backarrow, Alt-ESC prefix, encoder sync from
    terminal modes; SGR mouse click → `\x1b[<0;3;2M`
- [x] **M1 render**: `render.rs` split out of `lib.rs`; `row_cells` with
      style flags and `StyleColor` (palette/RGB), resolved `fg`/`bg`,
      `cursor()` (x/y, shape, visible, blink, password), `foreground()`,
      `background()`, `palette()`.
- [x] `terminal.rs`: `Terminal`, `Cell`, `TerminalCallbacks` types, paste
      with bracketed-paste framing and unsafe-text refusal.
- [x] `build.rs`: `static` feature exposes `libghostty-vt-static.a` (GNU ld
      only looks for `lib*.a`).
- [x] Green: `cargo test --workspace` (14 tests), `clippy -D warnings`,
      `fmt --check`.

## In progress

- Terminal callbacks (`bell`, `title_changed`, `write_pty`) crash with
  `STATUS_ACCESS_VIOLATION` inside `vt_write`. Declared and compiling, but
  the Rust trampoline ↔ Zig `Effects` calling convention is wrong. Tests for
  them were removed from `tests.rs`.

## Next step

Get a stack trace, stop guessing:
1. `winget install Microsoft.WinDbg` (gives `cdb`), or MinGW `gdb`.
2. Repro in `crates/vt-sys/examples/`: `USERDATA` set, `BELL` set, feed
   `"\x07"`, then read the faulting address.

Findings so far (tested, not guessed):
- Order matters: set `USERDATA` **before** the callback option.
- The library reads the option value as the callback pointer itself (pass
  the function address, not `&slot`) — passing `&slot` crashed immediately.
- Callback slots are process-wide: a second terminal sharing the same
  `Effects` breaks the first. Keep one terminal per process for now.

## Pitfalls / notes

- Zig must be **0.17.x**; pass `-Dtarget=x86_64-windows-gnu` as one token.
- Rust is GNU-ABI; PATH was set by hand after `--no-modify-path`.
- Render-state row iterator: create, then `ghostty_render_state_get(
  ROW_ITERATOR, &iterator)` **before** `next()`.
- Empty cells have codepoint 0; use `GHOSTTY_CELL_DATA_HAS_TEXT`.
- `cargo xtask` is a `.cargo/config.toml` alias, not the `cargo-xtask` crate.
- `toml = "1"` is required (0.9 fails on files starting with a comment).
- `#[path]` module declared inside `mod tests { … }` is not picked up by
  rustfmt/clippy as a test target; keep test modules flat.
- Windows exit code `0xc0000005` = access violation; there is no stack
  without a debugger. Do not burn time on blind experiments.
- `libghostty-vt` public API is the VT core only; windows/tabs/splits/fonts/
  rendering/config application are ours.
- `gh` 2.107.0 portable at `%TEMP%\opencode\gh\bin\gh.exe` (keyring auth).

## Files touched

- `crates/vt-sys/src/`: `ffi.rs`, `lib.rs`, `terminal.rs`, `render.rs`,
  `key.rs`, `mouse.rs`, `tests.rs`; `build.rs`
- `crates/core/`: `src/lib.rs`, `src/session.rs`
- `docs/state.md`, `docs/ROADMAP.md`
- `vendor/versions.toml`, `vendor/README.md`, `xtask/`
