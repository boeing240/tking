# tking: agent fullscreen (1B) и agent-mode в панели (2A)

Date: 2026-12-19. Status: **done** (1B released 0.13.0; 2A 2.1–2.8 done, tking 0.14.0 / agent 0.11.0; 2.9 done, agent 0.11.1).
Repo: план для `tking` (`crates/core`, `crates/app`); компаньон —
`tking-agent/docs/plans/agent-mode.md` (команды протокола).
Источник: запрос «агент на весь экран, а не только в правой части
консоли» (1B) и «режим агента прямо в консоли» (2A).

Решения пользователя:
- bridge API поднимаем до **2** (старые `api: 1` расширения больше не
  подключаются).
- fullscreen — существующий механизм `Workspace::toggle_zoom()`
  (`layout.rs:871`, `visible_rects` при `zoomed` отдаёт один rect на всю
  area `layout.rs:926-937`) через `workspace.open { fullscreen: true }`.
- отрисовка в 2A — агент шлёт **готовый ANSI-поток** в VT панели; свой
  UI агент не дублирует.
- keybind `toggle_agent_mode` = `Ctrl+Shift+A` (не занят: заняты O/E/Z/X/F/
  G/P/Enter/Tab/стрелки/`,`/Q/C/V; quick terminal `Ctrl+\``, глобальный).
- 2A — **та же панель** и тот же шелл под агентом; новая панель не
  создаётся.

## Что уже есть

- Bridge: `crates/app/src/bridge.rs` — named pipe, line-delimited JSON,
  запрос `{id, method, params}` → ответ `{id, result|error}`; события
  tking → extension через `Bridge::send_event` (writer-thread, канал
  `events`); `serve` читает линии в цикле и ждёт ответа (`bridge.rs:435-490`).
- Методы: `hello`, `events.subscribe`, `context.pane`, `pane.type`,
  `pane.run`, `pane.keys`, `workspace.list/open/focus/close`,
  `dialog.*`, `notify` (`core/src/extension.rs:366-405`).
- `API_VERSION = 1` (`core/src/extension.rs:9`); `authenticate` требует
  точного равенства (`app/src/bridge.rs:313`).
- Extension-панель всегда floating (`app.rs:2455`, `:2884`; при restore
  `app.rs:709-714`) и рисуется overlay последней (`app.rs:3589-3594`).
- `workspace.open` создаёт новый split и возвращает `{pane, linked}`
  (`app.rs:2411-2470`).
- Ввод панели: `State::key` → `surface.session.key(...)` (`app.rs:1151`);
  paste — `paste_from_clipboard` (`:2976`), `ime_commit` (`:3478`);
  `Event::Resize`/`apply_layout` → `session.resize` (`app.rs:2922-2950`).
- VT панели: `Session::feed(bytes)` (`core/src/session.rs:338`),
  `write` — в PTY (`:317`).
- zoom: `Workspace::zoomed`/`toggle_zoom` (`core/src/layout.rs:704,871`),
  `Action::ToggleSplitZoom` = `Ctrl+Shift+Enter` (`config.rs:1631`),
  обработка `app.rs:1408`.
- Права: `Permission::{TerminalRead, TerminalInput, Workspace, Dialogs,
  Notify}` (`core/src/extension.rs:41`), `allows()` — явный список.
- Конфиг: `Action` enum `config.rs:41-72`, разбор имени `:1335`,
  биндинги по умолчанию `:1578+`.

## Часть 1B — агент на весь экран в tking (релиз tking 0.13.0)

**1.1 API 2 в bridge.** `core/src/extension.rs`: `API_VERSION = 2`.
`app/src/bridge.rs::authenticate` требует `api == 2`; обновить тесты
(authenticate, known_method/allows). В манифестах (`extensions/index.json`
в tking, `manifest.json` в tking-agent) `api: 2`.
*Проверка:* `cargo test -p tking-core -p tking-app`.

**1.2 `workspace.open { fullscreen: true }`.** В `bridge_workspace_open`
(`app.rs:2411`): при `fullscreen: true` — панель не floating
(`set_floating(pane, false)`), `focus_pane(pane)`, zoom:
`if !workspace.zoomed() { workspace.toggle_zoom(); }`, `apply_layout()`.
Ответ `{pane, linked, fullscreen}`. Инвариант: zoom не «протекает» на
другие вкладки — `zoomed` глобальный (`layout.rs:653`); проверить тестом
(zoom в tab 1 → `goto_tab(2)` → виден весь layout; `toggle_zoom` не
сбрасывает при `goto_tab` — если сбрасывает, добавить сброс в
`close_surface`/закрытие панели).
*Проверка:* тест `layout.rs`/`app.rs`: open fullscreen → `visible_rects`
= 1 rect = вся area; close → layout как до.

**1.3 `workspace.zoom { pane?, on }`.** Чтобы агент мог свернуть/развернуть
**свою** панель без пересоздания (`workspace.open` создаёт новую). В
`core/src/extension.rs`: `allows("workspace.zoom")` →
`Permission::Workspace`, `known_method`; `app.rs` — dispatch:
`bridge_workspace_zoom(pane, params)` → `bridge_target` (pane по
умолчанию — своя), `focus_pane`, `toggle_zoom()` если состояние
отличается от `on`, `apply_layout`. Возврат `{pane, zoomed}`.
*Проверка:* тест dispatch (fake Bridge в `bridge.rs` тестах + app-тест
через `Bridge::fake`).

**1.4 Агент просит fullscreen.** В `tking-agent` (компаньон, A1): `hello`
с `api: 2`; `Agent::request_fullscreen()` → `workspace.zoom { on: true }`
для уже открытой панели, иначе `workspace.open { fullscreen: true }`;
триггеры CLI `--fullscreen`, slash `/fullscreen`, env `TKING_FULLSCREEN=1`;
`manifest.json`/`extensions/index.json` → `api: 2`, `min_tking: 0.13.0`.
Тест bridge-запроса через `Bridge::fake`. *Проверка:* живой QA в tking.

**1.5 Релизы.** tking `0.13.0` (`v0.13.0`), tking-agent `0.10.0`
(`v0.10.0`), zip sha256, `extensions/index.json` (agent 0.10.0, api 2,
min_tking 0.13.0), CI.

## Часть 2A — agent-mode в той же панели (tking 0.14.0, agent 0.11.0)

Суть: активная панель остаётся той же панелью с тем же шеллом; вход в
agent-mode (`Ctrl+Shift+A`) переводит ввод/экран на агента. Агент —
отдельный процесс `agent.exe`, запущенный как extension-child без PTY,
общение по pipe; его ANSI-кадры идут в VT-содержимое той же панели.
Шелл живёт, его экран сохраняется в alt-screen VT и возвращается при выходе.

**2.1 Двусторонний push в bridge.** Сейчас `serve` (`bridge.rs:435-490`)
обрабатывает только запросы. Добавить команды от extension: строка
`{"command": "...", "params": {...}}` (без `id`) → `on_command` →
`UserEvent::BridgeCommand { pane, command }` на UI-thread. Команды:
`agent.input`, `agent.frame`, `agent.exit` (см. протокол в
tking-agent/docs/plans/agent-mode.md). Авторизация: только
аутентифицированный bridge панели.
*Проверка:* unit-тест `parse_command`; тест доставки до UI-thread.

**2.2 Состояние agent-mode панели.** `App`/`State`: `agent_panes:
HashMap<PaneId, AgentPane>` где `AgentPane { bridge_pane: PaneId,
running: bool }`. Вход (`Action::ToggleAgentMode`): если в focused панели
нет extension-поверхности — спавнить `agent.exe --agent-mode` как child
этой панели **без PTY** (окружение как `extension_command`: `TKING_BRIDGE`/
`TKING_BRIDGE_TOKEN`/`TKING_PANE`, stdout/stderr → null), bridge повесить
на этот же `PaneId`; в VT панели послать `ESC[?1049h` (alt-screen) → экран
шелла сохраняется. Если панель — extension-поверхность, переводим её же
(без нового процесса). `Action::ToggleAgentMode` в `config.rs` (parse,
строковое имя `toggle_agent_mode`, bind `ctrl|shift, A`).
*Проверка:* тест `Session::feed("\x1b[?1049h")` → экран пуст,
`feed("\x1b[?1049l")` → прежние строки; fallback — сохранять
`session.text()` в `App`, если alt-screen не поддержан VT.

**2.3 Ввод в agent-mode.** В `State::key` (`app.rs:1151`): если focused
pane в agent-mode — вместо `session.key(...)` слать `agent.input {kind:
"key", key: serialize(input::key_input(&event, self.mods))}`; `paste` →
`agent.input {kind:"paste", text}`; `apply_layout`/resize →
`agent.input {kind:"resize", cols, rows}`. Keybind `toggle_agent_mode`
проверяется до маршрутизации (как `find_bar_key`/`binding_for`).
*Проверка:* unit-тесты: PTY шелла байт не получает, push уходит.

**2.4 Отрисовка кадров.** Команда `agent.frame { ansi }` →
`session.feed(ansi.as_bytes())` + `refresh()`. Кадры — те же ANSI-строки,
что `tui::draw_live`/`print_*` пишут в stdout. Скролл колеса/PageUp в
agent-mode: `scroll_pane` оставить VT-нативным (`session.scroll`).
*Проверка:* тест: `agent.frame` с ANSI → строки в `session.text()`.

**2.5 Режим `--agent-mode` в `agent.exe`** (компаньон, A2) — done.
`Frontend` trait: crossterm-реал и bridge-реал (`agent.frame`/`agent.input`).
*Проверка:* agent unit-тесты с fake Bridge; живой QA.

Сделано (2026-12-19): компаньон — в `tking-agent` (ветка/рабочая копия,
релиз 0.11.0 — 2.8), см. `tking-agent/docs/plans/agent-mode.md` A2.
В tking по ходу живого QA починены две вещи в bridge:
- `crates/app/src/bridge.rs::serve` — один I/O-поток на pipe: события/команды
  пишутся через `events.try_recv()`, чтение — только когда
  `PeekNamedPipe` показывает данные (2 мс пауза). Раньше writer-поток и
  reader-поток делили один синхронный handle: `WriteFile` при висящем
  `ReadFile` падал с `ERROR_PIPE_CLOSING` (error 232) — ввод панели не
  доходил до живого агента.
- `UserEvent::BridgeClosed` снимает bridge только если `Bridge::is_closed()`:
  старое уведомление от заменённого bridge (toggle off→on) убивало новый.
- `crates/app/src/app.rs::agent_tests`: два игнор-теста слиты в один
  `agent_mode_lifecycle_on_a_real_window` (winit — один `EventLoop` на
  процесс): ручной сценарий + живой `agent.exe --agent-mode` из
  QA-профиля (`%TEMP%\tking-agent-qa`): кадр `mode: exec` в VT, `/exit`+
  Enter → `agent.exit`, шелл вернулся. 3/3 прохода (`live_x3.ps1`).
*Проверка:* `cargo test -p tking-core -p tking-app --lib` 59+157 ok,
fmt/clippy зелёные; живой QA — тест выше.

**2.6 Выход из режима.** Повторный `Ctrl+Shift+A` или `agent.exit` от
агента: убить child, `feed("\x1b[?1049l\x1b[?25h")`, вернуть ввод шеллу.
Закрытие панели/таба → `Bridge::close`, агент умирает по pipe.
*Проверка:* живой QA (шелл не тронут, его экран на месте).

Сделано (2026-12-19): выход — `leave_agent_mode`/`end_agent_mode`: kill+wait
child, `Bridge::close`, `feed(LEAVE_ALT_SCREEN)`, ввод снова идёт в шелл;
`toggle_agent_mode` и `agent.exit` ведут туда же, `close_surface_handle` —
в `end_agent_mode`. Шелл больше не убивается при входе: он живёт за
alt-screen, его вывод в VT отбрасывается (`UserEvent::Output` при
`agent_panes`), на выходе `ESC[?1049l` возвращает его экран и ввод (раньше
`leave_agent_mode` звал `spawn_surface`, который создавал новый `Session`
и терял экран; новый шелл — только если старый успел выйти). Закрыт
разрыв: агент умер без `agent.exit` (краш, kill, pipe пропал) —
`UserEvent::BridgeClosed` снимает закрытый bridge и вызывает
`leave_agent_mode` для панели в agent-mode (раньше экран замирал, ввод
терялся); устаревшее уведомление от заменённого bridge по-прежнему
игнорируется (`Bridge::is_closed()`). `agent_tests::hand_driven`
проверяет, что «shell marker» на экране шелла до входа возвращается
после выхода, `BridgeClosed` (краш), stale-уведомление и
`close_surface_handle` в agent-mode; живой тест — фазы 3–4: повторный
`Ctrl+Shift+A` с живым `agent.exe` → агент убит, bridge закрыт, шелл и
его экран вернулись.

**2.7 Протокол + README.** `docs/plans/agent-mode.md` в tking-agent —
команды/схема; README обоих репозиториев; ADR 0027 (API 2 + agent-mode)
в tking. — done.

Сделано (2026-12-19): `tking-agent/docs/plans/agent-mode.md` — раздел
«Протокол agent-mode»: транспорт (named pipe, JSON-строки), `hello {token,
api: 2}`, методы bridge, таблица команд с направлениями, схема
`agent.input` (Ghostty-коды/моды/действия, `wire_code`), закрытие pipe с
обеих сторон; A2-блок обновлён под итоговый `Frontend`. README tking:
`ctrl+shift+a` в таблице клавиш и абзац про agent-mode в «Agent
extension»; README tking-agent: ссылка на протокол. ADR
`docs/decisions/0027-bridge-api-2-agent-mode.md` (API 2, push-команды,
состояние/вход/выход agent-mode, один I/O-поток на pipe, следствия).

**2.8 Релизы.** tking `0.14.0` (`v0.14.0`), tking-agent `0.11.0`
(`v0.11.0`), `extensions/index.json` (agent 0.11.0, api 2, min_tking 0.14.0).
— done (2026-12-19): ассеты обоих релизов опубликованы, sha256 сверены.

**2.9 Сабагент-ревьюер не падает по `max_steps` (вне 2A, `tking-agent`).**
В сессии 1.1 `task`/`task_send` без явного `max_steps` останавливался на
дефолтном лимите (10 шагов) без ответа, и ревью пришлось делать вручную.
В конфиге категорий (`tking-agent`: `categories` — `max_steps`, 0 — ошибка,
>32 — clamp к 32) поднять дефолт ревью-категории (`code-review`/`review`)
до 32 или передавать `max_steps: 32` в вызове `task` для ревью; при
исчерпании лимита ревьюер должен вернуть частичный отчёт (что успел
прочитать), а не пустой ответ. Тест: fake-провайдер/скрипт с N шагами —
вызов с `max_steps` 10 не даёт пустой ответ.
*Проверка:* `cargo test` в `tking-agent` + запуск ревью-сабагента через
`task` (без `max_steps`) на тестовом diff → ответ с findings/«no findings».

Сделано (2026-12-19): в `tking-agent` `src/subagent.rs::partial_report` —
при исчерпании `max_steps` модель получает запрос без инструментов на
частичный отчёт (стримится с префиксом `[subagent reached the N-step
limit; partial report]`); при ошибке/пустом ответе — fallback на последнюю
заметку прогресса или последние вызовы инструментов (до 8); отмена —
`Err("cancelled")`; фоновый агент стримит отчёт через `progress`.
`src/agent/task.rs::is_review_category` — категория с частью
`review`/`reviewer` в имени (`review`, `code-review`, `code-reviewer`,
`reviewer`) без явного `max_steps` получает дефолт 32; явный аргумент
`task`/категории главнее. `prompt.rs`/`specs.rs`/README — guidance
`max_steps: 32` для ревью и частичный отчёт. Тесты:
`cargo test --workspace` 325 + 2 (partial report на max_steps 10, fallback,
отмена в partial-запросе, фон, дефолт ревью-категории, end-to-end `task`
без `max_steps` на локальном SSE-сервере); ревью `omo-native-code-reviewer`
— APPROVE, findings нет (`.omo/evidence/agent-mode-2.9-code-review.md`).
Релиз `v0.11.1` (коммит `d7ad19c`): `agent-0.11.1.zip` sha256
`4cec0c61851c68ecbd65edb270d0ed70adead8ec1d09138276726d637dfdfe40`,
`extensions/index.json` → 0.11.1.

## Порядок

1B: 1.1 → 1.2 → 1.3 → 1.4 → 1.5.
2A: 2.1 → 2.2 → 2.3 → 2.4 → 2.5 → 2.6 → 2.7 → 2.8.
2.9 (сабагент-ревьюер) — вне 2A, в `tking-agent`; можно делать в любой
момент, не зависит от 2A.

Каждый пункт — отдельная атомарная сессия (AGENTS.md: одна сессия — один
пункт, затем commit/push; next item — из `docs/state.md`).

## Риски

- alt-screen в libghostty-vt через `Session::feed`: подтвердить
  сохранение/восстановление; fallback — сохранять `session.text()` в `App`.
- `workspace.zoom` и `zoomed` глобальный: проверить, что zoom не задевает
  другие вкладки.
- Процесс-менеджмент 2A: падение `agent.exe` → `BridgeClosed` → выход из
  agent-mode.
- Старые extension-поверхности `api: 1` перестанут подключаться — это
  сознательно (в индексе только agent).
- Сабагент-ревьюер упирается в `max_steps` и возвращает пустой ответ —
  пункт 2.9 (дефолт ревью-категории 32, частичный отчёт при лимите).

## Out of scope

- fullscreen в обычном терминале (1A, `ESC[?1049h` в собственном TUI
  агента) — отдельный пункт, не в этом плане.
- Остальные остатки 0.8 (monitor, observability, LSP code_actions, web_search).
