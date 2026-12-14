# State

> The current position, and the only file read at session start. Evidence
> lives in `docs/history.md`, read by offset on demand. Keep this file under
> 10 KB; the next step never moves out. Last updated: 2026-12-14

## Goal

M14 — Desktop extras (opacity/blur, scrollbar, geometry persistence, quick
terminal, auto-update, single instance) from `docs/ROADMAP.md`; no plan yet.
M13 shipped as `0.9.0` (ADR 0020); styling releases `0.9.1`–`0.9.2`
(ADR 0021).

## Now

- 0.9.2 (ADR 0021): antialiased dialog buttons and keyboard-only focus ring.
- Next: M14 (desktop extras).
- Live pitfalls: libghostty-vt applies GB9 only (extend/ZWJ attach
  leftwards); Segoe UI Emoji has no flag glyph (regional indicators read
  "R U"); ConPTY drops kitty APC/DCS before Windows 11 24H2.
- Last release: `v0.9.2` (2026-12-14, release 49337428861, CI
  49337421576), both green; `SHA256SUMS` ok, exe `tking 0.9.2`, subsystem 2.

## Milestones

One line each; the ADR holds the decision.

- M0 toolchain, vendored `libghostty-vt` 1.1.0 — ADR 0004
- M1 VT core FFI (`crates/vt-sys`) — ADR 0005
- M2 shell over ConPTY (`crates/pty`) — ADR 0006
- M3 fonts (fontdb, swash, glyph atlas) — ADR 0007
- M4 window + D3D11 renderer — ADR 0008
- M5 usable terminal (keys, IME, selection, paste, scrollback, config) — ADR 0009
- M6 Windows release `0.1.1` (installer, CI, update check) — ADR 0010
- M7 appearance `0.2.0`–`0.3.4` (themes, cursor, grid, 16 px) — ADR 0011, ADR 0013
- M8 window identity `0.3.0` (icon, title, rounded corners) — ADR 0012
- M9 tabs and splits `0.4.0` — ADR 0014
- Window header `0.5.0`–`0.5.2` (frameless, tabs in the caption) — ADR 0015
- M10 search, links, clipboard `0.6.0`–`0.6.1` (find bar overlay) — ADR 0017
- M11 shell integration and notifications `0.7.1` — ADR 0018
- M12 typography and graphics `0.8.0` (faces, ligatures, clusters, kitty images) — ADR 0019
- M13 configuration depth `0.9.0` (includes, CLI flags, theme catalog, hot reload) — ADR 0020
- Styling `0.9.1`–`0.9.2` (themed dialogs, antialiased buttons, header without a rule) — ADR 0021
## Pitfalls that still bite

Rules about the code now; the full list is in `docs/history.md`.

### Window and header

- A frameless winit window answers `HTCLIENT` everywhere: the app owns
  drag, resize (5 px edge band) and double-click maximize; DWM shadow needs
  `DwmExtendFrameIntoClientArea` 1 px margins.
- `Ui::header_layout` is the single header geometry source and
  `HeaderLayout::hit` the single hit-test; changing one side moves clicks off
  the pixels.
- The header is drawn even with one tab (it is the drag handle) and
  separates from the panes by shade alone: 5 % band, 13 % inactive tabs,
  pane background for the active tab; there is no bottom rule.

### Dialogs

- `crates/dialog` paints a frameless GDI window in the given palette (app:
  active theme, installer: Dracula) with its own modal loop;
  `WS_EX_DLGMODALFRAME` adds a 3 px white border — keep ex-style plain; set
  the title with `SetWindowTextW` after creation.
- State lives in `GWLP_USERDATA` (freed on `WM_NCDESTROY`); the chosen index
  returns via `Rc<Cell<Option<usize>>>`.
- No Win32 integration tests (user decision 2026-12-14): unit-test pure
  colors, verify with `PrintWindow` shots.

### Panes and layout

- `Workspace::visible_rects` returns one full-area rect when zoomed; hidden
  panes keep their old grid size until the next layout pass.
- `HashMap<PaneId, Surface>` cannot yield several `&mut Session`s via
  `get_mut`; build the frame from `iter_mut()` filtered by the visible rects.
- Keys, the wheel and a new selection go to the focused pane; a press
  focuses the pane under the pointer first.
- `close_surface` closes the pane, then its tab, then the window; a live
  child asks through the themed close dialog, and a child that exits on its own keeps
  its pane with `(exited)` in the tab title.

### Rendering

- The glyph atlas is shared by every pane and the header: an overflow clears
  it and rebuilds the whole frame, or earlier panes' UVs go stale.
- `GlyphAtlas` shelf heights round up to 4 px and spaces are cached as
  zero-size entries; otherwise a 1024² atlas fills after ~92 glyphs. Its
  coordinates are valid only for the generation that produced them (`Ui`
  bumps `atlas_generation` on insert, clear and DPI change).
- The swap chain presents with interval 0: `Present(1)` blocks the UI thread
  (~20 ms per frame under RDP). See ADR 0013.
- A scene paints in layers: base solids, then base glyphs. Overlays (the
  find bar) call `Scene::begin_overlay` first, or they look translucent
  over text.
- `cargo build --release` builds only the libraries; the window comes from
  `-p tking-app`, and a stale `target/release/tking.exe` shows an old frame.

### Search, links and clipboard

- `Search` lives on the UI thread bound to its terminal; a `GhosttySelection`
  from `SELECTED_MATCH`/`VIEWPORT_MATCHES` dies on the next mutating call, so
  convert it to viewport coordinates immediately.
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

- `Config::set` is the only parser for file lines and `--key=value`;
  `config-file` is intercepted by `ConfigLoad::feed` before the call.
- Line order matters: `theme = X` replaces the theme at its line; later
  color lines live in `ThemeOverrides` so a light/dark pair re-resolves
  without the file. `theme_name`, `theme_pair` and the overrides take part
  in `Config` equality, so `to_text` prints `theme` only when one was set.
- `build.rs` generates the catalog from `crates/core/themes/*.conf`; a new
  built-in theme is a file, and user themes in `%APPDATA%\tking\themes` win
  over built-ins.
- The stat poll sits at the top of `about_to_wait` and every branch must
  schedule `config_check_at`, or the unfocused branch freezes reloads; the
  stamp updates before a reload, or a broken file prints every second.
- `--show-config` and `--list-themes` print after `attach_console`; the
  release build is window-subsystem.

### Build and dependencies

- **`windows` stays 0.58** and `windows-sys` 0.60.x: 0.61+ needs
  `windows-link`/`dlltool` (missing here); wgpu is out (no D3D11 backend,
  DX12 needs 0.62). See ADR 0008.
- `Session` is `!Send` (callback closures and a raw userdata pointer): it
  lives on the UI thread, and a PTY reader thread only forwards bytes
  through `EventLoopProxy`.
- `UiConfig` is not `Copy` (`Option<String>`); build it once and pass by value.
- Release builds need `ghostty-vt.dll` next to `tking.exe`; `vt-sys` copies
  it into the profile directory.
- Any new CLI flag must run after `attach_console`, or its output has no
  handle (release builds are window-subsystem).

### Shell integration

- Windows PowerShell 5.1 clears the screen (`ESC[2J`) on the first prompt
  *after* its marks, and libghostty-vt drops the row's prompt with the cells;
  prompt rows live in `Session::prompt_rows` (stream: `docs/plans/m11.md`).
- `OSC 133;A` starts a fresh line off the left margin, so a mark written
  after the prompt text lands a row below; the script writes `9;9` and
  `133;A` from the prompt function (before text) and `133;D`/`133;B` from
  the read-line wrapper.
- Default PowerShell 5.1 policy `Restricted` refuses a `.ps1` in `%APPDATA%`;
  `-EncodedCommand` works. The integration travels as base64 UTF-16LE.
- `PSConsoleHostReadLine` may not exist at load; the wrapper installs from
  the first prompt, and the script otherwise writes marks from the prompt
  function (no `C`).
- PowerShell and `cmd` title their window with their own exe path at startup;
  `tab_title` ignores such a title. A prompt row whose first cell is blank is
  skipped when painting bars, so a `cls` leaves no bars on empty rows.

### Process and verification

- `cargo fmt --check && … ; echo DONE` reports success whatever the chain
  did; run checks separately or end with `&& echo OK`.
- Synthetic input does not reach the window here (input desktop disconnected)
  and `CopyFromScreen` fails: post `WM_*` messages and capture with
  `PrintWindow(hwnd, hdc, 2)`. Posted keys lose winit's character for the
  first press, so chords, the taskbar and toasts stay manual.
- CI (GNU host + MinGW on `windows-latest`) cannot be exercised locally; the
  first real run is a push.
- Release assets are immutable per tag: a changed build needs a new version
  and tag; a red release run leaves its tag — check the run first.
- The repository is private: `releases/latest` answers 404 without a token;
  the update check treats 404 as "no release".
- Windows PowerShell 5.1 writes UTF-8 with a BOM; `Config::parse` strips it.
