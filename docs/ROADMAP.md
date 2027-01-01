# Roadmap

Ordered milestones. Each one must leave the repository in a buildable state.

| #  | Milestone | Status | Exit criteria |
|----|-----------|--------|---------------|
| M0 | Toolchain + vendor | done | `rustup` and Zig 0.17.x installed; libghostty-vt 1.1.0 vendored with checksums; `cargo xtask build` produces a linked smoke test |
| M1 | VT core FFI | done | `crates/vt-sys` binds terminal, render state, key/mouse/paste encoders and terminal callbacks; unit tests write bytes, read the grid back, and see `bell`/`write_pty`/`title_changed` fire |
| M2 | Shell over ConPTY | done | `crates/pty` launches `pwsh`/`cmd` via ConPTY, streams bytes into the terminal, sends key input; headless test harness |
| M3 | Fonts | done | Discovery on Windows, shaping, glyph atlas rasterization; cell metrics exposed |
| M4 | Window + D3D11 | done | winit window, D3D11 renderer (ADR 0008) draws background, cells, cursor; resizing; DPI |
| M5 | Usable terminal | done | Keyboard (layout-aware, IME for Cyrillic), selection + copy, paste, scrollback, keybindings, Ghostty-compatible config |
| M6 | Windows release | done | Installer, signed binary, auto-update check; CI on GitHub Actions |
| M7 | Appearance | done | Built-in popular themes with a good default, configurable colors, fonts and cursor; dark title bar |
| M8 | Window chrome | done | App icon in the exe, taskbar and shortcut; `tking` as the window title; themed caption colors and rounded corners |
| M9 | Tabs and splits | done | Tab strip and split tree with per-surface sessions, focus/resize/zoom, tab titles, full tab/split keybinds |
| M10 | Search, links, clipboard | done | Scrollback search with highlights; OSC 8 links with Ctrl+Click; OSC 52 behind a consent policy |
| M11 | Shell integration | done | PowerShell OSC 133 prompt marks, command status, click-to-move cursor, notifications, taskbar progress |
| M12 | Typography and graphics | done | Ligatures, font features and fallbacks, bold/italic faces, emoji and grapheme clustering, Kitty graphics (ADR 0019) |
| M13 | Configuration depth | done | Hot reload, `config-file` includes, CLI flags for every key, a 75-theme catalog plus user themes, light/dark auto (ADR 0020) |
| M14 | Desktop extras | done | Opacity/blur/background image, scrollbar, geometry persistence, session restore, quick terminal, auto-update, single instance (ADR 0022) |
| M15 | Extensions and the agent | done | Native extension manifest/catalog/install/manager, host bridge with permissions, extension panes with keybinds and state restore, `tking extension` CLI; `extensions/index.json` catalog in tking and the `agent` extension in `tking-agent` (ADR 0023) |
| M16 | Command suggestions | done | Prompt popup while typing with history + built-in commands, frequency ordering, context-aware store, Tab/↑/↓/Esc handling, and PowerShell prompt fixes (ADR 0025) |
| M17 | Agent 0.2 + dialog.choose | done | tking-agent 0.2.0–0.5.0 (instructions, project memory, model compaction, persistent shell, interactive TUI, `dialog.choose` client with inline fallback, todo phases, plan chooser, session search and `/fork`, tking workspace commands, subagent v2: task params, background tasks, git worktree isolation and opt-in auto-merge) and tking 0.12.0 bridge `dialog.choose` under `dialogs` (ADR 0026); catalog at close: agent 0.5.0 |
| M18 | Agent fullscreen (1B) | done | tking 0.13.0: bridge API 2, `workspace.open {fullscreen: true}`, `workspace.zoom {pane?, on}`; tking-agent 0.10.0: `request_fullscreen`, `--fullscreen`/`/fullscreen`/`TKING_FULLSCREEN=1`, `api: 2`, `min_tking: 0.13.0`; catalog at close: agent 0.10.0 |
| M19 | Agent-mode in the pane (2A) | done | tking 0.14.0: `ctrl+shift+a` switches the focused shell pane to `agent.exe --agent-mode` (push commands `agent.frame`/`agent.input`/`agent.exit`, shell behind alt-screen, exit restores screen and input); tking-agent 0.11.0: `--agent-mode` frontend; catalog at close: agent 0.11.0 (ADR 0027) |
| M20 | Stabilization 0.14.x | done | [Release gate](plans/integration-regression.md#условие-закрытия-m20): main/quick isolation and shell output preservation regressions pass, load and shutdown are measured, the candidate is built as a draft release and published from the same assets (ADR 0030; the draft/publish path was exercised by the 0.14.3 release), the ZIP/installer pass clean Windows VM acceptance (WIN-01/WIN-08 on the `64261c5` build; 0.14.3 assets published without a new VM run by user decision), the remaining window checks ran locally, all 56 matrix scenarios are closed, and the full suite is green on `main` (`2dea1ca`, `3dd646d`, `a6da3db`, `e82ea42`) |
| M21 | [Glass UI](plans/glass-ui.md) | done | Glass defaults, integrated tabs, terminal layout, overlays, dialogs and optional animations pass visual and regression checks; tking 0.15.0 published (`6a1564e`) |

The extension catalog (`extensions/index.json`) points at Agent 0.11.2.

Milestone closures and their verification evidence are in
[docs/history.md](history.md); the current position is in
[docs/state.md](state.md).

## Backlog

- **macOS (was M7)** — Metal renderer, CoreText font discovery, `.app`
  bundle, and the update check without WinHTTP.
- **Linux (was M8)** — Vulkan or GL renderer, fontconfig discovery, distro
  packages.
- Accessibility: UI Automation exposure for screen readers (starts with M9).
- Secure keyboard entry and other macOS-only features: not planned on Windows.

