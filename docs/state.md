# State

> Current position; evidence: `docs/history.md`. Keep under 10 KB.
> Last updated: 2026-12-18 (plan 1.1)

## Goal

Agent 0.9.0 released (`v0.9.0`); tking 0.12.0 released.

## Now

- Plan `agent-0.8.md` closed: T1 in 0.7.3, pinned input in 0.8.0, T2
  (`3579b12`) and T3 (`f0cb789`) in 0.9.0 (`aa1f56a`, `v0.9.0`).
- Plan `module-split.md` closed: P3-18a/b/c (`6fe5191`), T2 M1 debt closed
  (`b98927e`, unreleased): `SubagentRequest`.
- `docs/plans/agent-mode.md` **approved**: 1B agent fullscreen (API 2,
  `workspace.open {fullscreen:true}` / `workspace.zoom`) → tking 0.13.0;
  2A agent-mode в той же панели (`Ctrl+Shift+A`, ANSI в VT, push в
  bridge) → tking 0.14.0; компаньон в `tking-agent`. **1.1 done**
  (`API_VERSION = 2`, тесты/пример/индекс обновлены). **1.2 done**
  (`workspace.open {fullscreen:true}` → зум-фокус, ответ `{pane,
  fullscreen}`, `close_surface` снимает зум при закрытии zoomed-панели,
  тест `closing_the_zoomed_pane_restores_the_layout`). **Next: 1.3.**
  Вне 2A добавлен пункт **2.9** (сабагент-ревьюер не падает по
  `max_steps`, `tking-agent`).

## Milestones

Through `0.12.0` (ADR 0026); agent `0.9.0` (`v0.9.0`). ADRs 0004–0026,
`ROADMAP.md`, `history.md`.

## Pitfalls

### Window and desktop

- Frameless winit window answers `HTCLIENT` everywhere: app owns drag,
  resize (5 px band), double-click maximize; DWM shadow needs
  `DwmExtendFrameIntoClientArea` 1 px. `Ui::header_layout`/`HeaderLayout::hit`
  are header geometry/hit-test. `winit` caches `VISIBLE`: toggle the quick
  window via `Window::set_visible`, not `ShowWindow`. State is written only on
  a clean exit; post `WM_CLOSE` in tests. Swap chain DirectComposition
  premultiplied alpha: clear alpha = `background-opacity`, base solids
  scale, overlays 1.0; `PrintWindow` opaque. `WinHTTP` needs
  `WINHTTP_OPTION_REDIRECT_POLICY_ALWAYS` for GitHub asset redirects;
  session/connect handles outlive the request. `cargo build --release`
  builds libraries only; the window is `-p tking-app`.

### Panes, rendering, search

- Floating pane (ADR 0024): `SplitTree::rects` gives the sibling the whole
  area, the floating pane its split side, sorted last; `PaneView.overlay`
  fills it opaquely with a 1 px separator; `pane_at`/`scrollbar_hit` reverse.
- ConPTY keeps its own screen buffer: `spawn_surface` sets
  `Session::set_resize_pull_scrollback(false)` so growing appends blank rows.
- `HashMap<PaneId, Surface>`: frames from `iter_mut()` filtered by visible
  rects. Keys/wheel/selection go to the focused pane; press focuses it
  first. `close_surface` closes pane, tab, window; a live child asks the
  close dialog, an exited one keeps its pane `(exited)`.
- Glyph atlas is shared by panes and header: overflow clears and rebuilds
  the frame or UVs go stale.
- Scenes paint base solids, base glyphs, then overlays (`begin_overlay` for
  find bar/scrollbar). `Search` lives on the UI thread; convert
  `GhosttySelection` from `SELECTED_MATCH`/`VIEWPORT_MATCHES` to viewport
  coordinates at once; `search_set` never under a render borrow.
- Clipboard callbacks run inside `vt_write`: reply once, never call back
  into the terminal; `OpenClipboard` busy → `BUSY`. OSC 8/URLs untrusted:
  cap length, allow `http`/`https`/`mailto`.
- Paste: `ghostty_terminal_paste` refuses `\n`/`\r`/`\x1b[201~` outside
  bracketed paste; PSReadLine 2.0.0 has none: trailing whitespace trimmed,
  rest asks `dialog::confirm_paste`; failures go to dialogs.
- `Ui::find_bar_layout` is geometry and `FindBarLayout::hit` hit-test; the
  bar is an overlay and never resizes the grid.
- Suggestions: per-context counts in `%APPDATA%\tking\suggestions`;
  popup 8, Ctrl+↑/↓ wrap, Tab replaces, Esc per pane/query, Enter/↑/↓ pass
  through.

### Input and vt

- `KeyInput.unshifted` = `key_without_modifiers()`; without it the Kitty
  encoder drops a modified key with no text (Ctrl+D). Numpad Enter is
  `KeyCode::Enter` (`input::numpad_code`) → `\x1b[57414u` (`kpenter`); plain
  Enter stays `\r`.
- Empty cells have no text; a wide char's trailing cell is empty, so style
  runs break there. Selection highlight swaps **resolved** colors (both
  `None` swaps to nothing).
- `ghostty_tracked_grid_ref_snapshot(ref, out)` takes no terminal; a drag
  anchor must be tracked.

### Config and themes

- Line order matters: `theme = X` replaces the theme at its line; later
  color lines live in `ThemeOverrides`. `build.rs` generates the catalog
  from `crates/core/themes/*.conf`; `%APPDATA%\tking\themes` wins. Every
  `about_to_wait` branch schedules `config_check_at`, stamp set before
  reload. A `global:` keybind names only `toggle_quick_terminal`.

### Build and dependencies

- **`windows` stays 0.58**, `windows-sys` 0.60.x: 0.61+ needs
  `windows-link`/`dlltool`; wgpu is out (no D3D11 backend, DX12 needs 0.62,
  ADR 0008). `Session` is `!Send`: UI thread only; PTY reader forwards bytes
  via `EventLoopProxy`. Release needs `ghostty-vt.dll` beside `tking.exe`;
  `tking.exe` is console CLI, `tking-gui.exe` window-subsystem.

### Shell integration

- PowerShell 5.1 clears the screen (`ESC[2J`) on its first prompt after
  marks and libghostty-vt drops that row; rows live in `Session::prompt_rows`.
  Don't send `133;A` (marks precede PSReadLine's newline); `tking.ps1` sends
  `9;9`, `133;B/C/D`.
- `Restricted` refuses `.ps1` in `%APPDATA%` (`-EncodedCommand` is base64
  UTF-16LE). PowerShell/cmd title the window with their exe path;
  `tab_title` ignores that. A prompt row starting with a blank cell is
  skipped when painting bars.

### Extensions and the bridge

- Extensions live in `%APPDATA%\tking\extensions\<id>`, staging in
  `%LOCALAPPDATA%\tking\extensions\tmp`; catalog fetched on
  manager/list/install.
- Bridge: per-surface pipe `\\.\pipe\tking-ext-<pid>-<n>`, env `TKING_BRIDGE`
  + `TKING_BRIDGE_TOKEN`; first request `hello {token, api}`; methods check
  `known_method` + `allows`. `workspace.close` closes panes opened via
  `workspace.open` (restored: `linked: None`); `dialog.choose` is additive
  api 1 under `dialogs`.
- Named pipes serialize I/O per file object: read/write on one thread or
  deadlock. `Pipe::close` sets the flag, calls `CancelIoEx`, closes in
  `Pipe::drop` (`CloseHandle` waits on the reader's `ReadFile`).
  `WinHttpReadData` blocks until its buffer fills or the response ends: 512
  gives ~0.3 s batches. Decode UTF-8 per SSE line; shell output whole (UTF-8,
  else OEM CP — `cmd` prints CP866).
- Extension env: `vars_os()` yields hidden per-drive entries (`=C:`, `=::`,
  `=ExitCode`); `environment_block` rejects `=` keys, so `merge_env` drops
  them (spawn failed silently).
- Agent persistent shell: `cmd /Q /D /V:ON /K "chcp 866>nul"` with
  `CREATE_NO_WINDOW`; CP866 in (CP 65001 pipe input gives U+FFFD), output
  UTF-8 else CP866. Each line sets `prompt __TK_P_<pid>_<seq>__& ...`;
  `reconcile()` consumes a finished command's token before input/signal.
  `shell_input` → `status: idle|running|exited`; `shell_signal interrupt`
  kills cmd's child tree (Toolhelp32) else kill-tree, `kill` kills tree;
  plain `shell` errors busy while an interactive command lives; 0x03 on a
  pipe drops cmd's next line. `cargo clippy` in CI (rust 1.100) is newer
  than local: run the pushed check before tagging.
- Esc/Ctrl+C latch in `cancel`; shell kills use `taskkill /F /T` or
  grandchildren hold pipes and reader joins hang. crossterm on Windows sends
  Press+Release: ignore `KeyEventKind::Release`; `ctrl+shift+a` opens the
  agent; Ctrl+letter carries the layout char (Russian: Ctrl+F=`Char('а')`),
  `tui::ctrl_letter` maps ЙЦУКЕН to QWERTY. No `Event::Paste` on Windows:
  `tui::key_input` splits a key burst into paste segments (`Enter+CONTROL`
  = pasted newline); `collect_paste` merges 120 ms before the
  inline/>500/block `[paste #N]` rule; choosers ignore pasted bursts/Enter
  for 120 ms.

### Agent

- QA: copy `tking-gui` with mutex renamed (`Local\boeing240-tking` →
  `…tkinG`), else it activates the user's window. Type with
  `WM_KEYDOWN(VK_PACKET)`+`WM_CHAR`; drive a dialog via its
  `TkingListDialogWindow`/`TkingDialogWindow` handle (`-Hwnd` on `post.ps1`).
  Enter with the completion popup open accepts it; Esc closes it first.
- Agent TUI live QA: `Bun.spawn(agent.exe, { terminal })` (ConPTY) → tking
  `Session` + `resize()` → `line_cells()`; write text and Enter separately
  (a burst becomes `[paste #N]`).
- Pinned panel (overlay, input/phase row, model row) in DECSTBM
  `ESC[1;{h-B}r`, one `ESC[?2026h`…`l` diff frame, `ESC[2K` per changed row;
  overlay/modal shrink scrolls the region up (cursor kept); `resize()` clears
  and repaints the tail from `transcript_styled`; `Event::Resize` handled
  inside a turn; ConPTY keeps row wrap flags.
- `tui` split (`tui/{theme,keys,text,panel,transcript,modal,input,tests}.rs`);
  one wrapping engine `CellLayout` in `text.rs`; `clamp_transcript_to_region`
  in `panel.rs` (pager restore skips it at top 0).
- `agent` split (`agent/{chat,compact,hooks,prompt,task,turn}.rs`);
  `pub(super)` only.
- Enter sends, Tab accepts completion; the phase row replaces the input while
  a turn runs and the model row stays under it; shell timeout `Err`
  `timed out after N ms`, drawn `✗ timed out … · time`.
- Task categories (`categories`): preset `provider`/`profile` (xor),
  `max_steps` (0 error, >32 clamp), `skills` in the subagent prompt;
  explicit args win; `preloaded` survives `set_root`.
- Plan chooser `Accept`/`Edit`/`Cancel`; Edit sets `Tui::input_hint`;
  Cancel/Esc keeps plan mode. Resume: exact id (`Session::exists`); query
  matches normalized text/id; `/fork` copies messages.
- MCP/LSP: list calls follow `nextCursor` (≤20 pages, 16k cap); prompt
  `arguments` strings only; `lsp_document_symbols`; `lsp_rename` (edits
  canonicalized/merged in root, rollback on write failure, server docs
  resynced); `mcp`/`lsp` permissions (`lsp_rename` ask, read-only allow);
  hidden from subagents.

### Process and verification

- `cargo fmt --check && … ; echo DONE` hides failures; run checks separately.
  `cargo test -p tking-app` needs `TKING_SHELL_INTEGRATION=` unset (this
  shell runs in tking). No foreground window (`SendInput` error 5): post
  `WM_*` messages; capture with `PrintWindow(hwnd, hdc, 2)`.
- CI (GNU+MinGW) can't run locally: first run is a push. Assets immutable per
  tag (changed build → new tag). Public repo: anonymous downloads; 404 = no
  release.
