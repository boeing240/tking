# Architecture

## Overview

```
+-----------------------------------------------------------+
| crates/app      platform adapters (Win32 now, macOS/Linux) |
|   winit window, D3D11 renderer, clipboard, IME, config     |
+-----------------------------------------------------------+
| crates/ui       render-state -> scene (quads, glyphs)      |
|   OS-free; no GPU calls, testable headlessly               |
+-----------------------------------------------------------+
| crates/core     session logic, no OS APIs                  |
|   terminal session, input encoding, selection, scrollback  |
+-----------------------------------------------------------+
| crates/font     discovery, shaping, glyph atlas            |
| crates/vt-sys   FFI to libghostty-vt (C ABI)               |
+-----------------------------------------------------------+
| vendor/libghostty-vt   built with Zig from the vt-1.1.0 tag |
+-----------------------------------------------------------+
```

## Rules

- `crates/core` must compile for any target and must not import OS crates.
  Platform behaviour enters through traits defined there.
- The only libghostty-vt FFI is `crates/vt-sys`. Platform crates may call
  Win32 through `windows-sys` (`crates/pty` does); everything above them is
  safe Rust.
- The renderer draws from a **render state** snapshot
  (`ghostty_render_state_*`), never from the live terminal, so rendering can
  run on its own thread later.
- `crates/ui` turns that snapshot into a scene of pixel-space quads and atlas
  entries; `crates/app` uploads the scene to D3D11. No GPU type crosses the
  boundary.
- `crates/core` must not import OS crates; the `Session` lives on the UI
  thread because its callbacks are `!Send`.
- Input is encoded by the library (`ghostty_key_encoder_*`,
  `ghostty_mouse_encoder_*`, `ghostty_terminal_paste`), which keeps key/mouse
  protocol support (Kitty, modifyOtherKeys, SGR mouse, bracketed paste)
  in sync with the core instead of reimplementing it.

## Fonts

`crates/font` owns the font pipeline and stays free of windowing/GPU code:

- `FontDatabase` wraps `fontdb`: it scans the system font directories and
  resolves the default family order (Cascadia Mono, Cascadia Code, Consolas,
  Lucida Console, Courier New, then any monospaced face).
- `Font` owns the font file and exposes `CellMetrics`:
  `cell_width = ceil(advance('0'))`,
  `cell_height = ceil(ascent + descent + leading)`,
  `baseline = ceil(ascent)`. Width and height are ceiled to whole pixels so
  the grid stays pixel-aligned.
- `Shaper` and `Rasterizer` hold the reusable `swash` contexts; keep one of
  each per thread. Shaping is one run at the font's size; itemization by
  script/direction and font fallback belong to the row renderer.
- `GlyphAtlas` packs 8-bit alpha masks with shelf packing and 1 px padding;
  one atlas belongs to one font at one size. The scene builder bumps an atlas
  generation whenever the pixels change, and the D3D11 backend re-uploads
  the `R8_UNORM` texture on that generation.

## Data flow

1. PTY reader thread receives bytes → `ghostty_terminal_vt_write`.
2. Library callbacks (`write_pty`, `bell`, `title_changed`, `pwd_changed`,
   `clipboard_write`) are forwarded to the session.
3. The frame loop calls `ghostty_render_state_update` and checks the dirty
   flag; a clean snapshot skips the frame.
4. `crates/ui` groups each row's cells into style runs, shapes each run with
   `Shaper`, rasterizes new glyphs into `GlyphAtlas`, and emits a `Scene`:
   background color, solid quads (cell backgrounds, cursor, decorations) and
   glyph quads `(x, y, u, v, w, h, color)` in physical pixels.
5. `crates/app` uploads the atlas when its version changes, maps the scene
   into vertex buffers and presents the swap chain.
6. Window events (keys, mouse, focus, paste) are encoded and written to the
   PTY; actions (`new_window`, `paste_from_clipboard`, …) are handled by the
   session.

## Renderer

Windows draws with Direct3D 11 through the `windows` 0.58 bindings (ADR 0008);
wgpu is not used because it has no D3D11 backend and its DX12 path needs
`windows-link`, which cannot link on this GNU host. The renderer keeps two
pipelines — solid quads and atlas-sampled glyph quads — plus a WARP fallback
for machines without a hardware device. `crates/ui` stays OS-free, so a
macOS/Linux backend (M7/M8) consumes the same `Scene`.

## Threading

- UI thread: window events, the `Session` (its callbacks are `!Send`), scene
  building and the D3D11 device.
- PTY reader thread: one per terminal; it forwards output chunks to the UI
  thread through the winit event-loop proxy.
- A render thread can be added later; the render-state snapshot is the seam.

## Vendor strategy

`libghostty-vt` is built from the official `vt-1.1.0` source tarball with
Zig 0.17.x, pinned by SHA-256 in `vendor/versions.toml`, and placed under
`vendor/` (git-ignored). Rebuild with `cargo xtask vendor` then
`cargo xtask build-vt`; `cargo xtask dist` installs the official prebuilt
Windows archive instead. `crates/vt-sys/build.rs` links the DLL import
library and stages `ghostty-vt.dll` next to the cargo output. See ADR 0004.
