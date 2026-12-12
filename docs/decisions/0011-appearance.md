# ADR 0011 — Appearance: themes, fonts, cursor and title bar (M7)

Status: accepted, 2026-12-12.

## Context

M5/M6 left the terminal functional but plain: the library's default colors,
no padding, a hard-coded font family and a light title bar next to a dark
window. M7 makes the look configurable without moving any decision into the
renderer: the terminal keeps owning colors, the UI keeps owning layout.

## Decisions

1. **Themes are data in `tking-core`.** `theme::Theme` holds background,
   foreground, cursor, selection colors and the 16 ANSI colors; `THEME_NAMES`
   lists eight built-ins (Catppuccin Mocha is the default). Lookup is
   case-insensitive and treats `_` as `-`. Indices 16-255 are not part of a
   theme: the library's generated palette stays, so the look is complete
   without copying 240 entries per theme.

2. **The session applies the theme.** `Session::apply_theme` reads
   `palette_default()`, replaces 0-15 with the theme's ANSI colors, writes the
   palette and the default foreground, background and cursor colors, then
   refreshes the snapshot. `Session::set_cursor` forwards the default cursor
   style and blink. The app calls both once at startup, before the first
   frame; OSC 4/10/11/12 still override a theme at runtime.

3. **Explicit config keys beat the theme.** `theme`, `background`,
   `foreground`, `cursor-color`, `selection-background`,
   `selection-foreground`, `palette = 0=#rrggbb` (0-15), `font-family`,
   `cursor-style` and `cursor-blink`. Theme and colors are collected while
   the file is parsed and resolved after the last line, so `background`
   before `theme` still wins. An unknown theme, color or palette index is a
   line error and the default is kept.

4. **Selection colors come from the theme, not from a swap.** The UI paints
   selected cells with `selection-background`; text that resolved to the
   default foreground takes `selection-foreground`, while explicitly colored
   text keeps its color. Without configured colors the old swap is the
   fallback (unit tests and the offscreen renderer use the default config).

5. **The font family is a preference with a fallback.** `font-family` is
   resolved through `fontdb`; an unknown family falls back to the built-in
   monospaced list instead of failing startup. `UiConfig` carries the family
   and the selection pair, and the UI crate stays OS-free.

6. **Padding is logical.** `window-padding-x/y` is in logical pixels and is
   scaled by the DPI factor in `Ui`, including after a scale change, so the
   margin looks the same at 100 % and 150 %.

7. **The title bar follows the theme.** `Theme::is_dark` uses the standard
   luminance weights; the app calls `DwmSetWindowAttribute` with
   `DWMWA_USE_IMMERSIVE_DARK_MODE` before the first frame. Windows older than
   1809 ignore the attribute and the failure is not fatal.

8. **Cursor blink is a window timer.** `cursor-blink` sets the terminal's
   default, and the app runs a 500 ms timer while the window is focused and
   the render state reports a blinking cursor; the UI hides and shows the
   cursor on request. An unfocused window or a program-chosen steady cursor
   stops the timer, so an idle terminal does not redraw twice a second.

## Consequences

- Themes are startup-only, like the rest of the config: a change needs a
  restart. Live reload is backlog.
- `--check-update` and `--version` never create a session, so they do not see
  the theme; that is intended.
- A theme without `selection-*` keys is impossible (every built-in defines
  them), but the UI still treats missing colors as "swap", which keeps the
  pure-UI tests independent of `tking-core`.
