# State

> Current position; the only file read at session start. Evidence lives in
> `docs/history.md`, read by offset. Keep this under 10 KB. Last updated:
> 2026-12-16

## Goal

QA 0.2/0.3 verified; A-QA1/A-QA2 shipped (`v0.3.1`/`v0.3.2`); next A-QA3,
then P1–P2 and Accessibility.

## Now

- `0.12.0` (tag `v0.12.0`): bridge `dialog.choose` (`{title, message,
  options}` → `{"index": N|null}`, permission `dialogs`, `ListDialog`
  Cancel/Choose); catalog at agent `0.3.2` (`v0.3.2`, A-QA2 fix).
  Plan `agent-next.md`: Phase 0 done (`docs/history.md`).
- QA 0.2/0.3 (2026-12-16): Phase 0 lines checked (caveats: `unknown
  method` not reproduced; toast not captured); A-QA1 fixed in 0.3.1
  (`drawn_layout`, Enter sends); A-QA2 fixed in 0.3.2 (`bg N` before the
  phase status, refreshed on start/finish); open A-QA3: timed-out shell
  shows `✓ exit -1` (`render.rs` `tool_result_lines`).
- Next: A-QA3 (`v0.3.3`), then P1–P2, Accessibility (UI Automation).
- Live pitfalls: libghostty-vt GB9 only; Segoe UI Emoji has no flag
  glyph; ConPTY drops kitty APC/DCS before Win11 24H2 and keeps its own
  screen buffer (`ResizePullScrollback` false); PowerShell omits `133;A`
  and captures the prompt row on draw.

## Milestones

M0–M15 through `0.11.0`; `0.11.2` overlays (0024); `0.11.4`
suggestions (0025); `0.11.5` ext env; `0.11.6` arrows; `0.12.0`
`dialog.choose` (0026); QA 0.2/0.3 real window (A-QA1–3). Table:
`docs/ROADMAP.md`; ADRs 0004–0026; evidence: `docs/history.md`.

## Pitfalls

### Window and desktop

- A frameless winit window answers `HTCLIENT` everywhere: the app owns
  drag, resize (5 px band) and double-click maximize; DWM shadow needs
  `DwmExtendFrameIntoClientArea` 1 px. `Ui::header_layout`/`HeaderLayout::hit`
  are header geometry/hit-test; the header shows even with one tab.
- `winit` caches `VISIBLE`: toggle the quick window via
  `Window::set_visible`, not `ShowWindow`. State is written only on a clean
  exit; post `WM_CLOSE` in tests. Swap chain is DirectComposition
  premultiplied alpha: clear alpha is `background-opacity`, base solids
  scale, overlays stay 1.0; `PrintWindow` is opaque. `WinHTTP` needs
  `WINHTTP_OPTION_REDIRECT_POLICY_ALWAYS` for GitHub asset redirects;
  session/connect handles must outlive the request. `cargo build --release`
  builds libraries only; the window is `-p tking-app`.
### Dialogs

- `crates/dialog` paints frameless GDI windows in the palette with a modal
  loop; `WS_EX_DLGMODALFRAME` adds a 3 px white border — keep it plain.
  `ListDialog` always has a button row (empty becomes `Close`); Enter picks
  the default button, Esc the cancel one — `dialog.choose` uses
  `Cancel`/`Choose` so Enter and Esc differ.

### Panes, rendering, search

- A floating pane (ADR 0024) overlays its sibling: `SplitTree::rects` gives
  the sibling the whole area, the floating pane its split side, sorted last;
  `PaneView.overlay` fills it opaquely with a 1 px separator; `pane_at`/
  `scrollbar_hit` iterate in reverse.
- ConPTY keeps its own screen buffer: `spawn_surface` sets
  `Session::set_resize_pull_scrollback(false)` so growing appends blank rows.
- `HashMap<PaneId, Surface>`: build frames from `iter_mut()` filtered by
  visible rects. Keys, wheel and selection go to the focused pane; a press
  focuses the pane under the pointer first. `close_surface` closes pane, tab,
  window; a live child asks via the close dialog, an exited one keeps its
  pane `(exited)`.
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
  trimmed and the rest asks `dialog::confirm_paste`. No stderr: failures go
  to dialogs.
- `Ui::find_bar_layout` is the geometry source and `FindBarLayout::hit` the
  hit-test; the bar is an overlay and never resizes the grid.
- Suggestions: counts/recent per context (`%APPDATA%\tking\suggestions`);
  popup up to 8, Ctrl+↑/↓ wrap, Tab replaces input, Esc dismisses per
  pane/query, Enter and plain ↑/↓ pass to the shell. `input_text` reads from
  the captured prompt start.

### Input and vt

- `KeyInput.unshifted` must come from `key_without_modifiers()`; without it
  the Kitty encoder drops a modified key with no text (Ctrl+D).
- Numpad Enter is `KeyCode::Enter` (`input::numpad_code`) as
  `\x1b[57414u` (`kpenter`): opencode then inserts a newline. Plain Enter
  stays `\r` in every mode.
- Empty cells have no text; a wide character's trailing cell is empty, so
  style runs break there. A selection highlight must swap **resolved**
  colors (`StyleColor` values both `None` swap to nothing).
- `ghostty_tracked_grid_ref_snapshot(ref, out)` takes no terminal; a drag
  anchor must be tracked. IME is wired but no real CJK IME was tested.

### Config and themes

- Line order matters: `theme = X` replaces the theme at its line; later
  color lines live in `ThemeOverrides`. `build.rs` generates the catalog
  from `crates/core/themes/*.conf`; user themes in
  `%APPDATA%\tking\themes` win. Every `about_to_wait` branch schedules
  `config_check_at`, stamp updated before a reload. A `global:` keybind may
  only name `toggle_quick_terminal`.

### Build and dependencies

- **`windows` stays 0.58**, `windows-sys` 0.60.x: 0.61+ needs
  `windows-link`/`dlltool` (missing here); wgpu is out (no D3D11 backend,
  DX12 needs 0.62, ADR 0008). `Session` is `!Send`: UI thread only; a PTY
  reader thread forwards bytes via `EventLoopProxy`. Release builds need
  `ghostty-vt.dll` next to `tking.exe`; `tking.exe` is a console-subsystem
  CLI, `tking-gui.exe` window-subsystem.

### Shell integration

- PowerShell 5.1 clears the screen (`ESC[2J`) on its first prompt after the
  marks and libghostty-vt drops that row; prompt rows live in
  `Session::prompt_rows`. Do not send `133;A` (fresh line; marks arrive
  before PSReadLine's newline). `tking.ps1` sends `9;9`, `133;B/C/D`; the
  prompt row updates when the prompt is drawn.
- `Restricted` refuses `.ps1` in `%APPDATA%` (`-EncodedCommand` is base64
  UTF-16LE). PowerShell/cmd title the window with their exe path at
  startup; `tab_title` ignores that. A prompt row starting with a blank cell
  is skipped when painting bars.

### Extensions and the bridge

- Extensions live in `%APPDATA%\tking\extensions\<id>`, staging in
  `%LOCALAPPDATA%\tking\extensions\tmp`; catalog fetched only on
  manager/list/install; the 1 s poll and `focused(true)` rescan installs.
- Bridge: per-surface pipe `\\.\pipe\tking-ext-<pid>-<n>`, env
  `TKING_BRIDGE` + `TKING_BRIDGE_TOKEN`; first request `hello {token, api}`;
  other methods check `known_method` + `allows`. `workspace.close` closes
  only panes opened via `workspace.open` (restored: `linked: None`).
  `dialog.choose` is additive api 1 under `dialogs`.
- Windows named pipes serialize I/O per file object: read and write on one
  thread or deadlock. Closing a bridge pipe from the UI thread hung the
  window (`CloseHandle` waits on the reader's `ReadFile`): `Pipe::close` sets
  the flag and calls `CancelIoEx`; the handle closes in `Pipe::drop`.
- WinHTTP `WinHttpReadData` blocks until its buffer fills or the response
  ends: 512 gives ~0.3 s batches. Decode UTF-8 per SSE line; shell output
  whole (UTF-8, else OEM CP — `cmd` prints CP866).
- Extension env: `vars_os()` on Windows yields hidden per-drive entries
  (`=C:`, `=::`, `=ExitCode`); `environment_block` rejects keys with `=`,
  so `merge_env` drops them (extension spawn failed silently).
- Agent persistent shell: `cmd /Q /D /V:ON /K "chcp 866>nul & prompt
  __TK_PROMPT__"` with `CREATE_NO_WINDOW`; write commands in CP866 (CP 65001
  pipe input turns every byte into U+FFFD), wait for the first prompt; output
  decodes as UTF-8 else CP866. `cargo clippy` in CI (rust 1.100) is newer
  than local: run the pushed check before tagging.
- Esc/Ctrl+C latch in `cancel`; shell kills use `taskkill /F /T` or
  grandchildren hold pipes and reader joins hang. crossterm on Windows
  sends Press+Release; ignore `KeyEventKind::Release`. `ctrl+shift+a` opens
  the agent.

### Agent

- QA the installed `tking-gui` as a copy with the mutex renamed
  (`Local\boeing240-tking` → `…tkinG`), else the new process only activates
  the user's window.
- Type with `WM_KEYDOWN(VK_PACKET)`+`WM_CHAR`; drive a dialog through its own
  `TkingListDialogWindow`/`TkingDialogWindow` handle (`-Hwnd` on `post.ps1`).
  Enter with the completion popup open accepts the completion, not sends; Esc
  closes the popup first. A 15 s notify showed only as the extra `tking` tray
  icon.
- Open: A-QA3 timed-out shell shown as `✓ exit -1`. `clear_live` clears
  by `drawn_layout` (never recompute from current state); Enter sends, Tab
  accepts completion; phase footer keeps `bg N` before the status
  (`is_bg_badge`).
- `post.ps1 -Text` (15 ms/char) drops pane chars: type char-by-char
  with sleeps (or short `.\a.exe`), Enter separately.

### Process and verification

- `cargo fmt --check && … ; echo DONE` hides failures; run checks separately.
  Local `cargo test -p tking-app` needs `TKING_SHELL_INTEGRATION=` unset
  (this agent's shell runs inside tking).
- No foreground window here (`SendInput` fails with error 5): post `WM_*`
  messages; capture with `PrintWindow(hwnd, hdc, 2)`.
- CI (GNU host + MinGW) cannot run locally: first run is a push. Assets are
  immutable per tag: a changed build needs a new version and tag; check the
  run before tagging. The repo is public: `releases/latest` and assets
  download anonymously; 404 means no release.
