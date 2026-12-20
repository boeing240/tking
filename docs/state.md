# State

> Current position; evidence `docs/history.md`. Keep under 10 KB.
> Last updated: 2026-12-20 (ревью 0.14.0)

## Goal

Стабилизация tking 0.14.0. ADRs 0004–0027, `ROADMAP.md`.

## Now

- `docs/plans/agent-mode.md`: **1.1–1.5, 2.1–2.9 done** (tking `v0.14.0`,
  agent `v0.11.0`/`v0.11.1`, каталог 0.11.1).
- `docs/plans/review-0.14.md`: п. 1–4 done (скрытый ввод, паника первой
  панели, агент до подключения, автоперезагрузка). Далее п. 5 (полоса
  прокрутки).
- Не коммитить: `tking-agent/docs_alias/`, `tking/.tmp-agent/`,
  `tking/.omo/`.

## Pitfalls

### Window and desktop

- Frameless winit window answers `HTCLIENT` everywhere: app owns drag,
  resize (5 px band), double-click maximize; DWM shadow needs
  `DwmExtendFrameIntoClientArea` 1 px. `winit` caches `VISIBLE`: toggle the
  quick window via `Window::set_visible`, not `ShowWindow`. State is written
  only on clean exit; post `WM_CLOSE` in tests. `cargo build --release`
  builds only libraries; the window is `-p tking-app`.

### Panes, rendering, search

- Floating pane (ADR 0024): `SplitTree::rects` gives the sibling the whole
  area, the floating pane its split side, sorted last; `PaneView.overlay`
  fills it opaquely; `pane_at`/`scrollbar_hit` reverse.
- ConPTY keeps its own screen buffer: `spawn_surface` sets
  `Session::set_resize_pull_scrollback(false)` (growing appends blank rows).
- `HashMap<PaneId, Surface>`: frames from `iter_mut()` filtered by visible
  rects; keys/wheel/selection go to the focused pane.
  `close_surface` closes pane, tab, window; a live child asks the close
  dialog, an exited one keeps its pane `(exited)`. `Surface.pty` stays in
  agent mode (shell alive behind alt-screen, its `Output` dropped). Glyph
  atlas is shared: overflow clears and rebuilds the frame or UVs go stale.
- Scenes paint base solids, base glyphs, then overlays (`begin_overlay` for
  find bar/scrollbar). `Search` lives on the UI thread; convert
  `GhosttySelection` to viewport at once; `search_set` never under a render
  borrow. Clipboard callbacks run inside `vt_write`: reply once, never call
  back into the terminal. OSC 8/URLs untrusted: cap length, allow
  `http`/`https`/`mailto`.

### Input and vt

- `KeyInput.unshifted` = `key_without_modifiers()`; without it the Kitty
  encoder drops a modified key with no text (Ctrl+D). Numpad Enter is
  `KeyCode::Enter` (`input::numpad_code`) → `\x1b[57414u` (`kpenter`); plain
  Enter stays `\r`. Empty cells have no text, so style runs break there.
  Selection highlight swaps **resolved** colors (both `None` → nothing).
  `ghostty_tracked_grid_ref_snapshot` takes no terminal; a drag anchor must
  be tracked.

### Config and themes

- `theme = X` replaces the theme at its line; later color lines live in
  `ThemeOverrides`. `build.rs` generates the catalog from
  `crates/core/themes/*.conf`; `%APPDATA%\tking\themes` wins.
  Config watch: `ConfigLoad.watched` (root + includes, read or not);
  `ConfigWatch.record` before error check keeps working config.
  `global:` keybind names only `toggle_quick_terminal`.

### Build and dependencies

- **`windows` stays 0.58**, `windows-sys` 0.60.x (0.61+ needs
  `windows-link`/`dlltool`; wgpu is out — ADR 0008). `Session` is `!Send`:
  UI thread only; PTY reader forwards bytes via `EventLoopProxy`. Release
  needs `ghostty-vt.dll` beside `tking.exe`; `tking.exe` is console CLI,
  `tking-gui.exe` window-subsystem.

### Shell integration

- PowerShell 5.1 clears the screen (`ESC[2J`) on its first prompt after
  marks and libghostty-vt drops that row; rows live in `Session::prompt_rows`.
  Don't send `133;A`; `tking.ps1` sends `9;9`, `133;B/C/D`. `Restricted`
  refuses `.ps1` in `%APPDATA%` (`-EncodedCommand` is base64 UTF-16LE).
  PowerShell/cmd title the window with their exe path; `tab_title` ignores
  that; a prompt row starting with a blank cell is skipped when painting bars.

### Extensions and the bridge

- Extensions in `%APPDATA%\tking\extensions\<id>`, staging
  `%LOCALAPPDATA%\tking\extensions\tmp`; catalog on manager/list/install.
- Bridge: per-surface pipe `\\.\pipe\tking-ext-<pid>-<n>`, env `TKING_BRIDGE`
  + `TKING_BRIDGE_TOKEN`; `hello {token, api}`; `known_method` + `allows`;
  `workspace.zoom` (api 2) defaults to the calling pane; `workspace.open
  {fullscreen}` zooms. Push-команды (без `id`): `on_command` только после
  ответа с объектным `result`; обратно: `Bridge::send_command`.
- agent-mode: `agent.input` (`agent_input::{key,paste,resize}_command`): key
  — `{key: GhosttyKey as i32, mods, text, action 0/1/2, unshifted}`; маршрут
  `State::route_key`, `ime_commit`/`paste_from_clipboard` → `paste`,
  `apply_layout` → `resize`; только при `agent_target` (Running, после hello).
  `AgentPane.status`: Starting до hello — ввод глотается, `Output` отброшен;
  `about_to_wait` → `poll_agent_starts` (`try_wait` + дедлайн
  `AGENT_CONNECT_TIMEOUT` 10 s) снимает режим с ошибкой; hello в
  `handle_bridge` → Running. Обратно (`parse_command` →
  `handle_bridge_command`): `agent.frame {ansi}` → `agent_frame` (feed в VT +
  refresh, только при `agent_panes.contains_key`), `agent.exit {code?}` →
  `leave_agent_mode`. Alt-screen `ESC[?1049h`/`l` в `Session::feed`; вход не
  убивает shell-PTY (живёт за alt-screen, `Output` при `agent_panes`
  отбрасывается), запускает `agent.exe --agent-mode` без PTY;
  `BridgeClosed`/`agent.exit` возвращают экран и ввод шеллу.
- Named pipes: один синхронный handle не переносит одновременные `ReadFile`
  и `WriteFile` (`ERROR_PIPE_CLOSING`/232, ввод не доходит). Обе стороны —
  один I/O-поток: `PeekNamedPipe` (2 мс) → `ReadFile` только если данные
  есть, запись — между опросами (tking `serve` + `events.try_recv`,
  tking-agent `io_loop` + `jobs.try_recv`). `Pipe::close` — флаг +
  `CancelIoEx`, `CloseHandle` в `Pipe::drop`. `BridgeClosed` снимает bridge
  только если `Bridge::is_closed()` (старое уведомление не убивает новый).
  `WinHttpReadData` блокирует до заполнения буфера: 512 → ~0.3 s батчи;
  SSE decode UTF-8 per line; shell output whole (UTF-8, else OEM CP).
- Extension env: `vars_os()` has hidden per-drive entries (`=C:` etc.);
  `merge_env` drops `=` keys.
- Agent persistent shell: `cmd /Q /D /V:ON /K "chcp 866>nul"` +
  `CREATE_NO_WINDOW`; CP866 in, UTF-8 else CP866 out; `prompt
  __TK_P_<pid>_<seq>__& ...`, `reconcile()` consumes a finished token;
  `shell_input` → `status: idle|running|exited`; interrupt/kill kill-tree
  (Toolhelp32/`taskkill /F /T`). CI clippy (rust 1.100) newer than local:
  check pushed CI before tagging.
- Esc/Ctrl+C latch in `cancel`. crossterm sends Press+Release: ignore
  `KeyEventKind::Release`; `ctrl+shift+a` opens the agent; `tui::ctrl_letter`
  maps ЙЦУКЕН to QWERTY (Ctrl+F=`Char('а')`). No `Event::Paste` on Windows:
  `tui::key_input` splits bursts into paste segments; `collect_paste` merges
  120 ms before the inline/>500/block `[paste #N]` rule; choosers ignore
  pasted bursts/Enter for 120 ms.

### Agent

- Agent-mode live QA — игнор-тест `agent_tests` с QA-профилем
  `%TEMP%\tking-agent-qa` (`stage_qa.ps1`: `agent.exe`+manifest,
  `TKING_AGENT_DEBUG` пишет лог). Ручной QA: копия `tking-gui` с мьютексом
  `…tkinG`. Agent TUI: `Bun.spawn(agent.exe, { terminal })` (ConPTY) →
  `Session` + `resize()` → `line_cells()`.
- Pinned panel (overlay, input/phase row, model row) in DECSTBM
  `ESC[1;{h-B}r`, one `ESC[?2026h`…`l` diff frame, `ESC[2K` per changed row;
  overlay/modal shrink scrolls the region up; `resize()` clears and repaints
  the tail from `transcript_styled`; ConPTY keeps row wrap flags.
- `tui` split (`tui/{theme,keys,text,panel,transcript,modal,input}.rs`); one
  wrapping engine `CellLayout` in `text.rs`; `agent` split
  (`agent/{chat,compact,hooks,prompt,task,turn}.rs`). Enter sends, Tab accepts
  completion; phase row replaces the input during a turn, model row under it.
- Task categories (`categories`): preset `provider`/`profile` (xor),
  `max_steps` (0 error, >32 clamp), `skills` in the subagent prompt;
  explicit args win; review-named categories default 32. Subagent step
  limit → `partial_report` (no-tools wrap-up; fallback last_text/last_tools).
- Plan chooser `Accept`/`Edit`/`Cancel`; Edit sets `Tui::input_hint`; Cancel
  keeps plan mode. Resume: exact id (`Session::exists`); query matches
  normalized text/id; `/fork` copies messages. MCP/LSP: list calls follow
  `nextCursor`; `lsp_rename` (rollback on write failure); `mcp`/`lsp` ask;
  hidden from subagents.

### Process and verification

- `cargo fmt --check && … ; echo DONE` hides failures; run checks separately.
  `cargo test -p tking-app` needs `TKING_SHELL_INTEGRATION=` unset (this shell
  runs in tking). No foreground window (`SendInput` error 5): post `WM_*`
  messages; capture with `PrintWindow(hwnd, hdc, 2)`. Sizes via `powershell`.
- CI (GNU+MinGW) can't run locally: first run is a push. Assets immutable per
  tag. Public repo: anonymous; 404 = no release.
- Оконные тесты — `-- --ignored agent_tests::` (один `EventLoop` на
  процесс): `agent_spawn`/`agent_errors` вместо диалога; `Bridge` хранит
  `Endpoint`; `agent_connect_timeout` сокращает ожидание hello. Пустой
  workspace: `visible_rects` пуст, `apply_layout` выходит; `State.launch_error`
  → `State::new` Err.
