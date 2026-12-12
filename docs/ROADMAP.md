# Roadmap

Ordered milestones. Each one must leave the repository in a buildable state.

| #  | Milestone | Status | Exit criteria |
|----|-----------|--------|---------------|
| M0 | Toolchain + vendor | done | `rustup` and Zig 0.17.x installed; libghostty-vt 1.1.0 vendored with checksums; `cargo xtask build` produces a linked smoke test |
| M1 | VT core FFI | done | `crates/vt-sys` binds terminal, render state, key/mouse/paste encoders and terminal callbacks; unit tests write bytes, read the grid back, and see `bell`/`write_pty`/`title_changed` fire |
| M2 | Shell over ConPTY | next | `crates/pty` launches `pwsh`/`cmd` via ConPTY, streams bytes into the terminal, sends key input; headless test harness |
| M3 | Fonts | planned | Discovery on Windows, shaping, glyph atlas rasterization; cell metrics exposed |
| M4 | Window + D3D11 | planned | winit window, wgpu/D3D11 renderer draws background, cells, cursor; resizing; DPI |
| M5 | Usable terminal | planned | Keyboard (layout-aware, IME for Cyrillic), selection + copy, paste, scrollback, keybindings, Ghostty-compatible config |
| M6 | Windows release | planned | Installer, signed binary, auto-update check; CI on GitHub Actions |
| M7 | macOS | planned | Metal renderer, CoreText discovery, app bundle |
| M8 | Linux | planned | Vulkan or GL renderer, fontconfig discovery, packages |

Repository bootstrap (layout, docs, ADRs, GitHub remote) is done; it is not a
milestone of its own.

M1 closed when the callback crash was traced to the `USERDATA` option value
(a pointer, not a pointer to a pointer) and the trampolines plus their tests
went green — see `docs/state.md`.

## Backlog

- Tabs and splits (after M5)
- Search, hyperlinks, kitty graphics, notifications
- Session restore
- Clipboard read/write callbacks (`OSC 52`) behind a consent policy
