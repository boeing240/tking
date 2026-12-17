# State

> Current position; read at session start. Evidence: `docs/history.md`
> (by offset). Keep under 10 KB. Last updated: 2026-12-17

## Goal

Agent 0.7.2 released (`v0.7.2`); tking 0.12.0 (`v0.12.0`).

## Now

- Plan `agent-next.md` closed: 0.4.0–0.7.0 shipped (`v0.4.0`–`v0.7.0`);
  hotfix 0.7.1 (`v0.7.1`): BOM-tolerant `config.json`;
  hotfix 0.7.2 (`v0.7.2`): provider retries/idle watchdog and shell-pane
  resolution after restore.
- Plan `agent-0.8.md` (tking-agent) in progress: R1+R2 done (R2 in 0.8.0,
  unreleased: auto-compaction on context overflow with one turn retry,
  forced fallback, in-stream provider errors). Next: S1 session metadata
  (`title`/`pinned`, `/rename`, `/delete`).
- Live pitfalls: libghostty-vt GB9; no flag emoji glyph; ConPTY drops kitty
  APC/DCS pre-24H2, owns screen buffer; PowerShell omits `133;A`.

## Milestones

Through `0.12.0` (ADR 0026); agent `0.7.2` (`v0.7.2`).
ADRs 0004–0026, `ROADMAP.md`, `history.md`.

## Pitfalls

### Window and desktop

- Frameless winit window answers `HTCLIENT` everywhere: app owns drag,
  resize (5 px band), double-click maximize; DWM shadow needs
  `DwmExtendFrameIntoClientArea` 1 px. `Ui::header_layout`/`HeaderLayout::hit`
  are header geometry/hit-test.
- `winit` caches `VISIBLE`: toggle the quick window via
  `Window::set_visible`, not `ShowWindow`. State is written only on a clean
  exit; post `WM_CLOSE` in tests. Swap chain is DirectComposition
  premultiplied alpha: clear alpha is `background-opacity`, base solids
  scale, overlays stay 1.0; `PrintWindow` is opaque. `WinHTTP` needs
  `WINHTTP_OPTION_REDIRECT_POLICY_ALWAYS` for GitHub asset redirects;
  session/connect handles must outlive the request. `cargo build --release`
  builds libraries only; the window is `-p tking-app`.
### Dialogs

- `crates/dialog`: frameless GDI windows in the palette, modal loop;
  `WS_EX_DLGMODALFRAME` adds a 3 px white border — keep it plain.
  `ListDialog` has a button row (empty → `Close`); Enter = default, Esc =
  cancel (`dialog.choose` uses `Cancel`/`Choose`).

### Panes, rendering, search

- A floating pane (ADR 0024) overlays its sibling: `SplitTree::rects` gives
  the sibling the whole area, the floating pane its split side, sorted last;
  `PaneView.overlay` fills it opaquely with a 1 px separator; `pane_at`/
  `scrollbar_hit` iterate in reverse.
- ConPTY keeps its own screen buffer: `spawn_surface` sets
  `Session::set_resize_pull_scrollback(false)` so growing appends blank rows.
- `HashMap<PaneId, Surface>`: build frames from `iter_mut()` filtered by
  visible rects. Keys/wheel/selection go to the focused pane; press focuses it
  first. `close_surface` closes pane, tab, window; a live child asks the
  close dialog, an exited one keeps its pane `(exited)`.
- Glyph atlas is shared by panes and header: overflow clears and rebuilds
  the frame or UVs go stale; coordinates hold per generation.
- Scenes paint base solids, base glyphs, then overlays (`begin_overlay` for
  find bar/scrollbar). `Search` lives on the UI thread; convert a
  `GhosttySelection` from `SELECTED_MATCH`/`VIEWPORT_MATCHES` to viewport
  coordinates immediately; `search_set` must not run under a render borrow.
- Clipboard callbacks run inside `vt_write`: reply once, never call back
  into the terminal; `OpenClipboard` busy → `BUSY`. OSC 8 and URLs are
  untrusted: cap length, check `http`/`https`/`mailto`.
- Paste: `ghostty_terminal_paste` refuses `\n`/`\r`/`\x1b[201~` outside
  bracketed paste; PSReadLine 2.0.0 has none, so trailing whitespace is
  trimmed and the rest asks `dialog::confirm_paste`. Failures go to dialogs.
- `Ui::find_bar_layout` is geometry and `FindBarLayout::hit` hit-test; the
  bar is an overlay and never resizes the grid.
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
- Empty cells have no text; a wide char's trailing cell is empty, so style
  runs break there. Selection highlight must swap **resolved** colors
  (`StyleColor` both `None` swaps to nothing).
- `ghostty_tracked_grid_ref_snapshot(ref, out)` takes no terminal; a drag
  anchor must be tracked. IME is wired but no real CJK IME was tested.

### Config and themes

- Line order matters: `theme = X` replaces the theme at its line; later
  color lines live in `ThemeOverrides`. `build.rs` generates the catalog
  from `crates/core/themes/*.conf`; `%APPDATA%\tking\themes` wins. Every
  `about_to_wait` branch schedules `config_check_at`, stamp updated before
  reload. A `global:` keybind may only name `toggle_quick_terminal`.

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
  before PSReadLine's newline). `tking.ps1` sends `9;9`, `133;B/C/D`.
- `Restricted` refuses `.ps1` in `%APPDATA%` (`-EncodedCommand` is base64
  UTF-16LE). PowerShell/cmd title the window with their exe path at
  startup; `tab_title` ignores that. A prompt row starting with a blank cell
  is skipped when painting bars.

### Extensions and the bridge

- Extensions live in `%APPDATA%\tking\extensions\<id>`, staging in
  `%LOCALAPPDATA%\tking\extensions\tmp`; catalog fetched only on
  manager/list/install.
- Bridge: per-surface pipe `\\.\pipe\tking-ext-<pid>-<n>`, env
  `TKING_BRIDGE` + `TKING_BRIDGE_TOKEN`; first request `hello {token, api}`;
  other methods check `known_method` + `allows`. `workspace.close` closes
  only panes opened via `workspace.open` (restored: `linked: None`).
  `dialog.choose` is additive api 1 under `dialogs`.
- Windows named pipes serialize I/O per file object: read and write on one
  thread or deadlock. Closing a bridge pipe from the UI thread hung the
  window (`CloseHandle` waits on the reader's `ReadFile`): `Pipe::close` sets
  the flag, calls `CancelIoEx`, closes in `Pipe::drop`.
- WinHTTP `WinHttpReadData` blocks until its buffer fills or the response
  ends: 512 gives ~0.3 s batches. Decode UTF-8 per SSE line; shell output
  whole (UTF-8, else OEM CP — `cmd` prints CP866).
- Extension env: `vars_os()` yields hidden per-drive entries (`=C:`, `=::`,
  `=ExitCode`); `environment_block` rejects keys with `=`, so `merge_env`
  drops them (extension spawn failed silently).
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

- QA runs `tking-gui` as a copy with mutex renamed
  (`Local\boeing240-tking` → `…tkinG`), else it activates the user's window.
- Type with `WM_KEYDOWN(VK_PACKET)`+`WM_CHAR`; drive a dialog through its own
  `TkingListDialogWindow`/`TkingDialogWindow` handle (`-Hwnd` on `post.ps1`).
  Enter with the completion popup open accepts it, not sends; Esc closes the
  popup first. A 15 s notify showed only as the extra `tking` tray icon.
- `clear_live` clears by `drawn_layout`; Enter sends, Tab accepts
  completion; phase footer keeps `bg N` before status (`is_bg_badge`); shell
  timeout is `Err` `timed out after N ms`, drawn `✗ timed out … · time`.
- Hooks: `cmd /S /C` via `raw_arg`; `tools::decode_output`, `kill_tree`.
  Commands: `commands\<name>.md` → `/name args`, `$ARGUMENTS`, names
  `[a-z0-9_-]`.
- Todo: legacy `done: true` → `Done`; `phases`/`items` replace, `updates`
  patches by text; badge `todo done/total: phase · current`; not persisted.
- Profiles: `default_provider` may name profile or provider (profile wins);
  `/model` saves it; compaction `compact_profile` → `smol` → current; task
  `profile` xor `provider`.
- Plan chooser: `Accept`/`Edit`/`Cancel`; Edit sets `Tui::input_hint`;
  Cancel/Esc keeps plan mode. Resume: exact id loads directly
  (`Session::exists`); query searches normalized text/id; `/fork` copies
  messages (`valid_id` guards open).
- `webfetch`: WinHTTP redirects off, manual 5-hop loop re-checks each URL
  (DNS resolved, local/private IPs refused unless `allow_local`); permission
  `web`; HTML→markdown-lite in `src/web.rs`.
- MCP/LSP: `mcp_list_resources`/`mcp_read_resource` (16k cap; blob → size;
  transport errors restart the server once, re-list tools, retry);
  `lsp_definition`/`lsp_references`/`lsp_hover` take 1-based
  `{path,line,character}`, print `path:line:col: snippet`; `mcp`/`lsp`
  permission keys apply; read-only, hidden from subagents.

### Process and verification

- `cargo fmt --check && … ; echo DONE` hides failures; run checks separately.
  `cargo test -p tking-app` needs `TKING_SHELL_INTEGRATION=` unset (this
  shell runs inside tking).
- No foreground window here (`SendInput` fails with error 5): post `WM_*`
  messages; capture with `PrintWindow(hwnd, hdc, 2)`.
- CI (GNU+MinGW) can't run locally: first run is a push. Assets immutable per
  tag (changed build → new tag). Public repo: anonymous downloads; 404 = no
  release.
