# 0025 — Command suggestions at the terminal prompt

Date: 2026-12-15
Status: accepted (implemented in 0.11.4; key handling amended in 0.11.6)

## Context

Typing a command in tking had no autocomplete. The requested shape was a
popup shown while typing at the prompt, with suggestions that can differ by
context (terminal commands vs agent commands later), a built-in list plus
the user's command history, global frequency ordering (most frequent
first), and the terminal as the first context.

## Decision

**Context-aware store in core.** `crates/core/src/suggest.rs` owns
`Suggestion { text, detail }` and `Suggestions`, a per-context map of
command counts plus a recent list (capped at 200). `record(context,
command)` trims and counts; `suggest(context, query)` does a
case-insensitive prefix match, skips an exact match, merges history and the
built-in list for that context, and orders by count descending, then
recency, then built-in order, then text. `TERMINAL_CONTEXT` is `"terminal"`
and `TERMINAL_BUILTINS` holds common Windows/PowerShell commands; an agent
context can use the same store without changing the format. The store is
saved atomically to `%APPDATA%\tking\suggestions` as `version = 1`,
tab-separated `count`/`recent` lines with escaped fields.

**Reading the prompt line.** `Session::input_text()` returns the text
between the captured input start column and the cursor when the cursor is
at the end of the prompt row, along with the cursor column and viewport
row. The input start column/row is captured when the prompt has actually
been drawn, not from the `133;B` event alone: Windows PowerShell sends the
marks before PSReadLine draws the prompt, and the prompt row can differ
from the row in the event. `Session::replace_input()` backspaces the typed
characters and pastes the accepted text (bracketed paste when available).

**App popup.** `State` keeps the focused shell pane's popup (`SuggestPopup`
with pane, query, anchor and selected index). `refresh_suggestions()` runs
at the start of `redraw()`, asks `input_text()`, takes up to 8 suggestions
and preserves the selection for the same pane/query. With a popup open,
Ctrl+↑/↓ move (wrapping), Tab accepts (replaces the line), Esc dismisses it
for that pane/query, and Enter, plain ↑/↓ and other keys pass through to the
shell. Plain arrows stay with the shell so they keep browsing command
history while the popup is visible (0.11.6; before that they moved the
popup selection and history was unreachable until Esc).
`CommandFinished` records the executed command in the terminal context and
saves the store.

**Rendering.** `Frame` gains `suggestions: Option<SuggestionPopup>`. The
UI lays it out above the input row when there is room, otherwise below,
clamped to the pane, and paints it as an overlay panel with a selected-row
highlight, text and a right-aligned source label (`history`/`builtin`).

**Shell integration.** `tking.ps1` no longer emits `133;A`: libghostty-vt
starts a fresh line on `133;A`, and PowerShell's prompt marks can reach the
terminal before PSReadLine writes the newline after the input line, which
added a blank row and left PSReadLine's cursor row out of sync. `133;B`,
`133;C` and `133;D` remain; the prompt row is updated when the prompt is
drawn.

## Consequences

Terminal suggestions work for PowerShell sessions with the integration
script; other shells do not record history yet but still get built-ins when
the prompt line can be read. The suggestions file is additive per context,
so a future agent popup can share the ranking and storage. The store is
plain text and contains commands only; it must not receive secrets.
