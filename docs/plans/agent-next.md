# Agent — QA 0.2/0.3 и оставшийся бэклог (P1–P2)

Date: 2026-12-16. Status: proposed, awaiting approval.
Repos: `boeing240/tking-agent` (основной), `boeing240/tking` (интеграция и
каталог). Источник пунктов: `docs/plans/agent-capabilities.md` (P1 №6–10,
P2 №11–15) и незакрытый раздел Verification из `docs/plans/agent-0.2.md`.

## Goal

Довести агента от выпущенного 0.3.0 до полного покрытия бэклога:
сначала проверить 0.2/0.3 в реальном окне tking, затем закрыть P1
(планирование, сессии, интеграция с tking, субагенты v2) и P2 (web,
MCP/LSP глубже, профили моделей, хуки/команды, markdown/диффы в TUI).
Каждый релиз — отдельный minor по правилу тегов; фиксы — patch.

## Current state (2026-12-16)

- `tking-agent 0.3.0` (`v0.3.0`): план `agent-0.2.md` закрыт кодом —
  A1–A5 (инструкции, проектная память, компакция моделью, persistent
  shell, hot reload), B1–B6 (render, статус/фазы, ввод, completion,
  chooser/`ask_user`, сессии/todo/notify), C2 (`dialog.choose` клиент с
  inline fallback). 75 unit-тестов.
- `tking 0.12.0` (`v0.12.0`): мост `dialog.choose` (ADR 0026), каталог
  указывает на агента 0.3.0.
- Не сделано: реальное оконное QA 0.2/0.3; пункты P1 и P2 из
  `agent-capabilities.md`.

## Decisions

1. **QA — отдельная фаза перед кодом.** Сначала прогнать сценарии 0.2/0.3
   в реальном окне; найденные дефекты чинить отдельными patch-релизами и
   фиксировать в `docs/history.md` tking, не смешивая с новыми фичами.
2. **Порядок P1:** 0.4.0 — todo с фазами, plan-выбор `Accept / Edit /
   Cancel`, поиск и `/fork` сессий, интеграция с tking (`workspace.*`,
   `pane.type`); 0.5.0 — субагенты v2 (модель/шаги, фон,
   `task_output`/`task_send`/`task_cancel`, опциональный git worktree).
3. **Порядок P2:** 0.6.0 — `webfetch`, MCP resources/переподключение,
   LSP `definition`/`references`/`hover`; 0.7.0 — профили моделей,
   хуки, пользовательские команды, подсветка кода и diff-блоки в TUI.
4. **Всё аддитивно.** Старые `config.json`, сессии JSONL, схемы
   инструментов и мост tking продолжают работать; новые поля и
   инструменты опциональны. `min_tking` агента остаётся `0.11.0`, пока
   новые методы моста не станут обязательными (они не обязательны:
   везде fallback/сообщение об ошибке).
5. **Без новых crate-зависимостей**, где это возможно: WinHTTP уже есть в
   `provider.rs`, мост и MCP/LSP — свои реализации. Markdown/подсветка —
   в `render.rs`, без внешних парсеров.
6. **Worktree нужен:** в 0.5.0 `task isolate: true` создаёт git worktree;
   по умолчанию субагент работает в общей папке проекта, авто-merge нет —
   ветка остаётся для ручного merge после отчёта.
7. **`web_search` не делаем:** в 0.6.0 только `webfetch`; поиск —
   отдельным решением после выбора провайдера и ключа.
8. **Хуки только `pre_tool`/`post_tool`:** хуков на ход
   (`turn_start`/`turn_end`) в 0.7.0 нет.

## Changes

### Phase 0 — реальное окно: QA 0.2/0.3

Без нового кода, если не найдены дефекты. Фикстурный/scripted-провайдер
(или локальный endpoint) + собранный `tking-gui` и установленный агент
0.3.0. Проверить и записать evidence в `docs/history.md` tking:

- `AGENTS.md`/`CLAUDE.md` попадают в системный промпт;
- `/remember` пишет в проектную память, `memory scope` читает/пишет;
- компакция на маленьком `context_window`: summary в JSONL, хвост
  сохранён, Esc отменяет, битый ответ → локальный fallback;
- persistent shell: `cd` и переменная живут между вызовами, таймаут
  пересоздаёт shell;
- фоновая задача (`shell background:true`) будит ход и видна как `bg N`;
- hot reload `config.json` на лету, битый JSON не ломает ход;
- UI: фазы/спиннер/время, markdown-lite, статус с `PLAN`, completion по
  `/`, `/model` и `/resume` списком, chooser подтверждения через
  `dialog.choose` (Allow once/session/Deny), `ask_user`, `/todos`,
  уведомление о ходе > 15 с;
- `dialog.choose` в реальном окне tking и fallback на старом мосту
  (`unknown method` → inline chooser).

Выход: evidence в `docs/history.md`; каждый дефект — либо отдельный
patch-релиз агента, либо строка в Phase 1/2 с причиной.

### Phase 1 — 0.4.0: план, сессии, интеграция с tking

**P1-6. Todo с фазами и статусами** — `src/tools.rs`, `src/tui.rs`,
`src/lib.rs`, `src/slash.rs`.
`TodoItem` расширяется до `{ text, status: Pending|InProgress|Done }` с
обратной совместимостью (`done: true` из старого JSONL читается как
`Done`); `todo` принимает либо прежний `items`, либо
`phases: [{ name, items: [...] }]`. Статус-строка показывает текущую
фазу и незавершённый пункт; `render_todos` и `/todos` группируют по
фазам; `todo` tool обновляет статусы, не требуя переписывать весь
список (если передан `phases` — заменяет целиком, как раньше).
Тесты: чтение старого формата, группировка, текущий пункт в статусе.

**P1-6. Plan-выбор** — `src/lib.rs`, `src/tui.rs`.
После ответа в plan mode вместо двух вариантов — `Accept plan`,
`Edit plan`, `Cancel`: `Edit plan` возвращает ввод с подсказкой, что
дописать; `Cancel` остаётся в plan mode. Работает через `dialog.choose`
и inline chooser. Тест: три исхода.

**P1-10. Поиск и `/fork` сессий** — `src/session.rs`, `src/slash.rs`,
`src/lib.rs`, `src/tui.rs`.
`/resume <query>` ищет по тексту сообщений и id (совпадение подсвечено в
списке выбора); `/fork [id]` создаёт новую сессию с копией сообщений
(текущей или указанной) и печатает новый id; текущая сессия остаётся
нетронутой. Тесты: поиск находит по тексту, fork копирует префикс,
старые сессии не меняются.

**P1-9. Интеграция с tking** — `src/bridge.rs`, `src/slash.rs`,
`src/lib.rs`.
Обёртки моста `workspace_list/open/focus` и `pane_type` (permission
`workspace` / `terminal.input`, уже в манифесте). Слэш-команды:
`/open <path>` открывает файл/папку в tking через `workspace.open`
(относительно `root`), `/panes` печатает `workspace.list`, `/focus <id>`
переключает панель. Ошибки/нет моста — понятное сообщение в ленте.
Тесты: разбор команд, вызовы моста на фейковом bridge.

### Phase 1 — 0.5.0: субагенты v2 (P1-8)

`src/subagent.rs`, `src/tools.rs`, `src/lib.rs`, `src/config.rs`,
`src/tui.rs`.

- **Параметры `task`**: `prompt` (как сейчас), опциональные `provider`
  (имя из конфига), `max_steps` (по умолчанию 8, максимум 32),
  `background: bool`, `isolate: bool`.
- **Фон**: фоновый субагент получает id и регистрируется в
  `BackgroundTasks` (как `shell background`), его завершение приходит
  событием в `run_turn`; новые инструменты `task_output` (хвост/статус),
  `task_send` (сообщение в продолжаемый субагент), `task_cancel`
  (отмена). Статус показывает `agents N`.
- **Изоляция (опционально)**: при `isolate: true` и git-корне — временный
  worktree `%LOCALAPPDATA%\tking-agent\worktrees\<id>` на ветке
  `tking-agent/<id>`; субагент работает там. По завершении печатается
  `git diff --stat` и имя ветки, worktree удаляется, ветка остаётся для
  ручного merge; при отмене/ошибке удаляются и worktree, и ветка.
- **Память/скиллы**: субагент получает проектные инструкции и `memory`
  tool (read-only чтение), как основной агент.

Тесты: параметры `task` (модель/шаги/фон), событие завершения фонового
субагента, `task_send`/`task_cancel` на scripted-провайдере, отказ
`isolate` вне git-репозитория, жизненный цикл worktree/ветки.

### Phase 2 — 0.6.0: web и глубже MCP/LSP

**P2-11. `webfetch`** — `src/tools.rs`, `src/config.rs`,
`src/provider.rs` (или новый `src/http.rs`).
`webfetch { url, format? }`: только `http`/`https`, WinHTTP с
`WINHTTP_OPTION_REDIRECT_POLICY_ALWAYS`, таймаут, лимит размера (1 МБ),
HTML → текст/markdown-lite, обрезка вывода; permission `web` (по
умолчанию `ask`). `web_search` не входит (см. Decisions 7). Тесты:
парсинг HTML, отказ не-http схем, лимит размера.

**P2-12. MCP resources и переподключение** — `src/mcp.rs`,
`src/tools.rs`.
Новые инструменты `mcp_list_resources { server }` и
`mcp_read_resource { server, uri }` поверх JSON-RPC `resources/list` /
`resources/read`; при обрыве stdio-процесса сервер перезапускается один
раз и повторяет `tools/list`; `tools/list` обновляется при hot reload.
Тесты: фейковый MCP-сервер (как в текущих тестах), повтор после
обрыва.

**P2-12. LSP глубже** — `src/lsp.rs`, `src/tools.rs`.
`lsp_definition`, `lsp_references`, `lsp_hover` с параметрами
`{ path, line, character }`, переиспользуют запуск сервера и
`textDocument/...`; результат форматируется `path:line:col` + фрагмент.
Тесты: разбор позиций и форматирование ответов на фейковом сервере.

### Phase 2 — 0.7.0: профили, хуки, команды, UI

**P2-13. Профили моделей** — `src/config.rs`, `src/provider.rs`,
`src/lib.rs`, `src/subagent.rs`, `src/slash.rs`.
`profiles: { "smol": { provider, model }, "default": ..., "slow": ... }`;
`task`, компакция и субагенты могут ссылаться на профиль; `/model`
показывает профили; выбор провайдера по умолчанию сохраняется.
Аддитивно: старые `providers` работают без `profiles`.

**P2-14. Хуки и пользовательские команды** — `src/config.rs`,
`src/lib.rs`, `src/slash.rs`, `src/tui.rs`.
`hooks`: `pre_tool`/`post_tool` — shell-команда с `matcher` (имя
инструмента), получает JSON входа в stdin/переменные, таймаут, ненулевой
код `pre_tool` блокирует вызов с выводом как причиной. Пользовательские
команды: `%APPDATA%\tking-agent\commands\<name>.md` с `$ARGUMENTS`,
доступны как `/name ...`, участвуют в completion и `/help`.
Тесты: pre-hook блокирует, post-hook получает результат, команда
подставляет аргументы.

**P2-15. Markdown, диффы, длинный вывод** — `src/render.rs`,
`src/tui.rs`.
Подсветка fenced-блоков (ключевые слова/строки/комментарии для
распространённых языков, ANSI-цвета темы); для `edit`/`write` — diff-блок
`+N -M` с зелёными/красными строками; длинный вывод инструмента
сворачивается до N строк с `… N more lines (see tool output)`.
Тесты: чистые функции на фиксированных входах, ширина с ANSI.

### Релизы и документация

- Каждый minor: README (возможности, клавиши, конфиг), `manifest.json`,
  тег `v0.X.0`, release, `extensions/index.json` в tking (version,
  sha256, `min_tking`), `docs/state.md` + `docs/history.md` в tking.
- Фиксы QA — patch-релизы (0.3.1, …) по правилу тегов.

## Contracts

- `config.json`: аддитивные `profiles`, `hooks`, `subagent`-лимиты;
  старые конфиги валидны.
- Инструменты: `todo` принимает старый и новый формат; `task` получает
  опциональные поля; новые инструменты аддитивны (`webfetch`,
  `task_output/send/cancel`, `mcp_list_resources`,
  `mcp_read_resource`, `lsp_definition/references/hover`).
- Сессии JSONL: старые читаются; todo-статусы и fork-сессии —
  совместимый формат.
- Мост tking: используются уже существующие методы api 1
  (`workspace.list/open/focus`, `pane.type`); `min_tking 0.11.0`.
- Память/скиллы субагентов не ломают глобальный формат заметок.

## Risks and alternatives

- **Todo-фазы ломают JSONL** — решается `#[serde(default)]` и чтением
  `done` как `Done`; старые сессии проверяются тестом.
- **Фоновые субагенты и отмена** — общий latch `cancel` плюс флаг
  задачи; `task_cancel` убивает дерево shell; осиротевшие потоки не
  пишут в сессию после отмены.
- **Git worktree** — требует git и чистого дерева; при ошибке
  `isolate: true` возвращается ошибка инструмента, а не тихий откат.
  Ветка остаётся после отчёта, авто-merge не выполняется.
- **Web** — риск SSRF/огромных ответов: только http/https, таймаут,
  лимит размера, обрезка; локальные адреса по умолчанию запрещены
  (кроме явного `allow_local: true` в конфиге).
- **Хуки** — произвольный shell: только по явному конфигу, таймаут,
  вывод в ленту; ошибки не роняют ход.
- **Подсветка** — самописная, без полного парсера; неизвестные языки
  остаются как есть.

## Verification

- `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D
  warnings`, `cargo test --workspace` в `tking-agent`; для интеграции —
  те же проверки в `tking`.
- Unit-тесты по каждому пункту (P1-6…P2-15), включая обратную
  совместимость форматов и scripted-провайдер.
- Реальное окно tking: Phase 0 целиком; после каждого релиза — ручной
  прогон новых сценариев (todo-фазы, `/open`, фоновый субагент,
  `webfetch`, LSP-переход, хук, diff-блок) с записью в `docs/history.md`.
- Релизы: CI success, тег, release, `SHA256SUMS`, `agent.exe --version`,
  `extensions/index.json` указывает на новый ассет.

## Out of scope

- Code-mode/eval-ядро, computer use, image gen, relay, DAG-воркфлоу,
  WASM-плагины.
- PTY через мост tking и `terminal.pty` (решено в agent-0.2: persistent
  `cmd.exe` + `visible` для интерактива).
- Alternate screen и полноэкранный TUI.
- Автоматический merge worktree субагентов (ветка остаётся для ручного
  merge).
- `web_search` (провайдер и ключ не выбраны; в 0.6.0 только `webfetch`).
- Хуки на ход `turn_start`/`turn_end` (в 0.7.0 только `pre_tool`/`post_tool`).
- macOS/Linux/Accessibility — это работа tking, не агента.

## Resolved questions (2026-12-16)

- **Worktree в 0.5.0?** Да: `task isolate: true` создаёт git worktree и
  ветку `tking-agent/<id>`; по умолчанию субагент работает в общей папке.
- **`web_search`?** Не нужен: в 0.6.0 только `webfetch`.
- **Хуки хода?** Нет: в 0.7.0 только `pre_tool`/`post_tool`.
