# 0023 — Extensions and the agent

Date: 2026-12-14
Status: accepted (implemented in M15, `docs/plans/m15.md`)

## Context

tking is a terminal emulator: every feature lives in `crates/core` and
`crates/app`. The roadmap backlog wants extensions loaded from
`%APPDATA%\tking\extensions` with a stable ABI (a WASM sandbox preferred)
and nothing installed by default. The first extension is an AI agent in the
spirit of omo, and the seam between the terminal and the agent is a product
requirement: working with the agent should feel like working with the
terminal.

Approved 2026-12-14: a native extension program plus a host bridge (not
WASM); the agent as a pane opened with one hotkey and sharing the terminal's
context; one new repository (`tking-agent`) with the catalog
`extensions/index.json` kept in the tking repository; the full agent feature
list.

## Decision

**Core stays a terminal.** `crates/core` gains no AI code. It gains the pure
extension model (`crates/core/src/extension.rs`: `Manifest`, `Surface`,
`Permission`, `Catalog`, `Entry`, `parse_manifest`, `parse_catalog`,
`allows(method, permissions)`), a small JSON module (`crates/core/src/json.rs`)
used by manifests, the catalog and the bridge, and `Action::Extension(String)`
for `extension:<id>[.<surface>]` actions (`Binding`/`Action` lose `Copy`).

**An extension is a folder** `%APPDATA%\tking\extensions\<id>\` with
`manifest.json`, a program and assets. Manifest fields: `id`, `name`,
`version`, `api` (1), `min_tking`, `summary`, `author`, `homepage`,
`permissions` (`terminal.read`, `terminal.input`, `workspace`, `dialogs`,
`notify`), `surfaces` (`id`, `title`, `program` relative to the folder,
`args`, `default_keybind`). Ids are `[a-z0-9-]+`. WASM is rejected for v1
because the agent needs streaming HTTP, child processes, MCP stdio and a
TUI; trust comes from the curated catalog, SHA-256, declared permissions and
a consent dialog. A WASM kind for small UI-less extensions can be added
later.

**Catalog and installation.** `extensions/index.json` in the tking
repository (`schema: 1`, entries with id, name, version, api, min_tking,
summary, author, homepage, permissions, url, sha256) with
`extensions/README.md` describing an entry.
`crates/app/src/extensions.rs` scans installed folders, fetches the catalog
only on an explicit action (`extension-catalog = URL`, default
`https://raw.githubusercontent.com/boeing240/tking/main/extensions/index.json`),
downloads the zip with the WinHTTP helpers moved to
`crates/app/src/http.rs`, checks SHA-256, unzips safely with the `zip` crate
into a temp folder, validates the manifest against the entry, asks consent
in a themed dialog and moves it into place. Remove closes the extension's
panes and deletes the folder; update installs the newer version.

**Manager.** `crates/dialog` gains `ListDialog` (rows, scroll, selection,
buttons). The action `show_extensions` (default `ctrl+shift+x`) fetches on a
background thread (`UserEvent::Catalog`), lists catalog and installed state
with `Install`/`Remove`/`Update`/`Close`, and runs installs/removes on
background threads (`UserEvent::ExtensionOp`). CLI mirrors it: `tking
extension list [--installed]`, `search <text>`, `install <id> [--yes]`,
`remove <id>`, `update [<id>]`.

**Surfaces are ordinary panes with a kind.** `State.kinds` maps every pane
to `SurfaceRef`; `Surface` carries the kind, `linked: Option<PaneId>` and the
last finished command. An extension pane runs the program through the PTY
layer with `TKING_SURFACE`, `TKING_PANE`, `TKING_BRIDGE`,
`TKING_BRIDGE_TOKEN` and `TKING_THEME_*` in the environment and skips shell
integration. The action `extension:<id>[.<surface>]` focuses a matching pane
in the active tab, returns to the linked pane when it is focused, or splits
the focused pane to the right and links the new pane to the previous one; the
quick window ignores it. The state leaf grows an optional
`ext "<id>.<surface>"` token (version 1 stays); restore spawns the extension
or falls back to a shell when it is missing. Manifest `default_keybind`s form
a second binding layer used when the action and chord are free.

**Bridge.** Per surface a named pipe `\\.\pipe\tking-ext-<pid>-<n>` with
line-delimited JSON: request `{"id":N,"method":"...","params":{...}}`,
reply `{"id":N,"result":{...}}` or `{"id":N,"error":"..."}`, event
`{"event":"...","params":{...}}`. The first request is `hello { token, api }`
returning surface, pane, linked pane, permissions and theme. Methods:
`context.pane` (terminal.read), `pane.type`/`pane.run`/`pane.keys`
(terminal.input), `workspace.list`/`open`/`focus`/`close` (workspace; close
only panes the extension opened), `dialog.confirm`/`message` (dialogs),
`notify` (notify), `events.subscribe` (events `command_finished`,
`focus_changed`, `pane_closed`, `theme_changed`). `pane` defaults to the
linked pane; `pane.keys` accepts `ctrl+<letter>`, `enter`, `escape`, `tab`
and the four arrows as fixed byte sequences. Requests run on the UI thread
(the owner of the sessions) via `UserEvent::Bridge`; a reader thread and a
writer thread own the pipe.

**The agent (`boeing240/tking-agent`, Rust, one exe).** Config
`%APPDATA%\tking-agent\config.json` (providers, default model, permission
overrides, MCP and LSP servers, cost table); API keys in Windows Credential
Manager through `CredWriteW`/`CredReadW`/`CredFree` from the `windows`
crate under `tking-agent:<provider>` (no `keyring` dependency), with
`TKING_AGENT_KEY_<PROVIDER>` as an environment override. Inline scrolling
TUI (no alternate screen, crossterm input, theme from `TKING_THEME_*`).
Providers: OpenAI-compatible `/chat/completions` and Anthropic
`/v1/messages`, both SSE streaming with tool calls over WinHTTP directly
(no HTTP client crate). Tools: `read`, `write`, `edit`, `glob`, `grep`,
`shell` (child process with captured output, timeout, cancel; `visible: true`
through `pane.run`), `todo`, `task` (subagents), `skill`, `memory`, MCP
tools, LSP diagnostics, background tasks (`shell` background,
`bash_output`, `bash_kill`). Permissions `ask`/`allow`/`deny`, `ask` through
bridge `dialog.confirm`. Sessions as JSONL under
`%APPDATA%\tking-agent\sessions\<project-hash>\`, `/resume`, `--continue`.
Context from the linked pane on start and on `focus_changed`; `/plan`;
`/model`, `/clear`, `/resume`, `/attach`, `/plan`, `/remember`, `/usage`,
`/help`. The manifest's surface keybind is `ctrl+shift+a` (the first choice
`ctrl+shift+g` collides with tking's `navigate_search:next`). The bridge
client owns its pipe in one I/O thread: on Windows a synchronous named pipe
shares one file-object lock, so a pending `ReadFile` on a duplicated handle
blocks a concurrent `WriteFile`. Release: a `v*` tag builds the exe, zips
manifest + exe + README, publishes a GitHub release; `extensions/index.json`
in tking points at it with SHA-256.

**Versioning.** tking stays `0.10.0` until the last M15 step, then `0.11.0`
with a tag and release; the agent starts at `0.1.0` (a `0.1.1` patch corrects
its `min_tking` to `0.11.0`; release assets are never replaced under an
existing tag).

## Verification

Evidence lands in `docs/history.md`. `cargo fmt --all --check`, `cargo
clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`
in tking and `cargo test --workspace` in `tking-agent`; unit tests for JSON,
manifests, the catalog, permissions, state `ext`, unzip path safety, the
list dialog and the bridge framing; real windows with a PowerShell fixture
extension and a local HTTP catalog fixture; `tking extension` CLI checks;
agent provider tests against SSE fixtures; real-window agent run against
the fixture provider (context, read/write with bridge dialog, subagent,
skill, LSP, MCP, plan mode, `/usage`, `/help`). Real LLM calls need API keys
and stay a manual check.

## Pitfalls to watch

- A surface program is resolved inside the extension folder: reject absolute
  paths, `..` and links both in the manifest and in unzip entries.
- The bridge reader must not touch `Session`: every request runs on the UI
  thread through the event-loop proxy; the reader thread only frames lines.
- A token mismatch closes the pipe; a missing permission answers an error
  and keeps the pipe open.
- Extension surfaces must skip shell integration and `config.command`; the
  cwd falls back to the linked pane's, then home.
- `winit`/`Session` stay on the UI thread; catalog and downloads run on
  background threads and post events.
- On Windows a synchronous named pipe allows only one I/O operation per file
  object: a client that reads in one thread must not write from another on
  the same or a duplicated handle; use one I/O thread or overlapped handles.
- crossterm on Windows reports both Press and Release key events; ignore
  `KeyEventKind::Release` or every character doubles.
