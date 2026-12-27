# ADR 0029 — Keep the shell VT live during agent mode

Status: accepted, 2026-12-27.

## Context

[ADR 0027](0027-bridge-api-2-agent-mode.md) kept the shell process alive
but dropped its PTY output while the agent used the same VT's alternate
screen. Foreground programs waiting for terminal replies could stall,
and any shell output drawn during agent mode was lost.

## Decision

The pane shows a separate VT for the agent, with no writer connected to
the shell's PTY. The original shell session stays live and receives PTY
output immediately, including terminal queries and shell integration.
Both VTs resize with the pane and receive updated rendering settings.
Input and frames over the agent bridge keep their existing API.

On leaving agent mode, the pane shows the original shell VT again,
including output that arrived while hidden. If the shell's PTY exited,
the existing restart behavior still applies. Selection and find act on
the visible screen, while shell metadata and bridge writes continue to
use the PTY session.

Raw output is not buffered for replay: that would defer terminal replies
and apply older output at the wrong geometry after a resize. The hidden
shell uses the ordinary configured VT scrollback limit.
