# State

> Current position; the only file read at session start. Evidence lives in
> `docs/history.md`, read by offset on demand. Keep this file under 10 KB;
> the next step never moves out. Last updated: 2026-12-15

## Goal

Next milestone from the ROADMAP backlog after the issue fixes shipped in
`0.11.1`.

## Now

- `0.11.1` released (tag `v0.11.1`, run `49573623937`): issues #1–#5
  and tking-agent#1 (rescan extensions on poll and focus). Evidence in
  history.
- Next: pick the next milestone from the backlog; on Windows that is
  Accessibility (UI Automation), macOS/Linux need another host.
- Live pitfalls: libghostty-vt applies GB9 only (extend/ZWJ attach
  leftwards); Segoe UI Emoji has no flag glyph; ConPTY drops kitty APC/DCS
  before Windows 11 24H2.

## Milestones

- M0–M2 toolchain, vendored `libghostty-vt` 1.1.0, VT FFI (`crates/vt-sys`),
  shell over ConPTY (`crates/pty`) — ADR 0004–0006
- M3–M4 fonts (fontdb, swash, glyph atlas), window + D3D11 renderer —
  ADR 0007, ADR 0008
- M5 usable terminal — ADR 0009
- M6 Windows release `0.1.1` — ADR 0010
- M7–M8 appearance, window identity `0.2.0`–`0.3.4` — ADR 0011–0013
- M9 tabs and splits `0.4.0` — ADR 0014
- Window header `0.5.0`–`0.5.2` — ADR 0015
- M10 search, links, clipboard `0.6.0`–`0.6.1` — ADR 0017
- M11 shell integration and notifications `0.7.1` — ADR 0018
- M12 typography and graphics `0.8.0` — ADR 0019
- M13 configuration depth `0.9.0` — ADR 0020
- Styling `0.9.1`–`0.9.2` — ADR 0021
- M14 desktop extras `0.10.0` — ADR 0022
- M15 extensions and the agent `0.11.0` — ADR 0023

## Pitfalls that still bite

Full list: `docs/history.md`.

### Window, header, desktop extras

- A frameless winit window answers `HTCLIENT` everywhere: the app owns
  drag, resize (5 px band) and double-click maximize; DWM shadow needs
  `DwmExtendFrameIntoClientArea` 1 px.
- `Ui::header_layout` / `HeaderLayout::hit` are header geometry and
  hit-test. The header shows even with one tab, separated by shade alone
  (5 % band, 13 % inactive tabs, active = pane background).
- `winit` caches `VISIBLE`: toggle the quick window via
  `Window::set_visible`, not `ShowWindow`. State is written only on a clean
  exit; post `WM_CLOSE` in tests.
- Swap chain is DirectComposition premultiplied alpha: clear alpha is
  `background-opacity`, base solids scale, overlays stay 1.0; `PrintWindow`
  is opaque. `Present(1)` blocks (~20 ms); interval is 0.
- `RegisterHotKey(None, …)` posts `WM_HOTKEY` to the thread queue; post
  `WM_HOTKEY` (wParam 1) to the process threads in tests.
- `WinHTTP` needs `WINHTTP_OPTION_REDIRECT_POLICY_ALWAYS` for GitHub asset
  redirects; session and connect handles must outlive the request.
- `tking-setup --wait-pid=N` waits before copying; `--launch` starts the exe
  without prompting.
- `cargo build --release` builds libraries only; the window is `-p tking-app`.

### Dialogs

- `crates/dialog` paints frameless GDI windows in the given palette with a
  modal loop; `WS_EX_DLGMODALFRAME` adds a 3 px white border — keep it plain;
  state in `GWLP_USERDATA`, choice via `Rc<Cell<Option<usize>>>`.
- No Win32 integration tests: unit-test pure colors and selection math,
  verify with `PrintWindow`.

### Panes, rendering, search

- `Workspace::visible_rects` returns one full-area rect when zoomed; hidden
  panes keep their old grid size until the next layout.
- `HashMap<PaneId, Surface>` cannot yield several `&mut Session`s via
  `get_mut`; build the frame from `iter_mut()` filtered by visible rects.
- Keys, wheel and a new selection go to the focused pane; a press focuses
  the pane under the pointer first.
- `close_surface` closes pane, then tab, then window; a live child asks
  through the close dialog, an exited one keeps its pane with `(exited)`.
- Glyph atlas is shared by panes and header: overflow clears and rebuilds
  the frame, or UVs go stale. Shelf heights round to 4 px, spaces are
  zero-size; coordinates hold only for their generation.
- Scenes paint base solids, base glyphs, then overlays (`begin_overlay` for
  find bar/scrollbar).
- `Search` lives on the UI thread; convert a `GhosttySelection` from
  `SELECTED_MATCH`/`VIEWPORT_MATCHES` to viewport coordinates immediately.
  `search_set` must not run under a render borrow (`Session::feed` refreshes).
- Clipboard callbacks run inside `vt_write`: reply once, never call back
  into the terminal; `OpenClipboard` busy maps to `BUSY`. OSC 8 and URLs are
  untrusted: cap length, check `http`/`https`/`mailto`.
- Paste: `ghostty_terminal_paste` refuses `\n`/`\r`/`\x1b[201~` outside
  bracketed paste, and PowerShell 5.1's PSReadLine 2.0.0 has none: trailing
  whitespace is trimmed, the rest asks `dialog::confirm_paste`. `open`
  retries 10→320 ms. The GUI has no stderr: failures go to dialogs.
- `Ui::find_bar_layout` is the geometry source and `FindBarLayout::hit` the
  hit-test; the bar is an overlay and never resizes the grid.

### Input and vt

- `KeyInput.unshifted` must come from `key_without_modifiers()`; without it
  the Kitty encoder drops a modified key with no text (Ctrl+D).
- Numpad Enter reports `KeyCode::Enter` (`input::numpad_code`): as
  `\x1b[57414u` (`kpenter`) opencode inserts a newline instead of
  submitting. Plain Enter stays `\r` in every mode.
- Empty cells have no text; a wide character's trailing cell is empty, so
  style runs break there. A selection highlight must swap **resolved**
  colors; swapping `StyleColor` values does nothing when both are `None`.
- `ghostty_tracked_grid_ref_snapshot(ref, out)` takes no terminal; a drag
  anchor must be tracked (plain refs die on mutation).
- `Ctrl+Shift+C` never reaches the window on this machine; `Ctrl+Insert` is
  a default copy binding. IME is wired (`set_ime_allowed`, `Ime::Commit`)
  but no real CJK IME was tested.
- Posted `WM_KEYDOWN` lacks winit modifiers, so a synthetic chord arrives
  as plain text.

### Config and themes

- `Config::set` parses file lines and `--key=value`; `config-file` is
  intercepted by `ConfigLoad::feed` first.
- Line order matters: `theme = X` replaces the theme at its line; later
  color lines live in `ThemeOverrides` so a light/dark pair re-resolves.
  `theme_name`, `theme_pair` and overrides count in `Config` equality.
- `build.rs` generates the catalog from `crates/core/themes/*.conf`; user
  themes in `%APPDATA%\tking\themes` win over built-ins.
- The stat poll sits at the top of `about_to_wait`; every branch must
  schedule `config_check_at`; the stamp updates before a reload.
- A `global:` keybind may only name `toggle_quick_terminal`;
  `action_for` skips global bindings.

### Build and dependencies

- **`windows` stays 0.58**, `windows-sys` 0.60.x: 0.61+ needs
  `windows-link`/`dlltool` (missing here); wgpu is out (no D3D11 backend,
  DX12 needs 0.62). See ADR 0008.
- `Session` is `!Send`: UI thread only; a PTY reader thread forwards bytes
  via `EventLoopProxy`. `UiConfig` is not `Copy`.
- Release builds need `ghostty-vt.dll` next to `tking.exe`; `vt-sys` copies
  it. `tking.exe` is console-subsystem, `tking-gui.exe` window-subsystem:
  `Run` spawns it detached, the shortcut and `--launch` target it,
  `package`/`icon` patch both. CLI actions stay in `tking.exe`: shells
  never wait for a GUI-subsystem exe.

### Shell integration

- PowerShell 5.1 clears the screen (`ESC[2J`) on the first prompt after its
  marks and libghostty-vt drops that row; prompt rows live in
  `Session::prompt_rows`.
- `OSC 133;A` starts a fresh line off the left margin: the script writes
  `9;9`/`133;A` from the prompt function, `133;D`/`133;B` from a
  `PSConsoleHostReadLine` wrapper. `Restricted` refuses `.ps1` in
  `%APPDATA%`; `-EncodedCommand` is base64 UTF-16LE.
- PowerShell/cmd title the window with their exe path at startup;
  `tab_title` ignores that. A prompt row whose first cell is blank is
  skipped when painting bars.

### Extensions and the bridge

- Extensions live in `%APPDATA%\tking\extensions\<id>`, staging in
  `%LOCALAPPDATA%\tking\extensions\tmp`; the catalog is fetched only on
  list/install/update/manager open. `extensions_stamp` in the 1 s poll and
  `focused(true)` rescan out-of-window installs; `extension_bindings` comes
  only from `reload_extensions`.
- Bridge: per-surface named pipe `\\.\pipe\tking-ext-<pid>-<n>`, env
  `TKING_BRIDGE` + `TKING_BRIDGE_TOKEN`; first request must be
  `hello {token, api}`. Bad token closes the pipe; other methods check
  `known_method` + `allows` (`permission denied` if missing).
- `workspace.close` only closes panes opened by that extension via
  `workspace.open`; restored extension panes have `linked: None`.
- Fixture `examples/extensions/echo`: `TKING_ECHO_SCRIPT` (script mode),
  `TKING_ECHO_LOG`; otherwise the `echo>` loop.
- PowerShell 5.1 `Set-Content -Encoding UTF8` writes a BOM; `manifest.json`
  and `index.json` must have none (parse fails at byte 0); `Config::parse`
  strips a BOM, the JSON parser doesn't.
- Windows synchronous named pipes serialize I/O per file object: read and
  write on one thread or deadlock (the agent does).
- crossterm on Windows sends Press and Release events; ignore
  `KeyEventKind::Release` or characters double.
- The agent's permission prompt is a modal `tking` window `Agent
  permission`; main-window keys queue until after the turn. `ctrl+shift+g`
  is `navigate_search:next`, so the agent binds `ctrl+shift+a`;
  `TKING_AGENT_DEBUG` logs startup.
- git-bash mangles `taskkill /IM`: use PowerShell `Stop-Process -Name tking
  -Force`. `computer.press` fails on a Cyrillic layout: use `keybd_event`.

### Process and verification

- `cargo fmt --check && … ; echo DONE` hides failures; run checks
  separately or end with `&& echo OK`.
- Synthetic input does not reach the window here and `CopyFromScreen`
  fails: post `WM_*` messages, capture with `PrintWindow(hwnd, hdc, 2)`;
  chords, taskbar, toasts stay manual.
- CI (GNU host + MinGW) cannot run locally: the first run is a push.
  Release assets are immutable per tag: a changed build needs a new version
  and tag; check the run before tagging.
- The repo is public: `releases/latest` and assets download anonymously;
  the update check treats 404 as "no release".
