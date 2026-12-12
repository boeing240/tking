# Architecture

## Overview

```
+-----------------------------------------------------------+
| crates/app      platform adapters (Win32 now, macOS/Linux) |
|   windowing, clipboard, IME, notifications, config paths   |
+-----------------------------------------------------------+
| crates/ui       renderer + window abstraction              |
|   trait Renderer (D3D11 via wgpu first), trait Window      |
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
- Input is encoded by the library (`ghostty_key_encoder_*`,
  `ghostty_mouse_encoder_*`, `ghostty_terminal_paste`), which keeps key/mouse
  protocol support (Kitty, modifyOtherKeys, SGR mouse, bracketed paste)
  in sync with the core instead of reimplementing it.

## Data flow

1. PTY reader thread receives bytes → `ghostty_terminal_vt_write`.
2. Library callbacks (`write_pty`, `bell`, `title_changed`, `pwd_changed`,
   `clipboard_write`) are forwarded to the session.
3. Frame loop calls `ghostty_render_state_update`, then iterates dirty rows
   and cells, builds GPU buffers, draws.
4. Window events (keys, mouse, focus, paste) are encoded and written to the
   PTY; actions (`new_window`, `paste_from_clipboard`, …) are handled by the
   session.

## Threading (planned)

- UI thread: window events and action dispatch.
- PTY reader thread: one per terminal.
- Render thread: owns the GPU device.

## Vendor strategy

`libghostty-vt` is built from the official `vt-1.1.0` source tarball with
Zig 0.17.x, pinned by SHA-256 in `vendor/versions.toml`, and placed under
`vendor/` (git-ignored). Rebuild with `cargo xtask vendor` then
`cargo xtask build-vt`; `cargo xtask dist` installs the official prebuilt
Windows archive instead. `crates/vt-sys/build.rs` links the DLL import
library and stages `ghostty-vt.dll` next to the cargo output. See ADR 0004.
