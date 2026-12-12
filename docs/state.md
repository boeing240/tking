# State

> Keep this file short and current. Overwrite stale content. No secrets.
> Last updated: 2026-12-12

## Goal

M5 — usable terminal: keyboard (layout-aware, IME for Cyrillic), selection +
copy, paste, scrollback, keybindings, Ghostty-compatible config. M0–M4 are
complete.

## Done

- [x] Approach decided: own GUI on `libghostty-vt` (ADR 0001, ADR 0002)
- [x] Repository skeleton, docs, private GitHub repo `boeing240/tking`
- [x] **M0**: toolchain + vendored core (ADR 0004)
- [x] **M1**: VT core FFI (terminal, render state, styles, cursor, encoders)
- [x] **M2**: shell over ConPTY (ADR 0006)
- [x] **M3**: fonts (ADR 0007)
- [x] **M4**: window + D3D11 renderer (ADR 0008)
  - `crates/ui` (`tking-ui`): render state → `Scene` of solid and glyph quads;
    style runs, palette/default color resolution, inverse/invisible, bold
    double draw, underline/strikethrough/overline, block/bar/underline/hollow
    cursor, atlas overflow rebuild, DPI font reload, `grid_size` from cell
    metrics and padding.
  - `crates/app` (`tking-app`, binary `tking`): winit 0.30 event loop; ConPTY
    reader thread → `EventLoopProxy`; resize → grid recompute → session and
    pty resize; `ScaleFactorChanged` reloads the font; window title from OSC;
    dirty-flag frame skipping.
  - D3D11 backend on `windows` 0.58: flip-discard swap chain, solid and glyph
    pipelines, R8 atlas texture uploaded per atlas generation, dynamic vertex
    buffers, WARP fallback, resize via `ResizeBuffers`.
  - Tests: 6 scene tests (`crates/ui/tests/scene.rs`), 3 offscreen D3D11
    tests (`crates/app/tests/offscreen.rs`), dirty-flag and resize tests in
    core/vt-sys.
  - Manual: the window shows the cmd banner and prompt with a block cursor;
    shrinking the window reflows the text; title follows cmd.

## In progress

Nothing. M5 has not started.

## Next step

Plan M5: key encoding through `KeyEncoder` (layout-aware, IME), selection and
clipboard, scrollback paging, keybindings, config file.

## Pitfalls / notes

- **`windows` must stay at 0.58.** 0.61+ and `windows-sys` 0.61+ go through
  `windows-link` (raw-dylib); rustc then calls `dlltool.exe`, which this host
  does not have (the toolchain's bundled one is a stub that fails). Verified:
  `windows-sys 0.61` and `windows 0.62` do not link.
- **wgpu is out on Windows.** It has no D3D11 backend; DX12 needs
  `windows 0.62`. No MSVC toolchain is installed either. See ADR 0008.
- `windows-sys` stays at 0.60.x for the same reason; `crates/pty` uses it.
- D3D11 flip-model swap chains want `DXGI_FORMAT_B8G8R8A8_UNORM` and
  `D3D11_CREATE_DEVICE_BGRA_SUPPORT`; without the flag the device rejects the
  swap chain format.
- Quad UVs must come from explicit corner flags. Comparing a vertex position
  to the quad's pixel coordinate fails because the position is already in
  NDC (this shipped as a bug: every glyph sampled the mask's bottom-right
  corner, which is transparent).
- `Session` is `!Send`: callbacks are `Box<dyn FnMut>` and userdata is a raw
  pointer. It lives on the UI thread; the PTY reader thread only forwards
  bytes through `EventLoopProxy`.
- `GlyphAtlas` coordinates are only valid for the atlas generation that
  produced them; `Ui` bumps `atlas_generation` on insert, clear and DPI
  change, and the renderer re-uploads on change.
- ConPTY: `PROC_THREAD_ATTRIBUTE_PSEUDOCONSOLE` takes the `HPCON` **value**,
  not `&hpc` (otherwise the child dies with `0xC0000142`).
- ConPTY: the child needs `STARTF_USESTDHANDLES` with `INVALID_HANDLE_VALUE`;
  otherwise it inherits the host's handles and writes past the pseudoconsole.
- `CreateProcessW` with `lpApplicationName = NULL` resolves the program from
  the first command-line token; a bare `lpApplicationName` is not searched
  through `PATH`.
- `ghostty_terminal_set` option values: USERDATA and every callback are the
  pointer value itself (`(const void*)fn`); sizes/colors are `T*` to the
  value. Never pass `&local` for the first kind.
- Render-state row iterator: create, then `ghostty_render_state_get(
  ROW_ITERATOR, &iterator)` **before** `next()`.
- Empty cells have codepoint 0; use `GHOSTTY_CELL_DATA_HAS_TEXT`. A wide
  character's trailing cell is empty, so runs break there.
- `ghostty_terminal_paste` applies the state-aware safety rule: a line break
  is safe inside bracketed paste (mode 2004) and rejected outside it.
- Zig must be **0.17.x**; pass `-Dtarget=x86_64-windows-gnu` as one token.
  Zig 0.17 removed `@cImport` from `zig cc`; write C repros in C, not Zig.
- `cargo xtask` is a `.cargo/config.toml` alias, not the `cargo-xtask` crate.
- `toml = "1"` is required (0.9 fails on files starting with a comment).
- `#[path]` module declared inside `mod tests { … }` is not picked up by
  rustfmt/clippy as a test target; keep test modules flat.
- Windows exit `0xc0000005` = access violation; `0xc0000142` = console/DLL
  init failure (invalid pseudoconsole handle at startup).
- No debugger installed: use the mini-debugger (`DebugActiveProcess`) in
  `%TEMP%\opencode` — see ADR 0005. `zig cc` C repros are the fastest way to
  separate an API question from our code.
- swash re-exports zeno: `Format` is `swash::zeno::Format`. Its
  `Metrics::descent` is already a positive magnitude.
- `fontdb::with_face_data` memory-maps on every call; `tking-font` copies the
  face into `Arc<[u8]>` once at load.
- One `GlyphAtlas` belongs to one font at one size; a full atlas returns
  `None` and `Ui` clears and rebuilds the scene once.
- The font pipeline and scene integration tests are `#![cfg(windows)]`
  because they need an installed monospaced system font and a D3D11 device.
- `PrintWindow(hwnd, hdc, 2)` captures the D3D11 flip-model window;
  `Graphics.CopyFromScreen` fails in this non-interactive session.

## Files touched

- `crates/ui/`: `Cargo.toml`, `src/lib.rs`, `src/scene.rs`,
  `tests/scene.rs`
- `crates/app/`: `Cargo.toml`, `src/lib.rs`, `src/main.rs`, `src/app.rs`,
  `src/d3d11.rs`, `src/shaders/solid.hlsl`, `src/shaders/glyph.hlsl`,
  `tests/offscreen.rs`
- `crates/core/src/session.rs`, `crates/vt-sys/src/render.rs`,
  `crates/vt-sys/src/tests.rs`
- `crates/font/src/atlas.rs` (`clear`)
- `docs/state.md`, `docs/ROADMAP.md`, `docs/architecture.md`,
  `docs/decisions/0008-windows-renderer.md`
- `Cargo.toml`, `Cargo.lock`
