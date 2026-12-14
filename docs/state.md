# State

> Current position; the only file read at session start. Evidence lives in
> `docs/history.md`, read by offset on demand. Keep this file under 10 KB;
> the next step never moves out. Last updated: 2026-12-14

## Goal

M15 — Extensions and the agent (`0.11.0`, ADR 0023, `docs/plans/m15.md`):
native extension programs with a host bridge, catalog and manager, and the
`agent` extension in its own repo `boeing240/tking-agent`.

## Now

- M15 steps 1–5 done and verified: core JSON/manifest/catalog/permissions,
  install/manager/CLI, surfaces/actions/state restore, named-pipe bridge with
  permissions and events, echo fixture, `extensions/index.json`. Version
  `0.10.0`; last release `v0.10.0`.
- Next: step 6 — `boeing240/tking-agent` (Rust, one exe `agent.exe`):
  manifest, config + Credential Manager keys, OpenAI/Anthropic SSE clients,
  inline TUI, bridge client; then steps 7–8 (tools, permissions, sessions,
  context, depth), step 9 release + catalog entry, step 10 docs + `0.11.0`.
- Live pitfalls: libghostty-vt applies GB9 only (extend/ZWJ attach
  leftwards); Segoe UI Emoji has no flag glyph; ConPTY drops kitty APC/DCS
  before Windows 11 24H2.

## Milestones

- M0 toolchain, vendored `libghostty-vt` 1.1.0 — ADR 0004
- M1 VT core FFI (`crates/vt-sys`) — ADR 0005
- M2 shell over ConPTY (`crates/pty`) — ADR 0006
- M3 fonts (fontdb, swash, glyph atlas) — ADR 0007
- M4 window + D3D11 renderer — ADR 0008
- M5 usable terminal — ADR 0009
- M6 Windows release `0.1.1` — ADR 0010
- M7 appearance `0.2.0`–`0.3.4` — ADR 0011, ADR 0013
- M8 window identity `0.3.0` — ADR 0012
- M9 tabs and splits `0.4.0` — ADR 0014
- Window header `0.5.0`–`0.5.2` — ADR 0015
- M10 search, links, clipboard `0.6.0`–`0.6.1` — ADR 0017
- M11 shell integration and notifications `0.7.1` — ADR 0018
- M12 typography and graphics `0.8.0` — ADR 0019
- M13 configuration depth `0.9.0` — ADR 0020
- Styling `0.9.1`–`0.9.2` — ADR 0021
- M14 desktop extras `0.10.0` — ADR 0022
- M15 extensions and the agent (in progress) — ADR 0023

## Pitfalls that still bite

Full list in `docs/history.md`.

### Window, header, desktop extras

- A frameless winit window answers `HTCLIENT` everywhere: the app owns
  drag, resize (5 px band) and double-click maximize; DWM shadow needs
  `DwmExtendFrameIntoClientArea` 1 px margins.
- `Ui::header_layout` is the single geometry source and `HeaderLayout::hit`
  the hit-test. The header shows even with one tab (drag handle) and
  separates by shade alone: 5 % band, 13 % inactive tabs, pane background
  for the active tab; no bottom rule.
- `winit` caches `VISIBLE`: toggle the quick window via
  `Window::set_visible`, not `ShowWindow`. State is written only on a clean
  exit; post `WM_CLOSE` in tests.
- Swap chain is DirectComposition premultiplied alpha: clear alpha is
  `background-opacity`, base solids scale, overlays stay 1.0; `PrintWindow`
  is opaque. `Present(1)` blocks (~20 ms under RDP); interval is 0.
- `RegisterHotKey(None, …)` posts `WM_HOTKEY` to the thread queue; post
  `WM_HOTKEY` (wParam 1) to the process threads in tests.
- `WinHTTP` needs `WINHTTP_OPTION_REDIRECT_POLICY_ALWAYS` for GitHub asset
  redirects; session and connect handles must outlive the request.
- `tking-setup --wait-pid=N` waits before copying; `--launch` starts the
  installed exe without the prompt.
- `cargo build --release` builds libraries only; the window is `-p tking-app`.

### Dialogs

- `crates/dialog` paints frameless GDI windows in the given palette with a
  modal loop; `WS_EX_DLGMODALFRAME` adds a 3 px white border — keep
  ex-style plain; set the title with `SetWindowTextW`. State lives in
  `GWLP_USERDATA`; the chosen index returns via `Rc<Cell<Option<usize>>>`.
- No Win32 integration tests (user decision 2026-12-14): unit-test pure
  colors and selection math, verify with `PrintWindow` shots.

### Panes, rendering, search

- `Workspace::visible_rects` returns one full-area rect when zoomed; hidden
  panes keep their old grid size until the next layout pass.
- `HashMap<PaneId, Surface>` cannot yield several `&mut Session`s via
  `get_mut`; build the frame from `iter_mut()` filtered by visible rects.
- Keys, wheel and a new selection go to the focused pane; a press focuses
  the pane under the pointer first.
- `close_surface` closes pane, then tab, then window; a live child asks
  through the close dialog, a child that exits keeps its pane with
  `(exited)` in the title.
- Glyph atlas is shared by panes and header: overflow clears it and
  rebuilds the frame, or earlier UVs go stale. Shelf heights round to 4 px,
  spaces are zero-size; coordinates are valid only for their generation.
- Scenes paint base solids, base glyphs, then overlays (`begin_overlay` for
  find bar/scrollbar).
- `Search` lives on the UI thread; convert a `GhosttySelection` from
  `SELECTED_MATCH`/`VIEWPORT_MATCHES` to viewport coordinates immediately.
  `search_set` must not run under a render borrow (`Session::feed` refreshes).
- Clipboard callbacks run inside `vt_write`: reply once, never call back
  into the terminal; `OpenClipboard` busy maps to `BUSY`. OSC 8 and URLs are
  untrusted: cap length, check `http`/`https`/`mailto`.
- `Ui::find_bar_layout` is the geometry source and `FindBarLayout::hit` the
  hit-test; the bar is an overlay and never resizes the grid.

### Input and vt

- `KeyInput.unshifted` must come from `key_without_modifiers()`; without it
  the Kitty encoder drops a modified key with no text (Ctrl+D).
- Empty cells have no text; a wide character's trailing cell is empty, so
  style runs break there. A selection highlight must swap **resolved**
  colors; swapping `StyleColor` values does nothing when both are `None`.
- `ghostty_tracked_grid_ref_snapshot(ref, out)` takes **no terminal**; a
  drag anchor must be tracked (plain refs die on the next mutation).
- `Ctrl+Shift+C` never reaches the window on this machine; `Ctrl+Insert` is
  a default copy binding. IME is wired (`set_ime_allowed`, `Ime::Commit`)
  but no real CJK IME has been run against it.
- Posted `WM_KEYDOWN` lacks winit modifiers, so a synthetic chord arrives
  as plain text.

### Config and themes

- `Config::set` is the only parser for file lines and `--key=value`;
  `config-file` is intercepted by `ConfigLoad::feed` before the call.
- Line order matters: `theme = X` replaces the theme at its line; later
  color lines live in `ThemeOverrides` so a light/dark pair re-resolves.
  `theme_name`, `theme_pair` and overrides take part in `Config` equality.
- `build.rs` generates the catalog from `crates/core/themes/*.conf`; user
  themes in `%APPDATA%\tking\themes` win over built-ins.
- The stat poll sits at the top of `about_to_wait` and every branch must
  schedule `config_check_at`; the stamp updates before a reload.
- `--show-config` and `--list-themes` print after `attach_console`; the
  release build is window-subsystem. A `global:` keybind may only name
  `toggle_quick_terminal`; `action_for` skips global bindings.

### Build and dependencies

- **`windows` stays 0.58** and `windows-sys` 0.60.x: 0.61+ needs
  `windows-link`/`dlltool` (missing here); wgpu is out (no D3D11 backend,
  DX12 needs 0.62). See ADR 0008.
- `Session` is `!Send` (callback closures + raw userdata pointer): it lives
  on the UI thread; a PTY reader thread only forwards bytes via
  `EventLoopProxy`. `UiConfig` is not `Copy`; build it once.
- Release builds need `ghostty-vt.dll` next to `tking.exe`; `vt-sys` copies
  it. Any new CLI flag must run after `attach_console`.

### Shell integration

- PowerShell 5.1 clears the screen (`ESC[2J`) on the first prompt after its
  marks and libghostty-vt drops that row with the cells; prompt rows live in
  `Session::prompt_rows` (`docs/plans/m11.md`).
- `OSC 133;A` starts a fresh line off the left margin; the script writes
  `9;9`/`133;A` from the prompt function and `133;D`/`133;B` from a
  `PSConsoleHostReadLine` wrapper. Policy `Restricted` refuses a `.ps1` in
  `%APPDATA%`; `-EncodedCommand` carries base64 UTF-16LE.
- PowerShell and `cmd` title the window with their exe path at startup;
  `tab_title` ignores that. A prompt row whose first cell is blank is
  skipped when painting bars.

### Extensions and the bridge

- Folders live in `%APPDATA%\tking\extensions\<id>`, temp staging in
  `%LOCALAPPDATA%\tking\extensions\tmp`. Catalog is fetched only on
  list/install/update/manager open (`extension-catalog`).
- Bridge: per-surface named pipe `\\.\pipe\tking-ext-<pid>-<n>`, env
  `TKING_BRIDGE` + `TKING_BRIDGE_TOKEN`; first request must be
  `hello {token, api}`. Bad token closes the pipe; other methods check
  `known_method` + `allows` (missing permission -> `permission denied`).
- `workspace.close` only closes panes opened by that extension via
  `workspace.open`; restored extension panes have `linked: None`.
- Fixture `examples/extensions/echo` accepts `TKING_ECHO_SCRIPT` (script
  mode) and `TKING_ECHO_LOG` (append results/events); otherwise it runs the
  interactive `echo>` loop.
- PowerShell 5.1 `Set-Content -Encoding UTF8` writes a BOM; `manifest.json`
  and `index.json` must be UTF-8 without BOM (parse fails at byte 0).
  `Config::parse` strips a BOM, the JSON parser does not.
- From git-bash `taskkill /IM` is MSYS-path-mangled; use PowerShell
  `Stop-Process -Name tking -Force`. `computer.press` fails on a Cyrillic
  layout; use Win32 `keybd_event` with VK codes. Background window drag
  needs a fresh `screenshot` frame of that window first.

### Process and verification

- `cargo fmt --check && … ; echo DONE` reports success whatever the chain
  did; run checks separately or end with `&& echo OK`.
- Synthetic input does not reach the window here and `CopyFromScreen`
  fails: post `WM_*` messages and capture with `PrintWindow(hwnd, hdc, 2)`;
  chords, the taskbar and toasts stay manual.
- CI (GNU host + MinGW on `windows-latest`) cannot be exercised locally;
  the first real run is a push. Release assets are immutable per tag: a
  changed build needs a new version and tag; check the run before tagging.
- The repository is public: `releases/latest` and asset downloads work
  anonymously; the update check treats 404 as "no release".
