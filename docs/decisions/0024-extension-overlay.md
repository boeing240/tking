# 0024 — Extension surfaces as overlay panes

Date: 2026-12-15
Status: accepted (implemented in 0.11.2)

## Context

ADR 0023 made an extension surface an ordinary split pane. Opening the agent
pane therefore narrowed the terminal: 190 → 94 columns in a maximized window,
80 → 39 at the default 816 px window. libghostty-vt reflows the scrollback to
the new width, and ConPTY programs that format to the console width (the
PowerShell `ls` table at 56 columns) hard-wrap their output with real line
breaks; widening the pane or maximizing the window never unwraps it, so the
terminal stayed mangled after the side pane had been opened once. A second
ConPTY mismatch: libghostty-vt's `ResizePullScrollback` option defaults to
true and pulls scrollback rows into the viewport when the pane grows, while
ConPTY keeps its own screen buffer and disagrees about what is on screen;
Ghostty turns the option off for ConPTY for the same reason.

## Decision

**Extension surfaces open as floating overlay panes.** `SplitTree` gains a
`floating: Vec<PaneId>` list (`Workspace::set_floating` / `is_floating`). In
`SplitTree::rects`, when a split's second child holds a floating pane and the
first does not, the first child keeps the whole node's rectangle and the
second child still gets its divided side; `rects` returns floating panes
last. Opening, closing, focusing or resizing the overlay never changes the
terminal pane's rectangle or grid size, so its session and ConPTY are not
resized and no text moves. The overlay keeps the split ratio, so
`resize_split` still changes its width.

**Rendering.** `PaneView` gains `overlay: bool`. The app sorts overlay panes
last; `Ui::build_frame` starts the overlay layer for an overlay pane and
fills its rectangle with the pane's default background plus a 1 px separator
at its left edge before drawing its cells, so the sibling's glyphs (base
layer) never show through empty cells. Scrollbars are not drawn while an
overlay is up (the covered pane's scrollbar sits under the overlay and the
overlay pane's own text paints above overlay solids). `pane_at` and
`scrollbar_hit` iterate `pane_rects` in reverse so the overlay wins clicks;
the find bar is clipped to the still-visible part of a covered pane.

**Persistence.** Floating is not added to the saved state format: on restore
every pane whose kind is an extension surface is marked floating again, and
`workspace.open` marks extension kinds floating too (shell panes opened by an
extension stay ordinary splits).

**ConPTY scrollback pull.** `spawn_surface` calls
`Session::set_resize_pull_scrollback(false)` on every ConPTY-backed session.

## Consequences

Opening or closing the agent pane leaves the terminal text exactly where it
was; the right side of the terminal is covered by the overlay instead of
being reflowed. The hidden half of the terminal is not visible while the
overlay is open, and full-width TUIs in the terminal are clipped rather than
redrawn at half width. With `background-opacity < 1` the overlay pane is
opaque because overlay solids stay at 1.0. Sessions saved with an extension
split by 0.11.1 and earlier restore as an overlay on 0.11.2.

The agent release 0.1.2 fixes `--set-key`: its credential target lacked the
NUL terminator `CredReadW` reads, so the stored key was unreachable.
