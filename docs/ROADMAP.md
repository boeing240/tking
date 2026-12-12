# Roadmap

Ordered milestones. Each one must leave the repository in a buildable state.

| #  | Milestone | Status | Exit criteria |
|----|-----------|--------|---------------|
| M0 | Toolchain + vendor | done | `rustup` and Zig 0.17.x installed; libghostty-vt 1.1.0 vendored with checksums; `cargo xtask build` produces a linked smoke test |
| M1 | VT core FFI | in progress | `crates/vt-sys` binds terminal, render state, key/mouse/paste encoders; a unit test writes bytes and reads the grid back |

M1 status: terminal, render state, cell styles/colors, cursor, key/mouse/paste
encoders are done and tested. Only terminal callbacks (`write_pty`, `bell`,
`title_changed`) remain. Crash narrowed to the Rust trampoline path (C repro
works; second-chance AV = execute fault on a bad pointer) — see `docs/state.md`
and ADR 0005.
| M2 | Shell over ConPTY | planned | `crates/pty` launches `pwsh`/`cmd` via ConPTY, streams bytes into the terminal, sends key input; headless test harness |
| M3 | Fonts | planned | Discovery on Windows, shaping, glyph atlas rasterization; cell metrics exposed |
| M4 | Window + D3D11 | planned | winit window, wgpu/D3D11 renderer draws background, cells, cursor; resizing; DPI |
| M5 | Usable terminal | planned | Keyboard (layout-aware, IME for Cyrillic), selection + copy, paste, scrollback, keybindings, Ghostty-compatible config |
| M6 | Windows release | planned | Installer, signed binary, auto-update check; CI on GitHub Actions |
| M7 | macOS | planned | Metal renderer, CoreText discovery, app bundle |
| M8 | Linux | planned | Vulkan or GL renderer, fontconfig discovery, packages |

Repository bootstrap (layout, docs, ADRs, GitHub remote) is done; it is not a
milestone of its own.

## Backlog

- Terminal callbacks (`bell`, `title_changed`, `write_pty`) — Rust trampoline
  ABI crash, see `docs/state.md`; next step is capturing the fault thread
  context with the mini-debugger (ADR 0005)
- Tabs and splits (after M5)
- Search, hyperlinks, kitty graphics, notifications
- Session restore
