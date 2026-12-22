# ADR 0009 — Input, selection, scrollback and config (M5)

Status: accepted, 2026-12-12.

## Context

M4 left the window read-only. M5 turns it into a usable terminal: keyboard
input that respects the layout, IME, selection with copy, paste, scrollback,
keybindings and a Ghostty-compatible config file.

The library already implements the protocol side of all of it:
`ghostty_key_encoder_*`, `ghostty_terminal_paste`,
`ghostty_terminal_scroll_viewport`, `GHOSTTY_TERMINAL_DATA_SCROLLBAR`, tracked
grid references, `ghostty_terminal_select_word/line`,
`ghostty_terminal_selection_contains`, the formatter with
`GHOSTTY_FORMATTER_OPT_SELECTION`, and the clipboard callbacks. The work is
wiring and layering, not reimplementing key or selection semantics.

## Decisions

1. **Keys are encoded by the library.** `tking-core` holds a `KeyEncoder` and
   syncs it from the terminal before every encode, so cursor-key application
   mode, `modifyOtherKeys`, `win32-input-mode` and the Kitty protocol follow
   what the program asked for. The app turns a winit event into a `KeyInput`:
   physical key first, layout text from `event.text`, empty for control
   characters, auto-repeat as `Repeat`, releases forwarded.

2. **Layout fallbacks live in the app.** When Windows reports no scan code
   (injected input, some virtual keyboards) the key comes from
   `key_without_modifiers()`; numpad keys with NumLock off report the
   navigation key they produce. Both are needed for shortcuts and for the
   encoder to see a real key.

3. **IME is the library's `Commit` text.** `set_ime_allowed(true)`; a commit
   is written to the pty as literal text, not as a paste.

4. **Clipboard is a platform concern.** `crates/app` reads and writes
   `CF_UNICODETEXT` through `windows` 0.58; `crates/core` stays OS-free and
   only sees text.

5. **Selection is terminal-owned.** A press tracks the anchor with
   `GhosttyTrackedGridRef` (plain refs die on the next terminal change, and
   output arrives during a drag), a drag snapshots the anchor and the pointer
   into a `GhosttySelection` installed with `OPT_SELECTION`; double and triple
   clicks use `select_word`/`select_line`. The library keeps the installed
   selection as tracked cells, so it follows the text across output,
   scrollback and resize; finishing a selection also captures its text
   (ADR 0028). Copy formats the selection with the library formatter, so
   trimming and wide cells match the core. The scene inverts *resolved*
   colors of selected cells: swapping `StyleColor` values is a no-op for
   default-colored text.

6. **Scrollback is a viewport operation.** The wheel and
   `Shift+PageUp/PageDown`, `Ctrl+Shift+Home/End` call
   `ghostty_terminal_scroll_viewport`; any key that produces input returns the
   viewport to the active area, which is what users expect after reading back.

7. **Config is parsed in core, loaded in the app.** Ghostty syntax, a subset
   of keys: `font-size`, `window-padding-x/y`, `scrollback-lines`, `keybind`.
   Bindings are `mods+key=action` with Ghostty's action names for the actions
   tking implements; a later binding for the same chord replaces the earlier
   one, `clear` drops the defaults. The app reads
   `%APPDATA%\tking\config`, reports bad lines on stderr and keeps the
   defaults for them. Bindings are resolved before key encoding, so a bound
   chord never reaches the program (a plain `Ctrl+C` without a selection does:
   ADR 0028).

## Consequences

- `Ctrl+Shift+C` is swallowed before the window sees the key down on this
  machine (verified: `Ctrl+Shift+X` arrives, `Ctrl+Shift+C` does not), so
  `Ctrl+Insert` and, since ADR 0028, plain `Ctrl+C` with a selection are also
  default copy bindings.
- Font-size actions reload the font and rebuild the atlas; the window keeps
  its pixel size, so the grid size changes.
- IME composition is wired but was only exercised through the `Commit` path;
  a real CJK IME has not been run against it.
