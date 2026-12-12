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
| M10 | Search, links, clipboard | planned | Scrollback search with highlights; OSC 8 links with Ctrl+Click; OSC 52 behind a consent policy |
| M11 | Shell integration | planned | PowerShell OSC 133 prompt marks, command status, click-to-move cursor, notifications, taskbar progress |
| M12 | Typography and graphics | planned | Ligatures, font features and fallbacks, bold/italic faces, emoji and grapheme clustering, Kitty graphics |
| M13 | Configuration depth | planned | Hot reload, `config-file` includes, CLI flags for every key, custom themes and a bundled catalog, light/dark auto |
| M14 | Desktop extras | planned | Opacity/blur/background image, scrollbar, geometry persistence, session restore, quick terminal, auto-update, single instance |

Repository bootstrap (layout, docs, ADRs, GitHub remote) is done; it is not a
milestone of its own.

M1 closed when the callback crash was traced to the `USERDATA` option value
(a pointer, not a pointer to a pointer) and the trampolines plus their tests
went green — see `docs/state.md`.

M2 closed with `crates/pty` (ConPTY on `windows-sys`), the `pty` traits in
`crates/core`, closure-based terminal callbacks, and an end-to-end test that
types into a real `cmd` and finds the answer on the grid — see ADR 0006.

M3 closed with `crates/font`: `fontdb` discovery, `swash` shaping and
rasterization, `CellMetrics`, and a CPU shelf-packed glyph atlas; the
integration test runs the whole pipeline on an installed monospaced font —
see ADR 0007.

M4 closed with `crates/ui` (render state → scene of quads) and `crates/app`
(winit 0.30 event loop, ConPTY wiring, D3D11 backend on `windows` 0.58).
The renderer test draws into an offscreen texture and reads pixels back; the
manual run shows the cmd banner, prompt and cursor, and the grid reflows on
resize — see ADR 0008.

M5 closed with key encoding through the library's `KeyEncoder` (layout text,
releases, auto-repeat, IME commits), paste through
`ghostty_terminal_paste`, tracked-ref selection with word/line gestures and
formatter copy, viewport scrollback, and a Ghostty-syntax config file with
keybindings — see ADR 0009.

M6 closed with a per-user Rust installer (`crates/setup`), zip and
`SHA256SUMS` artifacts from `cargo xtask release`, optional Authenticode
signing through `signtool` or PowerShell, a WinHTTP update check with a
configurable endpoint, and GitHub Actions for CI and tagged releases — see
ADR 0010.

M7 closed with eight built-in themes applied through the terminal's palette
and default colors, Ghostty-shaped color/font/cursor config keys, selection
colors and logical padding in `crates/ui`, and a DWM dark title bar plus a
blinking cursor in `crates/app` — see ADR 0011.

M8 closed with a generated `assets/tking.ico` (16-256 px), the icon embedded
for the window (`CreateIconFromResourceEx` + `WM_SETICON`) and patched into
the release exe by `cargo xtask icon` (`UpdateResourceW`), an explicit
AppUserModelID, `title`/`title-from-shell` config keys and `DWMWCP_ROUND`
on top of the themed caption — see ADR 0012.

M8–M14 come from the Ghostty gap analysis in `docs/plans/ghostty-parity.md`:
the order is window identity, tabs/splits, search/links/clipboard, shell
integration, typography/graphics, configuration depth and desktop extras.

M9 closed with a pure-geometry split tree and tab workspace in
`crates/core/src/layout.rs`, one surface (session + pty + reader thread) per
pane in `crates/app`, a single scene per frame with panes at their rectangles
and a tab strip above them (`crates/ui::frame`), Ghostty-compatible tab and
split actions, and a close policy that confirms before killing a running
child — see ADR 0014 and `docs/plans/m9.md`.

M9 also closed the window chrome: the window is frameless, and the tabs, the
new-tab button and the minimize/maximize/close controls share one 36 px
header, with the app owning drag, edge resize and double-click gestures — see
ADR 0015.

## Backlog

- **macOS (was M7)** — Metal renderer, CoreText font discovery, `.app`
  bundle, and the update check without WinHTTP.
- **Linux (was M8)** — Vulkan or GL renderer, fontconfig discovery, distro
  packages.
- **Extensions** — a plugin mechanism that adds functionality without
  changing the main repository: extensions loaded from
  `%APPDATA%\tking\extensions`, a stable ABI (a WASM sandbox is the
  preferred shape), declared capabilities (keybindings/actions, commands,
  rendering hooks) and config-declared enable/disable. Needs an ADR before
  implementation.
- Accessibility: UI Automation exposure for screen readers (starts with M9).
- Secure keyboard entry and other macOS-only features: not planned on Windows.

