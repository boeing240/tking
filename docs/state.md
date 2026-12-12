# State

> Keep this file short and current. Overwrite stale content. No secrets.
> Last updated: 2026-12-12

## Goal

M4 — window + renderer: winit window, wgpu/D3D11 draws background, cells and
cursor; resize and DPI. M0–M3 are complete.

## Done

- [x] Approach decided: own GUI on `libghostty-vt` (ADR 0001, ADR 0002)
- [x] Repository skeleton, docs, private GitHub repo `boeing240/tking`
- [x] **M0**: toolchain + vendored core (ADR 0004)
- [x] **M1**: VT core FFI (terminal, render state, styles, cursor,
  key/mouse/paste encoders, terminal callbacks).
- [x] **M2**: shell over ConPTY (ADR 0006) — `crates/pty`, `pty` traits in
  `crates/core`, e2e typing test.
- [x] **M3**: fonts (ADR 0007)
  - `crates/font` (`tking-font`) wired into the workspace.
  - `FontDatabase` (fontdb 0.24): system scan, default family order
    (Cascadia Mono, Cascadia Code, Consolas, Lucida Console, Courier New,
    then any monospaced face).
  - `Font` owns the file (`Arc<[u8]>` + face index); `CellMetrics` =
    ceil(advance('0')), ceil(ascent+descent+leading), ceil(ascent).
  - `Shaper` / `Rasterizer` (swash 0.2.10) with reusable per-thread contexts.
  - `GlyphAtlas`: 8-bit alpha, shelf packing, 1 px padding, per font+size.
  - Tests: 4 atlas unit tests + a Windows integration test that discovers a
    system monospace font, checks metrics, shapes `Hello`, rasterizes `H`,
    and packs it into the atlas.
  - Green: `cargo test --workspace`, `clippy --workspace --all-targets -D
    warnings`, `fmt --check`.

## In progress

Nothing. M4 has not started; no M4 code or plan exists yet.

## Next step

Plan M4 (window + renderer): choose winit/wgpu versions, decide the render
state → glyph-run → atlas → quad path, and where DPI scaling enters.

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
- swash re-exports zeno: `Format` is `swash::zeno::Format`, not
  `swash::scale::Format` (the latter is a private import).
- swash's `Metrics::descent` is already a positive magnitude (negated from
  hhea/OS2 internally), so cell height is a plain sum.
- `fontdb::with_face_data` memory-maps on every call; `tking-font` copies the
  face into `Arc<[u8]>` once at load, so the database can be dropped.
- One `GlyphAtlas` belongs to one font at one size; a full atlas returns
  `None` (growth/GPU upload is M4).
- The font pipeline integration test is `#![cfg(windows)]` because it needs
  an installed monospaced system font.

## Files touched

- `crates/font/`: `Cargo.toml`, `src/lib.rs`, `src/discovery.rs`,
  `src/metrics.rs`, `src/shape.rs`, `src/raster.rs`, `src/atlas.rs`,
  `tests/pipeline.rs`
- `crates/vt-sys/src/`: `ffi.rs`, `lib.rs`, `terminal.rs`, `render.rs`,
  `key.rs`, `mouse.rs`, `tests.rs`; `build.rs`
- `crates/core/src/`: `lib.rs`, `session.rs`, `pty.rs`
- `crates/pty/`: `Cargo.toml`, `src/lib.rs`, `src/win.rs`,
  `src/unsupported.rs`, `tests/conpty.rs`, `tests/e2e.rs`
- `docs/state.md`, `docs/ROADMAP.md`, `docs/architecture.md`,
  `docs/decisions/0005-*.md`, `docs/decisions/0006-pty-layer.md`,
  `docs/decisions/0007-fonts.md`
- `Cargo.toml`, `Cargo.lock`, `vendor/versions.toml`, `vendor/README.md`,
  `xtask/`
