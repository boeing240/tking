# 0028 — Copy, paste and selection in a TUI

Date: 2026-12-22
Status: accepted (implemented in 0.14.2)

## Context

The user reported that copy and paste do not work in omo (the agent TUI in
a tking pane): `Ctrl+C` deletes the input line, and paste does not work.
Three things were wrong:

- `ctrl+c` was not bound at all. Only `ctrl+shift+c` (swallowed by the OS
  before the window sees it on this machine, ADR 0009) and `ctrl+insert`
  copied, so a plain `Ctrl+C` went to the program as `^C`, and omo treats
  `^C` as "clear the input".
- A selection was a cell range in the terminal: when omo redrew its input
  row in place (every keystroke, and while the agent streams), the selected
  cells kept their position and changed their text. Probe in a real omo
  (ConPTY, `DO_NOT_TRACK=1`): selecting `llo` in `❯ hello` and typing one
  character made `selection_text()` return `llox`, and ` ulw` when the
  screen around it changed. Copy would have returned the wrong text.
- `paste_from_clipboard` showed a modal "The clipboard holds no text."
  dialog when the clipboard held no text — a screenshot, say — so `Ctrl+V`
  in omo raised a dialog instead of nothing.

## Decision

**`ctrl+c` is a default copy binding that passes through without a
selection.** `default_bindings` binds plain `Ctrl+C` to `copy_to_clipboard`.
The app resolves a bound chord before encoding as before, except that a
chord bound to `Action::Copy` which is plain `Ctrl+C` (exactly the Ctrl
modifier and physical key `C`, so any layout works) goes to the program when
the focused pane has no selection: `^C` keeps its interrupt meaning in a
shell and stays omo's interrupt. With a selection `Ctrl+C` copies and the
program never sees the chord. `Ctrl+Shift+C` and `Ctrl+Insert` stay copy
chords either way. The rule is the pure
`copy_passes(key, mods, has_selection)` in `crates/app/src/app.rs`.
`keybind = ctrl+c=unbind` or any other action overrides the default.

**A finished selection keeps its text.** The library already keeps the
installed selection as tracked cells: a probe in `tking-core` shows the text
surviving output that scrolls it into scrollback, viewport scrolling and
resize/reflow (an alt-screen switch drops the installed selection). What it
cannot survive is the program repainting the same cells, which is what a TUI
does. So `Session` captures the selected text when the selection is finished
— drag release (`end_selection`), `select_word_at`, `select_line_at` — in
`selection_text: Option<String>`, and `selection_text()` returns that
capture while `has_selection()` is true. While a drag is still in progress
the live cells are formatted as before; `begin_selection`,
`extend_selection` and `clear_selection` drop the capture. The highlight
keeps following the tracked cells (it is what the scene draws); only the
copied text is frozen.

**A clipboard without text pastes nothing and says nothing.** The three
"The clipboard holds no text." dialogs are gone: no text in the clipboard,
`PasteOutcome::Nothing`, or text that is only trailing whitespace all return
silently. Images are not tking's to paste: omo binds `Alt+V` for them
itself, and `Alt+V` already reaches it as a key.

## Consequences

- A plain `Ctrl+C` in a shell pane with a selection copies instead of
  interrupting the running program; clear the selection to send `^C` again.
- `Ctrl+C` copies what was selected even if the program redrew the cells
  since; the highlight still sits on the tracked cells and can drift to
  other text after a repaint.
- An alt-screen switch inside a pane drops the installed selection; the
  captured text stays until it is cleared or replaced.
- `Ctrl+V` with an image in the clipboard does nothing (no dialog); omo
  still gets images through `Alt+V`.
