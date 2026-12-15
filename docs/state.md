# State

> Current position; the only file read at session start. Evidence lives in
> `docs/history.md`, read by offset on demand. Keep this file under 10 KB;
> the next step never moves out. Last updated: 2026-12-15

## Goal

Next milestone from the ROADMAP backlog after `0.11.2` (extension overlay
panes).

## Now

- `0.11.2` released (tag `v0.11.2`): extension surfaces open as overlay
  panes and never resize the terminal (ADR 0024); ConPTY sessions disable
  libghostty resize scrollback pull; agent catalog at 0.1.2 (`--set-key`
  NUL-terminated target). Evidence: history.
- Next: pick the next milestone from the backlog; on Windows that is
  Accessibility (UI Automation); macOS/Linux need another host.
- Live pitfalls: libghostty-vt applies GB9 only (extend/ZWJ attach
  leftwards); Segoe UI Emoji has no flag glyph; ConPTY drops kitty APC/DCS
  before Windows 11 24H2; ConPTY keeps its own screen buffer, so
  `ResizePullScrollback` must be false.

## Milestones

M0–M15 shipped through `0.11.0`; `0.11.2` adds overlay panes (ADR 0024).
Table: `docs/ROADMAP.md`; decisions: ADR 0004–0024; evidence:
`docs/history.md`.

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

- `crates/dialog` paints frameless GDI windows in the palette with a modal
  loop; `WS_EX_DLGMODALFRAME` adds a 3 px white border — keep it plain;
  state in `GWLP_USERDATA`, choice via `Rc<Cell<Option<usize>>>`.
- No Win32 integration tests: unit-test pure math, verify with `PrintWindow`.

### Panes, rendering, search

- `Workspace::visible_rects` returns one full-area rect when zoomed; hidden
  panes keep their old grid size until the next layout.
- A floating pane (extension surface, ADR 0024) overlays its sibling:
  `SplitTree::rects` gives the sibling the whole area and the floating pane
  its split side, sorted last; `PaneView.overlay` paints it in the overlay
  layer with an opaque background fill and a 1 px separator. No scrollbars
  while open; `pane_at`/`scrollbar_hit` iterate in reverse; the find bar
  clips to the visible part of a covered pane; restore derives floating
  from the kind.
- ConPTY keeps its own screen buffer: `spawn_surface` sets
  `Session::set_resize_pull_scrollback(false)`, so growing the pane appends
  blank rows instead of pulling scrollback rows ConPTY overwrites.
- `HashMap<PaneId, Surface>`: build frames from `iter_mut()` filtered by
  visible rects, not several `get_mut`.
- Keys, wheel and a new selection go to the focused pane; a press focuses
  the pane under the pointer first.
- `close_surface` closes pane, then tab, then window; a live child asks via
  the close dialog, an exited one keeps its pane `(exited)`.
- Glyph atlas is shared by panes and header: overflow clears and rebuilds
  the frame or UVs go stale. Shelf heights round to 4 px, spaces are
  zero-size; coordinates hold per generation.
- Scenes paint base solids, base glyphs, then overlays (`begin_overlay` for
  find bar/scrollbar).
- `Search` lives on the UI thread; convert a `GhosttySelection` from
  `SELECTED_MATCH`/`VIEWPORT_MATCHES` to viewport coordinates immediately.
  `search_set` must not run under a render borrow.
- Clipboard callbacks run inside `vt_write`: reply once, never call back
  into the terminal; `OpenClipboard` busy maps to `BUSY`. OSC 8 and URLs are
  untrusted: cap length, check `http`/`https`/`mailto`.
- Paste: `ghostty_terminal_paste` refuses `\n`/`\r`/`\x1b[201~` outside
  bracketed paste; PSReadLine 2.0.0 has none, so trailing whitespace is
  trimmed and the rest asks `dialog::confirm_paste`. `open` retries 10→320
  ms. The GUI has no stderr: failures go to dialogs.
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
- `Ctrl+Shift+C` never reaches the window here; `Ctrl+Insert` is a default
  copy binding. IME is wired (`set_ime_allowed`, `Ime::Commit`) but no real
  CJK IME was tested.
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
  `%LOCALAPPDATA%\tking\extensions\tmp`; catalog fetched only on
  manager/list/install. `extensions_stamp` in the 1 s poll and
  `focused(true)` rescan out-of-window installs.
- Bridge: per-surface named pipe `\\.\pipe\tking-ext-<pid>-<n>`, env
  `TKING_BRIDGE` + `TKING_BRIDGE_TOKEN`; first request must be
  `hello {token, api}`. Bad token closes the pipe; other methods check
  `known_method` + `allows` (`permission denied` if missing).
- Agent `--set-key` needed a NUL-terminated UTF-16 target; without it
  `CredWriteW` stored an unreachable name (fixed in agent 0.1.2).
- `workspace.close` only closes panes opened by that extension via
  `workspace.open`; restored extension panes have `linked: None`.
- Fixture `examples/extensions/echo`: `TKING_ECHO_SCRIPT` (script mode),
  `TKING_ECHO_LOG`; otherwise the `echo>` loop.
- PS 5.1 `Set-Content -Encoding UTF8` writes a BOM; `manifest.json` and
  `index.json` must have none (parse fails at byte 0); `Config::parse`
  strips a BOM, the JSON parser doesn't.
- Windows named pipes serialize I/O per file object: read and write on one
  thread or deadlock (the agent does).
- crossterm on Windows sends Press and Release events; ignore
  `KeyEventKind::Release` or characters double.
- The agent's permission prompt is a modal `tking` window `Agent
  permission`; keys queue until the turn ends. `ctrl+shift+g` is
  `navigate_search:next`, so the agent binds `ctrl+shift+a`;
  `TKING_AGENT_DEBUG` logs startup.
- git-bash mangles `taskkill /IM`: use PowerShell `Stop-Process -Name tking
  -Force`. `computer.press` fails on a Cyrillic layout: use `keybd_event`.

### Process and verification

- `cargo fmt --check && … ; echo DONE` hides failures; run checks separately.
- Synthetic input does not reach the window here and `CopyFromScreen`
  fails: post `WM_*` messages, capture with `PrintWindow(hwnd, hdc, 2)`.
- CI (GNU host + MinGW) cannot run locally: the first run is a push. Assets
  are immutable per tag: a changed build needs a new version and tag; check
  the run before tagging.
- The repo is public: `releases/latest` and assets download anonymously; the
  update check treats 404 as "no release".
