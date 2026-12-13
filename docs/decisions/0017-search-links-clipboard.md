# 0017 — Search, links and clipboard policy

Date: 2026-12-13
Status: accepted

## Context

M10 adds the three things Ghostty users reach for daily that tking lacked:
finding text in scrollback, opening a link printed in the terminal, and a
program using the clipboard. The vendored libghostty-vt 1.1.0 already
implements all three — `ghostty_search_*`, `ghostty_grid_ref_hyperlink_uri`,
`ghostty_terminal_point_from_grid_ref` and the clipboard read/write callbacks
— so the work is driving the library, drawing one overlay and choosing a
policy. Two of the three touch untrusted terminal output, which makes the
policy the interesting part.

## Decision

**Search is driven by the library, in small slices.** `crates/vt-sys` wraps
`GhosttySearch` in `search.rs`: `set_needle`, `feed`, `tick`, `select_next`,
`select_prev`, `viewport_matches` and `selected_match`. `Session` owns
`Option<Search>` and exposes `search_set`, `search_step`, `search_progress`,
`search_navigate` and `search_clear`. A needle change sets it and feeds once;
after that the app spends at most 2 ms per frame in `search_step` (64 ticks
per call) and asks the event loop to come back with `WaitUntil` while the
status is not `COMPLETE`. Searching 10k lines therefore costs a few frames
instead of one frozen one. Output arriving while the bar is open feeds the
search and ticks it a little, so counts and highlights stay honest.

**Matches are drawn from cell flags, not per-cell queries.** `Session::
search_cells` converts each viewport match and the selected match to viewport
coordinates and writes 1 or 2 into a `Vec<u8>` the scene builder reads. Probing
every cell with `selection_contains` would be cells × matches library calls
per frame. The selected match is captured as viewport coordinates right after
a selection (and after each feed), because a `GhosttySelection` snapshot dies
on the next mutating terminal call.

**The find bar is an overlay, not a layout band.** `ui::frame::
find_bar_layout` owns the geometry of a 360 × 30 logical-pixel bar inset 8 px
into the top-right of the focused pane, and its `hit` is the one hit-test the
app uses for clicks — the same split as `HeaderLayout`. The bar never resizes
the grid, so opening it does not reflow the shell. It is drawn after the pane
loop so it lands on top, and its glyphs share the pane atlas and the
whole-frame overflow retry.

**Links: OSC 8 first, plain URLs second, three schemes only.** `Session::
hyperlink_at` reads the cell under the pointer; if it carries
`HAS_HYPERLINK`, the URI comes from `ghostty_grid_ref_hyperlink_uri`
(length-queried, capped at 2 KiB, lossy UTF-8). Otherwise the row is scanned
by `core::links::url_at`, a pure function with table tests. Both paths go
through `core::links::openable`, which accepts only `http`, `https` and
`mailto`; the app checks again before `ShellExecuteW`. Output is untrusted, so
`file:`, `javascript:` and custom schemes are ignored rather than followed.

**OSC 52 is config, not a prompt.** `clipboard-write` (default `allow`) and
`clipboard-read` (default `deny`) are parsed like `confirm-close-surface`.
There is no `ask` yet: the library requires the answer inside the VT callback
while the stream is paused, and the only synchronous prompt available
(`MessageBoxW`) runs a message pump on the UI thread with `vt_write` on the
stack. A denied request is answered with the library's `DENIED`, so the
program knows. `crates/core` owns a `Clipboard` trait and
`ClipboardPolicy`; `crates/app` implements the trait with Win32, and a failed
`OpenClipboard` maps to `BUSY`, never a panic.

## Consequences

- `crates/core` still imports no OS API: the clipboard enters through a trait,
  and link policy is a pure function.
- Search state is `!Send` with the session and lives on the UI thread; a PTY
  reader thread never touches it.
- The bar's keys are only bare printable text, `Backspace`, `Enter`,
  `Shift+Enter` and `Escape`; every chord still goes through the binding table,
  so tab and split shortcuts work while the bar is focused.
- `ask` for OSC 52 can arrive with a later ADR once there is a way to prompt
  without re-entering the event loop.
- Regex, case-sensitive and whole-word search, link hover underline, and URLs
  that wrap across rows stay out of M10.

## The bar needs its own layer

A scene is not a single paint order: the renderer batches every solid quad and
then every glyph quad, because the two use different pipelines. A panel drawn
after a pane therefore covered the pane's cell backgrounds but not its text —
measured on the release window, sixteen grid glyph pixels came through the
find bar at `(520,48)-(620,70)` and the bar read as translucent over the
banner underneath it.

`Scene` carries an overlay boundary instead: `begin_overlay` records the
current `(solid, glyph)` counts, and the backend draws base solids, base
glyphs, overlay solids, overlay glyphs. The find bar opens the overlay layer,
so its fill, border, chevrons, text and caret all paint above the grid. The
bar's fill also moved from 12 % to 18 % toward the foreground so it reads as a
panel over any theme. Everything else — the header, cell backgrounds, the
cursor — stays in the base layer, which keeps the common frame at two draw
calls per pipeline.
