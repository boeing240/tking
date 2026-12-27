# ADR 0027 — Bridge api 2 and agent-mode in the pane

Status: accepted, 2026-12-19 (implemented in 0.14.0).

The shell output behavior below describes the original implementation.
[ADR 0029](0029-live-shell-behind-agent.md) supersedes that part without
changing bridge API 2.

## Context

The extension bridge spoke api 1: request/response only
(`{id, method, params}` → `{id, result|error}`), and an extension lived in
its own floating overlay pane. Two things were missing for an agent that
works in the terminal itself:

- the host could answer an extension but the extension could not push
  anything back (a screen frame, a key, an exit);
- the agent had no pane of its own that the user could toggle with one
  chord, keeping the shell and its screen underneath.

Changing the contract (an exact `api` match, a new command frame shape)
without versioning would leave old manifests connecting to a host that no
longer behaves as they expect. The user chose to bump the API to **2**
(api 1 extensions stop connecting) instead of keeping two protocols.

## Decision

**API 2.** `API_VERSION = 2` in `crates/core/src/extension.rs`;
`bridge::authenticate` requires `api == 2` exactly; manifests and
`extensions/index.json` carry `api: 2`; new methods (`workspace.zoom`,
`workspace.open { fullscreen }`) arrive with it. `workspace.zoom` defaults
to the calling pane.

**Push commands (extension → host).** A line without `id`,
`{"command": "...", "params": {...}}`, is delivered to the bridge's
`on_command` only after the bridge has authenticated (`hello` answered
with an object result). `crates/app/src/agent_input.rs::parse_command`
decodes the two agent-mode commands:

- `agent.frame { ansi }` → `State::agent_frame` feeds the ANSI into the
  pane's VT (`Session::feed` + refresh), only for a pane in agent mode;
- `agent.exit { code? }` → `State::leave_agent_mode`.

The reverse direction uses the same shape through `Bridge::send_command`:
`agent.input { kind }` (`key` / `paste` / `resize`) for user input and
`agent.exit` when the agent leaves.

**Agent-mode state.** `State::agent_panes: HashMap<PaneId, AgentPane
{ bridge_pane, running }>`, `agent_children: HashMap<PaneId, AgentChild>`
(the `agent.exe --agent-mode` child), and the pane's bridge in
`bridges` keyed by the same `PaneId`. `Action::ToggleAgentMode`
(`ctrl+shift+a`, `toggle_agent_mode`) toggles the focused shell pane.

**Enter** (`enter_agent_mode`): the bridge starts first (a pane whose
pipe cannot start keeps its shell); the pane's VT gets `ESC[?1049h`
(alternate screen); the shell PTY is **not** killed — it keeps running
behind the alternate screen and its output is dropped while the pane is
in `agent_panes` (`UserEvent::Output`), so it cannot draw over the
agent's frames; then `agent.exe --agent-mode` is spawned without a PTY
with `TKING_BRIDGE`, `TKING_BRIDGE_TOKEN`, `TKING_PANE` (stdout/stderr
null). While `agent_target(pane)` is `Some` (the agent is running), keys,
paste and layout resizes go to the agent as `agent.input` instead of the
shell.

**Leave** (`leave_agent_mode` / `end_agent_mode`): kill and wait the
child, close the bridge, feed `ESC[?1049l ESC[?25h`, and the shell's
screen and input are back (a fresh shell only if the old one exited
meanwhile). The same path serves the repeat `ctrl+shift+a`, the agent's
`agent.exit`, and a bridge that closed while the pane was still in agent
mode (the agent crashed, was killed, or the pipe died): `UserEvent::
BridgeClosed` removes the closed bridge and leaves agent mode. A closed
notification from a bridge this pane already replaced is ignored
(`Bridge::is_closed()`), so toggling off and on again does not take the
fresh bridge down. Closing the pane or tab calls `end_agent_mode`
(`Bridge::close`, child killed); window shutdown kills every agent
child.

**One I/O thread per pipe.** `bridge.rs::serve` (tking) and
`bridge.rs::io_loop` (tking-agent) do both directions on one thread:
`events.try_recv()` / `jobs.try_recv()` writes between `PeekNamedPipe`
polls (2 ms) and a `ReadFile` only when data is pending. A synchronous
Windows pipe handle cannot take concurrent `WriteFile` and `ReadFile`:
the write fails with `ERROR_PIPE_CLOSING` (232) and pane input never
reaches the agent.

## Consequences

- Manifests with `api: 1` no longer connect; the catalog and the agent
  manifest moved to `api: 2` with `min_tking` for the methods they use
  (`0.13.0` for `workspace.zoom`/fullscreen, `0.14.0` for agent-mode).
- agent-mode is opt-in per pane and reversible: the shell process stays
  alive (one extra process while the agent runs), its screen is restored
  by the alternate screen, and a crashed agent falls back to the shell
  instead of a frozen pane.
- Shell output produced while the agent owns the pane is discarded; a
  resize during agent mode resizes the shell PTY too, but the shell's
  repaint is dropped until its next output.
- tking-agent 0.11.0 implements the companion side (`--agent-mode`,
  `Frontend` over the bridge, `agent.frame`/`agent.input`/`agent.exit`)
  and documents the wire protocol in `docs/plans/agent-mode.md`.
