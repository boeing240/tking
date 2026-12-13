# State

> The current position, and the only file read at session start. Evidence
> (run ids, measurements, checksums, screenshots) lives in `docs/history.md`
> and is read by offset on demand. Keep this file under 10 KB: if it grows,
> move evidence out, never the next step.
> Last updated: 2026-12-13

## Goal

M10 — Search, links, clipboard: a find bar over the scrollback with match
highlights and next/prev, OSC 8 hyperlinks with Ctrl+Click, and OSC 52
read/write behind a consent policy. The Ghostty gap analysis and the
milestones after it are in `docs/plans/ghostty-parity.md`.

## Now

- M10 is implemented, tested and published as `0.6.0`; `0.6.1` fixes the find
  bar, which read as translucent because grid glyphs painted over its fill.
- Next step: pick M11 (shell integration) from `docs/ROADMAP.md`; the manual
  pass for `ctrl+shift+f`, `Ctrl+Click` and an OSC 52 program still needs an
  interactive desktop.
- Last release: `v0.6.1` (2026-12-13) with `tking-0.6.1-x86_64-pc-windows-gnu.zip`,
  `tking-setup-0.6.1.exe` and `SHA256SUMS`.

## Milestones

One line each: the ADR holds the decision, `docs/history.md` the evidence.

- M0 toolchain, vendored `libghostty-vt` 1.1.0 — ADR 0004
- M1 VT core FFI (`crates/vt-sys`) — ADR 0005
- M2 shell over ConPTY (`crates/pty`) — ADR 0006
- M3 fonts (fontdb, swash, glyph atlas) — ADR 0007
- M4 window + D3D11 renderer — ADR 0008
- M5 usable terminal (keys, IME, selection, paste, scrollback, config) — ADR 0009
- M6 Windows release `0.1.1` (installer, CI, update check) — ADR 0010
- M7 appearance `0.2.0`–`0.3.4` (themes, cursor, grid snapping, 16 px) — ADR 0011, ADR 0013
- M8 window identity `0.3.0` (icon, title, rounded corners) — ADR 0012
- M9 tabs and splits `0.4.0` — ADR 0014
- Window header `0.5.0`–`0.5.2` (frameless, tabs in the caption) — ADR 0015
- M10 search, links, clipboard `0.6.0`–`0.6.1` (overlay layer for the bar) — ADR 0017

## Pitfalls that still bite

Rules about the code as it is now. The full list, including everything that
is history, is in `docs/history.md`.

### Window and header

- A frameless winit window answers `HTCLIENT` for every point, so the app
  owns drag (empty header), resize (5 px edge band) and double-click
  maximize; DWM's shadow needs `DwmExtendFrameIntoClientArea` with 1 px
  margins.
- `Ui::header_layout` is the single source of header geometry and
  `HeaderLayout::hit` the single hit-test; changing one side only moves
  clicks off the pixels.
- The header is drawn even with one tab: it is also the window's drag handle.

### Panes and layout

- `Workspace::visible_rects` returns one full-area rect when zoomed; hidden
  tabs and zoomed-out panes keep their old grid size until the next layout
  pass (tab switch, unzoom, window resize, font change).
- `HashMap<PaneId, Surface>` cannot hand out several `&mut Session`s through
  `get_mut` in a loop; build the frame from `iter_mut()` filtered by the
  visible rects.
- Keys go to the focused pane only; a mouse press focuses the pane under the
  pointer before starting a selection, and the wheel scrolls that pane.
- `close_surface` closes the pane, then its tab, then the window; a live
  child asks through `MessageBoxW`, and a child that exits on its own keeps
  its pane with `(exited)` in the tab title.

### Rendering

- The glyph atlas is shared by all panes and the header: an overflow clears
  it and rebuilds the whole frame, never one pane, or earlier panes' UVs go
  stale.
- `GlyphAtlas` shelf heights round up to 4 px and spaces are cached as
  zero-size entries; without that a 1024² atlas fills after ~92 glyphs and a
  frame re-rasterizes ~300 glyphs (33 ms).
- The swap chain presents with interval 0: `Present(1)` blocks the UI thread
  (~20 ms per frame under RDP). See ADR 0013.
- `GlyphAtlas` coordinates are only valid for the generation that produced
  them; `Ui` bumps `atlas_generation` on insert, clear and DPI change.
- A scene paints in layers, not in push order: the backend draws every base
  solid, then every base glyph, so a panel pushed after a pane covers its cell
  backgrounds but not its text. Anything that must cover text (the find bar
  today) calls `Scene::begin_overlay` first; forgetting it makes the panel
  look translucent over whatever text sits under it.
- `cargo build --release` builds only the workspace's `default-members`
  (libraries); the window comes from `cargo build --release -p tking-app`, and
  a stale `target/release/tking.exe` will happily show an old frame.

### Search, links and clipboard

- `Search` is bound to its terminal: create it, set the needle, feed and tick
  on the UI thread only; a `GhosttySelection` from `SELECTED_MATCH` or
  `VIEWPORT_MATCHES` dies on the next mutating terminal call, so it is
  converted to viewport coordinates immediately.
- `search_set` touches the terminal, so it must not run while a render borrow
  of the session is alive; `Session::feed` refreshes the search itself.
- Clipboard callbacks run inside `vt_write`: they must reply exactly once
  before returning and must never call back into the terminal. `OpenClipboard`
  can fail while another process holds it — that maps to `BUSY`.
- OSC 8 URIs and plain URLs are untrusted: cap the length, decode lossily and
  check the scheme (`http`, `https`, `mailto`) before `ShellExecuteW`.
- `Ui::find_bar_layout` is the single source of the bar's geometry and
  `FindBarLayout::hit` its hit-test; the bar is an overlay and must never
  resize the grid.
- Posted `WM_KEYDOWN` messages do not carry winit's modifier state, so a
  synthetic chord arrives as plain text; real chords still need a manual pass.

### Input and vt

- `KeyInput.unshifted` must come from `key_without_modifiers()`; without it
  the Kitty encoder drops a modified key that carries no text (Ctrl+D).
- Empty cells have codepoint 0 — use `GHOSTTY_CELL_DATA_HAS_TEXT`; a wide
  character's trailing cell is empty, so style runs break there.
- `ghostty_tracked_grid_ref_snapshot(ref, out)` takes **no terminal**; a drag
  anchor must be tracked, because plain refs die on the next mutating call.
- A selection highlight must swap **resolved** colors; swapping `StyleColor`
  values does nothing when both are `None`.
- `Ctrl+Shift+C` never reaches the window on this machine; `Ctrl+Insert` is a
  default copy binding for that reason.
- IME composition is wired (`set_ime_allowed`, `Ime::Commit`) but no real CJK
  IME has been run against it.

### Build and dependencies

- **`windows` must stay at 0.58** and `windows-sys` at 0.60.x: 0.61+ goes
  through `windows-link`/`dlltool`, which this host lacks; wgpu is out (no
  D3D11 backend, DX12 needs 0.62). See ADR 0008.
- `Session` is `!Send` (callback closures and a raw userdata pointer): it
  lives on the UI thread, and a PTY reader thread only forwards bytes
  through `EventLoopProxy`.
- `UiConfig` is not `Copy` (it holds `Option<String>`); build it once and
  pass it by value.
- A theme is applied once at startup: OSC 4/10/11/12 still override it, but
  editing the config needs a restart.
- Release builds need `ghostty-vt.dll` next to `tking.exe`; the `vt-sys`
  build script copies it into the cargo profile directory.
- Any new CLI flag must run after `attach_console`, or its output has no
  handle (release builds are window-subsystem).

### Process and verification

- `cargo fmt --check && … ; echo DONE` reports success whatever the chain
  did; run each check on its own or end with `&& echo OK`.
- Synthetic input does not reach the window in this session (`foreground=0`,
  input desktop disconnected); drive posted `WM_*` messages or use
  `PrintWindow(hwnd, hdc, 2)` for captures. Real chords need a manual check.
- CI (GNU host + MinGW on `windows-latest`) cannot be exercised locally; the
  first real run is a push.
- Release assets are immutable per tag: a changed build means a new version
  and tag. A red release run leaves its tag behind — check the run before
  calling a release done.
- The repository is private: `releases/latest` answers 404 without a token,
  and the update check treats 404 as "no release".
- Windows PowerShell 5.1 writes UTF-8 with a BOM; `Config::parse` strips it.

## Reading map

- `docs/architecture.md` — layering, data flow, input, selection, config,
  release, renderer, threading. Read the one `##` section a task touches.
- `docs/decisions/` — one ADR per area (0001–0016); open the one a task
  cites, not the recent ones by habit.
- `docs/history.md` — per-milestone evidence and the full pitfall archive.
- `docs/plans/` — per-milestone plans; `ghostty-parity.md` is the gap list.
