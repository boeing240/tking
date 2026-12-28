# ADR 0021 — Themed modal dialogs and a header without a rule

Status: accepted, 2026-12-14.

## Context

The app confirmed closing a live terminal through `MessageBoxW`, and the
installer asked "Launch tking now?" and reported errors the same way. Both
looked like stock Windows dialogs — white, system-colored and unrelated to
the terminal theme. The window header also drew a 1 px rule between itself
and the panes; the active tab already uses the pane background, so the rule
read as a seam rather than a separator.

## Decision

**One dialog crate for the app and the installer.** `crates/dialog`
(`tking-dialog`) owns a frameless Win32 window painted with GDI in the
palette it is given: a 36 px caption strip with a title in Cascadia Mono and
a close mark, wrapped Segoe UI message text, and a right-aligned row of
rounded buttons (`Secondary`, `Primary`, `Danger`). Primary and danger
buttons pick the text color with the higher WCAG contrast against the theme
background/foreground. The caption strip is `background` blended 5 % toward
`foreground`, the same shade the app header uses.

**The dialog owns its modal loop.** `Dialog::show` disables the owner window,
centres the dialog over it (or on the cursor's monitor), shows it with DWM
rounded corners, a 1 px shadow frame and the matching dark-mode/border
attributes, and pumps messages until a button, Enter, Escape or the close
mark is chosen. Enter activates the default button, Escape and the close
mark the cancel button, Tab/arrows move the focus, Space activates it, and
the caption strip drags the window. The call returns the chosen button index
synchronously, so existing call sites keep their shape. DPI awareness is set
once with `SetProcessDpiAwarenessContext(PER_MONITOR_AWARE_V2)` and the layout
is scaled from the owner's DPI.

**The app passes its active theme; the installer uses Dracula.** The app maps
`background`, `foreground`, `ansi[4]` (accent) and `ansi[1]` (danger) into the
dialog palette, so the confirmation follows the live theme. The installer
has no theme parser and uses `Theme::dracula()`. The close confirmation now
says "Cancel" / "Close terminal" with Cancel as the default; the installer
asks "Close" / "Launch tking" with Launch as the default.

**The header separates by shade, not a line.** `Ui::fill_header` no longer
pushes the 1 px bottom rule; the 5 % header shade, the 13 % inactive tab and
the pane-background active tab do the separation.

**Buttons are antialiased and focus is keyboard-only (0.9.2).** The button
body and the focus ring are blended straight into a 32-bit DIB by rounded-rect
SDF coverage instead of GDI `RoundRect`, which left a hard pixel staircase on
every corner. The focus ring is drawn only after Tab/arrow navigation (not on
the default button at open) and always in the theme accent; hover and press
still change the fill.

## Update — M21 Glass UI (2026-12-28)

G8 replaced the remaining Dracula-era dialog styling with the shared Glass
vocabulary: one matte surface without a caption shade, Segoe UI for title,
body, buttons and rows, theme-derived surface/control/active/label blends,
and WCAG 4.5:1 text contrast. Keyboard focus is still shown only after
Tab/arrows, but is now an inset hairline (accent on secondary buttons, the
button text colour on primary/danger) plus the active fill instead of an
outer accent frame. Startup errors and the installer use the built-in Glass
palette; the original decisions above remain historical context.

## Verification

- `tking-ui` scene test asserts no full-width 1 px solid sits at the bottom
  of the header while the active tab still merges with the pane background.
- `tking-dialog` unit tests cover color blending, WCAG contrast and dark /
  light theme detection.
- `PrintWindow` captures of the close confirmation and the installer launch
  prompt, and a release-window capture checking the header/pane boundary.
- GUI dialogs are not driven by Win32 integration tests (enumerating windows
  and posting messages): the user asked for simple unit tests plus visual
  checks instead. That preference is recorded in memory.

## Pitfalls

- `WS_EX_DLGMODALFRAME` on a `WS_POPUP` dialog draws a 3 px white double
  border over the theme colors; the dialog uses no extra border style.
- The creation-time `lpWindowName` came out empty in a capture check, so the
  window title is set explicitly with `SetWindowTextW` after creation.
- The dialog state is a boxed `State` stored in `GWLP_USERDATA` on
  `WM_NCCREATE` and freed on `WM_NCDESTROY`; the chosen index travels back
  through an `Rc<Cell<Option<usize>>>` because `WM_NCDESTROY` frees the state
  before `show` returns.
