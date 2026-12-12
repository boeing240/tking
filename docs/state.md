# State

> Keep this file short and current. Overwrite stale content. No secrets.
> Last updated: 2026-12-12

## Goal

M6 — Windows release: installer, signed binary, auto-update check, CI on
GitHub Actions. M0–M5 are complete.

## Done

- [x] Approach decided: own GUI on `libghostty-vt` (ADR 0001, ADR 0002)
- [x] Repository skeleton, docs, private GitHub repo `boeing240/tking`
- [x] **M0**: toolchain + vendored core (ADR 0004)
- [x] **M1**: VT core FFI (terminal, render state, styles, cursor, encoders)
- [x] **M2**: shell over ConPTY (ADR 0006)
- [x] **M3**: fonts (ADR 0007)
- [x] **M4**: window + D3D11 renderer (ADR 0008)
- [x] **M5**: usable terminal (ADR 0009)
  - `crates/vt-sys`: `ghostty_terminal_scroll_viewport` + scrollbar,
    tracked grid refs (`TrackedRef`), selection install/word/line/contains,
    formatter text, `terminal_scroll_viewport`; FFI for selection and
    formatter.
  - `crates/core`: `KeyInput` + `Session::key` (encoder synced per event),
    `paste`, `scroll`, `scroll_to_bottom`, `scrollbar`,
    `set_scrollback_lines`, selection API (`begin/extend/end`, word, line,
    text, `selection_cells`), and `config` (Ghostty-syntax subset, defaults,
    binding lookup).
  - `crates/app`: winit key mapping with logical and numpad-navigation
    fallbacks, IME commit, Win32 clipboard read/write, wheel and page
    scrolling, mouse drag/word/line selection, config loading from
    `%APPDATA%\tking\config`, actions (paste, copy, scroll, font size, quit).
  - `crates/ui`: selection highlight by inverting resolved cell colors,
    `cell_at`, `set_font_size`.
  - Tests: 19 core (keys, paste, scroll, selection, config), 2 clipboard
    (including a cross-process write), 3 pty e2e (typed keys, Cyrillic paste),
    6 scene, 3 offscreen D3D11.
  - Manual: typed `echo hello`, pasted `привет tking` with `Ctrl+Shift+V`,
    dragged a selection (inverted), copied it with `Ctrl+Insert`, scrolled a
    `dir /b` listing with the wheel, and ran with a config
    (`font-size = 18`, `keybind = ctrl+shift+x=copy_to_clipboard`) that
    resized the grid and remapped copy.

## In progress

Nothing. M6 has not started.

## Next step

Plan M6: installer (MSIX or WiX), code signing, update check, CI matrix on
GitHub Actions.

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
- Release builds need `ghostty-vt.dll` next to `tking.exe`; `crates/vt-sys`'s
  build script copies it into the active cargo profile directory (`debug` or
  `release`) and its `deps` folder.
- ConPTY: `PROC_THREAD_ATTRIBUTE_PSEUDOCONSOLE` takes the `HPCON` **value**,
  not `&hpc` (otherwise the child dies with `0xC0000142`).
- ConPTY: the child needs `STARTF_USESTDHANDLES` with `INVALID_HANDLE_VALUE`;
  otherwise it inherits the host's handles and writes past the pseudoconsole.
- `CreateProcessW` with `lpApplicationName = NULL` resolves the program from
  the first command-line token; a bare `lpApplicationName` is not searched
  through `PATH`.
- `ghostty_terminal_set` option values: USERDATA and every callback are the
  pointer value itself (`(const void*)fn`); sizes/colors are `T*` to the
  value. Never pass `&local` for the first kind. `OPT_SELECTION` takes a
  `GhosttySelection*`.
- Render-state row iterator: create, then `ghostty_render_state_get(
  ROW_ITERATOR, &iterator)` **before** `next()`.
- Empty cells have codepoint 0; use `GHOSTTY_CELL_DATA_HAS_TEXT`. A wide
  character's trailing cell is empty, so runs break there.
- `ghostty_terminal_paste` applies the state-aware safety rule: a line break
  is safe inside bracketed paste (mode 2004) and rejected outside it.
- `ghostty_tracked_grid_ref_snapshot(ref, out)` takes **no terminal**; passing
  one shifts the arguments and crashes. Plain grid refs die on the next
  mutating call, so a drag anchor must be tracked.
- Selection highlight must swap **resolved** colors: swapping `StyleColor`
  values does nothing when both are `None` (default fg/bg).
- `Ctrl+Shift+C` never reaches the window on this machine (the OS or another
  app eats the key down; `Ctrl+Shift+X` arrives). `Ctrl+Insert` is a default
  copy binding for that reason.
- Injected keys (`SendKeys`, `keybd_event` without scan codes) arrive as
  `PhysicalKey::Unidentified` or as `Numpad0` for Insert; real hardware is
  fine. Use `keybd_event` with `MapVirtualKey` when scripting the window.
- IME composition is wired (`set_ime_allowed`, `Ime::Commit`) but no real CJK
  IME has been run against it.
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

- `crates/vt-sys/`: `build.rs`, `src/ffi.rs`, `src/terminal.rs`,
  `src/selection.rs`, `src/lib.rs`
- `crates/core/`: `src/input.rs`, `src/config.rs`, `src/session.rs`,
  `src/lib.rs`
- `crates/app/`: `src/input.rs`, `src/clipboard.rs`, `src/app.rs`,
  `src/lib.rs`, `tests/clipboard.rs`, `Cargo.toml`
- `crates/ui/`: `src/lib.rs`
- `crates/pty/tests/e2e.rs`
- `docs/plans/m5.md`, `docs/decisions/0009-input-selection-config.md`,
  `docs/state.md`, `docs/ROADMAP.md`, `docs/architecture.md`
