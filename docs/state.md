# State

> Current position; the only file read at session start. Evidence lives in
> `docs/history.md`, read by offset. Keep this under 10 KB. Last updated:
> 2026-12-16

## Goal

Agent 0.2 shipped; next: real-window QA of the agent, then Accessibility.

## Now

- `0.12.0` (tag `v0.12.0`): bridge `dialog.choose` (`{title, message,
  options}` → `{"index": N|null}`, permission `dialogs`, `ListDialog`
  Cancel/Choose); catalog at agent `0.3.0` (tag `v0.3.0`, client with inline
  fallback). Plans: `agent-0.2.md` (QA pending), `agent-next.md`.
- `0.11.6`: history arrows with suggestions (ADR 0025).
- Next: real-window QA of agent 0.2/0.3; then P1–P2; Accessibility
  (UI Automation).
- Live pitfalls: libghostty-vt GB9 only; Segoe UI Emoji has no flag
  glyph; ConPTY drops kitty APC/DCS before Win11 24H2 and keeps its own
  screen buffer (`ResizePullScrollback` false); PowerShell omits `133;A`
  and captures the prompt row on draw.

## Milestones

M0–M15 through `0.11.0`; `0.11.2` overlays (0024); `0.11.4`
suggestions (0025); `0.11.5` ext env; `0.11.6` arrows; `0.12.0`
`dialog.choose` (0026). Table: `docs/ROADMAP.md`; ADRs 0004–0026;
evidence: `docs/history.md`.

## Pitfalls

### Window and desktop

- A frameless winit window answers `HTCLIENT` everywhere: the app owns
  drag, resize (5 px band) and double-click maximize; DWM shadow needs
  `DwmExtendFrameIntoClientArea` 1 px. `Ui::header_layout` /
  `HeaderLayout::hit` are header geometry/hit-test; the header shows even
  with one tab, separated by shade alone.
- `winit` caches `VISIBLE`: toggle the quick window via
  `Window::set_visible`, not `ShowWindow`. State is written only on a clean
  exit; post `WM_CLOSE` in tests. Swap chain is DirectComposition
  premultiplied alpha: clear alpha is `background-opacity`, base solids
  scale, overlays stay 1.0; `PrintWindow` is opaque. `Present(1)` blocks
  (~20 ms); interval is 0. `WinHTTP` needs
  `WINHTTP_OPTION_REDIRECT_POLICY_ALWAYS` for GitHub asset redirects;
  session/connect handles must outlive the request. `cargo build --release`
  builds libraries only; the window is `-p tking-app`.
### Dialogs

- `crates/dialog` paints frameless GDI windows in the palette with a modal
  loop; `WS_EX_DLGMODALFRAME` adds a 3 px white border — keep it plain;
  state in `GWLP_USERDATA`, choice via `Rc<Cell<Option<usize>>>`.
  `ListDialog` always has a button row (empty buttons become `Close`); Enter
  returns the default button plus the selected row, Esc the cancel button —
  `dialog.choose` uses `Cancel`/`Choose` so Enter and Esc differ.

### Panes, rendering, search

- `Workspace::visible_rects` returns one full-area rect when zoomed; hidden
  panes keep their old grid size until the next layout.
- A floating pane (ADR 0024) overlays its sibling: `SplitTree::rects`
  gives the sibling the whole area and the floating pane its split side,
  sorted last; `PaneView.overlay` fills it opaquely with a 1 px separator;
  `pane_at`/`scrollbar_hit` iterate in reverse; restore derives floating
  from the kind.
- ConPTY keeps its own screen buffer: `spawn_surface` sets
  `Session::set_resize_pull_scrollback(false)` so growing appends blank rows.
- `HashMap<PaneId, Surface>`: build frames from `iter_mut()` filtered by
  visible rects. Keys, wheel and a new selection go to the focused pane; a
  press focuses the pane under the pointer first. `close_surface` closes
  pane, then tab, then window; a live child asks via the close dialog, an
  exited one keeps its pane `(exited)`.
- Glyph atlas is shared by panes and header: overflow clears and rebuilds
  the frame or UVs go stale; coordinates hold per generation.
- Scenes paint base solids, base glyphs, then overlays (`begin_overlay` for
  find bar/scrollbar). `Search` lives on the UI thread; convert a
  `GhosttySelection` from `SELECTED_MATCH`/`VIEWPORT_MATCHES` to viewport
  coordinates immediately; `search_set` must not run under a render borrow.
- Clipboard callbacks run inside `vt_write`: reply once, never call back
  into the terminal; `OpenClipboard` busy maps to `BUSY`. OSC 8 and URLs are
  untrusted: cap length, check `http`/`https`/`mailto`.
- Paste: `ghostty_terminal_paste` refuses `\n`/`\r`/`\x1b[201~` outside
  bracketed paste; PSReadLine 2.0.0 has none, so trailing whitespace is
  trimmed and the rest asks `dialog::confirm_paste`. The GUI has no stderr:
  failures go to dialogs.
- `Ui::find_bar_layout` is the geometry source and `FindBarLayout::hit` the
  hit-test; the bar is an overlay and never resizes the grid.
- Suggestions: `Suggestions` stores counts/recent per context
  (`%APPDATA%\tking\suggestions`, atomic save); popup shows up to 8,
  Ctrl+↑/↓ wrap, Tab replaces input, Esc dismisses per pane/query, Enter
  and plain ↑/↓ pass to shell (history). `input_text` reads from captured
  prompt start on prompt draw.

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
  anchor must be tracked (plain refs die on mutation). IME is wired but no
  real CJK IME was tested.

### Config and themes

- Line order matters: `theme = X` replaces the theme at its line; later
  color lines live in `ThemeOverrides`. `build.rs` generates the catalog
  from `crates/core/themes/*.conf`; user themes in
  `%APPDATA%\tking\themes` win. The stat poll sits at the top of
  `about_to_wait`; every branch schedules `config_check_at`; the stamp
  updates before a reload. A `global:` keybind may only name
  `toggle_quick_terminal`.

### Build and dependencies

- **`windows` stays 0.58**, `windows-sys` 0.60.x: 0.61+ needs
  `windows-link`/`dlltool` (missing here); wgpu is out (no D3D11 backend,
  DX12 needs 0.62, ADR 0008). `Session` is `!Send`: UI thread only; a PTY
  reader thread forwards bytes via `EventLoopProxy`. Release builds need
  `ghostty-vt.dll` next to `tking.exe` (`vt-sys` copies it); `tking.exe` is
  console-subsystem CLI, `tking-gui.exe` window-subsystem.

### Shell integration

- PowerShell 5.1 clears the screen (`ESC[2J`) on the first prompt after its
  marks and libghostty-vt drops that row; prompt rows live in
  `Session::prompt_rows`. Do not send `133;A`: libghostty-vt starts a fresh
  line on it and prompt marks can arrive before PSReadLine's newline.
  `tking.ps1` sends `9;9`, `133;B`, `133;C`, `133;D`; the prompt row is
  updated when the prompt is drawn.
- `Restricted` refuses `.ps1` in `%APPDATA%` (`-EncodedCommand` is base64
  UTF-16LE). PowerShell/cmd title the window with their exe path at
  startup; `tab_title` ignores that. A prompt row whose first cell is blank
  is skipped when painting bars.

### Extensions and the bridge

- Extensions live in `%APPDATA%\tking\extensions\<id>`, staging in
  `%LOCALAPPDATA%\tking\extensions\tmp`; catalog fetched only on
  manager/list/install; the 1 s poll and `focused(true)` rescan installs.
- Bridge: per-surface pipe `\\.\pipe\tking-ext-<pid>-<n>`, env
  `TKING_BRIDGE` + `TKING_BRIDGE_TOKEN`; first request `hello {token, api}`;
  other methods check `known_method` + `allows`. `workspace.close` only
  closes panes opened via `workspace.open`; restored panes have
  `linked: None`. `dialog.choose` is additive api 1 under `dialogs`.
- Fixture `examples/extensions/echo`: `TKING_ECHO_SCRIPT`,
  `TKING_ECHO_LOG`; PS 5.1 `Set-Content -Encoding UTF8` writes a BOM;
  `manifest.json`/`index.json` must have none (`Config::parse` strips a
  BOM, JSON does not).
- Windows named pipes serialize I/O per file object: read and write on one
  thread or deadlock (the agent does). Closing a bridge pipe from the UI
  thread hung the window (`CloseHandle` waits on the reader's `ReadFile`):
  `Pipe::close` sets the flag and calls `CancelIoEx`; the handle closes in
  `Pipe::drop` (test `dropping_a_bridge_with_a_silent_client_does_not_block`).
- WinHTTP `WinHttpReadData` blocks until its buffer fills or the response
  ends: 4096 buffered a 3.6 s stream; 512 gives ~0.3 s batches. Decode
  UTF-8 per SSE line; shell output whole (UTF-8, else OEM CP — `cmd`
  prints CP866).
- Extension env: `std::env::vars_os()` on Windows can yield hidden
  per-drive entries (`=C:`, `=::`, `=ExitCode`); `environment_block`
  rejects keys with `=`, so `merge_env` drops them (shells inherit env;
  extension spawn failed silently).
- Agent 0.2 persistent shell: `cmd /Q /D /V:ON /K "chcp 866>nul & prompt
  __TK_PROMPT__"` with `CREATE_NO_WINDOW`; commands are written in CP866
  (console CP 65001 pipe input is broken — every byte becomes U+FFFD);
  wait for the first prompt before writing; output lines decode as UTF-8
  else CP866. `cargo clippy` in CI (rust 1.100) is newer than local: run
  the pushed check before tagging.
- Esc/Ctrl+C latch in `cancel`; shell kills use `taskkill /F /T` or
  grandchildren hold pipes and reader joins hang. crossterm on Windows
  sends Press+Release; ignore `KeyEventKind::Release`. Agent permission is
  a modal `tking` window; keys queue until the turn ends. `ctrl+shift+a`
  opens the agent.

### Process and verification

- `cargo fmt --check && … ; echo DONE` hides failures; run checks separately.
  Local `cargo test -p tking-app` needs `TKING_SHELL_INTEGRATION=` unset
  (this agent's shell runs inside tking).
- No foreground window here (`SendInput` fails with error 5): post `WM_*`
  messages; mouse clicks drive header/dialogs, `WM_KEYDOWN` (VK_PACKET)
  plus `WM_CHAR` types into a pane; capture with `PrintWindow(hwnd, hdc, 2)`.
- CI (GNU host + MinGW) cannot run locally: first run is a push. Assets are
  immutable per tag: a changed build needs a new version and tag; check the
  run before tagging. The repo is public: `releases/latest` and assets
  download anonymously; 404 means no release.
