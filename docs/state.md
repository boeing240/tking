# State

> The current position, and the only file read at session start. Evidence
> lives in `docs/history.md`, read by offset on demand. Keep this file under
> 10 KB; the next step never moves out. Last updated: 2026-12-14

## Goal

M14 — Desktop extras is complete (`0.10.0`, ADR 0022): state/session
restore, scrollbar, opacity/blur/background image, single instance, quick
terminal and silent auto-update. Next milestone not picked; choose from the
Backlog in `docs/ROADMAP.md` when asked.

## Now

- M14 code, docs and release `v0.10.0` done (release 49358026558, CI
  49358019830, both green); evidence in `docs/history.md`.
- Live pitfalls: libghostty-vt applies GB9 only (extend/ZWJ attach
  leftwards); Segoe UI Emoji has no flag glyph; ConPTY drops kitty APC/DCS
  before Windows 11 24H2.
- Last release: `v0.10.0` (2026-12-14), `SHA256SUMS` ok, exe `tking 0.10.0`,
  subsystem 2; installer `--wait-pid`/`--launch` and uninstall verified.

## Milestones

One line each; the ADR holds the decision.

- M0 toolchain, vendored `libghostty-vt` 1.1.0 — ADR 0004
- M1 VT core FFI (`crates/vt-sys`) — ADR 0005
- M2 shell over ConPTY (`crates/pty`) — ADR 0006
- M3 fonts (fontdb, swash, glyph atlas) — ADR 0007
- M4 window + D3D11 renderer — ADR 0008
- M5 usable terminal — ADR 0009
- M6 Windows release `0.1.1` — ADR 0010
- M7 appearance `0.2.0`–`0.3.4` — ADR 0011, ADR 0013
- M8 window identity `0.3.0` — ADR 0012
- M9 tabs and splits `0.4.0` — ADR 0014
- Window header `0.5.0`–`0.5.2` — ADR 0015
- M10 search, links, clipboard `0.6.0`–`0.6.1` — ADR 0017
- M11 shell integration and notifications `0.7.1` — ADR 0018
- M12 typography and graphics `0.8.0` — ADR 0019
- M13 configuration depth `0.9.0` — ADR 0020
- Styling `0.9.1`–`0.9.2` — ADR 0021
- M14 desktop extras `0.10.0` — ADR 0022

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

### Desktop extras

- `winit` caches `VISIBLE`: show/hide the quick window through
  `Window::set_visible`, not Win32 `ShowWindow`, or `set_visible(false)` is
  a no-op.
- The state file `%APPDATA%\tking\state` is written only by a clean exit;
  post `WM_CLOSE` to the main window in tests.
- Swap chain is DirectComposition with premultiplied alpha: clear alpha is
  `background-opacity`, base solids scale, overlays stay 1.0; `PrintWindow`
  is opaque, so translucency/blur need a human look.
- `RegisterHotKey(None, …)` posts `WM_HOTKEY` to the thread queue; synthetic
  input does not reach it here, so post `WM_HOTKEY` (wParam 1) to the
  process threads.
- `WinHTTP` needs `WINHTTP_OPTION_REDIRECT_POLICY_ALWAYS` for GitHub asset
  redirects; session and connect handles must outlive the request.
- `tking-setup --wait-pid=N` waits before copying; `--launch` starts the
  installed exe without the prompt.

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
  coordinates are valid only for the generation that produced them.
- The swap chain presents with interval 0: `Present(1)` blocks the UI thread
  (~20 ms per frame under RDP). See ADR 0013.
- A scene paints in layers: base solids, then base glyphs. Overlays (the
  find bar, the scrollbar) call `Scene::begin_overlay` first, or they look
  translucent over text.
- `cargo build --release` builds only the libraries; the window comes from
  `-p tking-app`, and a stale `target/release/tking.exe` shows an old frame.

### Search, links and clipboard

- `Search` lives on the UI thread bound to its terminal; a `GhosttySelection`
  from `SELECTED_MATCH`/`VIEWPORT_MATCHES` dies on the next mutating call —
  convert to viewport coordinates immediately. `search_set` must not run
  under a render borrow (`Session::feed` refreshes the search).
- Clipboard callbacks run inside `vt_write`: reply exactly once, never call
  back into the terminal; `OpenClipboard` busy maps to `BUSY`.
- OSC 8 and plain URLs are untrusted: cap the length, check the scheme
  (`http`, `https`, `mailto`) before `ShellExecuteW`.
- `Ui::find_bar_layout` is the one geometry source and `FindBarLayout::hit`
  the hit-test; the bar is an overlay and never resizes the grid.
- Posted `WM_KEYDOWN` lacks winit's modifiers, so a synthetic chord arrives
  as plain text.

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
  color lines live in `ThemeOverrides` so a light/dark pair re-resolves.
  `theme_name`, `theme_pair` and overrides take part in `Config` equality.
- `build.rs` generates the catalog from `crates/core/themes/*.conf`; a new
  built-in theme is a file, and user themes in `%APPDATA%\tking\themes` win
  over built-ins.
- The stat poll sits at the top of `about_to_wait` and every branch must
  schedule `config_check_at`, or the unfocused branch freezes reloads; the
  stamp updates before a reload, or a broken file prints every second.
- `--show-config` and `--list-themes` print after `attach_console`; the
  release build is window-subsystem.
- A `global:` keybind may only name `toggle_quick_terminal`; it replaces the
  previous global chord and `action_for` skips global bindings.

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

- PowerShell 5.1 clears the screen (`ESC[2J`) on the first prompt after its
  marks and libghostty-vt drops the row's prompt with the cells; prompt rows
  live in `Session::prompt_rows` (`docs/plans/m11.md`).
- `OSC 133;A` starts a fresh line off the left margin; the script writes
  `9;9` and `133;A` from the prompt function and `133;D`/`133;B` from a
  `PSConsoleHostReadLine` wrapper (which may not exist at load).
- Policy `Restricted` refuses a `.ps1` in `%APPDATA%`; `-EncodedCommand`
  carries the base64 UTF-16LE script.
- PowerShell and `cmd` title the window with their own exe path at startup;
  `tab_title` ignores that. A prompt row whose first cell is blank is
  skipped when painting bars.

### Process and verification

- `cargo fmt --check && … ; echo DONE` reports success whatever the chain
  did; run checks separately or end with `&& echo OK`.
- Synthetic input does not reach the window here (input desktop disconnected)
  and `CopyFromScreen` fails: post `WM_*` messages and capture with
  `PrintWindow(hwnd, hdc, 2)`; chords, the taskbar and toasts stay manual.
- CI (GNU host + MinGW on `windows-latest`) cannot be exercised locally; the
  first real run is a push.
- Release assets are immutable per tag: a changed build needs a new version
  and tag; a red release run leaves its tag — check the run first.
- The repository is public: `releases/latest` and asset downloads work
  anonymously; the update check treats 404 as "no release".
- Windows PowerShell 5.1 writes UTF-8 with a BOM; `Config::parse` strips it.
