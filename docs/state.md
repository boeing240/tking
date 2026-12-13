# State

> The current position, and the only file read at session start. Evidence
> lives in `docs/history.md`, read by offset on demand. Keep this file under
> 10 KB; the next step never moves out. Last updated: 2026-12-13

## Goal

M14 — Desktop extras (opacity/blur, scrollbar, geometry persistence,
quick terminal, auto-update, single instance) from `docs/ROADMAP.md`; no plan
yet. M13 shipped as `0.9.0` (ADR 0020).

## Now

- M13 is complete as `0.9.0` (ADR 0020): `Config::set` serves files,
  includes and flags, 75 generated themes plus user themes, a live
  light/dark pair and a 1 s stat poll that reloads the running window.
- Next step: M14 (desktop extras) from `docs/ROADMAP.md`.
- Live pitfalls: the vendored libghostty-vt applies GB9 only (extend and ZWJ
  attach leftwards); Segoe UI Emoji has no flag glyph, so regional
  indicators read "R U"; ConPTY drops kitty APC/DCS on Windows 11 23H2 and
  earlier, so images only arrive on 24H2+.
- Last release: `v0.9.0` (2026-12-13, run 49160806964), release run green,
  zip + installer + `SHA256SUMS` uploaded and checked; the unpacked exe
  reports `tking 0.9.0`, subsystem 2 and one window.

## Milestones

One line each; the ADR holds the decision.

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
- M11 shell integration and notifications `0.7.1` — ADR 0018
- M12 typography and graphics `0.8.0` (faces, ligatures, clusters, kitty images) — ADR 0019
- M13 configuration depth `0.9.0` (includes, CLI flags, theme catalog, hot reload) — ADR 0020
## Pitfalls that still bite

Rules about the code as it is now. The full list is in `docs/history.md`.

### Window and header

- A frameless winit window answers `HTCLIENT` everywhere, so the app owns
  drag, resize (5 px edge band) and double-click maximize; the DWM shadow
  needs `DwmExtendFrameIntoClientArea` with 1 px margins.
- `Ui::header_layout` is the single source of header geometry and
  `HeaderLayout::hit` the single hit-test; changing one side only moves
  clicks off the pixels.
- The header is drawn even with one tab: it is also the window's drag handle.

### Panes and layout

- `Workspace::visible_rects` returns one full-area rect when zoomed; hidden
  panes keep their old grid size until the next layout pass.
- `HashMap<PaneId, Surface>` cannot hand out several `&mut Session`s through
  `get_mut` in a loop; build the frame from `iter_mut()` filtered by the
  visible rects.
- Keys, the wheel and a new selection go to the focused pane; a press
  focuses the pane under the pointer first.
- `close_surface` closes the pane, then its tab, then the window; a live
  child asks through `MessageBoxW`, and a child that exits on its own keeps
  its pane with `(exited)` in the tab title.

### Rendering

- The glyph atlas is shared by every pane and the header: an overflow clears
  it and rebuilds the whole frame, or earlier panes' UVs go stale.
- `GlyphAtlas` shelf heights round up to 4 px and spaces are cached as
  zero-size entries; otherwise a 1024² atlas fills after ~92 glyphs.
- The swap chain presents with interval 0: `Present(1)` blocks the UI thread
  (~20 ms per frame under RDP). See ADR 0013.
- `GlyphAtlas` coordinates are only valid for the generation that produced
  them; `Ui` bumps `atlas_generation` on insert, clear and DPI change.
- A scene paints in layers, not in push order: every base solid, then every
  base glyph. Anything that must cover text (the find bar) calls
  `Scene::begin_overlay` first, or it looks translucent over that text.
- `cargo build --release` builds only the libraries; the window comes from
  `-p tking-app`, and a stale `target/release/tking.exe` shows an old frame.

### Search, links and clipboard

- `Search` is bound to its terminal and lives on the UI thread; a
  `GhosttySelection` from `SELECTED_MATCH`/`VIEWPORT_MATCHES` dies on the next
  mutating call, so it is converted to viewport coordinates immediately.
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
- Empty cells have no text (the graphemes buffer reports length 0); a wide
  character's trailing cell is empty, so style runs break there.
- `ghostty_tracked_grid_ref_snapshot(ref, out)` takes **no terminal**; a drag
  anchor must be tracked, because plain refs die on the next mutating call.
- A selection highlight must swap **resolved** colors; swapping `StyleColor`
  values does nothing when both are `None`.
- `Ctrl+Shift+C` never reaches the window on this machine; `Ctrl+Insert` is a
  default copy binding for that reason.
- IME composition is wired (`set_ime_allowed`, `Ime::Commit`) but no real CJK
  IME has been run against it.

### Config and themes

- `Config::set` is the only parser: a file line and `--key=value` go through
  it alike, so a new key is one match arm. A key that needs context
  (`config-file`) is intercepted by `ConfigLoad::feed` before the call.
- Line order matters: `theme = X` replaces the whole theme at its line, and
  color lines after it live in `ThemeOverrides` so a light/dark pair resolves
  again without the file. `theme_name`, `theme_pair` and the overrides take
  part in `Config` equality, so `to_text` prints a `theme` line only when one
  was set.
- `build.rs` generates the catalog from `crates/core/themes/*.conf`; a new
  built-in theme is a file, `THEME_NAMES` is gone, and user themes in
  `%APPDATA%\tking\themes` win over built-ins.
- The stat poll sits at the top of `about_to_wait` and every branch must
  schedule `config_check_at`, or the unfocused branch freezes reloads; the
  stamp updates before a reload, or a broken file prints every second.
- `--show-config` and `--list-themes` print after `attach_console`; the
  release build is window-subsystem.

### Build and dependencies

- **`windows` must stay at 0.58** and `windows-sys` at 0.60.x: 0.61+ goes
  through `windows-link`/`dlltool`, which this host lacks; wgpu is out (no
  D3D11 backend, DX12 needs 0.62). See ADR 0008.
- `Session` is `!Send` (callback closures and a raw userdata pointer): it
  lives on the UI thread, and a PTY reader thread only forwards bytes
  through `EventLoopProxy`.
- `UiConfig` is not `Copy` (it holds `Option<String>`); build it once and
  pass it by value.
- Release builds need `ghostty-vt.dll` next to `tking.exe`; the `vt-sys`
  build script copies it into the cargo profile directory.
- Any new CLI flag must run after `attach_console`, or its output has no
  handle (release builds are window-subsystem).

### Shell integration

- Windows PowerShell 5.1 clears the screen (`ESC[2J`) on the first prompt
  *after* writing its marks, and libghostty-vt drops the row's semantic
  prompt with the cells; prompt rows live in `Session::prompt_rows`, not in
  cell state (measured stream: `docs/plans/m11.md`).
- `OSC 133;A` starts a fresh line off the left margin, so a mark written
  *after* the prompt text lands a row below it. The script writes `9;9` and
  `133;A` from the prompt function (before the text) and `133;D`/`133;B` from
  the read-line wrapper (after it).
- Default Windows PowerShell 5.1 has execution policy `Restricted`: a `.ps1`
  in `%APPDATA%` is refused, `-EncodedCommand` is not. The integration
  travels as base64 UTF-16LE on the command line.
- `PSConsoleHostReadLine` may not exist at load time; the wrapper is
  installed from the first prompt, and the script otherwise writes the marks
  from the prompt function (no `C`).
- PowerShell and `cmd` title their window with their own exe path at startup;
  `tab_title` ignores such a title. A prompt row whose first cell is blank is
  skipped when painting bars, so a `cls` leaves no bars on empty rows.

### Process and verification

- `cargo fmt --check && … ; echo DONE` reports success whatever the chain
  did; run each check on its own or end with `&& echo OK`.
- Synthetic input does not reach the window here (the input desktop is
  disconnected) and `CopyFromScreen` fails: drive posted `WM_*` messages and
  capture with `PrintWindow(hwnd, hdc, 2)`. Posted keys lose winit's
  character for the first press, so real chords, the taskbar and a toast stay
  manual checks.
- CI (GNU host + MinGW on `windows-latest`) cannot be exercised locally; the
  first real run is a push.
- Release assets are immutable per tag: a changed build means a new version
  and tag. A red release run leaves its tag behind — check the run before
  calling a release done.
- The repository is private: `releases/latest` answers 404 without a token,
  and the update check treats 404 as "no release".
- Windows PowerShell 5.1 writes UTF-8 with a BOM; `Config::parse` strips it.
