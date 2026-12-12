# State

> Keep this file short and current. Overwrite stale content. No secrets.
> Last updated: 2026-12-12

## Goal

M3 — fonts: discovery on Windows, shaping, glyph atlas rasterization, cell
metrics. M0–M2 are complete: the VT core FFI works and a real shell runs over
ConPTY.

## Done

- [x] Approach decided: own GUI on `libghostty-vt` (ADR 0001, ADR 0002)
- [x] Repository skeleton, docs, private GitHub repo `boeing240/tking`
- [x] **M0**: toolchain + vendored core (ADR 0004)
- [x] **M1**: VT core FFI — terminal, render state, styles, cursor,
  key/mouse/paste encoders, terminal callbacks (fixed `USERDATA` to be the
  pointer itself, not `&local`).
- [x] **M2**: shell over ConPTY (ADR 0006)
  - `crates/core`: `pty` traits (`PtySystem`, `Pty`, `PtySize`,
    `CommandSpec`); `Session::attach_writer` / `Session::write` route
    terminal replies and user input to the pty.
  - `crates/vt-sys`: `TerminalCallbacks` are boxed closures now, so a
    callback can capture the pty writer; the callbacks allocation is leaked
    from its `Box` into `userdata` and freed in `Drop`.
  - `crates/pty`: `WinPtySystem` on `windows-sys 0.60` — two pipes,
    `CreatePseudoConsole(flags = 0)`, `STARTUPINFOEX` +
    `PROC_THREAD_ATTRIBUTE_PSEUDOCONSOLE`, `CreateProcessW`, `OwnedHandle`/
    `File` ownership, resize, `try_wait`, `kill`; non-Windows stub.
  - Tests: echo/resize/kill/writer/invalid-size plus an e2e that types
    `echo tking-e2e` through `Session::write`, feeds the pty output back and
    finds the line on the grid.
  - Green: `cargo test --workspace`, `clippy -D warnings`, `fmt --check`.
  - Committed as `5c5ff9a` and pushed to `origin/main`.

## In progress

M3 plan is written and **awaiting user approval**; no M3 code exists yet.
Proposed stack:

- discovery: `fontdb 0.24` (scans `%SYSTEMROOT%\Fonts` plus user font dirs;
  no registry/DirectWrite). Default family order: Cascadia Mono, Cascadia
  Code, Consolas, Lucida Console, Courier New, then any monospaced face.
- shaping + rasterization: `swash 0.2.10` (GSUB/GPOS, USE, Arabic, variable
  fonts, hinting, subpixel, COLR/CBDT/sbix) — one parser for both.
- metrics: `cell_width` = advance('0'), `cell_height` =
  ceil(ascent + descent + leading), baseline = ascent.
- atlas: CPU alpha atlas with shelf packing and a glyph cache; GPU upload
  belongs to M4.

## Next step

On approval, create `crates/font` (`tking-font`) and wire it into the
workspace, then implement discovery (step 1–2 of the proposed plan).

## Pitfalls / notes

- ConPTY: `PROC_THREAD_ATTRIBUTE_PSEUDOCONSOLE` takes the `HPCON` **value**,
  not `&hpc` (otherwise the child dies with `0xC0000142`).
- ConPTY: the child needs `STARTF_USESTDHANDLES` with `INVALID_HANDLE_VALUE`;
  otherwise it inherits the host's handles and writes past the pseudoconsole.
- `CreateProcessW` with `lpApplicationName = NULL` resolves the program from
  the first command-line token; a bare `lpApplicationName` is not searched
  through `PATH`.
- `windows-sys` must stay at `0.60.x` on this GNU host: `0.61+` uses
  `windows-link` (raw-dylib) and needs `dlltool`, which the Rust toolchain
  does not ship.
- `ghostty_terminal_set` option values: USERDATA and every callback are the
  pointer value itself (`(const void*)fn`); sizes/colors are `T*` to the
  value. Never pass `&local` for the first kind.
- `Terminal` (and so `Session`) is `!Send` now: callbacks are
  `Box<dyn FnMut>` and the userdata is a raw pointer. Before the PTY reader
  thread owns a session, add `+ Send` bounds to the callback aliases and an
  explicit `unsafe impl Send`, or move the session by channel.
- Zig must be **0.17.x**; pass `-Dtarget=x86_64-windows-gnu` as one token.
- Zig 0.17 removed `@cImport` from `zig cc`; write C repros in C, not Zig.
- Render-state row iterator: create, then `ghostty_render_state_get(
  ROW_ITERATOR, &iterator)` **before** `next()`.
- Empty cells have codepoint 0; use `GHOSTTY_CELL_DATA_HAS_TEXT`.
- `ghostty_terminal_paste` applies the state-aware safety rule: a line break
  is safe inside bracketed paste (mode 2004) and rejected outside it.
- `cargo xtask` is a `.cargo/config.toml` alias, not the `cargo-xtask` crate.
- `toml = "1"` is required (0.9 fails on files starting with a comment).
- `#[path]` module declared inside `mod tests { … }` is not picked up by
  rustfmt/clippy as a test target; keep test modules flat.
- Windows exit `0xc0000005` = access violation; `0xc0000142` = console/DLL
  init failure (invalid pseudoconsole handle at startup).
- No debugger installed: use the mini-debugger (`DebugActiveProcess`) in
  `%TEMP%\opencode` — see ADR 0005. `zig cc` C repros are the fastest way to
  separate an API question from our code.
- `libghostty-vt` public API is the VT core only; windows/tabs/splits/fonts/
  rendering/config application are ours.
- `gh` 2.107.0 portable at `%TEMP%\opencode\gh\bin\gh.exe` (keyring auth).

## Files touched

- `crates/vt-sys/src/`: `ffi.rs`, `lib.rs`, `terminal.rs`, `render.rs`,
  `key.rs`, `mouse.rs`, `tests.rs`; `build.rs`
- `crates/core/src/`: `lib.rs`, `session.rs`, `pty.rs`
- `crates/pty/`: `Cargo.toml`, `src/lib.rs`, `src/win.rs`,
  `src/unsupported.rs`, `tests/conpty.rs`, `tests/e2e.rs`
- `docs/state.md`, `docs/ROADMAP.md`, `docs/architecture.md`,
  `docs/decisions/0005-*.md`, `docs/decisions/0006-pty-layer.md`
- `Cargo.toml`, `Cargo.lock`, `vendor/versions.toml`, `vendor/README.md`,
  `xtask/`
