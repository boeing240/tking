# Фиксы окна и агента (0.14.4)

Status: done, 2026-12-27. Три бага из отчёта пользователя 2026-12-27. Один
фикс — одна сессия: 1 → 2 → 3, затем отдельный релиз.

## 1. Окно сворачивается при перетаскивании — сделано 2026-12-27

- Симптом. При перетаскивании окна за шапку оно внезапно уменьшается
  (сжимается из левого верхнего угла) до маленького окна.
- Причина. `Window::drag_window` в winit 0.30.13 шлёт
  `WM_NCLBUTTONDOWN/HTCAPTION`; обработчик winit (`event_loop.rs:1219–1250`)
  в ответ постит фиктивный `WM_MOUSEMOVE` с `lparam = 0`, а `WM_MOUSEMOVE`
  превращает его в `CursorMoved(0,0)` и доставляет приложению после
  окончания modal move loop. `State::cursor_moved` (`app.rs:4030`) пишет
  `(0,0)` в `self.cursor`. Следующее нажатие без реального движения мыши
  проверяет `resize_direction(self.cursor)` раньше `header_hit`
  (`app.rs:4080`): `edge_at(0,0)` → `NorthWest`, вместо перетаскивания
  вызывается `drag_resize_window(NorthWest)`, и движение вправо/вниз
  сжимает окно; минимального размера у окна нет.
- Исправление. После `drag_window()` игнорировать ровно одно следующее
  `CursorMoved(0,0)` (флаг в `State`), реальные перемещения обрабатывать
  как раньше.
- Приёмка. Перетаскивание шапки, отпускание и повторное перетаскивание
  без движения мыши двигает окно, а не меняет его размер; курсор у краёв
  по-прежнему меняет размер.
- Проверка. Headless-тест: press по `HeaderHit::Drag` → `drag_window`;
  затем `cursor_moved(0,0)` (фиктивное событие winit) и повторный press →
  снова `drag_window`, ни одного `drag_resize_window`.
- Сделано: флаг `State::ignore_origin_cursor` в `drag_header`/`cursor_moved`
  (`app.rs`), тест `win_10_header_drag_ignores_the_dummy_origin_cursor_move`
  (`headless/win_drag.rs`), `TestWindow` записывает `drag_window`/
  `drag_resize_window`. `cargo test --workspace` — 369 passed, 2 ignored;
  fmt и clippy зелёные.

## 2. Агент занимает только часть экрана в полноэкранном терминале — сделано 2026-12-27

- Симптом. Если окно терминала развёрнуто (больше 80×24), открытый
  `ctrl+shift+a` агент рисует TUI только в части панели (80×24 в левом
  верхнем углу).
- Причина. `agent_manifest()` (`app.rs:4708–4727`) даёт bridge
  agent-mode только право `Workspace`; `context.pane` требует
  `TerminalRead` (`core/src/extension.rs:368`). `BridgeFrontend::new`
  (`tking-agent/src/frontend.rs:127`) получает отказ и откатывается к
  80×24. Вторая причина того же класса: `BridgeFrontend` не обновляет
  `cols/rows` при `agent.input {kind:"resize"}` (`frontend.rs:178–185`),
  поэтому `size()` остаётся старым и `Tui::resize()` после
  maximize/zoom ничего не перерисовывает.
- Исправление. tking: выдать `agent_manifest()` те же права, что у
  установленного манифеста агента (`terminal.read`, `terminal.input`,
  `workspace`, `dialogs`, `notify`). tking-agent: `BridgeFrontend`
  записывает `cols/rows` из `Input::Resize` до возврата в очередь, чтобы
  `size()` и `Tui::resize()` видели новый размер.
- Приёмка. Агент, открытый в maximized-окне, занимает всю панель;
  изменение размера окна/панели во время работы агента сразу
  перерисовывает TUI под новый размер.
- Проверка. tking: headless-тест, что bridge agent-mode отвечает на
  `context.pane` размером VT панели агента. tking-agent: unit-тест
  `frontend.size()` после `agent.input resize`. Живой `agent_tests` с
  maximized-окном — по возможности. Правка tking-agent входит в релиз
  0.11.2 и обновление `extensions/index.json` (отдельный шаг релиза).
- Сделано: `agent_manifest()` выдаёт все права установленного манифеста
  (`app.rs`); `BridgeFrontend::apply` пишет `cols/rows` из `Input::Resize`
  (`tking-agent/src/frontend.rs`). Тесты:
  `agent_bridge_context_pane_reports_the_pane_size`
  (`headless/agent_bridge.rs`, окно 1400×900 → `context.pane` отдаёт размер
  VT панели) и `the_frontend_reads_keys_paste_and_resize_from_the_inbox`
  (проверяет `size() == (120, 40)` после resize). `cargo test --workspace`:
  tking — 89 lib + остальные наборы, 2 ignored; tking-agent — 325 passed;
  fmt и clippy зелёные. Живую оконную приёмку не делали.

## 3. Ломается вертикальный скролл чата в агенте — сделано 2026-12-27

- Симптом. Колесо мыши / прокрутка в панели агента (agent-mode,
  `ctrl+shift+a`) не листает чат: история не прокручивается.
- Причина. `enter_agent_mode` (`app.rs:2666`) заливает в свежий VT
  агента `ESC[?1049h` (альтернативный экран). У альтернативного экрана
  нет scrollback, а ghostty при прокрутке области `DECSTBM` с
  `top = 0` и `bottom < rows-1` на альтернативном экране идёт по ветке
  `deleteLines` (`vendor/.../Terminal.zig:3455–3485`) — строки,
  ушедшие вверх из области транскрипта, теряются. `session.scroll`
  (колесо, PgUp, скроллбар) прокручивать нечего. По ADR 0029 шелл живёт
  в отдельном `hidden_shell`, поэтому альтернативный экран для VT агента
  больше не нужен.
- Исправление. Не заливать `ENTER_ALT_SCREEN` в VT агента (убрать
  константу и вызов); VT агента — обычный экран, строки транскрипта
  уходят в scrollback.
- Приёмка. В agent-mode колесо/скроллбар/PgUp прокручивают историю чата;
  выход из агента возвращает экран шелла как раньше.
- Проверка. Headless-тест: кадры агента с областью прокрутки и числом
  строк больше высоты панели дают непустой scrollback и `session.scroll`
  сдвигает viewport. Существующие тесты agent-mode (`ext06`, `agent_tests`)
  остаются зелёными.
- Примечание. В fullscreen-агенте (обычный процесс в PTY) транскрипт уже
  идёт в scrollback; если после фикса всплывёт отдельный дефект pager
  (`TranscriptView::rebuild` сохраняет сырой offset при resize и прыгает к
  совпадению поиска), чинить его отдельным пунктом в tking-agent.
- Сделано: `ENTER_ALT_SCREEN` и его `feed` убраны из `enter_agent_mode`
  (`app.rs`); VT агента — обычный экран. Тест
  `agent_mode_transcript_keeps_scrollback` (`headless/agent_bridge.rs`):
  кадр с областью прокрутки `DECSTBM` и строками больше высоты панели
  даёт scrollback, `scroll_focused(-3)` двигает viewport к самой старой
  строке. С временно возвращённым `?1049h` тест падает (`total == len`).
  `cargo test --workspace` — 371 passed, 0 failed, 2 ignored (tking-app
  lib 90); `cargo fmt --all --check` и `cargo clippy --workspace
  --all-targets -- -D warnings` зелёные. Оконную приёмку вживую не делали.

## Порядок

1 → 2 → 3 → релиз (tking patch `0.14.4`; при изменении tking-agent —
`0.11.2`, zip и `extensions/index.json`). Каждый пункт — отдельная
сессия с commit/push и обновлением `docs/state.md`/`docs/history.md`.

Релиз выполнен 2026-12-27: tking 0.14.4 (`a6da3db`, тег `v0.14.4`) и
tking-agent 0.11.2 (`a7841b7`, тег `v0.11.2`); `extensions/index.json`
указывает на 0.11.2. Детали прогонов и ассетов — `docs/history.md`.
