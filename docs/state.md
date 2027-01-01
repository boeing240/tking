# State

> 2027-01-01. Evidence: `docs/history.md`. Budget: 10 KB.

## Goal

[M21 — Glass UI](plans/glass-ui.md) → 0.15.0. Согласованы G1–G11.

## Now

- 2027-01-01: шапка выровнена под макет `02-glass.png`
  ([история](history.md#m21--шапка-под-макет-02-glass-2027-01-01)),
  выпущено 0.15.1 (`v0.15.1` на `cfa0204`); 200% недоступно; следующий
  милстоун не выбран.
- [Планы](plans/README.md); агент — `tking-agent/docs/plans`.
- Не коммитить: `tking-agent/docs_alias/`, `tking/.tmp-agent/`, `tking/.omo/`.

## Pitfalls

### Window and desktop

- Шапка — по макету `.omo/design-preview/02-glass.png` (2× окна
  1008×488): заголовок 15, поле 16, крестик 8/12, глифы 10, неактивный
  0.85; узкие вкладки — отступ крестика `width / 8`.
- `Motion`/`Fade`: 120 мс, кадр 16 мс через `about_to_wait`, в покое
  без дедлайна. Hit-test мгновенный; плавающая панель скрывает полосу
  без фейда, `animations = false` — скачок.
- Frameless: resize 5 px, тень DWM — `DwmExtendFrameIntoClientArea` 1 px.
  ADR 0031: только системный backdrop, без GDI redirection bitmap.
  Ложный `CursorMoved(0,0)` после `drag_window()` → `ignore_origin_cursor`.
  Quick window: `Window::set_visible`, не `ShowWindow` (winit кэширует
  `VISIBLE`). Сохранение состояния только при чистом выходе (`WM_CLOSE`).

### Panes, rendering, search

- Floating pane (ADR 0024): `SplitTree::rects` gives its sibling the whole
  area and sorts the split-side overlay last; `PaneView.overlay` fills it.
- ConPTY owns scrollback: `spawn_surface` calls
  `Session::set_resize_pull_scrollback(false)`; growth adds blank rows.
- `HashMap<PaneId, Surface>`: `iter_mut()` renders visible rects; input
  goes to focus. `close_surface`: pane/tab/window, prompt for live child,
  keep dead pane `(exited)`. `Reaper`: `pty.kill()`+`drop`, `agent.kill()`+
  `wait()`. `Surface.closed` → drain to EOF; `shutdown` → `reaper.drain()`.
  Glyph atlas overflow rebuilds frame to refresh UVs.
- `begin_overlay` layers find/scrollbar/suggestions over base solids and
  glyphs. `suggestion_popup_layout` avoids search/input; a hidden popup
  leaves keys to the shell. UI-thread `Search`: convert `GhosttySelection`
  to viewport immediately; no `search_set` under render borrow.
  Clipboard in `vt_write`: reply once, no re-entry. Cap untrusted OSC 8
  URLs; allow `http`/`https`/`mailto`.
- ANSI contrast ≥ 4.5:1 else selection fg/white/black. Search: tint, or
  selection + cursor box. Block glyph: `cursor-text`; stroke 2 logical px.

### Input and vt

- `KeyInput.unshifted` = `key_without_modifiers()`; без него Kitty
  encoder drops a modified key with no text (Ctrl+D). Shift, съеденный
  раскладкой ради текста (`,` RU Slash, `А`, `!`) → `KeyInput.consumed_mods`
  (`input.rs::consumed_mods`) → `ghostty_key_event_set_consumed_mods`,
  иначе `CSI u` вместо utf8. Numpad Enter — `KeyCode::Enter`
  (`input::numpad_code`) → `\x1b[57414u`; plain Enter — `\r`. Empty cells
  have no text (style runs break). `ghostty_tracked_grid_ref_snapshot` takes
  no terminal; a drag anchor must be tracked. Выделение: библиотека
  трекает ячейки (скролл, resize), но не перерисовку; `Session` фиксирует
  текст в `end_selection`/`select_word_at`/`select_line_at`; `Ctrl+C` без
  выделения — в программу.

### Config and themes

- `theme = X` replaces the theme at its line; later color lines live in
  `ThemeOverrides`. `build.rs` builds the catalog from
  `crates/core/themes/*.conf`; `%APPDATA%\tking\themes` wins for named themes.
  Omitted theme keys use Dracula.
  Один `window-padding-x/y` задаёт обе оси; два — независимо.
  `ConfigLoad.watched` (root + includes, read or not);
  `ConfigWatch.record` before error check keeps working config.
  `global:` keybind names only `toggle_quick_terminal`.

### Build and dependencies

- **`windows` stays 0.58**, `windows-sys` 0.60.x (0.61+ needs
  `windows-link`/`dlltool`; wgpu is out — ADR 0008). `Session` is `!Send`:
  UI thread only; PTY/bridge events carry window lifetime ID + `PaneId`. Release
  needs `ghostty-vt.dll` beside `tking.exe`; `tking.exe` is console CLI,
  `tking-gui.exe` window-subsystem.

### Shell integration

- PS 5.1 clears screen (`ESC[2J`) on first prompt after marks; row lost by
  libghostty-vt — rows in `Session::prompt_rows`. Don't send `133;A`;
  `tking.ps1` sends `9;9`, `133;B/C/D`. `Restricted` refuses `.ps1` in
  `%APPDATA%`. PS/cmd title with exe path ignored by `tab_title`.

### Extensions and the bridge

- Extensions in `%APPDATA%\tking\extensions\<id>`, staging
  `%LOCALAPPDATA%\tking\extensions\tmp`; catalog on manager/list/install.
- `agent_manifest()` must list the installed agent's permissions: without
  `terminal.read` `context.pane` fails and the agent TUI falls back to
  80×24. tking-agent `BridgeFrontend::apply` records `Input::Resize` in
  `cols/rows` so `size()`/`Tui::resize()` see the new size. VT агента —
  обычный экран (не `?1049h`): на alt-screen прокрутка `DECSTBM` теряет строки.
- Bridge: per-surface pipe `\\.\pipe\tking-ext-<pid>-<n>`, env `TKING_BRIDGE`
  + `TKING_BRIDGE_TOKEN`; `hello {token, api}`; `known_method` + `allows`;
  `workspace.zoom` (api 2) defaults to the calling pane; `workspace.open
  {fullscreen}` zooms. Push (без `id`): `on_command` только после ответа с
  объектным `result`; обратно: `Bridge::send_command`.
- agent-mode: `agent.input` (`agent_input::{key,paste,resize}_command`): key
  `{key, mods, text, action, unshifted}`; `State::route_key`,
  `ime_commit`/`paste_from_clipboard` → `paste`, `apply_layout` → `resize`;
  только при `agent_target` (Running). `AgentPane.status`: Starting до hello —
  ввод глотается; `about_to_wait` → `poll_agent_starts` (10 s) снимает
  режим. `agent.frame {ansi}` → `agent_frame` (feed в VT + refresh),
  `agent.exit` → `leave_agent_mode`. Отдельный VT рисует кадры; живой shell
  VT отвечает PTY в фоне (ADR 0029).
- Named pipes: один handle не переносит одновременные `ReadFile`/`WriteFile`
  (232). Обе стороны — один I/O-поток: `PeekNamedPipe` (2 мс) → `ReadFile`,
  запись между опросами (`events.try_recv`/`jobs.try_recv`). `Pipe::close` —
  флаг + `CancelIoEx`, `CloseHandle` в `drop`. `BridgeClosed` снимает bridge,
  если `Bridge::is_closed()`. `WinHttpReadData` блокирует до заполнения
  буфера: 512 → ~0.3 s батчи; SSE — UTF-8 per line.
- Scrollbar: `ui::frame::scrollbar_visible` — для отрисовки и мыши;
  скрытая полоса не берёт мышь, `apply_layout`/`cursor_moved` очищают drag.
  Покой — только ползунок (24%/40%); наведение — дорожка 8% и ползунок
  68%; `State::scrollbar_hover` обновляют `cursor_moved`, `apply_layout`,
  press/release.
- Extension env: drop hidden `=C:` keys in `merge_env`.
- Agent persistent shell: `cmd /Q /D /V:ON /K "chcp 866>nul"` +
  `CREATE_NO_WINDOW`; CP866 in, UTF-8 else CP866 out; `shell_input` →
  `status: idle|running|exited`; interrupt/kill kill-tree. CI clippy
  (rust 1.100) newer than local: check pushed CI before tagging.
- tking-agent TUI: ignore `KeyEventKind::Release`; `tui::ctrl_letter` maps
  ЙЦУКЕН to QWERTY (Ctrl+F=`Char('а')`); no `Event::Paste` on Windows:
  `tui::key_input` splits bursts, `collect_paste` merges 120 ms before the
  inline/>500/block `[paste #N]` rule; choosers ignore pasted Enter 120 ms.

### Process and verification

- Проверки отдельно. `cargo test --workspace` без `TKING_SHELL_INTEGRATION`
  (иначе нет `OSC 9;9`). VM-набор и `-- --ignored agent_tests::` — только
  на VM. Перед релизом — полный набор. Без foreground `SendInput` даёт 5;
  снимок — `PrintWindow(hwnd, hdc, 2)`.
- Headless-тесты (`app/headless.rs`): `State` с `TestWindow` и реальным
  ConPTY; `CommandSpec.env` заменяет окружение целиком; PS 5.1 читает
  `.ps1` без BOM как ANSI, `UTF8Encoding($false)` — без BOM. Фикстура:
  `Child`/`pane_has_line`/`process_alive`/`start_with_files`. ConPTY:
  `ClosePseudoConsole` и закрытие writer `Session` шлют `CTRL_CLOSE`; на
  24H2+ первый возвращается сразу, конец очистки — смерть процесса.
- CI GNU+MinGW после push, ассеты тега immutable, 404 = релиза нет.
- VM-набор (`tests/vm.rs`): `lock()` возвращает прежний буфер;
  `TKING_INSTANCE_NAME` изолирует мьютекс/канал; окно — по pid,
  `SendInput` только при foreground, ожидания — курсор окна и подсветка
  (`PrintWindow`), DIB — BGRA; нужен 100% масштаб (96 DPI).
- `-- --ignored agent_tests::` (один `EventLoop` на процесс). Без диалогов:
  `agent_spawn`/`agent_errors`/`confirm_close_answer`. `Bridge` хранит
  `Endpoint`, `agent_connect_timeout` сокращает hello. Live agent 0.11.1:
  `APPDATA=%TEMP%\tking-agent-qa`, лог `TKING_AGENT_DEBUG`, любой
  `TKING_AGENT_KEY_OPENAI`. `BlockingPty` ждёт сигнал в Drop до 5 s. Пустой
  workspace: `visible_rects` пуст, `apply_layout` выходит. `launch_error` →
  `State::new` Err.
