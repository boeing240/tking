# Roadmap

Ordered milestones. Each one must leave the repository in a buildable state.

| #  | Milestone | Exit criteria |
|----|-----------|---------------|
| M0 | Toolchain + vendor | `rustup` and Zig 0.17.x installed; libghostty-vt 1.1.0 vendored with checksums; `cargo xtask build` produces a linked smoke test |
| M1 | VT core FFI | `crates/vt-sys` binds terminal, render state, key/mouse/paste encoders; a unit test writes bytes and reads the grid back |
| M2 | Shell over ConPTY | `crates/pty` launches `pwsh`/`cmd` via ConPTY, streams bytes into the terminal, sends key input; headless test harness |
| M3 | Fonts | Discovery on Windows, shaping, glyph atlas rasterization; cell metrics exposed |
| M4 | Window + D3D11 | winit window, wgpu/D3D11 renderer draws background, cells, cursor; resizing; DPI |
| M5 | Usable terminal | Keyboard (layout-aware, IME for Cyrillic), selection + copy, paste, scrollback, keybindings, Ghostty-compatible config |
| M6 | Windows release | Installer, signed binary, auto-update check; CI on GitHub Actions |
| M7 | macOS | Metal renderer, CoreText discovery, app bundle |
| M8 | Linux | Vulkan or GL renderer, fontconfig discovery, packages |

## Backlog

- Tabs and splits (after M5)
- Search, hyperlinks, kitty graphics, notifications
- Session restore
