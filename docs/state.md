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
- [x] **M1 input**: `key.rs` (KeyEncoder/KeyEvent), `mouse.rs`
      (MouseEncoder/MouseEvent), paste API on `Terminal`. Tests green:
  - Ctrl+C → `\x03`, Ctrl+A, Enter, Esc, Backspace, Tab, arrows
  - application-cursor-keys mode, backarrow mode, Alt-ESC prefix,
    encoder sync from terminal modes
  - SGR mouse click → `\x1b[<0;3;2M`
- [x] **M1 render**: `render.rs` split out of `lib.rs`; `row_cells` with
      bold/italic/faint/underline (style + color), `StyleColor`
      (palette/RGB), resolved `fg`/`bg`, `cursor()` (x/y, shape, visible,
      blink, password), `foreground()`, `background()`, `palette()`.
- [x] `terminal.rs`: `Terminal`, `Cell`, `TerminalCallbacks` types,
      `paste()` with bracketed-paste and unsafe-text refusal.

## In progress

- Terminal callbacks (`bell`, `title_changed`, `write_pty`) crash with
  `STATUS_ACCESS_VIOLATION` inside `vt_write`. The C ABI is declared in
  `ffi.rs` and the wrapper compiles, but the calling convention between the
  Rust trampoline and the Zig-side `Effects` struct is wrong. Callback tests
  are removed from `tests.rs` until this is fixed.

## Next step

Get a stack trace. Install WinDbg/cdb (`winget install Microsoft.WinDbg`)
or MinGW `gdb`, then a 10-line repro:
`ghostty_terminal_set(USERDATA)`, then `ghostty_terminal_set(BELL, bell_fn)`,
then `ghostty_terminal_vt_write("\x07")`. Read the crash address from the
stack. Likely suspects, in order:
1. `GhosttyTerminalBellFn` is declared `Option<extern "C" fn>` and passed
   as `&slot` — the library may expect the pointer itself (pass by value)
   or a pointer to an `Effects` struct, not a function pointer.
2. Calling convention: Zig `lib.calling_conv` may not be plain `"C"` on
   Windows GNU.
3. `userdata` is a `?*anyopaque`; the library may dereference it as
   `Effects*`, not as our `Callbacks*`.

## Pitfalls / notes

- Zig must be **0.17.x**; pass `-Dtarget=x86_64-windows-gnu` as one token.
- Rust is GNU-ABI; PATH was set by hand after `--no-modify-path`.
- Render-state row iterator: create, then `ghostty_render_state_get(
  ROW_ITERATOR, &iterator)` **before** `next()`.
- Empty cells have codepoint 0; use `GHOSTTY_CELL_DATA_HAS_TEXT`.
- `cargo xtask` is a `.cargo/config.toml` alias, not the `cargo-xtask` crate.
- `toml = "1"` is required (0.9 fails on files starting with a comment).
- The `static` feature copies `ghostty-vt-static.lib` to
  `libghostty-vt-static.a` in `build.rs`; the GNU linker only finds `lib*.a`.
- Debugging callbacks: no cdb/procdump installed; `Access violation` exits
  without a stack. Do not spend time on experiments without a debugger.
- `libghostty-vt` public API is the VT core only; windows/tabs/splits/fonts/
  rendering/config application are ours.
- `gh` 2.107.0 portable at `%TEMP%\opencode\gh\bin\gh.exe` (keyring auth).

## Files touched

- `crates/vt-sys/src/`: `ffi.rs`, `lib.rs`, `terminal.rs`, `render.rs`,
  `key.rs`, `mouse.rs`, `tests.rs`, `build.rs`
- `crates/core/`: `src/lib.rs`, `src/session.rs`
- `docs/state.md`, `docs/ROADMAP.md`
- `vendor/versions.toml`, `vendor/README.md`, `xtask/`
