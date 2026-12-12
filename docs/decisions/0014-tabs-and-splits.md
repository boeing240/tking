# 0014 — Tabs, splits and several surfaces

Date: 2026-12-12
Status: accepted

## Context

M9 adds the daily-use ergonomics Ghostty users name first: tabs in one window
and splits inside a tab. The app until now had exactly one `Session` and one
`Pty` in `State`, one grid sized to the window, and one `Ui::build` call that
filled the whole scene. Every one of those assumptions has to change without
breaking the single-pane path that M0–M8 verified.

## Decision

**The pane tree is core logic.** `crates/core/src/layout.rs` owns `PaneId`, a
binary `SplitTree` (leaf or split with axis and ratio), `Rect` math, and a
`Workspace` of tabs with one focused pane each. It computes pane rectangles
with a minimum size, directional focus, split resizing and the zoomed view,
and it is unit-tested without a terminal. `crates/core` still imports no OS
API; the split tree is bookkeeping, not a platform concern.

**A surface is app state.** `crates/app` keeps `HashMap<PaneId, Surface>`
where a `Surface` is `{ Session, Box<dyn Pty>, exited }`. `Session` stays
`!Send` on the UI thread; every pane gets its own PTY, its own writer and its
own reader thread, and the reader sends `UserEvent::Output(PaneId, bytes)`.
Closing a pane kills its child, drops the surface and lets the reader end on
EOF. `Workspace` only knows pane ids, so core never sees a pty.

**One scene per frame.** `crates/ui` gained `frame::{Frame, PaneView,
TabStrip}` and `Ui::build_frame`, which fills each pane at its own rectangle
and then draws the tab strip from the same font and the same glyph atlas.
`Ui::build` is now a one-pane wrapper over it, so existing tests and the
offscreen renderer test keep working. Because the atlas is shared, an atlas
overflow clears it and rebuilds the whole frame; a per-pane retry would leave
the other panes' UVs stale.

**Geometry.** When more than one tab exists, a `30 * scale` pixel strip takes
the top of the client area; the rest is the split area. Each pane keeps the
configured padding inside its rectangle, so neighbors are separated by twice
the padding. Split boundaries round to whole pixels and clamp the ratio so
both sides keep at least two cells. Window resize, DPI change and font-size
change re-run one layout pass that resizes every visible pane's session and
pty.

**Tabs.** The strip appears only with two or more tabs. A tab is at most
`220 * scale` wide and shares the strip evenly when they do not fit. The
active tab is filled with the theme background, inactive tabs show the strip
shade (background blended 8% toward the foreground), the bottom border uses
the selection color, and the title is the focused pane's OSC title truncated
with `…`. A left click activates a tab; a middle click closes it.

**Close policy.** `close_surface` closes the focused pane; the last pane of a
tab closes the tab, and the last tab quits. `confirm-close-surface = true`
(default) asks through `MessageBoxW` before closing a surface whose child has
not exited. The window's close button still exits immediately. A child that
exits on its own leaves its pane in place and appends `(exited)` to the tab
title; auto-close waits for `wait-after-command`.

**Keybinds follow Ghostty's non-macOS defaults**, with one deviation: Ghostty
resizes splits with `ctrl+shift+super+arrows`, and Windows consumes
`Win+Ctrl+Shift+arrows` for virtual desktops, so tking uses `alt+shift+arrows`.
Action names in the config are Ghostty's: `new_tab`, `close_surface`,
`new_split:right|down`, `goto_split:…`, `resize_split:dir,cells`,
`toggle_split_zoom`, `goto_tab:N`, `last_tab`, `previous_tab`, `next_tab`.

## Consequences

- A frame builds one scene for the window; per-pane scenes would need a
  viewport/clip concept the renderer does not have.
- Hidden tabs and zoomed-out panes keep their sessions alive but are not
  resized until they become visible; one layout pass on activation brings them
  back in sync.
- Tab titles depend on OSC 0/2, which PowerShell 5.1 sets to the window title;
  a shell that sets no title shows `title` from the config.
- New surfaces start in the config's `command` cwd (home by default).
  Inheriting the focused pane's directory needs OSC 7 and belongs to M11.
- The tab strip is a client-area band under the native caption; tabs inside a
  custom caption need their own ADR.
- The strip is drawn, not a child control: keyboard access is complete, but UI
  Automation exposure (names, actions) is still the first accessibility item.
