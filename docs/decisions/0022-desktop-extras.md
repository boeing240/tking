# 0022 — Desktop extras: state, scrollbar, translucency, quick terminal, updates

Date: 2026-12-14
Status: accepted

## Context

M13 finished configuration; M14 adds the desktop-facing extras: window
geometry and session restore, scrollbar, translucency/blur/background
picture, single instance, quick terminal and silent auto-update.
`docs/plans/m14.md` holds the approved plan and decisions 1–9; this ADR
records what was built and why.

## Decision

**State file.** `%APPDATA%\tking\state` (version 1, line-based `key = value`,
atomic temp + rename) holds the window geometry (`window-x/y/width/height/
maximized`) and the workspace snapshot (`active-tab`, one
`tab = <focused> <tree>` line with `leaf "cwd"` or
`[H|V ratio first second]`, escaped strings). `crates/core/src/state.rs` is
pure and unit-tested. Restore validates geometry against the monitor work
area (`fit_to_work_area`: an off-screen position falls back to the default
placement, a size below 2×2 cells clamps); `window-save-state =
always|never` (default `always`) and `session-restore` (default `true`)
gate saving and restoring separately. Only a clean exit writes state; a
restored pane spawns in its saved cwd when that directory exists.

**Session snapshot is the tree, not contents.** `SplitTree::shape` /
`from_shape` and `Workspace::snapshot` / `restore` with `TreeShape`,
`TabSnapshot`, `WorkspaceSnapshot` and `RestoredWorkspace` in
`crates/core/src/layout.rs`. Split ratios clamp to 0.05..0.95; restored
leaves get fresh `PaneId`s.

**Scrollbar.** `scrollbar_layout` in `crates/ui/src/frame.rs` is the single
geometry and hit-test source (`ScrollbarHit::Thumb` / `Track(fraction)`):
6 logical px wide at the pane's right edge, hidden when `total <= len`,
drawn after `Scene::begin_overlay()` with colors blended from the theme.
Dragging maps the pointer to a row through `Session::scroll_to(row)` (new
`vt-sys` wrapper over `ghostty_terminal_scroll_viewport`). `scrollbar = true`
default.

**Translucency, blur, background picture.** The swap chain moved from
`CreateSwapChainForHwnd` to DirectComposition (`CreateSwapChainForComposition`
with an `IDCompositionDevice`/`Target`/`Visual`, `DXGI_ALPHA_MODE_PREMULTIPLIED`,
`FLIP_SEQUENTIAL`, window `with_transparent(true)`). Shaders output
premultiplied alpha and the blend state is `ONE / INV_SRC_ALPHA`; the clear
color carries `background-opacity` in alpha; solids are split into a base
layer scaled by opacity and an overlay layer at 1.0. `background-image` is
decoded by WIC (`crates/app/src/background.rs`, 32bpp RGBA, 8192² and 64 M
pixel caps), cover-fitted and drawn as a quad with `background-image-opacity`
between the clear and the grid. `background-blur = true` sets
`DwmEnableBlurBehindWindow` with a full-window region (updated on resize).
Hot reload diffs opacity, image and blur. Acrylic
(`SetWindowCompositionAttribute`) stays out of scope.

**Single instance.** `crates/app/src/instance.rs`: a `Local\boeing240-tking`
mutex plus a `\\.\pipe\boeing240-tking` byte pipe carrying `Activate` /
`NewTab`. A second launch sends a command and exits 0; the first instance
listens on a thread and forwards the command through the event-loop proxy.
`--new-tab` opens a tab in the running window (CLI flag, cannot combine
with another action). No jumplist (removed from the plan).

**Quick terminal.** A `global:` keybind prefix registers the chord with
`RegisterHotKey` on a dedicated message-loop thread
(`crates/app/src/hotkey.rs`: `WM_HOTKEY` → `UserEvent::ToggleQuickTerminal`;
a reload re-registers through `PostThreadMessageW(WM_APP)`). Default
`global:ctrl+backquote=toggle_quick_terminal`; `grave` is an alias for
`backquote`, and only `toggle_quick_terminal` may be global. `App` keeps
`HashMap<WindowId, State>` with roles `Main`/`Quick`: the quick window is
skip-taskbar, undecorated, hidden at creation and top-docked (top half of
the work area of the monitor under the pointer), has no header
(`Ui::set_header_height(0)`, `Frame.header = None`), one workspace, no state
save/restore and no update check. Toggling shows/hides; losing focus hides
when `quick-terminal-autohide = true` (default); closing hides; `new_tab`
is ignored.

**Auto-update.** `crates/core/src/update.rs` gains `Release`, `Asset`,
`parse_release` (scanner over the GitHub JSON: `tag_name` and
`assets[].name` / `browser_download_url`), `Release::installer()`
(`tking-setup-<version>.exe`), `checksums()` (`SHA256SUMS`) and
`checksum_for`. `crates/app/src/update.rs` adds `prepare(url)`: check,
download `SHA256SUMS`, download the installer with WinHTTP streaming
(redirects enabled, 128 MB cap) to `%LOCALAPPDATA%\tking\updates\`, verify
SHA-256 with `sha2`, reusing a cached file whose hash already matches.
`auto-update = false` default; when true the startup check also prepares
the installer and asks through the themed dialog
(`dialog::confirm_update`). Accepting spawns
`tking-setup-<ver>.exe /S --wait-pid=<pid> --launch` and quits so the
installer can replace files. `crates/setup` understands `--wait-pid=N`
(wait up to 30 s for that process before copying) and `--launch` (start the
installed `tking.exe`, skipping the interactive prompt). A release without
the setup or checksum asset keeps the title-only notice.

## Verification

- `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D
  warnings`, `cargo test --workspace` green.
- Unit tests: state round-trip/clamp/off-screen; snapshot/restore; scrollbar
  geometry and hit; opacity and background-image offscreen tests; hotkey
  spec mapping; release asset parsing and checksum lookup; SHA-256 of a
  file; CLI `--new-tab`; setup flag parsing.
- Real windows (`PrintWindow`, temp `APPDATA`): state restore with two tabs,
  three panes and saved cwds plus geometry; scrollbar visible at 300 lines;
  background image behind the grid; second launch exits 0 with one process
  and `--new-tab` adds a tab; quick terminal via posted `WM_HOTKEY` opens at
  0,0 1920×516 with the PowerShell prompt and no header, toggles hidden and
  `WM_CLOSE` hides without exiting; auto-update against a local HTTP fixture
  downloaded `tking-setup-0.10.0.exe`, hash matched, the themed dialog was
  captured and dismissing kept the app alive.
- Not verified on this host: a real global chord keypress (synthetic input
  does not reach the window), visual translucency/blur against the desktop
  (`PrintWindow` composites opaque), autohide on real focus loss.

## Pitfalls

- `winit` tracks `VISIBLE` in its cached window flags; showing the quick
  window with Win32 `ShowWindow` leaves the cache stale, so a later
  `set_visible(false)` becomes a no-op. Show and hide through
  `Window::set_visible`.
- `WinHTTP` needs `WINHTTP_OPTION_REDIRECT_POLICY_ALWAYS` for GitHub asset
  redirects; the session and connect handles must outlive the request.
- `--wait-pid` must run before the installer copies files, or the running
  exe is locked.
