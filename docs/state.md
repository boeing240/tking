# State

> Keep this file short and current. Overwrite stale content. No secrets.
> Last updated: 2026-12-12

## Goal

M2 — run a real shell over ConPTY: `crates/pty` launches `pwsh`/`cmd`,
streams its output into `ghostty_terminal_vt_write`, and sends encoded key
input back. M1 (VT core FFI) is complete.

## Done

- [x] Approach decided: own GUI on `libghostty-vt` (ADR 0001, ADR 0002)
- [x] Repository skeleton, docs, private GitHub repo `boeing240/tking`
- [x] **M0**: toolchain + vendored core (ADR 0004)
- [x] **M1 complete**: terminal, render state, cell styles/colors, cursor,
  key/mouse/paste encoders, terminal callbacks.
  - **Callback crash fixed**: `ghostty_terminal_set(..., USERDATA, value)`
    takes the userdata pointer **itself**, not a pointer to it. The binding
    passed `&context` (address of a local), so a callback read a dead stack
    slot, treated the garbage as a function pointer and jumped to it
    (`0xC0000005`, execute at a low address). Fixed in `set_userdata`,
    `crates/vt-sys/src/terminal.rs`.
  - Callback tests re-added: `bell_callback_fires`,
    `write_pty_callback_receives_query_replies` (DECRQM reply),
    `title_changed_callback_fires`,
    `paste_wraps_in_bracketed_mode_and_flags_unsafe`.
  - Green: `cargo test --workspace`, `clippy -D warnings`, `fmt --check`.

## In progress

Nothing; M1 is closed and M2 has not started.

## Next step

Start M2: `crates/pty` with a ConPTY-backed `Pty` behind a trait in
`crates/core` (no OS APIs in core), one reader thread per terminal, `write`
from encoded keys. Headless test: spawn `cmd /c echo hi`, feed the bytes into
a `Terminal`, read the grid back.

## Pitfalls / notes

- `ghostty_terminal_set` option values: USERDATA and every callback are the
  pointer value itself (`(const void*)fn`); sizes/colors are `T*` to the
  value. Never pass `&local` for the first kind.
- Zig must be **0.17.x**; pass `-Dtarget=x86_64-windows-gnu` as one token.
- Zig 0.17 removed `@cImport` from `zig cc`; write C repros in C, not Zig.
- Rust is GNU-ABI; PATH was set by hand after `--no-modify-path`.
- Render-state row iterator: create, then `ghostty_render_state_get(
  ROW_ITERATOR, &iterator)` **before** `next()`.
- Empty cells have codepoint 0; use `GHOSTTY_CELL_DATA_HAS_TEXT`.
- `ghostty_terminal_paste` applies the state-aware safety rule: a line break
  is safe inside bracketed paste (mode 2004) and rejected outside it.
- `cargo xtask` is a `.cargo/config.toml` alias, not the `cargo-xtask` crate.
- `toml = "1"` is required (0.9 fails on files starting with a comment).
- `#[path]` module declared inside `mod tests { … }` is not picked up by
  rustfmt/clippy as a test target; keep test modules flat.
- Windows exit `0xc0000005` = access violation; no stack without a debugger.
- No debugger installed: no `winget`/`choco`/`scoop`, no `cdb`/`gdb`;
  `rust-gdb.exe` is unavailable for the GNU host. Use the mini-debugger
  (`DebugActiveProcess`) in `%TEMP%\opencode` — see ADR 0005.
- `libghostty-vt` public API is the VT core only; windows/tabs/splits/fonts/
  rendering/config application are ours.
- `gh` 2.107.0 portable at `%TEMP%\opencode\gh\bin\gh.exe` (keyring auth).

## Files touched

- `crates/vt-sys/src/`: `ffi.rs`, `lib.rs`, `terminal.rs`, `render.rs`,
  `key.rs`, `mouse.rs`, `tests.rs`; `build.rs`
- `crates/core/`: `src/lib.rs`, `src/session.rs`
- `docs/state.md`, `docs/ROADMAP.md`, `docs/decisions/0005-*.md`
- `vendor/versions.toml`, `vendor/README.md`, `xtask/`
