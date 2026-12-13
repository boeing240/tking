# 0015 — Custom window header with tabs

Date: 2026-12-12
Status: accepted

## Context

ADR 0014 drew the tab strip as a client-area band under the native caption.
The result looked like two stacked bars: a Windows caption with `tking` in it,
then a tab strip in a different shade. The tabs read as chrome that belongs to
the window, yet they sat under the chrome instead of in it. The same ADR
already named this as the follow-up: tabs inside a custom caption need their
own decision.

## Decision

**The window is frameless.** `crates/app` creates the winit window with
`with_decorations(false)`. winit keeps `WS_THICKFRAME`, `WS_SYSMENU`,
`WS_MINIMIZEBOX` and `WS_MAXIMIZEBOX` and collapses the non-client area in
`WM_NCCALCSIZE`, so the client area covers the whole window and tking draws
the whole frame. DWM keeps the drop shadow and the 1 px frame through
`DwmExtendFrameIntoClientArea` with 1 px margins; without it a frameless
window looks pasted onto the desktop.

**The header is one row.** `crates/ui::frame::header_layout` divides the top
`36 * scale` px into tabs on the left, the new-tab button after them and the
three window controls at the right edge, `46 * scale` px each. Tabs share the
space evenly, stop growing at `220 * scale`, shrink further when many must fit
and drop their close button when narrower than three buttons.
`HeaderLayout::hit` turns a pointer position into `Tab(i)`, `CloseTab(i)`,
`NewTab`, `Caption(Minimize|Maximize|Close)` or `Drag`; the app and the
renderer use that one layout, so a click lands on the pixels it looks like.

**Look.** The header sits 5% between background and foreground, inactive tabs
at 13%, hovered tabs at 20%. The active tab is the terminal background with
rounded top corners (6 px), so its color alone marks it and it merges with the
pane below; tabs are separated by even 2 px gaps, with no accent stripe and no
separator lines. The close button is a vector `×` on the active and
the hovered tab, centred on the header row so it lines up with the `+`
button and the window controls, drawn 2 px thick; the window's own `×`
uses the same stroke, the window controls are vector glyphs (a dash, a
square or two overlapping squares when maximized, a `×`) that turn red on
hover as on Windows, and the whole header dims its text when the window
loses focus.

**Input.** Every point of a frameless winit window answers `HTCLIENT`, so the
app owns the window gestures: the outer `5 * scale` px start
`drag_resize_window` with the matching resize arrow, empty header space starts
`drag_window` (a native `SC_MOVE`, which keeps drag-to-snap and
un-maximize-on-drag), a second press on the same spot within 400 ms toggles
maximize, and the controls minimize, toggle maximize and close. The pointer
turns into a hand over tabs and the new-tab button. The close control and
`Alt+F4` both ask through `confirm_close_surface` before killing a running
child.

## Consequences

- The native caption is gone, and with it the snap-layout flyout on hover over
  the maximize control (it needs a `WM_NCHITTEST` subclass), the right-click
  system menu on the header and `DWMWA_CAPTION_COLOR`; the border color still
  applies.
- `title` and the OSC title now name the tab and the taskbar entry instead of
  the window chrome. The header is always drawn, with one tab or many, because
  it is also the only place the window can be dragged from.
- Anything that relies on `DefWindowProc`'s frame — snap layouts,
  `WM_NCLBUTTONDBLCLK`, the caption menu — stays out until a hit-test subclass
  lands.
- The initial window height adds the header, so a fresh window still shows 24
  rows.
