# History

Evidence behind `docs/state.md`: what each milestone shipped, how it was
verified, and the pitfalls that were learned the hard way. This file is
append-only and is **not** read at session start — read a section by offset
when a past run, measurement or fix is actually needed.

Decisions live in `docs/decisions/`; the current state lives in
`docs/state.md`; per-milestone plans live in `docs/plans/`.

## Milestones

- [x] Approach decided: own GUI on `libghostty-vt` (ADR 0001, ADR 0002)
- [x] Repository skeleton, docs, private GitHub repo `boeing240/tking`
- [x] **M0**: toolchain + vendored core (ADR 0004)
- [x] **M1**: VT core FFI (terminal, render state, styles, cursor, encoders)
- [x] **M2**: shell over ConPTY (ADR 0006)
- [x] **M3**: fonts (ADR 0007)
- [x] **M4**: window + D3D11 renderer (ADR 0008)
- [x] **M5**: usable terminal (ADR 0009)
- [x] **M6**: Windows release (ADR 0010)
  - Version `0.1.1`; `tking --version`, `--help`, `--check-update`.
  - `tking-core::update`: `Version` parse/compare and `release_tag`
    (JSON scanner), 7 tests; config keys `update-check`, `update-url`.
  - `crates/app::update`: WinHTTP GET with 5 s timeouts, background thread at
    startup, `— update X available` in the title, silent failures; 4 tests
    against a local HTTP stub (200/404/500).
  - `xtask`: `package` (stage + zip), `setup` (payload-embedded installer),
    `checksums`, `release`, `sign` (signtool or PowerShell).
  - `crates/setup`: per-user install to `%LOCALAPPDATA%\Programs\tking`,
    Start Menu shortcut via `IShellLinkW`, `HKCU` uninstall entry, silent and
    `--dir` flags, uninstall through a `%TEMP%` helper.
  - CI: `.github/workflows/ci.yml` (fmt, clippy, tests) and `release.yml`
    (tag/manual build, optional signing, GitHub Release).
  - Release publishing fixed: `release.yml` creates or updates the GitHub
    Release on `workflow_dispatch` too (`v{version}` from `Cargo.toml`),
    not only on a tag push; the installer hides its own console on a
    double-click, shows a message box and offers to launch tking, and
    `--uninstall` refuses a directory without `tking.exe`.
  - Verified: dispatch run 48987211580 published `v0.1.0` with the zip, the
    setup exe and `SHA256SUMS`; the downloaded assets pass `sha256sum -c`;
    install from the release asset creates files, shortcut and uninstall
    entry; a double-click shows the message box and launches tking;
    uninstall leaves nothing behind.
  - One window: `tking.exe` is a window-subsystem binary in release builds
    (`windows_subsystem = "windows"`), so Windows no longer adds a console
    next to the terminal window; the CLI flags attach to the parent console
    (`AttachConsole` + `CONOUT$`) so `--version`, `--help` and
    `--check-update` still print, and a startup failure shows a message box
    instead of vanishing.
  - Installer PATH: the install directory is appended to the user `PATH`
    (`HKCU\Environment`, `REG_EXPAND_SZ`, idempotent) with a
    `WM_SETTINGCHANGE` broadcast, and `--uninstall` removes exactly that
    entry again.
  - Released as `v0.1.1` from a tag push; `release.yml` no longer overwrites
    published assets (a re-run uploads only missing files), so a changed
    build needs a new version and tag.
  - Verified: tag run 48991795703 published `v0.1.1` (checksums pass, the exe
    is window-subsystem, `--version` prints 0.1.1, `--check-update` sees no
    newer release); a repeated dispatch kept the same asset ids and logged
    `already published under v0.1.1; keeping it` for all three files.
  - Verified: the release exe reports PE subsystem 2 (GUI) and owns one
    visible window, while the debug build still shows the extra console
    window; `--version`, `--help` and an unknown flag print through a
    redirected handle; install puts the directory on the user PATH once (a
    second install keeps one entry), uninstall restores the previous PATH
    string exactly and leaves no files behind.
  - Verified: fmt, clippy `-D warnings`, `cargo test --workspace` green;
    `dist/tking-0.1.0-x86_64-pc-windows-gnu.zip` (exe + DLL + licenses);
    install → shortcut/registry/run → uninstall leaves nothing; self-signed
    Authenticode signature accepted by `Get-AuthenticodeSignature`; release
    window runs for 5 s with empty stderr.
- [x] **M7**: appearance (ADR 0011)
  - `tking_core::theme`: 8 built-in themes (Catppuccin Mocha default, Latte,
    Tokyo Night, Dracula, Nord, Gruvbox Dark, Solarized Dark, One Dark),
    `#rgb`/`#rrggbb` parsing and `Theme::is_dark`.
  - Config: `theme`, `background`, `foreground`, `cursor-color`,
    `selection-background`, `selection-foreground`, `palette = 0=#rrggbb`
    (0-15), `font-family`, `cursor-style`, `cursor-blink`; theme and colors
    resolve after the file is read, so their order does not matter.
  - `Session::apply_theme` writes the 16 ANSI colors over the library
    palette (16-255 kept) plus the default background, foreground and cursor
    color; `Session::set_cursor` sets the default shape and blink.
  - `UiConfig` gained `font-family` (unknown family falls back to the built-in
    list), theme selection colors and logical padding; selected cells use the
    theme's selection pair, explicitly colored text keeps its color.
  - The app applies all of it before the first frame, asks DWM for a dark
    title bar when the theme background is dark, and blinks the cursor every
    500 ms while focused and while the program wants a blinking cursor.
  - Verified: fmt, clippy `-D warnings` and `cargo test --workspace` green;
    release screenshots show Catppuccin Mocha (dark background, theme ANSI
    colors, dark title bar) and Catppuccin Latte (light background, light
    title bar); a config saved with a UTF-8 BOM now parses (the first Latte
    capture silently used the default theme until the BOM was stripped);
    `cursor-blink = true` in a focused window alternates the cursor every
    500 ms (8 captures, 2 distinct frames) and idles at ~0.05 s CPU per 3 s.
  - Released as `v0.2.0` from a tag push (run 48996350923, tag target
    `c863829`): the release carries the zip, the setup exe and `SHA256SUMS`;
    `sha256sum -c` passes on the downloaded assets, the unpacked `tking.exe`
    reports PE subsystem 2 and `--version` prints 0.2.0, and it renders
    Catppuccin Latte from a config. CI run 48996346996 is green.
- [x] Shell: the `command` key (`pwsh -NoLogo`, `cmd.exe`, a quoted path)
  overrides the shell; the default is `powershell.exe` started in
  `%USERPROFILE%`, with `cmd.exe` as the fallback when PowerShell cannot
  start, so `ls` and the other PowerShell aliases work out of the box.
  Released as `v0.2.1` (run 48997841904, tag on `e013a97`): checksums pass,
  the unpacked exe prints `0.2.1`, and `ls` lists the home directory from the
  release artifact.
- [x] Rendering fixes and new defaults (release `0.2.3`):
  - Glyphs are placed on the cell grid. The grid is `ceil(advance)` wide while
    text used the raw advance, so text drifted left of the grid by about a
    cell per 11 characters and the cursor looked offset to the right; a
    regression test asserts every glyph sits in its own cell. Glyph quads are
    pixel-snapped.
  - The bar, underline and hollow cursor strokes scale with the DPI, and
    `cursor-style = bar` is the default; `block` is one setting away.
  - The default theme is Dracula.
  - The window caption, border and caption text take the theme colors, so the
    frame and the terminal are one surface instead of two shades of dark.
  - Dropped: an sRGB render target for linear glyph blending. DXGI rejects an
    sRGB render target view over the flip-model `UNORM` buffer on WARP, so
    the approach only worked on one driver. The reported soft text came from
    the old theme and the grid drift.
- [x] M7 (macOS) and M8 (Linux) moved to the backlog; extensions added to
  the backlog as a plugin mechanism (WASM sandbox, declared capabilities).
- [x] **M8**: window identity (ADR 0012)
  - `assets/tking.ico` (16/24/32/48/64/256) is drawn by
    `assets/make-icon.ps1` (Dracula square, `>_` prompt) and committed; the
    small frames are 32-bit DIBs, the 256 px frame is PNG.
  - `crates/app/src/icon.rs` embeds the ICO with `include_bytes!`, picks the
    frame for a size and installs it with `CreateIconFromResourceEx` +
    `WM_SETICON` (big 48, small 16); the handles live in `State`.
  - `cargo xtask icon [--exe PATH]` rewrites the exe icon group with
    `BeginUpdateResourceW`/`UpdateResourceW` (images 1..N, group 1, neutral
    language) and verifies it with `ExtractIconExW`; `cargo xtask package`
    runs it on the staged `tking.exe`.
  - `SetCurrentProcessExplicitAppUserModelID("boeing240.tking")` gives the
    process one taskbar identity.
  - Config: `title` (default `tking`) and `title-from-shell` (default
    `false`); the window title no longer shows the shell's exe path, and
    OSC 0/2 titles apply only when enabled. The update suffix still appends.
  - `DWMWA_WINDOW_CORNER_PREFERENCE = DWMWCP_ROUND` rounds the frame on
    Windows 11 on top of the themed caption, border and text.
  - Verified: fmt, clippy `-D warnings` and `cargo test --workspace` green;
    `cargo xtask icon` reports the patched exe, and `ExtractIconExW` on it
    returns 2 (large + small); the window capture shows the icon in the
    caption, the `tking` title and the rounded corners.
  - Released as `v0.3.0`. That build left the installer without an icon,
    so `cargo xtask setup` now patches `tking-setup.exe` too and `v0.3.1`
    republishes the artifacts.
- [x] Performance: frame cost (ADR 0013, release `0.3.2`)
  - The atlas packed one full-width shelf per distinct glyph height, so a
    1024² atlas filled after ~92 glyphs; every frame then re-rasterized
    ~300 glyphs (33 ms of scene building). Shelf heights are rounded up to
    4 px now, and glyphs without an outline (spaces) are cached as
    zero-size entries instead of being rasterized again every frame.
  - `Present(0)` instead of `Present(1)`: the UI thread no longer waits for
    the compositor (20 ms per frame under RDP).
  - `TKING_TRACE=1` prints `frame: build … draw … present …` to stderr.
  - Verified: on `dir /s C:\Windows\System32` the trace shows build 1.8 ms,
    draw 0.2 ms, present 0.3 ms (was 33/0.2/20 ms), 163 fps; `opencode`
    inside tking renders at ~2 ms per frame (build 1.3, draw 0.4, present
    0.3) and its screenshot is correct.
  - Released as `v0.3.2` from a tag push (run 49009322688, tag target
    `bfa3d59`): `sha256sum -c` passes on the downloaded zip and setup exe,
    the unpacked exe reports PE subsystem 2, owns one visible window titled
    `tking`, and prints `tking 0.3.2`; the setup exe installs the files,
    shortcut, uninstall entry and PATH entry, and uninstall restores the
    previous PATH string exactly and leaves nothing behind. CI run
    49009319831 is green.
- [x] Usability fixes (release `0.3.3`)
  - Ctrl+D under the Kitty keyboard protocol: the encoder identifies a
    modified key that carries no text by its unshifted codepoint, which the
    app never set, so Ctrl+D encoded to nothing. `KeyInput.unshifted` now
    carries the character from `key_without_modifiers()`; legacy mode still
    sends `0x04`, Kitty disambiguate/report-all send `CSI 100;5u`.
  - A plain left click no longer leaves a one-cell selection highlight: a
    press and release without a pointer move clears the selection, while
    word/line selections from double/triple clicks and drags stay.
  - Verified: `cargo fmt --all --check`, `cargo clippy --workspace
    --all-targets -- -D warnings` and `cargo test --workspace` green;
    `crates/core/tests/kitty_keys.rs` pins both Ctrl+D encodings.
  - Released as `v0.3.3` from a tag push (run 49018538111, tag target
    `bd77aaa`): `sha256sum -c` passes on the downloaded zip and setup exe,
    and the unpacked exe prints `tking 0.3.3`. The click and Ctrl+D fixes
    were not driven through the window this time: the input desktop was
    disconnected (`input desktop open=False`), so SendInput is refused while
    `PrintWindow` still works. Check them by hand in the shipped build.

- [x] Default font size (release `0.3.4`)
  - The font that was settled on by hand (`Cascadia Mono`, 16 px) is now the
    built-in default: `Config::default().font_size` and `UiConfig::default()`
    are 16, and the default family order still starts at Cascadia Mono. A
    fresh install and a machine without a config file render the same as the
    tuned local config, instead of the old 14 px.

- [x] **M9**: tabs and splits (ADR 0014)
  - `tking_core::layout`: `PaneId`, `SplitTree` (axis, ratio, minimum sizes,
    directional focus, split resize) and `Workspace` (tabs, focus, zoom,
    close effects) with unit tests; no OS API.
  - `crates/ui::frame`: `Frame`/`PaneView`/`TabStrip` and
    `Ui::build_frame`, which draws every pane at its rectangle and the tab
    strip from the shared glyph atlas; `Ui::build` stays as the one-pane
    wrapper. Scene tests pin pane containment, the single focused cursor and
    tab-title placement.
  - Config actions `new_tab`, `close_surface`, `new_split:right|down`,
    `goto_split:…`, `resize_split:dir,cells`, `toggle_split_zoom`,
    `goto_tab:N`, `last_tab`, `previous_tab`, `next_tab`, plus
    `confirm-close-surface`; default chords follow Ghostty's non-macOS set
    except `alt+shift+arrows` for resizing, because Windows owns
    `Win+Ctrl+Shift+arrows`.
  - App: one `Surface { Session, Pty, exited }` per pane, one reader thread
    per pty, `UserEvent::Output(PaneId, …)`, one layout pass that resizes
    every visible session and pty, tab-strip and pane hit-testing,
    middle-click tab close, `MessageBoxW` confirmation, `(exited)` titles.
  - Verified: fmt, clippy `-D warnings` and `cargo test --workspace` green;
    window captures show two tabs with the active one connected to the
    terminal (pixel check: 40,42,54 active vs 57,58,69 strip), a 2x2 split,
    zoom, focus moved to the left pane, a resized split with both grids
    reflowed, pane close (tab stays), tab close (strip disappears) and the
    app exiting after the last surface closes. Synthetic chords do not reach
    the window in this session (`foreground=0`, disconnected input desktop),
    so the visual pass drove the same methods through a temporary debug hook
    that was removed before the commit; the chords still need a manual check.
  - Released as `v0.4.0` from a tag push (run 49024998008): `sha256sum -c`
    passes on the downloaded zip and setup exe, the unpacked exe reports PE
    subsystem 2 and `tking 0.4.0`, and it opens one window titled `tking`
    that renders PowerShell; CI run 49024995587 is green.
- [x] Window header (ADR 0015)
  - The window is frameless (`with_decorations(false)`) and
    `DwmExtendFrameIntoClientArea` keeps the DWM shadow and the 1 px frame.
  - `crates/ui::frame` gained `Header`, `HeaderLayout`, `HeaderHit` and
    `CaptionButton`; `UiConfig.tab_bar_height` became `header_height`
    (36 logical px), the header is always drawn, and the tabs are rounded,
    separated, hoverable blocks with a close button, a `+` button and vector
    window controls at the right.
  - `crates/app` maps header hits to actions, drags the window from empty
    header space (`drag_window`), resizes from a 5 px edge band
    (`drag_resize_window`), toggles maximize on a double click and asks
    `confirm-close-surface` before the close control or `Alt+F4` kills a
    running child.
  - Verified: fmt, clippy `-D warnings` and `cargo test --workspace` green;
    window captures show one and three tabs, a hovered tab and `+`, the red
    close control, the restore glyph when maximized, a tab closing, a 560 px
    window with shrunk tabs and no close buttons, and the app exiting from
    its own close control. Clicks were driven with posted
    `WM_MOUSEMOVE`/`WM_LBUTTONDOWN`/`WM_LBUTTONUP` because the session has no
    input desktop; dragging, edge resizing and double-click maximize still
    need a manual check.
  - Tab styling: the active tab is marked by its color alone (the terminal
    background, so it merges with the pane below). The 2 px accent stripe on
    top and the separator lines between tabs are gone, leaving even 2 px gaps.
    Verified by window captures with three tabs (each position active) and a
    hovered inactive tab.
  - Tab close marks: the `×` of a tab is centred on the header row instead of
    inside the tab box, which put it 2 px below the `+` button and the window
    controls; it is drawn 8 px across with a 2 px stroke, and the window's
    own `×` takes the same stroke at 10 px. A regression test pins the close
    box to the header middle.
  - Released as `v0.5.0` from a tag push (run 49030977077, CI run
    49030965851): `sha256sum -c` passes on the downloaded zip and setup exe,
    the unpacked exe reports PE subsystem 2 and `tking 0.5.0`, and it opens
    one window that draws the header, adds tabs from `+`, maximizes from its
    own control and exits from its own close control.
  - Released as `v0.5.1` from a tag push (run 49076788831, CI run
    49076780520): `sha256sum -c` passes on the downloaded zip and setup exe,
    the unpacked exe reports PE subsystem 2 and `tking 0.5.1`, and the window
    capture of the released build shows the color-only active tab with even
    gaps and no separators.
  - Released as `v0.5.2` from a tag push (run 49092448007): `sha256sum -c`
    passes on the downloaded zip and setup exe, the unpacked exe reports PE
    subsystem 2 and `tking 0.5.2`, and the window capture of the released
    build shows the tab crosses 8 px across with a 2 px stroke, level with
    the `+` button and the window `×` (ink rows 14-21, 12-23 and 13-22).
    CI run 49092438554 failed at Format on the tag commit; `a3e713e`
    reformats one call (whitespace only, the binaries are unchanged) and CI
    run 49093008397 is green.

## Pitfalls archive (everything before the 2026-12-13 split)

`docs/state.md` keeps the live subset; this is the full list.

- A frameless winit window answers `HTCLIENT` for every point (checked with
  `WM_NCHITTEST`), so the resize edges and the caption drag are the app's own
  work: a 5 px band starts `drag_resize_window`, empty header space starts
  `drag_window` (a native `SC_MOVE`), and DWM's shadow needs
  `DwmExtendFrameIntoClientArea` with 1 px margins.
- `Ui::header_layout` is the single source of header geometry: the app
  hit-tests with it and `Ui::fill_header` draws the same `HeaderLayout`.
  Changing one side only moves clicks off the pixels.
- `HeaderLayout::hit` lets a tab's close button win over the tab, and a tab
  narrower than three close buttons gets a zero-width close rect, so nothing
  invisible is clickable.
- The header is drawn with one tab too, because it is also the window's drag
  handle; the tab strip of M9 appeared only with two or more tabs.
- `Workspace::visible_rects` returns one full-area rect when zoomed; hidden
  tabs and zoomed-out panes keep their old grid size until the next layout
  pass (tab switch, unzoom, window resize, font change).
- The glyph atlas is shared by all panes and the tab strip: an overflow
  clears it and rebuilds the whole frame, never one pane, or earlier panes'
  UVs go stale.
- `HashMap<PaneId, Surface>` cannot hand out several `&mut Session`s through
  `get_mut` in a loop; build the frame from `iter_mut()` filtered by the
  visible rects.
- Keys go to the focused pane only; mouse presses focus the pane under the
  pointer before starting a selection, and the wheel scrolls that pane.
- `close_surface` closes the pane, then its tab, then the window; a live
  child asks through `MessageBoxW` (`confirm-close-surface = true`). A child
  that exits on its own keeps its pane with `(exited)` in the tab title.
- Ghostty resizes splits with `ctrl+shift+super+arrows`; Windows consumes
  `Win+Ctrl+Shift+arrows` for virtual desktops, so tking uses
  `alt+shift+arrows`.
- Synthetic input does not reach the window in this session (`foreground=0`,
  the input desktop is disconnected). The M9 window pass used a temporary
  `TKING_ACTIONS` debug hook calling the same methods as the keybindings; it
  was removed before the commit. Real chords still need a manual check.

- `font-size` is in logical pixels, while Windows Terminal's `size` is in
  points: WT's default 12 pt is 16 px at 96 DPI. tking now defaults to
  `Cascadia Mono` at 16 px, the same metrics as WT; WT's default weight is
  `normal`, and its default `intenseTextStyle: "bright"` draws SGR bold as a
  bright color, while tking still double-draws bold at x+1.
- `KeyInput.unshifted` must come from `key_without_modifiers()`: without it
  the Kitty encoder treats a modified key with no text as plain UTF-8 (or
  nothing), which is how Ctrl+D vanished under `\x1b[>1u`.
- `mouse_left` clears the selection when a press and release share a cell;
  `drag_moved` is set only when the pointer reaches another cell, so
  double/triple-click selections survive the release.
- `GlyphAtlas` shelf heights are rounded up to 4 px. Without the bucket every
  glyph taller than all previous ones adds a full-width shelf, a 1024² atlas
  fills after ~92 glyphs, and the scene rebuilds the atlas twice per frame.
- A glyph without an outline (spaces) must be cached as a zero-size atlas
  entry; otherwise every space is rasterized on every frame (~300 misses,
  33 ms for a full screen).
- `Present(1)` blocks the single UI thread under RDP (~20 ms per frame), so
  the swap chain presents with interval 0 (ADR 0013).

- `LoadImageW` with `LR_LOADFROMFILE` treats the file as a stand-alone icon
  file and returns nothing for an exe even when the icon group is valid; use
  `ExtractIconExW(exe, -1, …)` to count an exe's icons, which is what Explorer
  does. The `xtask icon` step verifies with it.
- The exe icon is patched after the link (`cargo xtask icon` / `package` /
  `setup`); a plain `cargo build` keeps the default exe icon but still shows
  the window icon. The patch rewrites PE resources, so Authenticode signing
  stays after `package`.
- `WM_SETICON` does not take ownership: the `HICON`s from
  `CreateIconFromResourceEx` must outlive the window (`State::_icons`).
- `windows::core::w!` accepts a literal only; build the wide string for a
  const AppUserModelID (`encode_utf16().chain(Some(0))`).
- The ICO directory stores 256 as width/height 0; the runtime picker and the
  xtask writer both map 0 to 256.

- `release.yml` publishes a GitHub Release on a tag push **and** on
  `workflow_dispatch`: the dispatch path derives `v{version}` from
  `Cargo.toml` and creates or updates that release. Workflow artifacts alone
  are not a release (they need a login and expire).
- Assets are immutable per tag: the workflow uploads only files missing from
  the release. Fixing a published build means bumping the workspace version,
  committing and pushing a new tag; `--clobber` is deliberately gone.
- `v0.2.2` is a tag whose release run failed at the Test step and published
  nothing; the corrected build is `0.2.3`. A red release run leaves a tag
  behind, so check the run before calling a release done.
- An sRGB render target view over the flip-model `UNORM` swap-chain buffer is
  rejected by WARP (`CreateRenderTargetView: 0x80070057`) although a hardware
  driver accepts it; the offscreen renderer test runs on WARP, which is where
  the difference shows.
- The installer hides its console only when the console belongs to the setup
  process alone (`GetConsoleProcessList`); started from a shell, it keeps the
  shell's console. A double-click ends with a message box that offers to
  launch tking.
- `tking.exe` is built for the window subsystem only in release
  (`cfg_attr(not(debug_assertions), windows_subsystem = "windows")`); debug
  builds keep the console for backtraces. Any new CLI flag must run after
  `attach_console`, otherwise its output has no handle.
- The installer edits the user `PATH` in place: it appends only when the
  directory is missing, keeps `REG_EXPAND_SZ` so `%USERPROFILE%`-style
  entries survive, and uninstall filters the entry out instead of rewriting
  the list.
- `tking-setup --uninstall` without `--dir` uses the exe's directory only when
  `tking.exe` sits next to it; otherwise the default install directory. It
  refuses a directory without `tking.exe`, so it cannot delete an arbitrary
  folder (the old code would have deleted `Downloads`).

- **`windows` must stay at 0.58.** 0.61+ and `windows-sys` 0.61+ go through
  `windows-link` (raw-dylib); rustc then calls `dlltool.exe`, which this host
  does not have (the toolchain's bundled one is a stub that fails). Verified:
  `windows-sys 0.61` and `windows 0.62` do not link.
- **wgpu is out on Windows.** It has no D3D11 backend; DX12 needs
  `windows 0.62`. No MSVC toolchain is installed either. See ADR 0008.
- `windows-sys` stays at 0.60.x for the same reason; `crates/pty` uses it.
- D3D11 flip-model swap chains want `DXGI_FORMAT_B8G8R8A8_UNORM` and
  `D3D11_CREATE_DEVICE_BGRA_SUPPORT`; without the flag the device rejects the
  swap chain format.
- Quad UVs must come from explicit corner flags. Comparing a vertex position
  to the quad's pixel coordinate fails because the position is already in
  NDC (this shipped as a bug: every glyph sampled the mask's bottom-right
  corner, which is transparent).
- `Session` is `!Send`: callbacks are `Box<dyn FnMut>` and userdata is a raw
  pointer. It lives on the UI thread; the PTY reader thread only forwards
  bytes through `EventLoopProxy`.
- `GlyphAtlas` coordinates are only valid for the atlas generation that
  produced them; `Ui` bumps `atlas_generation` on insert, clear and DPI
  change, and the renderer re-uploads on change.
- Release builds need `ghostty-vt.dll` next to `tking.exe`; `crates/vt-sys`'s
  build script copies it into the active cargo profile directory (`debug` or
  `release`) and its `deps` folder.
- ConPTY: `PROC_THREAD_ATTRIBUTE_PSEUDOCONSOLE` takes the `HPCON` **value**,
  not `&hpc` (otherwise the child dies with `0xC0000142`).
- ConPTY: the child needs `STARTF_USESTDHANDLES` with `INVALID_HANDLE_VALUE`;
  otherwise it inherits the host's handles and writes past the pseudoconsole.
- `CreateProcessW` with `lpApplicationName = NULL` resolves the program from
  the first command-line token; a bare `lpApplicationName` is not searched
  through `PATH`.
- `ghostty_terminal_set` option values: USERDATA and every callback are the
  pointer value itself (`(const void*)fn`); sizes/colors are `T*` to the
  value. Never pass `&local` for the first kind. `OPT_SELECTION` takes a
  `GhosttySelection*`.
- Render-state row iterator: create, then `ghostty_render_state_get(
  ROW_ITERATOR, &iterator)` **before** `next()`.
- Empty cells have codepoint 0; use `GHOSTTY_CELL_DATA_HAS_TEXT`. A wide
  character's trailing cell is empty, so runs break there.
- `ghostty_terminal_paste` applies the state-aware safety rule: a line break
  is safe inside bracketed paste (mode 2004) and rejected outside it.
- `ghostty_tracked_grid_ref_snapshot(ref, out)` takes **no terminal**; passing
  one shifts the arguments and crashes. Plain grid refs die on the next
  mutating call, so a drag anchor must be tracked.
- Selection highlight must swap **resolved** colors: swapping `StyleColor`
  values does nothing when both are `None` (default fg/bg).
- `Ctrl+Shift+C` never reaches the window on this machine (the OS or another
  app eats the key down; `Ctrl+Shift+X` arrives). `Ctrl+Insert` is a default
  copy binding for that reason.
- Injected keys (`SendKeys`, `keybd_event` without scan codes) arrive as
  `PhysicalKey::Unidentified` or as `Numpad0` for Insert; real hardware is
  fine. Use `keybd_event` with `MapVirtualKey` when scripting the window.
- IME composition is wired (`set_ime_allowed`, `Ime::Commit`) but no real CJK
  IME has been run against it.
- Zig must be **0.17.x**; pass `-Dtarget=x86_64-windows-gnu` as one token.
  Zig 0.17 removed `@cImport` from `zig cc`; write C repros in C, not Zig.
- `cargo xtask` is a `.cargo/config.toml` alias, not the `cargo-xtask` crate.
- `toml = "1"` is required (0.9 fails on files starting with a comment).
- `#[path]` module declared inside `mod tests { … }` is not picked up by
  rustfmt/clippy as a test target; keep test modules flat.
- Windows exit `0xc0000005` = access violation; `0xc0000142` = console/DLL
  init failure (invalid pseudoconsole handle at startup).
- No debugger installed: use the mini-debugger (`DebugActiveProcess`) in
  `%TEMP%\opencode` — see ADR 0005. `zig cc` C repros are the fastest way to
  separate an API question from our code.
- swash re-exports zeno: `Format` is `swash::zeno::Format`. Its
  `Metrics::descent` is already a positive magnitude.
- `fontdb::with_face_data` memory-maps on every call; `tking-font` copies the
  face into `Arc<[u8]>` once at load.
- One `GlyphAtlas` belongs to one font at one size; a full atlas returns
  `None` and `Ui` clears and rebuilds the scene once.
- The font pipeline and scene integration tests are `#![cfg(windows)]`
  because they need an installed monospaced system font and a D3D11 device.
- `cargo fmt --check && … ; echo DONE` reports success whatever the chain
  did: the `echo` owns the exit code, so an unformatted call shipped in the
  `v0.5.2` tag and CI's Format step went red. Run each check on its own or
  end the chain with `&& echo OK`.
- `PrintWindow(hwnd, hdc, 2)` captures the D3D11 flip-model window;
  `Graphics.CopyFromScreen` fails in this non-interactive session.
- Windows `CreateProcess` searches `System32` before `PATH`, so xtask's `tar`
  is `bsdtar` (writes real zips) while Git Bash's `tar` is GNU tar (writes a
  plain tar even with `-a` and a `.zip` name). Inspect archives with
  `C:\Windows\System32\tar.exe`, not the shell's `tar`.
- MSYS Bash rewrites a `/S` argument into `S:/`; call the installer with
  `--silent` from Git Bash.
- Uninstall must not delete the running executable: the installer copies
  itself to `%TEMP%` and that helper removes the directory, retrying until
  the files unlock. `cmd /C ... & rmdir` raced the lock and left
  `uninstall.exe` behind.
- Rust quotes inner quotes with backslashes; a `cmd /C` line that contains a
  quoted path must go through `CommandExt::raw_arg`, not `arg`.
- `windows` 0.58: `IShellLinkW::SetPath` takes one argument (the two-argument
  form is the ANSI interface), `HKEY` lives in `Win32::System::Registry`, and
  `CLSID_ShellLink` is `Win32::UI::Shell::ShellLink`.
- The repository is private: `api.github.com/.../releases/latest` answers 404
  without a token. The update check treats 404 as "no release" and stays
  silent; `tking --check-update` says "no newer release".
- CI (GNU host + MinGW on `windows-latest`) cannot be exercised locally; the
  first real run is a push to `main`.
- `UiConfig` is no longer `Copy` (it holds `Option<String>` for the font
  family); build it once and pass it by value.
- A theme is applied once at startup: OSC 4/10/11/12 from the program still
  override it, but editing the config needs a restart.
- The dark title bar needs `DWMWA_USE_IMMERSIVE_DARK_MODE` (attribute 20) and
  the `Win32_Graphics_Dwm` feature; Windows before 1809 returns an error that
  is ignored.
- Windows PowerShell 5.1 writes UTF-8 **with a BOM** (`Set-Content -Encoding
  utf8`); `Config::parse` strips the BOM so the first line still parses.
  Scripts that write the config should use `UTF8Encoding($false)` anyway.

## Milestone closures (old `docs/ROADMAP.md` text)

M1 closed when the callback crash was traced to the `USERDATA` option value
(a pointer, not a pointer to a pointer) and the trampolines plus their tests
went green — see the milestone entry above.

M2 closed with `crates/pty` (ConPTY on `windows-sys`), the `pty` traits in
`crates/core`, closure-based terminal callbacks, and an end-to-end test that
types into a real `cmd` and finds the answer on the grid — see ADR 0006.

M3 closed with `crates/font`: `fontdb` discovery, `swash` shaping and
rasterization, `CellMetrics`, and a CPU shelf-packed glyph atlas; the
integration test runs the whole pipeline on an installed monospaced font —
see ADR 0007.

M4 closed with `crates/ui` (render state → scene of quads) and `crates/app`
(winit 0.30 event loop, ConPTY wiring, D3D11 backend on `windows` 0.58).
The renderer test draws into an offscreen texture and reads pixels back; the
manual run shows the cmd banner, prompt and cursor, and the grid reflows on
resize — see ADR 0008.

M5 closed with key encoding through the library's `KeyEncoder` (layout text,
releases, auto-repeat, IME commits), paste through
`ghostty_terminal_paste`, tracked-ref selection with word/line gestures and
formatter copy, viewport scrollback, and a Ghostty-syntax config file with
keybindings — see ADR 0009.

M6 closed with a per-user Rust installer (`crates/setup`), zip and
`SHA256SUMS` artifacts from `cargo xtask release`, optional Authenticode
signing through `signtool` or PowerShell, a WinHTTP update check with a
configurable endpoint, and GitHub Actions for CI and tagged releases — see
ADR 0010.

M7 closed with eight built-in themes applied through the terminal's palette
and default colors, Ghostty-shaped color/font/cursor config keys, selection
colors and logical padding in `crates/ui`, and a DWM dark title bar plus a
blinking cursor in `crates/app` — see ADR 0011.

M8 closed with a generated `assets/tking.ico` (16-256 px), the icon embedded
for the window (`CreateIconFromResourceEx` + `WM_SETICON`) and patched into
the release exe by `cargo xtask icon` (`UpdateResourceW`), an explicit
AppUserModelID, `title`/`title-from-shell` config keys and `DWMWCP_ROUND`
on top of the themed caption — see ADR 0012.

M8–M14 come from the Ghostty gap analysis in `docs/plans/ghostty-parity.md`:
the order is window identity, tabs/splits, search/links/clipboard, shell
integration, typography/graphics, configuration depth and desktop extras.

M9 closed with a pure-geometry split tree and tab workspace in
`crates/core/src/layout.rs`, one surface (session + pty + reader thread) per
pane in `crates/app`, a single scene per frame with panes at their rectangles
and a tab strip above them (`crates/ui::frame`), Ghostty-compatible tab and
split actions, and a close policy that confirms before killing a running
child — see ADR 0014 and `docs/plans/m9.md`.

M9 also closed the window chrome: the window is frameless, and the tabs, the
new-tab button and the minimize/maximize/close controls share one 36 px
header, with the app owning drag, edge resize and double-click gestures — see
ADR 0015.

M10 closed with the library's own search driving a find bar overlay: the
vendored `ghostty_search_*` API is wrapped in `crates/vt-sys/src/search.rs`,
`Session` spends at most 2 ms per frame scanning and the event loop returns
with `WaitUntil` while the status is not complete. Matches become per-cell
flags (`Session::search_cells`) that the scene builder paints with the
selection colors, with the selected run boxed in the cursor color. Links come
from OSC 8 (`HAS_HYPERLINK` + `ghostty_grid_ref_hyperlink_uri`, capped at
2 KiB) or from a row scan in `core::links`, and only `http`, `https` and
`mailto` reach `ShellExecuteW`. OSC 52 is `clipboard-write = allow` /
`clipboard-read = deny` by default through a `core::clipboard::Clipboard`
trait the app implements with Win32 — see ADR 0017.

Evidence (2026-12-13): `cargo test --workspace` 129 tests green (vt-sys 23,
core 79, ui 20, app 5), `cargo clippy --workspace --all-targets -- -D
warnings` clean, `cargo fmt --all -- --check` clean. On the release window
(816×508, one `Window Class` window, no console) the demo frame showed the
bar with a caret, `0/2`, chevrons and `×`; the selection-colored pixels of
the two matches measured 3432 px; a posted click on the next chevron moved
the counter to `1/2` and boxed the selected match. Real chords could not be
injected in this session (`foreground=0`; posted `WM_KEYDOWN` loses winit's
modifier state), so `ctrl+shift+f`, `Ctrl+Click` and an OSC 52 program need a
manual pass on an interactive desktop.

M10 follow-up (2026-12-13): the bar looked translucent because the renderer
batches every solid and then every glyph, so grid text painted over the bar's
fill. `Scene::begin_overlay` now records a `(solid, glyph)` boundary and the
backend draws base solids, base glyphs, overlay solids, overlay glyphs; the
find bar opens the overlay layer and its fill moved from 12 % to 18 % toward
the foreground. Measured on the release window at `(520,48)-(620,70)` inside
the bar: before 15 distinct colors with 16 grid-glyph pixels (core
`248,248,242`), after a single color `77,79,88` over all 2200 pixels. The
offscreen test `overlay_solids_paint_above_glyphs` fails with the old pass
order (`168,168,255,198` where the fill should be) and passes now. Shipped as
`0.6.1`.

M11 closed with the shell integration in place: `crates/vt-sys` wraps the
library's OSC 133 / OSC 9 / OSC 9;4 callbacks and `cursor_at_prompt`,
`Session` turns them into `SessionEvent`s and keeps `prompt_rows`,
`exit_marks` and the input start, and the app paints a gutter bar per prompt
row, shows a tray balloon for a notification or a long command, mirrors
OSC 9;4 onto the taskbar, beeps for BEL and moves the shell's cursor on a
click — see ADR 0018 and `docs/plans/m11.md`.

Evidence (2026-12-13): `cargo test --workspace` 188 tests green (vt-sys 30,
core 95, ui 23, app 26, pty 8, font 6), `cargo clippy --workspace
--all-targets` clean, `cargo fmt --all -- --check` clean. The end-to-end test
`crates/app/tests/integration.rs` spawns `powershell.exe` through ConPTY with
the injected `-EncodedCommand` script, feeds 100 % of the pty bytes into a
`Session` and asserts two marks — row 0 `Failed` after `cmd /c exit 7`, row 1
`Prompt` — plus the OSC 9;9 directory; it fails on the old prompt-string
script with `[PromptMark { row: 1, kind: Prompt }]`. On the release window
(`PrintWindow`, 816×508) the first prompt row carries a red bar after a
failed command and the second the neutral one, and the tab reads `jouyj`
(the directory) instead of
`C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe`.

M11 shipped as `0.7.1`: the `0.7.0` tag's release run failed on the new
end-to-end test, and the first two fixes were themselves test bugs — it read
the shell's directory the moment the prompt text appeared (the mark can
arrive in a later chunk) and compared it with the runner's 8.3 temp path.
With those fixed the test found a real defect: on a cold shell PSReadLine
loads late, so the prompt marks went out *after* the prompt text, and
`133;A`'s fresh line put the first prompt's mark on the second prompt's row
(`marks [PromptMark { row: 1, kind: Failed }]`, reproduced locally by
feeding the runner's byte stream). The script now writes `9;9` and `133;A`
before the text and `133;D`/`133;B` after it, `133;A` no longer clears the
input row, and the test waits for the marks instead of the prompt text. The
tag stayed, no assets were published, and the fix went out under a new
version and tag.

M11 found three shell facts worth keeping (all measured on the raw pty
stream): Windows PowerShell 5.1 clears the screen on the first prompt of a
session *after* writing that prompt's escape sequences, so marks in the
prompt string are erased and `B` lands at column 0 — hence the read-line
wrapper and `Session::prompt_rows`; the same clear drops libghostty-vt's
per-cell semantic prompt, which is why the gutter does not read cell state;
and a default machine's `Restricted` execution policy refuses a `.ps1`, so
the script travels as base64 UTF-16LE on the command line. `CopyFromScreen`
fails in this session (invalid handle), so the taskbar bar and a toast could
not be captured, and the first key posted with `PostMessage` arrives without
its character (one `text=None` press logged); a real keyboard, the taskbar
and a toast stay manual checks.

M12 step 1 closed the single-face pipeline: `crates/font/src/stack.rs` loads
four styles per family in the configured chain (six families at most, the
configured list first, then the built-in one), shares one `Arc<[u8]>` per
face file, and caches `(char, style) -> face`. A family whose bold or italic
query comes back with the regular face's metadata is synthesized in the
rasterizer (`Render::embolden(size * 0.03)` for bold, `Transform::skew(12°)`
plus `embolden(size * 0.0125)` for italic), and each synthesized face keeps
its own atlas slot. The atlas is keyed by `GlyphKey { face, glyph }`.

Evidence (2026-12-13): `cargo test --workspace` green (font 6 + 2 + 6,
core 96, ui 25, app 11), `cargo clippy --workspace --all-targets -- -D
warnings` and `cargo fmt --all -- --check` clean. The release window
(`PrintWindow`, 816×508, `APPDATA` pointed at a temp dir with a
`command = powershell ...` that prints four styled lines) shows bold, italic
and bold-italic as distinct faces; a 4× nearest-neighbour zoom shows the
italic leaning right with stems as heavy as the upright face. Two findings:
the first skew attempt put `0.2126` in `Transform::xy` and produced a
*vertical* shear (the mask grew two rows taller and not one pixel wider),
because zeno reads `x' = x*xx + y*yx` — the horizontal shear belongs in
`yx`; and `CascadiaMono.ttf` on this machine is the only Cascadia Mono file,
so bold and italic here are the synthesized paths, not shipped faces.

M12 step 2 added the colour path: `GlyphImage` carries `GlyphContent`, the
rasterizer asks swash for `ColorOutline(0)` then `ColorBitmap(BestFit)` then
`Outline`, and `GlyphAtlas` gained a four-channel mode (`new_rgba`,
`channels()`). `Ui` keeps a second atlas, the scene carries `color_glyphs`,
and the D3D11 backend uploads an `R8G8B8A8_UNORM` texture and draws the
colour quads with a `PSColor` entry point. The fallback chain now ends with
`Segoe UI Emoji` and `Segoe UI Symbol` (eight families at most).

Evidence (2026-12-13): `cargo test --workspace` green (font 3 + 7 + 6, core
96, ui 26, app 12), clippy and fmt clean. The release window shows a yellow
smiley, a rocket, a red heart, a party popper, a blue snowman and a purple
check: 639 pixels with more than 25 levels of channel spread, in the emoji
line's bounding box (81,103)-(176,136). The offscreen test
`colour_glyphs_reach_the_target_texture_in_colour` is the automated proof.

Two traps worth keeping. The first capture showed grey emoji because the
shader declared `Texture2D<float> atlas`: `atlas.Sample` returns one scalar,
so `return atlas.Sample(...)` in `PSColor` broadcast the red channel into all
three (atlas texel `[150,103,27,150]` came out as `[88,88,88,193]`); a
separate `Texture2D<float4> color_atlas` bound to the same `t0` fixes it. And
the demo text has to reach the pty as UTF-8: PowerShell 5.1 writing
`Write-Host '😀'` emits CP866, which the terminal decodes as Cyrillic
(`😀` arrives as `ЁЯША`), and a `.ps1` without a BOM is read as ANSI, so
`[Console]::OutputEncoding = UTF8` must live in a BOM-prefixed script.

M12 step 3 wired ligatures: `Shaper` now applies `liga`, `calt` and `clig`
(the programming-font ligatures live in `calt`), `Shaper::with_overrides`
starts from those defaults and applies each `font-feature` entry, and
`crates/core` parses `font-feature = -calt, +ss01` into
`FontFeature { tag, value }` with repeated lines appending.

Evidence (2026-12-13): the release window with `font-family = Cascadia Code`
draws `->`, `=>`, `!=`, `<=`, `>=`, `<-`, `|>` as joined arrows and
operators, and the same config with `font-feature = -calt` draws the plain
pairs. Tests: `a_ligature_family_replaces_the_arrow_pair` (the arrow pair is
not `[hyphen, greater]`), `turning_calt_off_restores_the_plain_pair`, and the
ui-level `a_ligature_family_joins_the_arrow_in_the_scene` (the two atlases
differ with `-calt`); `cargo test --workspace` green, clippy and fmt clean.

One measurement changed the plan: shaping `->` still yields **two** glyphs,
which first read as "no ligature". Comparing against the single characters
settled it — `-` is glyph 765 and `>` is 909, while `->` gives 842 + 1437,
because Cascadia Code implements its ligatures as a substituted glyph per
cell. A monospaced ligature keeps the grid, so two glyphs is the correct
result and the run builder needs no change for this case.

M12 step 4 gave every cell its grapheme cluster. `read_cell` now reads
`GHOSTTY_RENDER_STATE_ROW_CELLS_DATA_GRAPHEMES_BUF` into a 16-codepoint stack
buffer (one FFI call, replacing the old Codepoint + HasText pair), fills
`StyledCell.ch` with the base scalar and `StyledCell.cluster` with the whole
cluster as an `Arc<str>` when there is more than one codepoint. The ui run
builder appends the cluster when the cell has one and the plain character
otherwise, so a combining mark shapes with its base inside one cell.

Measured what the library actually joins (2026-12-13): `a` + U+0301 + U+0302
and `e` + U+0301 become one cluster; `❤` + U+FE0F (variation selector)
becomes one cluster; but `👍` + U+1F3FD (emoji modifier), `👩` + ZWJ + `💻`
and the regional-indicator flag `🇷🇺` split into separate cells — the vendored
libghostty-vt applies only GB9 (extend/ZWJ attach leftwards), not GB10/GB11/GB12.
In the window the heart renders as one colour glyph, the thumbs-up leaves a
lone skin-tone square in the next cell and the flag renders as "R U"
(`caps-graphemes/frame-0.png`, `zoom.png`). Joining those in the renderer is
step 5's work, not a vt-sys change.

`StyledCell` lost `Copy` with the `Arc` field; `resolve_pair` takes
`&StyledCell`. Tests: `a_combining_mark_stays_in_one_cell`,
`a_variation_selector_joins_the_base_cell`, and the ui-level
`a_combining_mark_shapes_inside_its_base_cell` (no quad lands in the next
cell, the atlas differs from a plain `e`).

M12 step 5 joined the clusters the terminal core splits. `continues_cluster`
extends a run when the next cell is an emoji modifier (U+1F3FB..U+1F3FF) or
the run text ends with a ZWJ; an empty cell (the trailing half of a wide
cluster) no longer flushes the run, so a continuation after the gap can still
reach the base. Glyph placement changed with it: `ShapedGlyph` now carries the
byte offset of its source cluster (from `GlyphCluster::source.start`) and
`Run` keeps `(byte offset, column)` per cluster, so every glyph is drawn at its
own grid column instead of at the pen's accumulated advance. A composed
cluster therefore cannot shift the rest of the row.

Measured in Segoe UI Emoji (2026-12-13): `👍🏽` shapes to one glyph (1218),
`👩‍💻` to one glyph (1625), `❤️` to one glyph (4009) — the font composes all
three. `🇷🇺` shapes to two glyphs (290, 293): Segoe UI Emoji has no flag
glyph, so joining regional indicators would draw both letters on one column.
They are deliberately left as separate cells and still read "R U".

The core gives `👍🏽` four columns (base 2, modifier 2), so the composed
two-cell glyph leaves the modifier's two columns blank; the cursor sits after
them, so text and cursor agree. In the window `caps-graphemes/zoom.png` shows
one skin-toned thumbs up, one woman-technologist and no stray swatch. Tests:
`an_emoji_cluster_does_not_shift_the_row` (one colour quad, the following
letter stays on the core's column 5), plus the whole suite and clippy.

M12 step 6 added Kitty graphics end to end. `vt-sys` binds the image API:
`RenderState::images()` walks the placement iterator into `ImagePlacement`
(id, generation, layer, z, viewport cell, grid size, pixel size, source rect),
`Terminal::image_pixels` reads a stored image decoded to RGBA (RGB, gray and
gray-alpha widened), and `set_kitty_storage_limit` turns the protocol off by
setting a zero limit. `Session` exposes `images`, `image_pixels`,
`image_generation` and `set_kitty_graphics`. `Ui` caches pixels by
`(id, generation)` and emits `Scene::images` sorted by layer then z; the d3d11
backend uploads one RGBA texture per image, drops the ones the scene no longer
uses and draws three layers (below background, below text, above text) with
the colour pixel shader and a white vertex colour.

Two measurements shaped the work. First, the render state only reports
placements when the terminal knows its pixel size: `ghostty_terminal_resize`
carries the cell size, and a session created without it reports zero-sized
images and the iterator drops them. Second, a placement can appear without any
cell changing, so the app's `dirty` check kept the frame off screen; `Surface`
now also compares `Session::image_generation` (`IMAGE_PLACEMENTS_GENERATION`).

The blocker on this machine is ConPTY, not our code. A child's `ESC _ G ...`
never reaches the client: `powershell` writing the bytes through
`[Console]::OpenStandardOutput()` yields zero bytes on the pty while the same
command piped to a file writes them, and a DCS (`ESC P`) is dropped the same
way — conhost parses and swallows every control string it does not implement.
`PSEUDOCONSOLE_PASSTHROUGH_MODE` (0x8) is now passed to `CreatePseudoConsole`
with a fallback to flags 0 when a build rejects it, but Windows 11 23H2
(build 22631, this machine) accepts the flag and still drops the sequence, and
a `ESC[?9001h` handshake changes nothing. So images render only where the OS
forwards them (Windows 11 24H2 and later); the pipeline itself is proven by
tests: `a_kitty_image_reports_a_placement_and_pixels` (vt-sys),
`a_kitty_image_lands_in_the_scene` (ui) and
`a_kitty_image_reaches_the_target_texture` (offscreen D3D11, green pixels at
the quad's centre).

M13 made the config a first-class surface. `Config::set(name, value)` replaced
the per-line `match`, and `ConfigLoad::load` walks `config-file` includes with
`?optional`, `~`/`%VAR%` expansion, a canonical-path stack for cycles and a
depth cap of 16; `ConfigError` carries the file, so an error in an include
prints `path:line: message`. Line order now matters — a `theme` line replaces
the whole theme where it stands — and the color lines after it are kept in
`ThemeOverrides`, so a `light:X,dark:Y` pair resolves again without re-reading
the file. `Config::to_text` prints the effective settings and round-trips
through `parse`, including all bindings and a quoted `command`.

Themes became data: 75 Ghostty files from iTerm2-Color-Schemes (MIT, commit
`fc1d21a`, vendored under `crates/core/themes` with its license and a README)
are compiled into `builtin_themes.rs` by `build.rs`; a user theme is a file in
`%APPDATA%\tking\themes` and wins over the catalog.
`crates/app/src/system_theme.rs` reads `AppsUseLightTheme`, and the pair
follows it.

The CLI parses every key (`--name=value` through the same `Config::set`), plus
`--config-file`, `--show-config` and `--list-themes`, in `tking_app::cli` with
unit tests; unknown names and values exit 2 with the parser's message.
`State::reload_config` runs from a 1 s stat poll at the top of `about_to_wait`
and diffs the config into `Ui` (`set_font`, `set_padding`, `set_colors`), the
caption and the session setters; `ctrl+shift+,` forces it.

Evidence (2026-12-13): `cargo test --workspace` 244 tests green, clippy
`--all-targets -D warnings` clean, `fmt --check` clean. On a live window
(`PrintWindow`, temp `--config-file`): `font-size = 16` and `theme = dracula`
counted 10 888 samples of `#282a36` and 0 of `#eff1f5`; rewriting the file to
`font-size = 24` and `theme = catppuccin-latte` switched to 10 859 samples of
`#eff1f5` and 0 dracula within ~2 s; a broken `font-size = big` kept the
window running with the latte frame and printed
`...\config:1: \`big\` is not a font size`. With `APPDATA` pointed at a temp
dir, `theme = light:catppuccin-latte,dark:catppuccin-mocha` drew mocha with
`AppsUseLightTheme=0`, latte after flipping it to 1, and the registry value
was restored; a `my-test.conf` user theme drew its `#102030` background and
`--list-themes` printed `my-test (user)`.

M13 shipped as `0.9.0` (release run 49160806964, CI run 49160795364, both
green). `sha256sum -c SHA256SUMS` passes on the downloaded zip and installer;
the unpacked exe reports `tking 0.9.0`, `--list-themes` prints 75 names and
`--show-config` 61 lines, PE subsystem is 2, and the window report shows one
`Window Class` window (816×508), the winit event target, no visible
`PseudoConsoleWindow` and `conhost.exe`/`powershell.exe` as children.

`0.9.1` is the styling release (ADR 0021). `Ui::fill_header` dropped its 1 px
bottom rule, so the header and panes are separated only by the 5 % header
band, the 13 % inactive tabs and the pane-background active tab; a scene test
asserts no full-width 1 px solid sits at the header bottom. The close
confirmation and the installer's launch/error prompts no longer use
`MessageBoxW`: `crates/dialog` (`tking-dialog`) paints a frameless GDI dialog
in the theme palette (caption strip, wrapped message, rounded Secondary /
Primary / Danger buttons with a focus ring, hover, Enter/Escape/Tab/Space,
caption drag, DWM rounded corners and shadow, DPI scaling) and runs its own
modal loop. The app maps its active theme (`background`, `foreground`,
`ansi[4]`, `ansi[1]`); the installer uses Dracula.

Evidence (2026-12-14): `cargo fmt --check`, `cargo clippy --workspace
--all-targets -- -D warnings` and `cargo test --workspace` green (dialog
unit tests cover blend/contrast/dark detection; no Win32 window-driving
tests — user asked to keep GUI tests simple). `PrintWindow` captures: close
dialog 440×143 and launch prompt 440×218 with Dracula colors, a dark header
strip, purple primary / red danger buttons and a `tking` / `tking setup`
title; removing `WS_EX_DLGMODALFRAME` removed a 3 px white border (edge
pixels now 50,52,63 and 40,42,54). Release window capture at x=400: y=33..35
header `#32343f`, y=36..38 pane `#282a36` — no rule. `v0.9.1` shipped
(release run 49322437110, CI 49322428494, both green); `sha256sum -c
SHA256SUMS` ok on zip + installer; unpacked exe prints `tking 0.9.1`,
subsystem 2, one `Window Class` window 816×508 and no visible
`PseudoConsoleWindow`.

`0.9.2` fixes the dialog button outline (ADR 0021 follow-up): GDI
`RoundRect` left hard pixel staircases on the rounded buttons and focus
ring, so `crates/dialog` now blends the button body and ring directly into
a 32-bit DIB using rounded-rect SDF coverage. The ring is shown only after
Tab/arrow navigation (not on the default button at open) and always uses
the theme accent. Evidence (2026-12-14): `cargo fmt --check`, `cargo clippy
--workspace --all-targets -- -D warnings`, `cargo test --workspace` green;
`PrintWindow` captures of the close and launch dialogs show no ring at
open, and a posted `WM_KEYDOWN VK_TAB` shows the smooth purple ring on the
next button. `v0.9.2` shipped (release run 49337428861, CI 49337421576,
both green); `sha256sum -c SHA256SUMS` ok on zip + installer; unpacked exe
prints `tking 0.9.2`, subsystem 2.

M14 — Desktop extras (ADR 0022, `docs/plans/m14.md`). `crates/core/src/state.rs`
adds the `%APPDATA%\tking\state` format (version 1, line-based, atomic
write) with `WindowGeometry`/`WorkArea`/`fit_to_work_area`; `SplitTree` gains
`shape`/`from_shape` and `Workspace` `snapshot`/`restore`
(`TreeShape`, `TabSnapshot`, `WorkspaceSnapshot`, `RestoredWorkspace`). The
app saves geometry and the workspace on a clean exit and restores both with
`window-save-state`/`session-restore`, validating the window against the
monitor work area and spawning panes in their saved cwd. The scrollbar is a
pure layout in `crates/ui/src/frame.rs` (`scrollbar_layout`,
`ScrollbarHit`), drawn in the overlay layer, dragging through
`Session::scroll_to` (new `vt-sys` wrapper). The swap chain moved to
DirectComposition with premultiplied alpha, transparent window, premultiplied
shaders and a base/overlay opacity split; `background-opacity`,
`background-blur` (DWM blur-behind), `background-image` (WIC decoder in
`crates/app/src/background.rs`, cover fit) and `background-image-opacity`
apply live. Single instance uses a `Local\boeing240-tking` mutex and a named
pipe (`Activate`/`NewTab`), plus `tking --new-tab`. Quick terminal: `global:`
keybinds, `toggle_quick_terminal`, `RegisterHotKey` on a message-loop thread
(`crates/app/src/hotkey.rs`), `App` on `HashMap<WindowId, State>` with
`Role::Main`/`Role::Quick`, a top-docked, skip-taskbar, headerless quick
window with `quick-terminal-autohide`. Auto-update: `parse_release`,
`Release::installer`/`checksums`, `checksum_for` in core; `update::prepare`
downloads `SHA256SUMS` and `tking-setup-<ver>.exe` over WinHTTP (redirects,
128 MB cap), checks SHA-256 with `sha2`, and `auto-update = true` asks via
`dialog::confirm_update`, then spawns `/S --wait-pid=<pid> --launch`;
`crates/setup` gained `--wait-pid` and `--launch`.

Evidence (2026-12-14): `cargo fmt --all --check`, `cargo clippy --workspace
--all-targets -- -D warnings`, `cargo test --workspace` green (core 127+
integration, ui 4+30, app unit + offscreen 8, setup 2). Real windows with
`PrintWindow` and temp `APPDATA`: WM_CLOSE wrote the state file; a prefilled
state (2 tabs, 3-pane split, cwds) restored the layout, cwds and 900×600 at
120,90; a 300-line session showed the scrollbar thumb; a gradient
`background-image` drew behind the grid; a second launch exited 0 with one
`tking` process and `--new-tab` produced 2 tabs; a posted `WM_HOTKEY` opened
the quick window at 0,0 1920×516 with the PowerShell prompt and no header,
second post hid it, `WM_CLOSE` hid it without exiting and another toggle
showed it; against a local HTTP fixture `auto-update = true` downloaded
`tking-setup-0.10.0.exe` whose SHA-256 matched `SHA256SUMS`, the themed
`tking update` dialog (440×193) appeared, dismissing kept the app alive.
Not verified here: real global chord keypress, desktop translucency/blur
look (`PrintWindow` composites opaque), autohide on real focus loss.

M14 shipped as `0.10.0` (release run 49358026558, CI run 49358019830,
both green). `sha256sum -c SHA256SUMS` passes on the downloaded zip and
installer; the unpacked exe reports `tking 0.10.0`, PE subsystem 2. The
released `tking-setup-0.10.0.exe /S --dir=<tmp> --no-shortcut
--wait-pid=<pid> --launch` waited for a 3 s sleeper (3.3 s total), installed
the five files, launched `tking.exe`, added the directory to the user PATH
and the uninstall entry; `uninstall.exe --uninstall /S` removed the
directory, the PATH entry and the registry key.

M15 — Extensions and the agent (steps 1–5, 2026-12-14). Core:
`crates/core/src/json.rs` (strict `Value` parser/writer) and
`extension.rs` (manifest/catalog/Entry/Permission/SurfaceRef/permission
table, `valid_id`, `validate_program`, `parse_surface_name`, tests);
`config.rs` gains `Action::ShowExtensions`, `Action::Extension(String)`,
`extension-catalog` and the default `ctrl+shift+x` binding; `layout.rs`
`TabSnapshot.kinds` and state `ext "<id>.<surface>"` token with restore.
App: `http.rs` (WinHTTP moved out of `update.rs`), `extensions.rs`
(scan/download/SHA-256/safe unzip/install/remove/status, tests),
`dialog.rs` generic confirm + message, `crates/dialog` `ListDialog` with
pure `ListView` selection math, `cli.rs`/`main.rs` `tking extension
list|search|install|remove|update` (consent, `--yes`, `--installed`,
overrides), manager UI (`show_extensions`, `UserEvent::Catalog`/
`ExtensionOp`, background install/remove, consent dialogs), extension
surfaces (`State.kinds`, `Surface.kind/linked/last_command`,
`spawn_surface` env `TKING_SURFACE/PANE/BRIDGE/BRIDGE_TOKEN/THEME_*`,
`toggle_extension` with split/focus/link, default bindings layer,
`extension_title`, restore/fallback), and `bridge.rs` (named pipe,
32-hex token, reader/reply + writer threads, `hello`/`authorize`,
`events.subscribe`, dispatcher for context/pane/workspace/dialog/notify,
`workspace.open` tracking, `pane.keys` fixed bytes, events
command_finished/focus_changed/pane_closed/theme_changed, tests).
Fixture `examples/extensions/echo` (PowerShell `NamedPipeClientStream`,
`TKING_ECHO_SCRIPT`/`TKING_ECHO_LOG`) and `extensions/index.json` +
`README.md`.

Evidence (2026-12-14): `cargo fmt --all --check`, `cargo clippy
--workspace --all-targets -- -D warnings`, `cargo test --workspace` green
(core 143, app lib 43, dialog 4, plus integration suites). Local HTTP
fixture + temp `APPDATA`: CLI list/search/install/remove/update
(0.1.0 -> 0.2.0) passed; real window (computer screenshots, temp
profile, `TKING_ECHO_SCRIPT/LOG`): ctrl+shift+a opened Echo split (linked
pane 1), hello result carried extension/surface/pane/linked/permissions/
theme, context.pane returned cwd/viewport/selection/title/cols/rows/
last_command, pane.run typed and command_finished fired, pane.type/keys
worked, workspace.list/open/focus/close worked (close of unopened pane
-> `not opened by this extension`, closing opened pane emitted
pane_closed + focus_changed), dialog.confirm themed dialog returned
confirmed true, dialog.message showed OK dialog, notify returned {},
raw bad JSON -> `{"id":null,"error":"bad request"}`, bogus method ->
`unknown method`, theme reload emitted `theme_changed` (dracula -> nord),
mouse selection returned in `context.pane.selection`; limited manifest
(only terminal.read) returned `permission denied` for pane.type/run/keys,
workspace.open/close, dialog.confirm/message, notify; manager ctrl+shift+x
listed Echo not installed, Install consent dialog -> installed 0.1.0,
Remove consent -> folder gone, status not installed; toggle ctrl+shift+a
split -> linked shell focus -> Echo focus (tab title changed); state
file `ext "echo.echo"` restored on relaunch, and after removing the
extension the same state fell back to a shell pane with no bridge log.

M15 — Extensions and the agent (steps 6–9, 2026-12-14). Agent repo
`boeing240/tking-agent` (Rust, edition 2024, package `agent`): `manifest.json`
(surface `agent`, keybind `ctrl+shift+a`, five permissions, `min_tking`
`0.11.0`), config with Windows Credential Manager keys
(`CredWriteW`/`CredReadW`, env override), OpenAI/Anthropic SSE providers
over WinHTTP, tools (read/write/edit/glob/grep/shell visible|background|
captured/todo/task/skill/memory/bash_output/bash_kill/lsp_diagnostics/MCP),
permission engine with bridge `dialog.confirm` and TUI fallback, JSONL
sessions (`/resume`, `--continue`, `/clear`), linked-pane context and
selection quoting, plan mode, subagents, MCP and LSP stdio clients,
usage/cost, slash commands and the inline crossterm TUI. Fixes found by the
real-window run: the bridge client keeps all pipe I/O in one thread (a
synchronous Windows named pipe deadlocks on `WriteFile` while another
handle has a pending `ReadFile`), key events ignore
`KeyEventKind::Release` (Windows sends Press and Release, every typed
character doubled), LSP relative paths are canonicalized and matched by
language, `display_relative` strips the `\\?\` prefix, Ctrl+C cancels a
stream and quits. CI and release workflows (GNU host + MinGW) are green on
`main` and on tags.

Evidence (agent): `cargo fmt --all --check`, `cargo clippy --workspace
--all-targets -- -D warnings`, `cargo test --workspace` green (34 tests).
Standalone `--once` against the local SSE fixture: hello/bridge, READFILE,
WRITEASK approve/deny, SUBAGENT, SKILLDEMO, LSPFX, BGFX, MCPTOOL, PLANWRITE,
`/help`, `/remember`, `/usage`, `/model`, `--set-key`/`--delete-key`
(cmdkey), `--version`. Real tking window (debug build, temp `APPDATA`,
fixture provider + fixture MCP/LSP, `TKING_AGENT_DEBUG`): `ctrl+shift+a`
opened the Agent split linked to pane 1; welcome showed provider/model, root,
linked pane (bridge on), permissions and key hints; `CONTEXT` returned the
linked pane cwd/title/viewport; `WRITEASK` showed the themed `Agent
permission` dialog and after OK wrote `agent-note.txt`; `/clear` started a
new session; `READFILE` showed the tool block and file contents; `SUBAGENT`
returned the subagent answer; `SKILLDEMO` loaded the skill; `LSPFX` showed
`main.rs:1:1: warning: fixture diagnostic`; `BGFX` asked permission for
`shell` and started background task 1 (`bash_output` returned running);
`MCPTOOL` asked permission for `mcp_fixture_echo` and returned `echo: hi`;
`/usage` printed `in 500 / out 250 tokens, $0.0010`; `/plan` switched to
read-only and `PLANWRITE` got `plan mode is read-only; write is disabled
until the plan is accepted`, then the accept prompt declined with `n`;
`/help` listed the commands. Not verified: a real LLM turn (no API keys).

Release and catalog: agent `v0.1.0` (run 49394033074, CI 49393956997 green)
published `agent-0.1.0.zip` + `SHA256SUMS`; the manifest still said
`min_tking 0.10.0`, so `0.1.1` (`91b98e4`, tag `v0.1.1`, CI + release green)
sets `min_tking 0.11.0` and publishes `agent-0.1.1.zip` (498534 bytes,
sha256 `eb05764f337022f5b661071f3a1c86ccd213b3c80b6b69703eb6d5016d8df5db`).
`extensions/index.json` lists `agent` `0.1.1` with that URL, sha256,
`min_tking 0.11.0` and the five permissions; `extensions/README.md` shows
the same entry. tking bumped to `0.11.0` (workspace `Cargo.toml`); fmt,
clippy and `cargo test --workspace` green (core 143, app lib 43, dialog 4,
integration/offscreen/update/clipboard, font, pty, ui, vt-sys, setup).

Real-catalog install (2026-12-14, debug `tking 0.11.0`, clean temp
profile, fixture provider on 8766): manager (`ctrl+shift+x`) fetched
`https://raw.githubusercontent.com/boeing240/tking/main/extensions/index.json`
and listed `AI Agent — agent` `not installed`; Install opened the themed
`tking extensions` consent dialog `Install AI Agent 0.1.1?` with the five
permissions; after Install the manager showed `installed 0.1.1`, and
`%APPDATA%\tking\extensions\agent\` held `agent.exe`, `manifest.json`,
`README.md`. `ctrl+shift+a` opened a tab `Agent` whose welcome showed
`Agent 0.1.1 · fixture/fixture-model`, root, `linked pane: 1 (bridge on)`,
permissions and key hints; a `hello` turn replied `hello from fixture` and
the fixture request log recorded the request with the linked-pane tool set.
CI `49396577122` on `f2c67c3` green. Tag `v0.11.0` pushed; release run
`49397491695` success published `v0.11.0` (`releases/latest` points at it):
`tking-0.11.0-x86_64-pc-windows-gnu.zip` (2510416 bytes, sha256
`204b90a833114a24e16503edf7c73b487ae783dc8423668f149beb6d8ca9adea`),
`tking-setup-0.11.0.exe` (6432768 bytes, sha256
`2681778e9083932e8d96233c44c08ef8ef4764723fadeab74c01e5e32ba480e0`), and
`SHA256SUMS` (both checked with `sha256sum -c` OK); the zipped `tking.exe`
prints `tking 0.11.0`, PE machine `0x20b`, subsystem 2 (GUI).

GitHub issues #1–#5 (2026-12-15): #1 `extension list` now prints
`AI Agent (id: agent) 0.1.1 — …` (`print_entry` and the `--installed`
branch) and the manager subtitle reads `id: agent — …`. #2 reproduced in
PowerShell: release `tking.exe` was window-subsystem, PowerShell returned
to the prompt and PSReadLine consumed `y` while `tking.exe` blocked in
`read_line()` on `Proceed? [y/N]` (same interleaving in the #1 screenshot;
git-bash waited and worked). Fixed by splitting the binaries: `tking.exe`
(console) runs CLI actions and spawns `tking-gui.exe` (window) with
`DETACHED_PROCESS` and null stdio for `Run`; the shortcut, `--launch` and
the setup launcher target `tking-gui.exe`; `xtask package`/`icon` patch
both. Verified: PE subsystem 3 for `tking.exe` and 2 for `tking-gui.exe`;
from PowerShell with a temp `APPDATA`, `--version` and `extension list`
wait and print in order, interactive `extension install agent` read `y`
and printed `installed agent 0.1.1`, `tking` returned at once and left
one responding `tking-gui` window, `--new-tab` reached it; `cargo xtask
package` zip and `cargo xtask setup` payload contain both exes; fmt,
app/xtask clippy and `cargo test --workspace` green (local clippy 1.89
flags the pre-existing `clippy::const_is_empty` on `payload::FILES` in
setup, CI on stable is green). Issues #3–#5 remain.

GitHub issue #3 (2026-12-15): two causes. (1) `paste_from_clipboard`
answered `PasteOutcome::Unsafe` with stderr (nowhere in the GUI):
`ghostty_terminal_paste` refuses any line terminator outside bracketed
paste, and the default `powershell.exe` 5.1 ships PSReadLine 2.0.0, which
has no bracketed paste (DLL strings carry neither "bracketed" nor
"2004"), so every multiline paste was dropped silently; (2)
`OpenClipboard` was called once, so a process holding the clipboard made
`read_text` return `None`. Fix: `clipboard::open` retries with a doubling
delay (10→320 ms, 630 ms total); `paste_from_clipboard` trims trailing
whitespace and retries without consent (Windows Terminal's trimPaste),
asks `dialog::confirm_paste` ("Paste anyway", Cancel default) otherwise,
and reports an empty clipboard or an error in a message dialog. Tests:
`paste_with_consent_writes_a_line_break_outside_bracketed_paste` (writes
`a\rb`), `reads_text_while_another_process_holds_the_clipboard_open`
(PowerShell helper holds `OpenClipboard` for 150 ms). Clipboard tests now
share a mutex; not verified in the real window (synthetic input does not
reach it here).

GitHub issue #4 (2026-12-15): `ctrl+v` was not in
`default_bindings` (only `ctrl+shift+v` and `shift+insert` pasted), so it
reached the program as `^V`; Windows Terminal and conhost paste on
`ctrl+v`. Added `bind(ctrl, V, Action::Paste)` and the `unbind` keybind
action (`keybind = ctrl+v=unbind` removes a default binding, as in
Ghostty). Tests: `defaults_cover_paste_and_copy` checks `ctrl+v`;
`a_keybind_can_unbind_a_default` checks the removal leaves `ctrl+shift+v`
pasting. README documents the keys and `unbind`.

GitHub issue #5 (2026-12-15): Enter in opencode. opencode 1.19.6
(OpenTUI, Bun) turns on the Kitty keyboard protocol with flags 5
(`\x1b[>5u`). A PTY probe of the tking encoder against that opencode
shows plain `GhosttyKey::Enter` sending `\r` and submitting (session
created, `session.prompt` sent), while `GhosttyKey::NumpadEnter` sends
`\x1b[57414u`; OpenTUI decodes 57414 as `kpenter`, and opencode binds
`input_submit` to `return` only, so `kpenter` falls into the textarea's
newline action and inserts `\n`. The prompt history of the incident
matches: entry #26 ends in a trailing `\n`. `crates/app/src/input.rs`
kept the physical `KeyCode::NumpadEnter`, which also kept numpad Enter
from triggering Enter bindings and find-bar navigation. Fix:
`pressed_code` now folds numpad keys through `numpad_code`, which maps
`NumpadEnter` + logical `Enter` to `KeyCode::Enter` (the same value
Windows consoles send for both Enter keys) next to the existing
NumLock-off navigation rule. Tests: `input::tests::numpad_enter_reports_enter`
and `numpad_navigation_and_plain_enter_keep_their_codes`;
`crates/core/tests/kitty_keys.rs::enter_stays_carriage_return_in_every_mode`
pins `\r` for legacy, `\x1b[>1u` and `\x1b[>5u`. Verified: fmt, clippy
`-D warnings` on app/core, `cargo test -p tking-app -p tking-core` green.
Not driven through the real window (synthetic input does not reach it
here). One detail left open: Ctrl+C while opencode is creating a session
(`session.create` in flight) makes opencode submit an empty text part
(`{"type":"text","text":""}` in `opencode.db`, prompt history entry
#27); that is inside opencode, not reproducible from tking's encoder.

Reproduction note from omo memory: the OpenCode 1.19.6 probe on Windows
used temporary directories for `XDG_DATA_HOME`, `XDG_STATE_HOME`, and
`XDG_CONFIG_HOME` to isolate its database, prompt history, and configuration
from the user's regular OpenCode sessions.

GitHub issue boeing240/tking-agent#1 (2026-12-15): agent mode did not
open on `ctrl+shift+a`. A running window built `extension_bindings` only
at startup and after an in-window manager install/remove, so the agent
installed by the CLI while tking was open (the #2 flow ran the CLI inside
a terminal) left `installed` stale: the manifest keybind never matched
and the chord went to the shell. Fix: `extensions_stamp()` (size + mtime
of the extensions folder and every `manifest.json`) is checked in the
1 s `poll_config`, and `focused(true)` calls `reload_extensions()` so a
background CLI install lands on return; `reload_extensions` stores the
stamp after scanning. Verified in a real debug `tking-gui` window with a
temp profile: copying `agent 0.1.1` into `extensions/agent` while the
window ran, waiting ~2 s, then `keybd_event` `ctrl+shift+a` opened the
Agent split (the pane showed the no-key message from the temp profile);
`tking.exe extension install agent --yes` into a fresh temp profile,
then launching the window, opened the same split; fmt, clippy
`-D warnings` (app) and `cargo test --workspace` green. Not verified: a
real LLM turn (no API keys).

Release 0.11.1 (2026-12-15): CI `49572779509` on `81a9381` green; tag
`v0.11.1` pushed; release run `49573623937` success; `releases/latest`
points at `v0.11.1`. Assets: `tking-0.11.1-x86_64-pc-windows-gnu.zip`
(2865148 bytes, sha256
`ef49d0d7f35b7a47b70af0b11720ced444b2156a1610b3623260e86f2b712bad`),
`tking-setup-0.11.1.exe` (7188992 bytes, sha256
`cdc44f7fdd976bc6c794e27aa95c898855bfc3f62a4a13f4f664405c6f7b6dfb`),
`SHA256SUMS` (both `sha256sum -c` OK); the zip holds `tking.exe`
(subsystem 3, prints `tking 0.11.1`) and `tking-gui.exe` (subsystem 2).
Issue `boeing240/tking-agent#1` closed with the cause and fix comment;
the agent repo stays at `v0.1.1` (no commits after the tag). The
`v0.11.0` tag stayed without the `679adae` fixes, which shipped here.

Extension overlay panes (2026-12-15): opening the agent pane narrowed the
terminal (190 → 94 columns maximized, 80 → 39 at the default 816 px
window) and libghostty-vt reflowed the scrollback; ConPTY programs that
format to the console width (the PowerShell `ls` table at 56 columns)
hard-wrap with real line breaks and never unwrap when the pane widens, so
the text stayed mangled. A second ConPTY mismatch: `ResizePullScrollback`
defaulted to true, pulling scrollback rows into the viewport when the pane
grows, which ConPTY then overwrote. Fix (ADR 0024): extension surfaces are
floating overlay panes (`SplitTree::floating`, `Workspace::set_floating`);
the terminal keeps its whole rect and grid, the overlay takes its split
side on top (`PaneView.overlay` paints it in the overlay layer with an
opaque default-background fill and a 1 px separator, sorted last); no
scrollbars while an overlay is up, `pane_at`/`scrollbar_hit` iterate in
reverse, the find bar clips to the visible part of a covered pane, and
restore derives floating from the extension kind. `spawn_surface` also
calls `Session::set_resize_pull_scrollback(false)`. Verified in a
temp-profile debug `tking-gui`: 1936×1048 window with 166-char ROW lines —
before the split one line per row, after it the same unwrapped rows with
the right half covered by the Agent pane; 816×508 window with `ls` at 80
columns — the table stayed unchanged after the split (was 80 → 39 reflow).
Tests: `layout::tests::a_floating_pane_overlays_its_sibling_without_taking_space`,
`resizing_a_floating_split_moves_only_the_overlay`,
`closing_a_floating_pane_clears_its_flag`,
`unsetting_floating_restores_the_normal_split`,
`session::tests::resize_with_pull_disabled_keeps_the_viewport_anchored`,
`an_overlay_pane_covers_its_sibling_in_the_overlay_layer`; fmt, clippy
`-D warnings`, `cargo test --workspace` green.

Agent provider, key and 0.1.2 (2026-12-15): `%APPDATA%\tking-agent\config.json`
now defaults to `starimg` (`kind: openai`, `https://ai.starimg.ru/v1`, model
`deepseek-v4.1-flash-1017`), with `openai` and `anthropic` entries kept;
`STARIMG_API_KEY` is stored in Windows Credential Manager as
`tking-agent:starimg` and `agent --once` replies (`pong`). `agent 0.1.1
--set-key` stored an unreachable credential: `set_key` encoded the target
without the NUL terminator `CredReadW` reads, so `key_for` never found it.
Fixed in `tking-agent` 0.1.2 (`credential_target_utf16`, test
`credential_targets_end_with_a_nul`); CI run `49607908165` green, release
run `49607913473` success, `agent-0.1.2.zip` sha256
`63230c334b6db5e4f117f7d5bc16322168b32379b5db4beed657b250ca068c1c`;
`extensions/index.json` updated to 0.1.2.

Release 0.11.2 (2026-12-15): CI `49609502307` on `f02258a` green; tag
`v0.11.2` pushed; release run `49610422130` success; `releases/latest`
points at `v0.11.2`. Assets: `tking-0.11.2-x86_64-pc-windows-gnu.zip`
(2875548 bytes, sha256
`a5e88a85b5319abd7fc2f3ecb05cdd8876d5c4b03bb530431d0dcba62da009c1`),
`tking-setup-0.11.2.exe` (7207936 bytes, sha256
`4c2455236f1aa51f6d89d05d32d5daf4776dc61662e03d09f3b1287edcba26a3`),
`SHA256SUMS` (both `sha256sum -c` OK); the zip holds `ghostty-vt.dll`,
`LICENSE-libghostty-vt.txt`, `README.md`, `tking.exe` (subsystem 3, prints
`tking 0.11.2`) and `tking-gui.exe` (subsystem 2). Installed agent updated
to 0.1.2 with `tking extension update agent --yes` against the updated
catalog.

Agent live region stays put while typing (2026-12-15): typing in the
agent pane moved the status line and prompt up one row per keystroke,
eating the transcript above. Cause: `Tui::clear_live` issued `MoveUp(2)`,
but `draw_live` leaves the cursor on the prompt row, one row below the
status row, so the clear started one row above the status line. Fix in
`tking-agent` 0.1.3 (`src/tui.rs`): `live_layout(width)` simulates the
prompt and input (wrap by cell width, Shift+Enter newlines, cursor
position) and `clear_live` moves up `1 + cursor_row`; `draw_live` places
the cursor from the last input row; `status_line` truncates by cells, not
chars; `\x1b[K` is skipped on a full row so pending wrap cannot erase the
last cell. Tests:
`the_live_region_stays_on_the_status_row_while_typing`,
`live_layout_tracks_wrapped_and_multiline_input`,
`status_is_truncated_by_cells_not_chars`. Verified in a temp-profile
debug `tking-gui` with the debug agent: typing `абвгде` through posted
`WM_KEYDOWN`+`WM_CHAR` left the welcome lines and status row in place.
Agent CI run `49618988364` green; release run `49618996224` success;
`agent-0.1.3.zip` sha256
`fb8a4951ffec528b5b688e3a93f7419733138cb55b7714e298dc2a8a4edbf9a3`
(manifest 0.1.3, `agent.exe --version` prints `agent 0.1.3`);
`extensions/index.json` updated to 0.1.3.

Closing an extension pane hung tking (2026-12-15): closing the tab or pane
of the agent froze the window (Not Responding) with the agent still alive
and the state file not rewritten. Repro: restored `[H 0.5 shell agent]`,
clicked the tab close button, confirmed the close dialog — tking froze.
Cause: `close_surface_handle` drops the pane's `Bridge` before killing the
PTY; `Bridge::drop` called `CloseHandle` on the pipe while the bridge
reader thread sat in a synchronous `ReadFile` on the same handle, and
`CloseHandle` waits for pending synchronous I/O — the agent was idle and
never wrote, so the UI thread blocked forever. Fix: `Pipe::close` only
marks the pipe closed and calls `CancelIoEx` to wake the reader/writer;
the handle is closed in `Pipe::drop` once the last `Arc<Pipe>` is gone
(`Bridge::close` now cancels too). Test:
`dropping_a_bridge_with_a_silent_client_does_not_block`. Verified with
the same repro after the fix: tab close and confirm exit cleanly; fmt,
clippy `-D warnings`, `cargo test --workspace` green.

Release 0.11.3 (2026-12-15): CI `49619742836` on `e696425` green; tag
`v0.11.3` pushed; release run `49621093706` success; `releases/latest`
points at `v0.11.3`. Assets: `tking-0.11.3-x86_64-pc-windows-gnu.zip`
(2875828 bytes, sha256
`7864eb1ba734dcd6fc33c5a20aac8b16889b41c7c4ff7363fabfd11300b893ff`),
`tking-setup-0.11.3.exe` (7207936 bytes, sha256
`82f3c33ea37d81e8132a62e57f24bef15433c916334db4e81154b4f1d5ee7ade`),
`SHA256SUMS` (both match); the zip holds `ghostty-vt.dll`,
`LICENSE-libghostty-vt.txt`, `README.md`, `tking.exe` (subsystem 3, prints
`tking 0.11.3`) and `tking-gui.exe` (subsystem 2).

Agent 0.1.4: status strip during turns, UTF-8 squares, hung-turn cancel
(2026-12-15): three user reports fixed in `tking-agent` 0.1.4 (`7490343`,
tag `v0.1.4`).
- Status strip disappeared on submit and came back only after the answer:
  the main loop cleared the live region on submit and `run_turn` printed
  without redrawing it. `Tui` now has a turn footer (`begin_turn`,
  `end_turn`, `clear_footer`, `draw_footer`, `advance_stream`): the status
  row stays under streamed text and printed tool lines, refreshed after
  usage updates, and `end_turn` hands the row to the normal live region.
  Verified in a temp-profile debug `tking-gui` with a local fake provider
  streaming 20 Cyrillic lines: mid-turn the status row sat below partial
  text, after the turn above the prompt.
- Output occasionally showed `�` squares: `post_sse` decoded every
  WinHTTP read with `String::from_utf8_lossy` (4096-byte buffer), so a
  multi-byte character split across reads became U+FFFD; shell output
  `Sink`/`spawn_reader` did the same. Added `SseBuffer` (whole SSE lines)
  and `Utf8Stream` (streaming decoder keeping incomplete tails); tests
  `sse_buffer_keeps_a_character_split_across_reads`,
  `utf8_stream_keeps_a_character_split_across_reads`. Also found
  `WinHttpReadData` waits until the buffer fills or the response ends:
  with 4096 a 3.6 s stream arrived as one burst at 3.6 s; 512 delivers
  batches every ~0.3 s, so streaming is visibly incremental.
- A hung agent could not be interrupted: Esc only worked inside
  `stream_step`; tools (shell, MCP, LSP, bridge waits) blocked the UI
  thread. Added `cancel` (Esc/Ctrl+C latch, polled on the UI thread,
  read by workers), detached parallel subagents with cancel checks, and
  `taskkill /F /T` tree-kill for cancelled/timed-out shell commands
  (killing only `cmd` left `ping` holding the pipes, so reader joins
  hung). Verified in the real window: Esc cancels a hung provider stream
  and a `ping -n 30` shell call, both print `[cancelled]` and return to
  the prompt within a second.
Agent CI run `49642779941` green; release run `49642784535` success;
`agent-0.1.4.zip` sha256
`f23fa5f505a1d2282e769d5d917d4deeb52c0205f6239e1f6965e5c08f370c9e`
(manifest 0.1.4, `agent.exe --version` prints `agent 0.1.4`);
`extensions/index.json` updated to 0.1.4.

Agent 0.1.5: cmd output decoded from the OEM code page (2026-12-15): the
user still saw squares when the agent ran `ls`. The session log showed
the real cause: `cmd /C` writes its own messages and legacy output in
the console OEM code page (CP866 on Russian Windows), while the agent
decoded every shell stream as UTF-8. `shell_command` now prefixes
`chcp 65001>nul &` so builtins and UTF-8-aware tools emit UTF-8, and
shell output is accumulated as bytes and decoded whole: valid UTF-8 as
UTF-8, otherwise `MultiByteToWideChar(CP_OEMCP)` (tests
`output_decodes_utf8_and_oem_codepage`,
`shell_output_has_no_replacement_characters`). Agent 0.1.5 (`e8a471e`,
tag `v0.1.5`): CI run `49646458331` green, release run `49646464147`
success, `agent-0.1.5.zip` sha256
`14b4b897edfb7a1c53b672f3b2b7572ec735499df1b85cebd62299d46ff22d38`
(manifest 0.1.5, `agent.exe --version` prints `agent 0.1.5`);
`extensions/index.json` updated to 0.1.5.

Command suggestions at the terminal prompt (2026-12-15): added a popup while
typing at a shell prompt. New `crates/core/src/suggest.rs` stores counts and
recency per context in `%APPDATA%\tking\suggestions` (atomic save, format
`version = 1`), merges `TERMINAL_BUILTINS` with history, and ranks by count,
recency, built-in order, then text; tests
`frequent_prefix_matches_come_first`,
`builtins_are_offered_and_recent_breaks_frequency_ties`,
`round_trips_counts_and_recent`. `Session::input_text()` reads the typed
prefix from a captured prompt start to the cursor; `replace_input()` sends
backspaces and pastes the accepted text. `Frame` gains
`SuggestionPopup` / `suggestion_layout` (above the input row, else below,
clamped) drawn as an overlay; the app shows up to 8 suggestions, ↑/↓ wrap,
Tab accepts, Esc dismisses per pane/query, Enter passes to the shell, and
`CommandFinished` records the command. While verifying in a real window, a
pre-existing PowerShell bug surfaced: char-by-char input left an extra blank
row and the cursor on a ghost row after the second command, because
libghostty-vt starts a fresh line on `133;A` and ConPTY delivers the prompt
marks before PSReadLine's newline. `tking.ps1` now omits `133;A` and the
prompt row/col is captured when the prompt is actually drawn (tests
`input_text_reads_the_prompt_line_and_captures_the_command`,
`input_text_follows_the_drawn_prompt_row`). Verified in a temp-profile debug
`tking-gui` (Cascadia Mono 16): history popup for `echo`, Tab replaced the
line with `echo one`, built-ins for `git` (history first after running
`git log`), ↓ selected `git log`, Tab accepted it, Esc hid the popup; the
suggestions file recorded `echo one` (2) and `git log` (1) with no prompt
text. `cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D
warnings` and `cargo test --workspace` green.

Release 0.11.4 (2026-12-15): CI `49660375316` on `f0e55c5` green; tag
`v0.11.4` pushed; release run `49660994758` success; `releases/latest`
points at `v0.11.4`. Assets: `tking-0.11.4-x86_64-pc-windows-gnu.zip`
(2918041 bytes, sha256
`223264f0dfcea53891e52ce2c4a89798372110c59ecb3dfbc9dbb0915aeed39f`),
`tking-setup-0.11.4.exe` (7306752 bytes, sha256
`b311ee1430376611af3faba231dfa8a0d356d1625f92dd31ed27429678a49d34`),
`SHA256SUMS` (both OK); the zip holds `ghostty-vt.dll`,
`LICENSE-libghostty-vt.txt`, `README.md`, `tking.exe` (prints
`tking 0.11.4`) and `tking-gui.exe`.

Extension hotkey dead in a tking-gui launched from cmd (2026-12-16):
Ctrl+Shift+A stopped opening the agent pane in the running 0.11.4 window.
Repro: a debug window launched from cmd with `TKING_TRACE_EXT=1` logged
`toggle_extension(agent.agent)` then `spawn failed ... cwd=Some("C:\\Users\\nuvez"): invalid environment entry` naming `=C:`, and closed the pane
(`surface=None`); the same debug window from bash (no pseudo entries)
kept the pane. Cause: `merged_env` copied `std::env::vars_os()`, which on
Windows can include hidden per-drive variables (`=C:`, `=::`, `=ExitCode`),
into the extension's `CommandSpec`; `crates/pty/src/win.rs::environment_block`
rejects keys containing `=` (Windows forbids them), so extension spawn
failed, and `apply_layout` only logs the error with no stderr in the GUI.
Shells were unaffected because they inherit the parent env. Fix in
`crates/app/src/app.rs`: `merge_env(parent, extra)` drops empty and
`=`-containing parent keys before applying `extra`; test
`windows_pseudo_variables_are_dropped_from_the_extension_env`. Verified
with the same cmd-launched debug window: `toggle_extension created
pane=PaneId(3) surface=Some(false)` (pane stayed). fmt, clippy for
`tking-app`, `cargo test --workspace` green (the local run needs
`TKING_SHELL_INTEGRATION` unset because this agent's own shell runs inside
tking).

Release 0.11.5 (2026-12-16): CI `49784753069` on `75ee3a3` green; tag
`v0.11.5` pushed; release run `49784760923` success; `releases/latest`
points at `v0.11.5`. Assets: `tking-0.11.5-x86_64-pc-windows-gnu.zip`
(2918159 bytes, sha256
`15488b26e0771466f1c2933f61855cac3bdc38cadf3a35ac40f5431c2e705a92`),
`tking-setup-0.11.5.exe` (7307264 bytes, sha256
`a5515c0d9274e6bb6a4ee04e72955586fbe529e5e9728e1401dd95ea06b5fc2c`),
`SHA256SUMS` (both OK); the zip holds `ghostty-vt.dll`,
`LICENSE-libghostty-vt.txt`, `README.md`, `tking.exe` (subsystem 3, prints
`tking 0.11.5`) and `tking-gui.exe` (subsystem 2).

Suggestion popup swallowed history arrows (2026-12-16): with the popup
open, ↑/↓ moved the suggestion selection and never reached PSReadLine, so
command history could not be browsed while typing. Cause:
`App::suggestion_key` in `crates/app/src/app.rs` captured bare ArrowUp and
ArrowDown whenever `self.suggest` was open (which is any non-empty query
with matches). Fix: the decision moved into the pure
`suggest_action(mods, key)`; plain arrows return `None` and pass through to
`session.key` (shell history), Ctrl+↑/↓ move the selection, Tab accepts,
Esc dismisses; Ctrl+Shift+arrows and Ctrl+Tab still fall through to window
bindings. Test `plain_arrows_browse_history_while_the_popup_is_open`. fmt,
clippy for `tking-app`, `cargo test --workspace` green (with
`TKING_SHELL_INTEGRATION` unset as before).

Release 0.11.6 (2026-12-16): CI `49793817469` on `12f8f06` green; tag
`v0.11.6` pushed; release run `49793829150` success; `releases/latest`
points at `v0.11.6`. Assets: `tking-0.11.6-x86_64-pc-windows-gnu.zip`
(2918063 bytes, sha256
`af0df66376f6884e98be38b0438ece8c1b4d7b0e42c017fb18ea9f1ae14c5648`),
`tking-setup-0.11.6.exe` (7307264 bytes, sha256
`65f500f092b006ed191eb7577a51a39d5d126f2d4707b0a93a1e726f1289cfb5`),
`SHA256SUMS` (both OK); the zip holds `ghostty-vt.dll`,
`LICENSE-libghostty-vt.txt`, `README.md`, `tking.exe` (prints
`tking 0.11.6`) and `tking-gui.exe`.

Agent 0.2.0 and tking 0.12.0 (2026-12-16): plan `docs/plans/agent-0.2.md`.
tking-agent 0.2.0 (A1–A5, B1–B6): project instructions (`AGENTS.md`/`CLAUDE.md`
from root up to home, 16 KB per file, 32 KB total), project/global memory
(`memory/projects/<hash>`, `memory` tool `scope`, `/remember` → project notes),
model compaction (`context_window`, `compact_at`, system summary entry, local
fallback), persistent `cmd` shell (`chcp 866`, CP866 command input, marker with
exit code, timeout/cancel resets), background task events inside the turn,
config hot reload (`load_stamped`, `reload_if_changed`), `render.rs`
markdown-lite and tool lines, two-sided status with phase/footer, history file
+ editing shortcuts + completion, inline `choose` (Allow once / Allow for
session / Deny, plan accept, `/model`, `/resume`), `ask_user`, `/todos`, and a
15 s turn notification when the bridge grants `notify`. fmt, clippy, 73 tests
green; CI `49804782788` on `ee2c9ed` green; tag `v0.2.0`; release run
`49805330454` success; `agent-0.2.0.zip` (568151 bytes, sha256
`35b86262bc77dc069bd91406bea64df02b9e802a80a2e83fa7c9face03f4d750`) matches
`SHA256SUMS`; catalog moved to 0.2.0.

tking 0.12.0: `dialog.choose` (`{title, message, options}` → `{"index":
N|null}`, permission `dialogs`, `known_method`), `ListDialog` with
Cancel/Choose so Enter and Esc differ, `bridge::choose_params` validation +
test, ADR 0026. tking-agent 0.3.0: `Bridge::dialog_choose` → `choose_index`,
`Agent::choose` uses the bridge when it answers and falls back to inline
`tui.choose` on any error (an old bridge answers `unknown method`), test
`choose_index_reads_the_reply_and_treats_null_as_cancel`; fmt, clippy, 74
tests green; CI `49807269214` on `9d99eb7` green; tag `v0.3.0`; release run
`49808332927` success; `agent-0.3.0.zip` (568910 bytes, sha256
`ecc2a04d73ec4c101cf41e7d111d56291ef03dccf360606db843490aba6dec60`) matches;
catalog moved to 0.3.0.

tking 0.12.0 release: CI `49806442976` on `04982bd` green; tag `v0.12.0`;
release run `49807239804` success; `tking-0.12.0-x86_64-pc-windows-gnu.zip`
(2919828 bytes, sha256
`f73afa05f6d3c11e88a136b1653a3c0203df0d2a53c87b1988cc909261434fb3`) and
`tking-setup-0.12.0.exe` (7311872 bytes, sha256
`0a53859bc09a85ed68e5c7b3461bcde78480dc616776ded9c24f54e7431f2240`), both match
`SHA256SUMS`. Local `cargo test -p tking-app` needs `TKING_SHELL_INTEGRATION`
unset (the PowerShell integration test fails without it). Real-window QA of
agent 0.2/0.3 (phases, markdown, chooser through `dialog.choose`) was not run.

Agent 0.2/0.3 real-window QA (2026-12-16, plan `docs/plans/agent-next.md`
Phase 0; artifacts in the temp dir `tking-agent-qa/`: `fixture.mjs`,
`requests.jsonl`, `shots/01..78-*.png`, `post.ps1`/`shot.ps1`/`click.ps1`): the installed `tking-gui 0.12.0` (copied to `tking-qa.exe` with
the mutex renamed so the user's window stayed untouched) ran the installed
`agent 0.3.0` from a temp QA profile (`APPDATA`/`LOCALAPPDATA`/
`TKING_AGENT_HOME` redirected, `TKING_AGENT_DEBUG` log) against a local
Node SSE fixture (`/v1/chat/completions` on 127.0.0.1:8767, requests logged,
per-prompt scripted replies, `qa-control.json` for compaction modes). Input
was posted as `WM_KEYDOWN(VK_PACKET)`+`WM_CHAR` to the window, dialogs were
driven by `WM_KEYDOWN` to their own `TkingListDialogWindow`/`TkingDialogWindow`
handles, captures via `PrintWindow(hwnd, hdc, 2)`.

Verified PASS:
- `AGENTS.md` + `CLAUDE.md` (project root = pane cwd) both reached the
  system prompt (markers present in the logged request), root is the pane
  directory.
- `/remember QA-NOTE-FRESH-123` wrote `memory/projects/<hash>/notes.md`
  (`- QA-NOTE-FRESH-123`); `memory write` scope global wrote
  `memory/qa-note.md`; `memory read` without scope in a project without
  that note falls back to global; the system prompt carried `# Memory` with
  `## project notes` and the global note summary.
- Compaction on `context_window: 120`: after the 2nd/3rd turn the feed
  printed `[compacted N earlier messages]`, the session JSONL began with a
  system `Summary of earlier conversation: COMPACT-SUMMARY-OK…` row and kept
  the recent tail; with `compact: slow` the footer showed
  `compacting… 2.1s` and Esc printed `[compaction cancelled]` with the
  turn continuing and no summary row; with `compact: empty` the summary was
  built locally (`Summary of earlier conversation:\nsystem: … user: …`).
- Persistent shell: `cd /d C:\Windows && cd` printed `C:\Windows` and the
  next call's `cd` also printed `C:\Windows`; `set QA_VAR=hello` survived
  to a later `echo %QA_VAR%` (`hello`); `ping -n 30` with
  `shell_timeout_ms: 4000` printed `timed out after 4000 ms`, `exit: -1`
  and the next call found `%QA_VAR%` unset (shell recreated).
- Background task: `shell background:true` printed `started background task
  1`, the turn ended, and ~5 s later the feed got
  `[background task 1 finished: exited 0]` + `BG-DONE` and the turn resumed
  to its final text.
- Hot reload: editing `model` in `config.json` mid-session printed
  `config reloaded` and the next request used the new model; broken JSON
  printed `config reload failed: … key must be a string at line 1 column 3`
  and the turn continued on the old model.
- UI: phases and spinner with elapsed time (`⠧ thinking… 2.8s`,
  `⠋ compacting… 2.1s`), markdown-lite in an answer (heading, bold, inline
  code, list, fenced block), `PLAN` in the status after `/plan` (accent,
  `plan mode on: read-only tools until the plan is accepted`), `write` in
  plan mode refused with `plan mode is read-only; \`write\` is disabled until
  the plan is accepted` and no file written; `/` completion list, `/rem`
  filter, Tab accept.
- `/model fixture` switched provider; `/model ` (Esc to close the
  completion popup) opened the real tking `Model` `ListDialog`
  (`* fixture …`, `fixture2 …`), Down+Enter switched to
  `fixture2/fixture-model-2`; `/resume ` opened `Resume session` with two
  sessions (time · messages · preview), Enter loaded
  `resumed session 1797437576679 (3 messages)`.
- `ask_user` with options opened the real `Question` dialog (Red/Green/Blue),
  Down+Enter returned `Green`; `ask_user` without options showed
  `Type a word:` in the prompt and returned the typed text; `todo` tool
  rendered the checklist and the status right showed `todo 1/3: second task`;
  `/todos` printed the list.
- Permission chooser through `dialog.choose` (`permissions.shell = ask`):
  real `Agent permission` dialog `Allow \`shell\`?\necho ASK-OK` with
  `Allow once / Allow for session / Deny`; Enter (Allow once) ran the shell;
  with `Allow for session` the next `shell` call ran without a dialog;
  `Deny` on `write` returned `permission denied by user: \`write\`` and
  wrote no file.
- Plan chooser: a plan-mode answer without tool calls printed
  `[plan mode] accept the plan to execute it` and opened the real
  `Plan ready` dialog (`Execute the plan?`, `Execute plan` / `Keep planning`);
  Down/Up moved the selection, Enter on `Execute plan` turned plan mode off
  and sent `Proceed with the plan.` as the next turn.
- Inline fallback chooser: `agent.exe` started in a plain terminal pane
  (no `TKING_BRIDGE`, `pane: off (standalone)`) drew the inline chooser
  (`Question` / `Pick a color` / `1. Red` with ▸, `2. Green`, `3. Blue`),
  Down+Enter returned `ANSWER: Green`. The `unknown method` path itself was
  not reproduced (it needs an older bridge); `Agent::choose` falls back to
  `tui.choose` on any bridge error.
- Esc cancels a hung turn: a 120 s silent reply showed the spinner, Esc
  printed `[cancelled]` and returned the prompt.
- Notification after 15 s: the tray overflow listed two `tking` icons
  (user's `tking-gui` + `tking-qa`, the agent's `Notifier` adds its icon
  only on `bridge.notify`) after 18.1 s / 16.5 s turns; the Windows toast
  itself is not a top-level window here and could not be captured.
  `should_notify` is pinned by `notify_only_after_a_long_turn_with_permission`.

Defects found (to fix as separate patch items in tking-agent; no code
changed in this QA session):
- **A-QA1 completion overlay leaves ghost rows**: `Tui::live_clear_sequence`
  moves up by `1 + overlay_rows + cursor_row` computed from the CURRENT
  completion state (`overlay_rows()` = `items.len().min(COMPLETION_VISIBLE)`),
  so when the list shrinks or closes the previously drawn rows are not
  erased and later output is overwritten by them (visible after `/` → Tab →
  Enter, after `/model`/`/resume`, and on every later repaint). Fix idea:
  remember the number of overlay rows actually drawn and clear by that.
  `src/tui.rs`: `clear_live`, `live_clear_sequence`, `overlay_rows`,
  `draw_live`; test `overlay_rows_extend_the_live_region_above_the_status`.
- **A-QA2 `bg N` never visible while a background task runs**:
  `Agent::update_status` runs after a model response/tool call and at turn
  end but never when a background task starts, and while a turn is running
  `footer_line` prints the phase + `·` + the right status truncated to the
  remaining width, which pushes `bg N` (and `pane`/`todo`) off the
  line (`thinking… 2.8s · agent 0.3.0 · fixture2/fixture-model-2 · exec`).
  Fix idea: refresh the status when a background task starts and keep the
  `bg N` part before the long status when the phase is active.
  `src/tui.rs` `footer_line`, `src/lib.rs` `build_status_right`.
- **A-QA3 shell timeout renders as success**: a timed-out shell returns
  `ToolOutcome::ok` with `exit: -1`, so `render::tool_result_lines` shows
  `✓ exit -1 · 4.1s` in dim instead of an error (`✗ error`).
  `src/render.rs` `tool_result_lines` (`name == "shell"` branch);
  test `tool_result_lines_show_icon_time_diff_and_preview_limit`.
- Minor UX note: with the completion popup open, Enter accepts the
  completion instead of sending, so a bare `/model` needs Esc then Enter
  (typing `/model` Enter yields `/model `, Enter again `/model fixture`).

Agent 0.3.1 — A-QA1 fix (2026-12-16, tking-agent `237f371`, tag `v0.3.1`):
`Tui` now stores the `LiveLayout` of the frame actually drawn
(`drawn_layout: Option<LiveLayout>`) and `clear_live` erases by that stored
layout instead of recomputing `overlay_rows`/`cursor_row` from the current
completion state, so a list that shrank or closed no longer leaves ghost
rows or erases conversation output; Enter always submits and Tab is the
completion accept key (`completion_changes_input` removed, README key table
updated). New tests `clear_erases_the_overlay_rows_that_were_actually_drawn`
and `enter_sends_while_the_completion_list_is_open`; `cargo test
--workspace` 76 passed, `cargo fmt --all --check`, `cargo clippy
--workspace --all-targets -- -D warnings` clean; reviewer approved. Real
window (QA copy of `tking-gui 0.12.0`, temp profile, fixture on 8767, agent
0.3.1): `/` showed the 6-row list, `/mo` narrowed it to 1 row with the
other 5 erased (`shots/84..85`), Esc closed it with no ghosts (`86`), Enter
on `/mo` with the popup open submitted `unknown command /mo` instead of
accepting `/model ` (`88`), `hello` rendered cleanly after (`87`). CI run
`49853218326` success, release run `49853224826` success:
`agent-0.3.1.zip` sha256
`5314951195e5d3988422f7ded484117a41a26b4ee5c176e9fa20063429b57126`,
`extensions/index.json` updated to 0.3.1. Next QA fix: A-QA2 (`v0.3.2`).

Agent 0.3.2 — A-QA2 fix (2026-12-16, tking-agent `f57080d`, tag `v0.3.2`):
`bg N` was invisible while a background task ran. `Agent::run_calls` now
calls `update_status` + `refresh_footer` after every tool call (a
`shell background:true` call shows `bg 1` immediately) and
`drain_background_events` refreshes when a task finishes; `Tui::footer_line`
hoists the `bg N` badge (matched as `bg <digits>` via `rposition`) ahead of
the long left status during an active phase and passes the remaining right
parts to `status_line_with_right`, so the badge is never pushed off and is
not duplicated. New tests
`footer_keeps_background_badge_before_the_status_during_a_phase` and
`background_task_start_and_finish_refresh_the_status`; `cargo test
--workspace` 78 passed, `cargo fmt --all --check`, `cargo clippy
--workspace --all-targets -- -D warnings` clean; reviewer approved (both
MEDIUM findings fixed). Real window (QA copy of `tking-gui 0.12.0`, temp
profile, fixture on 8767, agent 0.3.2, standalone pane): `bg` printed
`started background task 1`, the footer during the phase showed
`⠋ thinking… 2.3s · bg 1 · agent 0.3.2 · fixture/fixture-model-reloaded · exec`
(`shots/105`), then `[background task 1 finished: exited 0]` + `BG-DONE`
and the footer dropped `bg 1` (`106`), final answer and idle status clean
(`107`). CI run `49857355740` success, release run `49857365988` success:
`agent-0.3.2.zip` sha256
`74fb60c4dd40f7a27a90f7033b96ab449a590144b62df9d1e68f9712a0f701d6`,
`extensions/index.json` updated to 0.3.2. Next QA fix: A-QA3 (`v0.3.3`).

Agent 0.3.3 — A-QA3 fix (2026-12-16, tking-agent `77324e8`, tag `v0.3.3`):
a timed-out shell rendered as a success (`✓ exit -1 · 4.1s`).
`PersistentShell::run` (`src/tools.rs`) now returns `Err` with the same
content (`timed out after N ms` / `exit: -1` / output), so the model-facing
text is unchanged; `src/render.rs` `tool_result_lines` renders a shell
timeout error as `✗ timed out after N ms · <time>` and drops the injected
`timed out after` / `exit:` lines from the preview. Tests
`persistent_shell_timeout_recreates_the_shell` (expects `Err` with
`exit: -1`) and `tool_result_lines_show_icon_time_diff_and_preview_limit`
(timeout header/preview); `cargo test --workspace` 78 passed, `cargo fmt
--all --check`, `cargo clippy --workspace --all-targets -- -D warnings`
clean; reviewer approved (LOW-only findings). Real window (QA copy of
`tking-gui 0.12.0`, temp profile, fixture on 8767, agent 0.3.3, standalone
pane): `shell-timeout` (`ping -n 30` with `shell_timeout_ms: 4000`) showed
`⠇ running shell… 3.3s · agent 0.3.3 · fixture/fixture-model-reloaded · exec`
while running (`shots/113`), then `✗ timed out after 4000 ms · 4.1s` with
the ping output preview and `… 1 more lines`; the model still received
`RESULT: timed out after 4000 ms` / `exit: -1` (`shots/114`). CI run
`49861250453` success, release run `49861257951` success:
`agent-0.3.3.zip` sha256
`d4b3edf3e4c3896e14a268d30be58b77356d5e74a65bae11837b84d828114a6d`,
`extensions/index.json` updated to 0.3.3. Next: `0.4.0` `P1-6a` todo
phases.

Agent 0.4.0 — P1-6a todo phases (2026-12-16, tking-agent `5258168`, no tag
yet: release bookkeeping REL-0.4.0 comes after P1-9): `TodoItem` is now
`{ text, status: TodoStatus, phase: Option<String> }` with `TodoStatus`
`pending`/`in_progress`/`done` (snake_case); a private `TodoItemRaw` with
`#[serde(from)]` reads legacy `done: true` as `Done` and `done: false` as
`Pending`, and serializes only `status`/`phase`. `todo` tool
(`src/tools.rs`): `phases: [{ name, items }]` or legacy `items` replace the
whole list, `updates: [{ text, status }]` patches matching items in place
(all-or-nothing: unknown text returns `unknown todo item: ...`, no
mutation); items accept strings or `{ text, status?, done?, phase? }`.
`render_todos` groups phased items under `## <phase>` with `  [ ]` /
`  [~]` / `  [x]` lines and keeps unphased items flat; `/todos` prints it.
`lib.rs` `todo_badge` builds `todo done/total: phase · current` (prefers
`InProgress`, else first unfinished; phase 16 chars, item 24 chars) and
`build_status_right` uses it; `system_prompt` documents the tool;
`render.rs` call line shows `N phases · M items` / `update N`. README
updated. Tests: `todo_phases_group_and_updates_patch_statuses`,
`todo_items_read_the_legacy_done_format`,
`todo_badge_shows_current_phase_and_unfinished_item`, plus a render case;
`cargo test --workspace` 81 passed, `cargo fmt --all --check`,
`cargo clippy --workspace --all-targets -- -D warnings` clean; reviewer
approved (MEDIUM: removed undocumented status aliases and `done` from
`updates`; LOW: tightened failed-update assertion). Next: P1-6b plan
chooser.

Agent 0.4.0 — P1-6b plan chooser (2026-12-16, tking-agent `30422e5`, no tag
yet: release bookkeeping REL-0.4.0 comes after P1-9): plan mode after a
response now offers `Accept plan` / `Edit plan` / `Cancel` (`PLAN_OPTIONS`,
`PlanChoice`, `apply_plan_choice` in `src/lib.rs`): Accept clears
`plan_mode` and continues with "Proceed with the plan."; Edit keeps plan
mode, sets `Tui::input_hint` (shown instead of the placeholder while the
input is empty, cleared on submit) and prints a hint to describe what to
add or change; Cancel (and Esc/`None` from the chooser) keeps plan mode.
Works through `Agent::choose` (`dialog.choose` with inline fallback).
README updated. Tests: `plan_choice_accepts_edits_and_cancels` (three
outcomes, None, labels) and `input_hint_replaces_the_placeholder_until_submit`;
`cargo test --workspace` 83 passed, `cargo fmt --all --check`, `cargo
clippy --workspace --all-targets -- -D warnings` clean; reviewer approved
(LOW-only: added `PLAN_OPTIONS` assertion). Next: P1-10a session search.

Agent 0.4.0 — P1-10a session search (2026-12-16, tking-agent `d0d5bd5`, no
tag yet: release bookkeeping REL-0.4.0 comes after P1-9): `Session::search`
(`src/session.rs`) scans session JSONL messages (normalized whitespace,
case-insensitive) and ids, returning `SessionMatch { info, snippet }` with
a snippet around the match; `Session::exists` checks an exact id without
parsing every session; `read_sessions` shares the scan between `list` and
`search`. `find_ci_matches` (`src/lib.rs`) maps lowercased chars back to
original char indices (Unicode-safe, e.g. `İ`), used by search and inline
chooser highlighting. `/resume <id>` keeps direct load; `/resume <query>`
shows up to 20 matches (`id · time · N messages · snippet`), highlights
only matched id/snippet ranges via `Tui::choose_highlighted`, and reports
`no sessions match` when empty. Bridge `dialog.choose` receives plain
options. README/slash help updated. Tests:
`search_finds_sessions_by_text_and_id_without_touching_them`,
`search_handles_unicode_folding_and_whitespace`,
`resume_exact_id_loads_and_missing_query_leaves_the_session`,
`chooser_highlights_search_matches`; `cargo test --workspace` 87 passed,
fmt/clippy clean; reviewer initially blocked on a Unicode panic and other
findings, all fixed and re-review approved (CLEAR). Next: P1-10b `/fork`.

Agent 0.4.0 — P1-10b `/fork` (2026-12-16, tking-agent `3c0a649`, no tag yet:
release bookkeeping REL-0.4.0 comes after P1-9): `/fork [id]` branches the
current (no id) or named session into a new JSONL file with the same
messages and switches to it; the source file is untouched. `Session::fork`
+ `Session::from_messages` (`src/session.rs`) copy via `rewrite`;
`Session::new` uses `next_free_id` so a same-millisecond fork cannot collide
with the source; `Session::open`/`exists` share `valid_id` (rejects empty,
`/`, `\`, `:`, `..`) so `/fork ../outside` cannot escape the sessions dir.
`/fork` on a fresh/empty current session creates an empty fork; explicit
missing ids error. `SlashCommand::Fork` + `COMMANDS` entry + parse tests
(`src/slash.rs`); `Agent::fork_session` returns the source id and
`handle_slash` prints `forked <source> -> <new> (N messages)`; TUI
completion lists session ids for `fork` like `resume` (`src/tui.rs`);
README and `/help` updated. Tests:
`fork_copies_messages_and_leaves_the_source_untouched`,
`session_ids_skip_existing_files`,
`fork_command_branches_current_or_named_session`, completion case;
`cargo test --workspace` 90 passed, fmt/clippy clean; reviewer initially
blocked on path traversal in `Session::open` and `/fork` failing on an
empty current session, both fixed and re-review CLEAR. Next: P1-9 tking
integration.

Agent 0.4.0 — P1-9 tking integration (2026-12-16, tking-agent `e365965`, no
tag yet: next is REL-0.4.0): bridge wrappers `workspace_list`,
`workspace_open(cwd)` -> pane, `workspace_focus(pane)` -> pane, and
`pane_type(text)` -> pane in `src/bridge.rs`, each checking its permission
(`workspace` / `terminal.input`) and requiring a numeric `pane` in the reply;
`Bridge::fake` (cfg(test)) drives them from a channel loop. Slash commands
`/open <path>` (resolves relative to `root`, trims surrounding quotes, opens a
folder or a file's folder via `workspace.open`, prints
`opened pane N at <dir>` / `... for <file>`), `/panes` (`format_panes` prints
`* id  tab N  title  cwd` lines), `/focus <id>`, and `/type <text>` (types
into the linked pane without Enter, giving the required `pane_type` wrapper a
caller); missing bridge, bad path, bad pane id and usage errors print a clear
`error:` line. `Session::create` now takes an avoided id so `/fork` of an
empty current session after `/clear` always gets a new id in the same
millisecond (flake seen by the reviewer), and session tests clean
`sessions_dir`. README/help updated. Tests: parse cases,
`workspace_and_pane_wrappers_call_the_bridge_methods`,
`workspace_wrappers_reject_replies_without_a_pane`,
`workspace_and_pane_wrappers_check_permissions`,
`format_panes_lists_focused_and_other_panes`,
`open_command_resolves_paths_relative_to_root`,
`panes_and_focus_commands_call_the_bridge`,
`type_command_types_into_the_linked_pane`,
`tking_commands_report_a_missing_bridge`; `cargo test --workspace` 98
passed (3 consecutive runs), fmt/clippy clean; reviewer approved (APPROVE,
CLEAR after applying non-blocking fixes). Next: REL-0.4.0.

REL-0.4.0 (2026-12-16): tking-agent `18fe7d9` (`chore: release 0.4.0`,
tag `v0.4.0`) ships P1-6a todo phases, P1-6b plan chooser, P1-10a session
search, P1-10b `/fork`, P1-9 tking workspace commands (`/open`, `/panes`,
`/focus`, `/type`) — 98 unit tests, fmt/clippy clean. CI run `49883174177`
success, release run `49883173183` success; `agent-0.4.0.zip` (591889 bytes)
sha256 `869937de0e58814209efa06eb082f25419e2b32d41f6d3890efe87290d364f33`
(matches `SHA256SUMS`; manifest 0.4.0, `agent.exe --version` prints
`agent 0.4.0`); `extensions/index.json` updated to 0.4.0. Next: 0.5.0
P1-8a task params.

Agent 0.5.0 — P1-8a task params (2026-12-16, tking-agent `3e9e9ae`, no tag yet:
0.5.0 is released at REL-0.5.0): `task` accepts optional `provider` (a name
from `config.json`; unknown name or missing key -> tool error, omitted or the
current provider -> the current provider instance) and `max_steps` (default
8, max 32; non-string `provider` or non-positive-integer `max_steps` -> tool
error, values above 32 clamp to 32, `subagent::run` clamps to 1..=32).
`task_args` parses/validates the arguments and
`Agent::task_provider` resolves the provider before the parallel threads
start (`src/lib.rs`); `subagent::run` takes `max_steps` and reports
`subagent stopped after N steps` (`src/subagent.rs`); the `task` schema and
README document both parameters. Tests:
`task_args_parse_optional_provider_and_max_steps`,
`task_provider_resolves_config_name_or_falls_back_to_current`,
`task_call_uses_requested_provider_and_reports_bad_args` (fixture server sees
`"model":"other-model"`), `subagent_stops_after_max_steps`,
`subagent_caps_max_steps_at_32`; `cargo test` 103 passed, fmt/clippy clean;
reviewer APPROVE (WATCH: non-string provider error, literal 8/32 test pins
and `max_steps: 0` rejection applied). Next: P1-8b background subagents.

Agent 0.5.0 — P1-8b background subagents (2026-12-16, tking-agent `3ea85ca`, no
tag yet: 0.5.0 is released at REL-0.5.0): `task background: true` spawns a
`BackgroundAgent` thread, registers it in `BackgroundTasks` (shared id counter
with shell tasks) and returns `started background subagent N`; its completion
arrives as `[background subagent N finished: done|failed: …]` in `run_turn`
(and the idle main loop now drains background events and refreshes the badge).
Status shows `agents N` next to `bg N`, both hoisted before the long status
during a phase. New tools `task_output { task_id }` (`status: …` + 16k tail,
truncated once so the status line survives long output), `task_send { task_id,
message }` (continues a done/failed/running subagent with its messages, todos
and shell preserved) and `task_cancel { task_id }` (cancels, including a shell
running inside the subagent via the new `ToolContext.cancel` callback; a
pending completion event of a finished agent is preserved). Agent state is an
`AgentStatus` enum (running/done/cancelled/failed) guarded by the shared
mutex; the worker only exits on cancel/channel close and parks after an error
so queued `task_send` messages retry instead of being dropped. Permissions:
`task_output` allow, `task_send`/`task_cancel` ask; `task_output` is read-only
for plan mode; subagents do not receive `task*` tools. README updated. Tests:
`background_subagent_reports_output_and_finished_event`,
`background_subagent_accepts_follow_up_message`,
`background_subagent_can_be_cancelled`,
`background_subagent_output_keeps_status_with_long_output`,
`cancelling_a_done_agent_keeps_its_pending_event`,
`task_tools_report_missing_subagents_and_empty_messages`,
`shell_honours_the_context_cancel_callback`,
`background_task_spawns_agent_badge_and_drains_events`; `cargo test` 111
passed, fmt/clippy clean; reviewer first BLOCK (double truncation, cancel
dropping pending events, send/cancel races), all fixed and re-review
APPROVE/CLEAR. Next: P1-8c git worktree isolation.

Agent 0.5.0 — P1-8c git worktree isolation (2026-12-16, tking-agent `f35d40c`, no
tag yet: 0.5.0 is released at REL-0.5.0): `task isolate: true` resolves the git
repository root (`git rev-parse --show-toplevel`; outside a repository the tool
returns `isolate requires a git repository`), creates a temporary worktree
`%LOCALAPPDATA%\tking-agent\worktrees\<id>` (fallback temp dir) on branch
`tking-agent/<id>` at `HEAD`, and runs the subagent there. New `src/worktree.rs`
(`Worktree::create/create_in/commit/detach/reattach`): `commit` stages all
changes (`git add -A`), commits when dirty as `tking-agent`, and returns
`git diff --stat <base>..HEAD`; `detach(keep_branch)` removes the worktree
(`git worktree remove --force`, fallback `remove_dir_all` + `prune`) and
optionally deletes the branch. Foreground `task`: on success the answer is
followed by `branch tking-agent/<id> (merge with ...)` and the diff stat, the
worktree is removed and the branch is kept for a manual `git merge`; on error
or cancel the worktree and branch are removed. A failed commit keeps the
worktree on disk and reports its path. Background `task`: `spawn_background`
now takes `Option<Worktree>`; after each done turn it commits, appends the
report to the subagent output (visible in the finished event and
`task_output`), resets the subagent shell / kills its background shells and
detaches keeping the branch; `task_send` re-attaches the same branch
(`git worktree add <path> <branch>`); cancel/exit removes the worktree and
keeps the branch if a turn already succeeded, otherwise deletes the branch;
after an error with no successful turn the next follow-up creates a fresh
worktree. `PersistentShell::set_root` and `Drop for BackgroundTasks` (kills
leftover shell children) added. README updated. Tests:
`create_fails_outside_a_git_repository`,
`worktree_lifecycle_commits_branch_and_removes_directory`,
`worktree_detach_without_keep_deletes_branch`,
`worktree_reattach_restores_committed_files`,
`worktree_commit_failure_keeps_worktree_attached`,
`task_isolate_requires_a_git_repository`,
`task_isolate_runs_in_worktree_and_keeps_branch` (subagent reads the committed
file, not the dirty main tree; main tree untouched; branch kept; worktree
list back to one), `task_isolate_error_removes_worktree_and_branch`,
`background_isolated_task_reports_branch_and_keeps_main_tree`,
`background_isolated_subagent_uses_worktree_and_reopens_branch_on_follow_up`,
`cancelling_an_isolated_subagent_removes_worktree_and_branch`,
`background_isolated_commit_failure_fails_turn_and_keeps_worktree`; `cargo test` 123
passed, fmt/clippy clean; reviewer first BLOCK (background commit failure
swallowed, commit before shell reset, detach leaked the worktree on a Windows
lock, 400-char event tail truncated the branch name, foreground cancel race),
all fixed (fail_worker keeps the worktree on commit failure, shell/background
killed before commit, detach keeps `attached` on failure, branch line last,
per-batch `abandoned` flag, tests for commit failure/foreground error/lib
background+isolate) and re-review APPROVE/CLEAR. Next: P1-8d opt-in auto-merge.

Agent 0.5.0 — P1-8d opt-in auto-merge (2026-12-16, tking-agent `412a677`, no
log yet: 0.5.0 is released at REL-0.5.0): `task isolate: true, merge: true` is
parsed in `task_args` (`merge` must be boolean; `merge: true` without
`isolate: true` returns `` `merge` requires `isolate: true` ``; default
`merge: false` keeps the P1-8c branch+report behavior). `Worktree` gains a
`merge` flag and `create_with`/`create_in_with`: with `merge` it checks
`git status --porcelain` in the main repository before creating the worktree
and records `base = HEAD` (dirty tree -> `merge requires a clean working tree
in the main repository`, no worktree or branch created). `Worktree::merge_into_base`
runs under a process-wide `MERGE_LOCK`, re-checks the clean tree and
`HEAD == base`, then `git merge --no-edit tking-agent/<id>` in the main repo:
on success it deletes the branch (`git branch -d`; a delete failure is noted
in the result) and returns `merged into <branch> (<summary>)`; on failure it
runs `git merge --abort` when `MERGE_HEAD` exists and returns the git error
(branch kept). Foreground `task` commits, detaches keeping the branch, then
merges if requested and detach succeeded: success renders `branch
<id> auto-merged: merged into ...` with the diff stat, failure appends
`merge failed: <err> (branch <id> kept)` after the normal stat+branch report.
Background `spawn_background` carries the merge flag and `create_in_with` on
re-create; after a successful turn it commits, detaches and merges: success
appends the auto-merged report, sets `worktree = None` and `keep_branch =
false` so the next `task_send` creates a fresh worktree from the new `HEAD`;
merge failure appends `merge failed: ... (branch <id> kept)` and keeps the
detached branch for re-attach. `WorkerState::set_root` also refreshes the
subagent system prompt path after worktree re-create/re-attach. Removed dead
`Worktree::create_in`. README updated (merge param, follow-up wording). Tests:
`task_args_parse_optional_provider_and_max_steps` (merge parsing/errors),
`worktree_merge_into_base_merges_and_deletes_branch`,
`worktree_merge_refuses_dirty_main_tree_and_keeps_branch`,
`worktree_merge_refuses_moved_head_and_keeps_branch`,
`worktree_merge_git_failure_keeps_branch_and_leaves_main_clean`,
`worktree_create_with_merge_requires_clean_main_tree`,
`task_isolate_merge_merges_branch_into_clean_main_tree`,
`task_isolate_merge_requires_clean_main_tree`,
`task_isolate_merge_failure_keeps_branch_and_reports_stat`,
`background_isolated_merge_merges_into_main_tree`,
`background_isolated_merge_creates_fresh_worktree_on_follow_up`,
`background_isolated_merge_failure_keeps_branch_and_reports_stat`; `cargo test`
134 passed, fmt/clippy clean; reviewer APPROVE/WATCH with no blockers (findings
addressed: in-process mutex around check+merge, background follow-up and
merge-failure tests, abort/branch-delete error reporting, dead wrapper,
stale follow-up prompt path, README). Evidence: `.omo/evidence/p1-8d-code-review.md`.
Next: REL-0.5.0 (version bump, tag, release, catalog).

REL-0.5.0 (2026-12-16, tking-agent `da1a8c5`, tag `v0.5.0`): version bumped
0.4.0 -> 0.5.0 in `Cargo.toml`, `Cargo.lock`, `manifest.json` (README already
documented P1-8a–8d); `cargo fmt --all --check` clean, `cargo test --workspace`
134 passed; release run 49912128682 success; release assets `agent-0.5.0.zip`
and `SHA256SUMS`; downloaded zip sha256
`0bf066ab0915c3bb9f4ff4676d08d39b753f20da3c0e1eb2f62b6963af6ab9f9` matches
`SHA256SUMS`, extracted `agent.exe --version` prints `agent 0.5.0` and
`manifest.json` has version 0.5.0; `extensions/index.json` in tking points at
0.5.0 (`min_tking` 0.11.0, same sha256). Next: P2-11 `webfetch` (0.6.0).

Agent 0.6.0 — P2-11 webfetch (2026-12-16, tking-agent `a9b0348`, no log yet:
0.6.0 is released at REL-0.6.0): new `src/web.rs` — `parse_url` (http/https
only, case-insensitive scheme, credentials/fragments rejected, bracketed IPv6
with optional port, `%`/whitespace/control rejected), `check_url`/
`validate_host` (local/private IPv4 incl. 100.64/10 and >=224, IPv6 loopback/
ULA/link-local/mapped/compatible, `.local`/`.internal`/`localhost`,
non-canonical numeric literals refused, hostnames resolved via
`ToSocketAddrs` and refused if any address is local; `allow_local: true`
bypasses), `resolve_redirect` (absolute, `//`, `/`, `?`, `#`, relative) and a
manual redirect loop (`fetch` -> `fetch_with`, max 5 hops, every hop
re-checked; WinHTTP `WINHTTP_OPTION_REDIRECT_POLICY_NEVER` set and errors
propagated), 10 s connect/20 s receive timeouts, 30 s overall deadline and
cancel callback checked between reads, 1 MB response cap (`truncated` flag),
16 000-char output cap including the `… (truncated)` marker. HTML converter
(`html_to_markdown`/`html_to_text`): script/style/noscript/svg/template
skipped, comments handled before the tag scan, bare `<` kept as text,
quote-aware tag end and attribute scanner, headings/lists/links/images/
emphasis/code/pre/table cells, entities (incl. `colon` and other
punctuation), unsafe href schemes rejected, markdown destinations
percent-encoded, inline markers disabled inside `<pre>`. Config:
`allow_local` (default false) and `Config::policy` maps `webfetch` to the
`web` permission key (default `ask`; exact `"webfetch"` overrides). Tool:
`webfetch { url, format? }` (`markdown` default | `text`) in `tools.rs`
specs/dispatch, `render.rs` label, `is_read_only` for plan mode; HTTP >= 400
returns `HTTP <status>: <body snippet>`. README updated. Tests:
`parse_url_accepts_http_https_and_rejects_other_schemes`,
`local_hosts_are_detected`, `check_url_refuses_non_canonical_numeric_hosts`,
`redirects_are_resolved_and_rechecked_for_local_targets`,
`fetch_follows_redirects_and_reads_headers`, `fetch_caps_redirect_hops`,
`fetch_stops_at_the_size_limit`,
`fetch_refuses_local_addresses_without_allow_local`,
`fetch_rechecks_every_redirect_hop`, `fetch_honours_cancel`,
`html_to_markdown_converts_structure_and_drops_scripts`,
`html_parser_keeps_bare_less_than_and_quoted_gt`,
`html_comments_with_quotes_do_not_break_conversion`,
`html_to_markdown_drops_unsafe_links_and_escapes_destinations`,
`html_to_text_strips_tags_and_keeps_blocks`,
`truncate_output_keeps_the_limit_and_marks_cut_text`,
`webfetch_converts_html_and_guards_local_urls_and_errors`,
`allow_local_is_opt_in_and_round_trips`; 152 tests pass, fmt/clippy clean;
live HTTPS check (`example.com`, GitHub release redirect) passed. Reviewer:
first BLOCK (redirect SSRF, DNS/numeric host bypass, bracketed IPv6, HTML
parser bare `<`/quoted `>`, `&colon;` href bypass), second BLOCK (apostrophe
in `<!-- ... -->` comment aborted conversion), third APPROVE/CLEAR.
Evidence: `.omo/evidence/p2-11-code-review.md`. Next: P2-12a MCP resources +
reconnect.

Agent 0.6.0 — P2-12a MCP resources and reconnect (2026-12-17, tking-agent
`7e95b76`, no log yet): `src/mcp.rs` — `McpManager` keeps per-server
`tools` and rebuilds the flat list (`refresh_tools`); `connect` = spawn +
`initialize` + `notifications/initialized` + `tools/list`;
`McpError::{Transport, Remote, Cancelled}`; `request_with_reconnect`
retries once on a transport error (removes and stops the dead server,
reconnects, repeats the same method, refreshes tools) and never retries
remote errors or cancellation. New `list_resources` (`resources/list`,
follows `nextCursor` up to 20 pages, `uri — name (mime): description`
lines) and `read_resource` (`resources/read`, joins `contents[].text`,
reports `blob` as `[binary <mime>: N base64 chars]`, 16 000-char cap). Tools
`mcp_list_resources { server }` and `mcp_read_resource { server, uri }` in
`tools::specs`, dispatched in `Agent::execute_call` (missing-argument
errors), rendered in `render.rs`, read-only for plan mode, default `allow`
with the `mcp` permission key (or exact tool name) overriding, excluded
from subagent specs and dispatch. Config hot reload still rebuilds the
manager and re-lists tools; a restart also re-fetches `tools/list`.
Fixture `tests/fixtures/mcp_server.ps1` gained `resources/list`,
`resources/read` (text, blob, error), `crash_once` (creates
`MCP_FIXTURE_CRASH_FILE` and exits) and `echo_after_restart`, listed only
when the marker exists. Tests: `lists_and_calls_tools_over_stdio`,
`lists_and_reads_resources`,
`restarts_the_server_once_and_relists_tools_after_a_crash`,
`hot_reload_refreshes_mcp_tools_and_resource_tools_are_dispatched`,
`subagent_specs_exclude_agent_only_and_resource_tools`; 156 tests pass,
fmt/clippy clean; reviewer APPROVE/CLEAR (evidence
`.omo/evidence/p2-12a-code-review.md`). Next: P2-12b LSP.

Agent 0.6.0 — P2-12b LSP definition/references/hover (2026-12-17,
tking-agent `11e066a`): `src/lsp.rs` — `LspManager::open_document` extracts
the shared server lookup, spawn and `didOpen`/`didChange` sync; new
`definition`, `references` (`includeDeclaration: true`) and `hover` call
`textDocument/definition`, `textDocument/references` and
`textDocument/hover`. Tool args `{ path, line, character }` are 1-based;
`lsp_position` converts to 0-based LSP positions and rejects 0. Location /
LocationLink results format as `path:line:col: <trimmed source line>`
(relative path, URI decoded from `file:///`, snippet capped at 120 chars,
max 50 entries + `… N more`); hover contents (string, MarkupContent,
MarkedString[]) joined and capped at 16 000 chars; empty results print `no
definition found` / `no references found` / `no hover information`.
Tools `lsp_definition`, `lsp_references`, `lsp_hover` added to
`tools::specs`, dispatched in `Agent::execute_call` (missing-argument and
1-based validation errors), rendered in `render.rs` as
`path:line:character`, read-only for plan mode, default `allow` with the
`lsp` permission key (or exact tool name) overriding (also wired for
`lsp_diagnostics`), excluded from subagent specs and dispatch. Fixture
`tests/fixtures/lsp_server.ps1` answers `definition` (null on line 9),
`references` (two locations) and `hover` (markdown). Tests:
`converts_one_based_positions_to_lsp_positions`,
`formats_locations_and_hover_contents`,
`definition_references_and_hover_use_the_fixture_server`,
`lsp_symbol_tools_are_dispatched_and_validate_positions`; 160 tests pass,
fmt/clippy clean; reviewer APPROVE/CLEAR (evidence
`.omo/evidence/p2-12b-code-review.md`). Next: REL-0.6.0.

REL-0.6.0 (2026-12-17, tking-agent `3e98e9c`, tag `v0.6.0`): version bumped
0.5.0 -> 0.6.0 in `Cargo.toml`, `Cargo.lock`, `manifest.json` (README already
documented P2-11/P2-12a/P2-12b); `cargo fmt --all --check` and `cargo clippy
--workspace --all-targets -- -D warnings` clean, `cargo test --workspace`
160 passed; CI run 49993092476 and release run 49993096571 success; release
assets `agent-0.6.0.zip` and `SHA256SUMS` (CRLF; strip `\r` before
`sha256sum -c`); downloaded zip sha256
`f204577c0d3399f18e7fb9a350adfb2bba136c0341e2ec13616b2ad28d048b5a` matches
`SHA256SUMS`, extracted `agent.exe --version` prints `agent 0.6.0` and
`manifest.json` has version 0.6.0; `extensions/index.json` in tking points at
0.6.0 (`min_tking` 0.11.0, same sha256). Next: P2-13 model profiles (0.7.0).

Agent 0.7.0 — P2-13 model profiles (2026-12-17, tking-agent `b0f1b25`):
`config.json` gains `profiles` (name -> `{ provider, model?,
context_window? }`) and `compact_profile`. `Config::resolve_model`
resolves a selection name: a profile wins over a provider of the same
name, and its `model`/`context_window` override the provider entry; a
profile pointing at a missing provider errors `profile \`x\` refers to
unknown provider \`y\``, an unknown name errors `unknown provider or
profile \`x\``. `provider::create` resolves a profile or a provider
(key looked up by the underlying provider name) and
`provider::create_profile` requires a profile. `default_provider` may
name a profile or a provider; `/model <name>` and the `/model` chooser
(sorted profiles first, then providers, active marked `*`) switch and
persist the choice through `config::save_default_selection`: an existing
file only gets `default_provider` updated (other and unknown keys
preserved), a missing file is written as the full config so the default
providers survive. `/model ` completion lists profiles (detail
`profile`) before providers. `task` takes optional `profile` (mutually
exclusive with `provider`); background subagents get the resolved
provider. Compaction uses `compact_profile` when it names an existing
profile, else the `smol` profile, else the current model, falling back
to the current provider if it cannot be created. Hot reload compares
resolved provider configs so a profile model/context_window change
rebuilds the provider. README updated. End-to-end on the debug binary:
`--once "/model smol"` printed `model: smol (small-model)` and wrote
`default_provider: "smol"`; the next run started from the profile and
`/model local` wrote `default_provider: "local"`; with no config file
and dummy keys `/model anthropic` wrote a full config with both default
providers and the next run started cleanly. Tests:
`profiles_resolve_provider_model_and_context_window`,
`save_default_selection_keeps_other_keys_and_creates_the_file`,
`profile_uses_the_provider_endpoint_with_the_profile_model`,
`task_call_uses_a_profile_and_rejects_combined_provider`,
`model_command_switches_to_profile_and_saves_the_default`,
`model_choices_list_profiles_and_providers_with_the_active_marker`,
`compaction_uses_the_configured_or_smol_profile`,
`reload_recreates_the_provider_when_the_active_profile_changes`,
`completion_lists_profiles_before_providers_for_model`; 169 tests pass,
fmt/clippy clean; reviewer APPROVE/CLEAR (evidence
`.omo/evidence/p2-13-code-review.md`). Next: P2-14a hooks.

Agent 0.7.0 — P2-14a hooks (2026-12-17, tking-agent `9d444a4`):
`config.json` gains `hooks` (`pre_tool`/`post_tool`), each `{ matcher,
command, timeout_ms }`; `matcher` is an exact tool name, `*`/empty, or a
trailing-`*` prefix (`mcp__*`); `timeout_ms` defaults to 5000. Hooks run
through `cmd /S /C` with `CommandExt::raw_arg` so quoted commands survive,
cwd = project root; stdin gets JSON `{ hook, tool, arguments }` (plus
`result: { ok, is_error, output }` for `post_tool`) and env gets
`TKING_AGENT_HOOK_EVENT`/`TOOL`/`TOOL_ARGS`, `TKING_AGENT_TOOL_OK`/`OUTPUT`
(NUL replaced); stdout/stderr decoded with `tools::decode_output` (CP866
fallback). Non-zero exit or timeout in `pre_tool` blocks the call with the
hook output as the reason; timeout kills the process tree via
`tools::kill_tree`; `post_tool` failures only warn; hooks hot-reload. Tests:
`hooks_are_optional_and_round_trip`,
`hook_matcher_supports_exact_wildcards_and_prefixes`,
`pre_tool_hook_blocks_the_call_with_its_output_as_reason`,
`pre_tool_hook_keeps_quoted_arguments_and_non_ascii_output`,
`pre_tool_hook_timeout_kills_the_process_tree`,
`post_tool_hook_receives_the_tool_result`; 175 tests pass, fmt/clippy
clean; first review CHANGES REQUESTED (quoted commands corrupted by
`Command::arg` escaping, CP866 output mojibake), both fixed; re-review
APPROVE/WATCH (evidence `.omo/evidence/p2-14a-code-review.md`, checks
`p2-14a-checks.log`). Next: P2-14b custom commands.

Agent 0.7.0 — P2-14b custom commands (2026-12-17, tking-agent `925459f`):
`src/slash.rs` gains `CustomCommand { name, description, template }`,
`commands_dir()` (`%APPDATA%\tking-agent\commands`), `load_custom_from(dir)`,
`load_custom()`, `arguments(line)` and `help_with(&custom)`. Each `*.md`
file is a command: the lowercased stem is the name (letters, digits, `-`,
`_` only; built-in names win; duplicate lowercased names deduped), the
first `# heading` line is the description, the whole body is the prompt
template with `$ARGUMENTS` replaced by the text typed after `/name`. In
`Agent::handle_slash`, an unknown command name is looked up in
`tui.custom_commands` (then on disk), expanded, echoed as `> prompt`, and
run through `run_turn` (wrapped in `begin_turn`/`end_turn` only in
interactive mode); invocation is case-insensitive; unknown commands print
`help_with`. `refresh_sessions` loads the commands into
`tui.custom_commands`; `--once` now calls `update_status` and
`refresh_sessions` before `handle_slash` so `/help` lists them too. Tui
`compute_completion` lists custom commands after built-ins; `/help` appends
a `Custom` group with `/name [args]` when the template has `$ARGUMENTS`.
README updated. End-to-end on the debug binary with a temp
`TKING_AGENT_HOME`: `--once "/help"` printed the `Custom` group with
`/review [args] Review changes`; `--once "/review src/lib.rs"` printed
`> # Review changes / Look at src/lib.rs and report.` and dispatched a turn
(provider connection error as expected); `/nope x` printed `unknown command
/nope`. Also hardened `pre_tool_hook_timeout_kills_the_process_tree` from
P2-14a: the ping-marker version flaked under full-suite load (taskkill
could fire while the outer cmd was still starting); it now writes a
`started-<pid>.txt` marker from the grandchild and checks via a
`Win32_Process` CIM query that no process with that marker in its command
line survived (4/4 full-suite runs green). Tests:
`custom_commands_load_from_markdown_and_expand_arguments`,
`arguments_returns_text_after_the_command_name`,
`completion_includes_custom_commands`,
`custom_command_expands_arguments_and_runs_a_turn`; 179 tests pass,
fmt/clippy clean; reviewer APPROVE/WATCH, its MEDIUM (whitespace stems
uninvokable, duplicate names) and case-insensitivity/error-color LOW fixed
after review (evidence `.omo/evidence/p2-14b-code-review.md`, checks
`p2-14b-checks.log`). Next: P2-15a code highlighting.

Agent 0.7.0 — P2-15a code highlighting (2026-12-17, tking-agent `ae01799`):
`MarkdownLite` remembers the fence info string (first word, lowercased) in
`code_lang`; `render.rs` adds `CodeLang` (Rust, Js/Ts, Python, Shell,
C-like/Java/Go/JSON), keyword tables per language and `highlight_code(line,
lang, theme)` coloring comments (`//`, `/* */`, `#`), strings (escapes,
backticks for Js/Shell), numbers and keywords; untagged or unknown fences
stay dim as before. Rust `'` is only a char literal (`'x'`, `'\n'`,
`'\''`) via `char_literal_end` — lifetimes stay plain and comments after
them survive. `Theme` gains `keyword`/`string`/`number` from
`TKING_THEME_ANSI_5`/`2`/`6` with the accent fallback (tking already passes
all 16 ANSI colors); plain code text uses `fg` falling back to `dim`.
README updated. Tests:
`highlight_code_colors_keywords_strings_comments_and_numbers`,
`highlight_code_does_not_treat_rust_lifetimes_as_strings`,
`markdown_highlights_fenced_code_by_language` (incl. `ts title=demo`),
`parses_hex_colors_and_builds_theme` (ANSI_5/2/6 + accent fallbacks); 182
tests pass, fmt/clippy clean; first review CHANGES REQUESTED (Rust
lifetimes tokenized as strings), fixed; re-review APPROVE/WATCH (evidence
`.omo/evidence/p2-15a-code-review.md`, checks `p2-15a-checks.log`). Next:
P2-15b diff blocks.

Agent 0.7.0 — P2-15b diff blocks (2026-12-17, tking-agent `03c2871`):
`render::line_diff` trims the common leading/trailing lines of the edit's
`old`/`new`; `render::diff_preview(name, args, theme)` builds ANSI-painted
`- ` red (`theme.error`) lines for removed text and `+ ` green
(`theme.string`, accent fallback) lines for added text — edit shows removed
then added, write shows the written content lines — capped at
`PREVIEW_LINES` (6) with `… N more lines` and truncated to `PREVIEW_CHARS`
before painting. `render_outcome` now takes the `ToolCall` and prints the
diff lines (`print_styled(..., None)`, keeping embedded ANSI) instead of
the plain preview for non-error `edit`/`write`; the header stays
`+N -M · time` (the counts still come from the tool outcome and can exceed
the trimmed preview lines; write overwrites show only green lines).
README updated. Tests:
`diff_preview_marks_removed_lines_red_and_added_lines_green`,
`diff_preview_trims_context_and_caps_the_preview` (context trimming, cap,
empty old, identical texts, CRLF, invalid JSON, long-line truncation
before painting); 184 tests pass, fmt/clippy clean; reviewer
APPROVE/WATCH (evidence `.omo/evidence/p2-15b-code-review.md`, checks
`p2-15b-checks.log`). Next: P2-15c long-output collapsing.

Agent 0.7.0 — P2-15c long-output collapsing (2026-12-17, tking-agent
`ee6bb5b`): `render::more_lines_hint(count)` produces `… N more lines (see
tool output)`; `tool_result_lines` (preview capped at `PREVIEW_LINES` = 6
lines, each truncated to `PREVIEW_CHARS` = 120 before the hint) and
`diff_preview` use it, so long tool output previews and diff blocks end
with the hint; the full output stays in the tool result sent to the model.
README updated. Tests:
`long_tool_output_collapses_at_the_threshold_with_a_counter` (6 lines no
hint, 7 lines `… 1 more lines (see tool output)`, 11 lines `… 5 more lines
(see tool output)`), existing preview/diff tests updated; 185 tests pass,
fmt/clippy clean; reviewer APPROVE/WATCH (evidence
`.omo/evidence/p2-15c-code-review.md`, checks `p2-15c-checks.log`). Next:
REL-0.7.0.

REL-0.7.0 (2026-12-17, tking-agent `f2ef38a`, tag `v0.7.0`): version bumped
0.6.0 -> 0.7.0 in `Cargo.toml`, `Cargo.lock`, `manifest.json` (README
already documented P2-14a/P2-14b/P2-15a/P2-15b/P2-15c); `cargo fmt --all
--check` and `cargo clippy --workspace --all-targets -- -D warnings` clean,
`cargo test --workspace` 185 passed. The first CI run 50012080899 failed on
`pre_tool_hook_keeps_quoted_arguments_and_non_ascii_output`: on the English
runner `cmd` with CP437 turns `echo Привет` into `??????`; the hook now
emits the CP866 bytes of `Привет` directly via PowerShell
`[Console]::OpenStandardOutput().Write(...)`, which is locale-independent
and still fails on the old `from_utf8_lossy` path (`f2ef38a`). CI run
50012680287 and release run 50013156732 success; release assets
`agent-0.7.0.zip` and `SHA256SUMS` (CRLF; strip `\r` before
`sha256sum -c`); downloaded zip sha256
`119812a228fcd6af499a948f0e86f32a27fa921b6a4e91977add13d4f1337cf7` matches
`SHA256SUMS`, extracted `agent.exe --version` prints `agent 0.7.0` and
`manifest.json` has version 0.7.0; `extensions/index.json` in tking points at
0.7.0 (`min_tking` 0.11.0, same sha256). The `agent-next.md` backlog
(0.4.0–0.7.0, P1/P2) is complete; next: a new plan from the backlog.

Agent 0.7.1 — hotfix UTF-8 BOM in config (2026-12-17, tking-agent `a1a05d7`,
tag `v0.7.1`): a PowerShell 5.1 `Set-Content -Encoding UTF8` rewrite of
`%APPDATA%\tking-agent\config.json` added a leading U+FEFF, and
`Config::load`/`save_default_selection` fed the raw text to `serde_json`,
so the agent failed to load its settings. `config::strip_bom` now removes a
single leading BOM before parsing on both paths; tests
`load_accepts_utf8_bom_from_powershell_writers` and
`save_default_selection_accepts_utf8_bom`; `cargo fmt --check`, clippy clean,
187 tests pass; reviewer APPROVE/WATCH (no blockers; save-path test added
for its MEDIUM finding). CI run 50021387935 and release run 50021392368
success; `agent-0.7.1.zip` sha256
`0450cc2e0741b7e7203d7967582508ba7296d24e9d02321f5725150e59468de4` matches
`SHA256SUMS`, extracted `agent.exe --version` prints `agent 0.7.1` and
`manifest.json` has version 0.7.1; `extensions/index.json` points at 0.7.1.

Agent 0.7.2 — hotfix stalled provider streams and restored shell pane
(2026-12-17, tking-agent `e54eee8`, tag `v0.7.2`): the agent hung twice on
2026-12-17: a `shell visible:true` waited 120 s because after a restored
layout the extension pane has no `linked` pane and `pane.run` targeted the
agent pane itself (no `command_finished`), and a `starimg` stream stalled
silently because WinHTTP's receive timeout does not cover `WinHttpReadData`.
`Bridge::shell_target` now resolves a shell pane via `context.pane` +
`workspace.list` (validating `extension` is null); visible shell, `/type` and
context use explicit pane ids. `provider::post_sse` retries 408/429/5xx and
network failures before the first delta (3 attempts, exponential backoff,
`Retry-After` capped at 30 s), reads on a worker thread with a 30 s line-idle
timeout, and takes a per-request `CancelToken` (foreground stream/compaction
use their own flag; background subagents keep `worker_cancel`). `config.json`
was verified valid (no BOM, key present, model `deepseek-v4.1-flash-1017`
answers stream and non-stream); 196 tests pass, fmt/clippy clean, reviewer
APPROVE/WATCH after three rounds. CI run 50031864265 and release run
50031869153 success; `agent-0.7.2.zip` sha256
`a7f341919c9a0b024c0cdad2e4c3d661281c1d2afdf67147a0164556ea875000` matches
`SHA256SUMS`, extracted `agent.exe --version` prints `agent 0.7.2` and
`manifest.json` has version 0.7.2; `extensions/index.json` points at 0.7.2.

Agent 0.8.0 — R2 auto-compaction on context overflow (2026-12-17, tking-agent
`177de0d`, not yet released): `run_turn_inner` catches a provider
context-overflow error once per turn (`is_context_overflow`: explicit codes
and phrases such as `context_length_exceeded`, `maximum context length`,
`prompt is too long`), forces compaction and retries the step. Forced
compaction keeps the last user prompt: it summarizes older turns when they
exist and the current-turn suffix fits the 25% keep budget, otherwise it
summarizes the whole history including current assistant/tool steps and
keeps only the prompt (this covers post-compaction states and oversized
tool output); the non-forced path is unchanged. `apply_compaction` restores
the previous messages if the session rewrite fails, and `compact` returns
`Compaction { Compacted, Skipped, Cancelled }` so a cancelled compaction
ends the turn cleanly. Provider SSE error events (OpenAI non-null
`{"error":...}`, Anthropic `type:"error"`) now return `Err` with
`code`/`type` included instead of an empty response. Tests: 208 pass,
clippy/fmt clean; reviewer APPROVE/WATCH after three rounds (fixed
forced-compaction progress in multi-turn and post-summary states, code-only
stream errors, null error chunks, detector false positives, behavioral
tests, session-rewrite assertions).

Agent 0.8.0 — S1 session metadata, rename/pin/delete (2026-12-17, tking-agent
pending commit, not yet released): sessions keep optional sidecar
`<id>.meta.json` (`title`, `created`, `pinned`) next to `<id>.jsonl`; the
JSONL format is unchanged. `SessionInfo` gains `title`/`created`/`pinned`
and `display_title()` (explicit `/rename` title, else the first user message,
whitespace-normalized). New `Session::meta`/`rename`/`set_pinned`/`delete`;
`/rename <title>` titles the current session, `/pin [id]` toggles pinning
(pinned sessions sort first in the `/resume` chooser and completion), and
`/delete <id> [--yes]` asks for confirmation in the interactive TUI (or
requires `--yes` when non-interactive), removes both files, and starts a new
session when the deleted one was current. `/resume` search now matches
explicit titles too. Tests: 211 pass (+3), clippy/fmt clean; reviewer
APPROVE/WATCH (fixed `/pin missing` test to assert no sidecar is written,
`Session::meta` rejects invalid ids, `Session::delete` treats sidecar cleanup
as best-effort after the JSONL is gone).

Agent 0.8.0 — S2 session list screen with live filter (2026-12-17,
tking-agent pending commit, not yet released): `/sessions [query]` opens a
filtered picker over sessions (pinned first, then updated): typing narrows
by id/title/preview with highlighted matches, Backspace/Ctrl+U edit the
filter, Up/Down and PageUp/PageDown move, Enter loads the session, Esc
cancels; the list shows a 10-row window with above/below counts. In a
non-interactive run `/sessions [query]` prints the matching list instead.
TUI gained `PickerItem`/`PickerAction`/`filter_picker`/`PickerState` and
`Tui::pick_filtered` (shared by future pickers); `PickerState::apply` holds
the key/filter state machine so selection wrap/clamp, refilter reset and
Enter/Esc are unit-tested. Renamed sessions still show the preview in the
label, and the filter searches every displayed field. Tests: 216 pass (+5),
clippy/fmt clean; reviewer APPROVE/WATCH (preview matches now visible,
selection/filter state tested, empty backspace keeps selection, narrow
placeholder truncated).

Agent 0.8.0 — S3 CLI session flags (2026-12-17, tking-agent pending commit,
not yet released): `--resume <id|query>` opens an exact session id or the
most recent session matching the query (`Session::resolve` checks id, title
and message text; missing query errors `no sessions match`), `--list` prints
a `PIN ID UPDATED MSGS TITLE` table for the project and exits without
loading a provider, and `--new` explicitly starts a new session and is
rejected when combined with `--continue`/`--resume`. `resolve_root` is now
public for CLI paths that need the project root (bridge pane cwd or the
current directory). Verified the built binary: `--list` prints the table,
`--new --continue` and `--resume` without a value exit 1 with clear errors.
Tests: 222 lib + 2 bin pass (+4), clippy/fmt clean; reviewer
APPROVE/WATCH (fixed: `--list` conflicts with `--continue`/`--resume`/`--new`,
bridge errors propagate instead of falling back to cwd, `resolve_root` and
`Agent::new` share `root_with_cwd`, CLI parsing/conflict matrix extracted to
`parse_args`/`validate_args` with bin tests, table test checks the MSGS
column, empty `--resume` rejected, HELP columns aligned).



Agent 0.8.0 — U1 transcript pager and Ctrl+F (2026-12-17, tking-agent
`c00c056`, not yet released): `Tui` records every printed/styled/streamed
line in `transcript`; each line goes through `sanitize_line` (CSI/OSC and
two-byte ESC sequences stripped, tabs expanded to 8-column stops, CR and
other C0 controls dropped) before wrapping, searching and rendering.
`PageUp` opens a pager over it scrolled up one page, `PageDown` opens it
at the end, `Ctrl+F` opens it with the search prompt; the pager runs on
the alternate screen so the prompt and scrollback return unchanged. Inside:
Up/Down/PageUp/PageDown, Home/End, `/` new search, `n`/`N`/Enter cycle
matches, `q`/Esc/Ctrl+C close; search mode types/backspaces, Enter keeps
the query and highlights, Esc clears the query and leaves search mode (Esc
again closes). Matches use `find_ci_matches` on the trimmed query with
highlight and an active-row marker; the first match at/after the current
offset is selected (else the first). `TranscriptView` holds wrap/scroll/
search state and rebuilds on terminal resize; `apply_pager_key` is a pure
key-dispatch state machine with tests, and `handle_key` returns
`InputAction::Browse { search, scroll_up }` handled by the main loop.
Fixed Ctrl+letter shortcuts on the Russian keyboard layout: crossterm on
Windows reports the active layout character (PTY probe: `\x06` arrives as
`Char('а')` + CONTROL, `\x03` as `Char('с')`), so `input::ctrl_letter`
maps the Russian ЙЦУКЕН physical keys back to QWERTY and is used by Ctrl+F,
Ctrl+C/W/U/K, picker Ctrl+U/C, the pager's Ctrl+C, `cancel::is_cancel_key`
and `stream_step`; pager `q`/`n`/`N` also accept the Russian
`й`/`т`/`Т` keys. Tests: 227 lib + 2 bin pass, clippy/fmt clean; PTY
runs (Bun terminal + local SSE fixture, 40-line reply) showed
`transcript · 11-28 of 46` after PageUp, `search: needle` with
`4 matches` after Ctrl+F, Esc leaving search with the pager open, a second
Esc returning to the prompt, Ctrl+C exit 0. Reviewer: APPROVE/WATCH after two rounds (first round BLOCK on transcript
sanitization; fixed with `sanitize_line` and a stricter `strip_ansi`,
removed dead `stream_pending`, extracted and tested `apply_pager_key`,
added Russian-layout tests for picker/cancel, handled short terminals/
resize/Esc/search-nearest, moved `ctrl_letter` to `src/input.rs`; second
round verified all fixes, remaining non-blocking: `tui.rs` module size).


Agent 0.8.0 — U2 safe paste blocks and confirmation (2026-12-17, tking-agent
`6870fdd`, not yet released): pasted text is sanitized — CRLF/CR → LF, then
`strip_ansi` (DCS/APC/PM/SOS, C1 CSI/OSC, payloads to BEL/ST; an
unterminated escape or malformed CSI never consumes a newline) runs on the
whole text before line splitting; tabs expand and control chars drop per
line. Small single-line text inserts inline at the cursor; multiline or
>500-char text becomes an atomic block: a private-use marker char in
`input` plus `PasteBlock { marker, id, text, lines, chars }`, rendered as
`[paste #N: L lines, C chars]` (layout and cursor account for the label
width). Backspace/Delete/Ctrl+W remove the whole marker; markers avoid
input/paste text/stashed draft/history/blocks; an inline paste or a typed
Char equal to an existing marker becomes a block; orphan blocks are
pruned; blocks stay across history navigation so the stashed draft still
expands, and literal history text `[paste #N: ...]` is never expanded.
Enter with a referenced block returns `InputAction::ConfirmPaste` and opens
the `Send`/`Cancel` chooser; `Send` calls `finish_submit` and runs the turn
with expanded text, `Cancel` keeps input and block, Esc clears both. On
Windows crossterm/ConPTY never emits `Event::Paste` (probe: pasted text
arrives as individual `KeyEvent`s, newline as `Enter + CONTROL`);
`tui::key_input` splits a 25 ms key burst into ordered segments — runs of
≥2 text keys become `Paste(text)`, a lone `Enter+CONTROL` becomes
`Paste("\n")` (never a submit; `handle_key` also treats Ctrl+Enter as
no-op), other keys replay via `apply_key`; non-key events are deferred in
`VecDeque<Event>`. `collect_paste` merges text keys arriving within 120 ms
into one paste before the inline/block rule (a 10 000-char ConPTY paste
stayed one block; probe max gap 9.18 ms). Choosers gather a 25 ms burst and
ignore Ctrl/Alt keys, multi-key bursts, Repeat Enter and Enter within
120 ms of opening, so a pasted `1\n` cannot pick or confirm an option.
Tests: 245 lib + 2 bin pass, fmt/clippy clean; ConPTY harness
`.omo/evidence/agent-0.8-u2-pty-harness.mjs` (19/19 PASS, log
`agent-0.8-u2-pty-run.log`, summary `agent-0.8-u2-pty-check.md`):
multiline paste → block no auto-submit, Enter → chooser, Send delivered
`line one\nline two`, pasted `1\n` in chooser ignored (Cancel kept token),
Backspace removed block, lone pasted newline ignored, inline paste + typed
Enter submitted, split trailing newline ignored, 10k paste → one block.
Reviewer: rounds 1–2 BLOCK (partial token edits, history/stashed
collisions, dropped non-text keys, consumed non-key events, multiline/DCS
sanitize, pasted newline treated as submit, chooser auto-confirm,
malformed escape swallowing newlines, split paste); fixes above; final
verdict APPROVE (round 3; codeQualityStatus WATCH — deferred oversized
`src/tui.rs`).

Agent 0.8.0 — U3 manual /compact, live $cost, per-model /usage (2026-12-17,
tking-agent `9507ac5`, not yet released): `/compact` (`SlashCommand::Compact`
→ `compact_now`) summarizes everything before the last user turn on demand,
bypassing `compact_at`; it reuses `compact(force=true)` (keeps the last turn
when it fits the 25% keep budget, else keeps only the last user prompt), prints
`[nothing to compact]` when there is no older non-system history, brackets the
run with `begin_turn`/`end_turn` only when interactive so the footer shows
`compacting…`, and Esc cancels. Usage is tracked per model (`Usage.models:
BTreeMap<String, ModelUsage>`, `add_for` prices each step with that model's
`cost` entry, `reprice` on config reload, `compact_profile`/`smol`/current
model billing for summarization); `/usage` prints totals plus an indented
`model: in/out tokens, $cost` breakdown. Live footer cost: `Usage.live`
(`serde(skip)`, merged by `Usage::display` at the current model rate) is set
at the start of `stream_step_inner` from `estimate_message` over the request,
updated on each `Text`/`ToolCall` event before redrawing, replaced by
provider-reported usage (or the same estimates when no usage event arrives)
on step completion, and cleared by the `stream_step` wrapper on error/cancel;
`status_right` is rebuilt before `stream_chunk`/`refresh_footer`. Tests: 258
lib + 2 bin pass, fmt/clippy clean; ConPTY harness
`.omo/evidence/agent-0.8-u3-pty-harness.mjs` (14/14 PASS, log
`agent-0.8-u3-pty-run.log`, summary `agent-0.8-u3-pty-check.md`): live footer
`tokens 196/0 · $0.3920` while the stream was in flight, then provider usage
`tokens 1000/500 · $6.0000`, `/usage` totals + `test-model` line, second turn
accumulates `2000/1000 · $12.0000`, `/compact` → `[compacted 2 earlier
messages]` with summarization request (no tools) billed to the same model
(`2200/1050 · $12.8000`), `/clear` + `/compact` → `[nothing to compact]` with
no request. Reviewer: APPROVE (codeQualityStatus WATCH; no blockers;
MEDIUM-1 test gaps closed after review — fallback estimate pricing, error
clearing live, multi-step accumulation, distinct compact-model billing,
switch-model keeps old costs, reload reprice, legacy serde; MEDIUM-2 deferred
lib.rs split, MEDIUM-3 background notifications as role=user kept as known
edge; LOW doc wording fixed).

Agent 0.8.0 — T1 `shell_input`/`shell_signal` for the persistent shell
(2026-12-17, tking-agent `5b2faee`, not yet released): `PersistentShell`
state is `prompt: String` + `at_prompt: bool` instead of a `busy` flag;
every command launched from the prompt sets a unique token via
`prompt __TK_P_<pid>_<seq>__& ...`, `reconcile()` consumes the current token
before input/signal (returning pending output; `run()` prepends it), and
`wait_for_prompt()` waits for that token or 250 ms quiet. `shell_input
{ text?, enter?, wait_ms? }` writes text + CRLF (empty text polls,
`enter:false` sends a partial line) and returns `status: idle|running|exited
(N)` + output; `shell_signal { signal }` (required) `interrupt` kills cmd's
child tree (Toolhelp32; `Win32_System_Diagnostics_ToolHelp`) and keeps
cwd/env when the prompt returns within 500 ms, else kill-tree; `kill` kills
the tree; 0x03 is never written (on a pipe cmd drops the next line). `run()`
re-arms a token when a command changes `prompt`; the reader keeps the tail of
the last 4 MB (+256 KB slack); `clean_output` strips only
`__TK_P_<digits>_<digits>__`. Registration: config Ask, system prompt,
render, README, plan. Tests: 264 lib + 2 bin pass, fmt/clippy clean; new
tests cover interactive `set /p`, busy guard, poll, `enter:false`,
`__TK_PROMPT__` literal, exited/restart, interrupt child-kill vs builtin
fallback, stale command between calls (input, interrupt, `run()` pending
output), prompt-change recovery, missing signal, token stripping. Reviewer
round 1: BLOCK (HIGH: stale prompt in buffer broke busy/interrupt with 0x03
dropping the next cmd line); token rework; round 2: APPROVE (no blockers;
MEDIUM fixes applied: run() pending output, shell_signal description,
prompt-change re-arm, chunked reader drain; LOW: empty-token guard, start()
token helper, render missing signal).

Agent 0.7.3 — hotfix removes the 24-step turn cap and reports the real turn
outcome (2026-12-18, tking-agent `1abec4b`, tag `v0.7.3`): a long agent turn
stopped at step 24 with a fixed "Paused after 24 steps" notification and no
way to continue. `MAX_TURN_STEPS` is gone: `Config.max_turn_steps` is an
optional cap (unset/0 = unlimited, hot-reloadable), `TurnOutcome`
(`Finished`/`Cancelled`/`StepLimit(n)`) drives `turn_notification` and
`notify_turn_finished`, so the bridge notification says "Turn finished",
"Turn cancelled", "Turn failed: <error>" or "Paused after N steps" with the
elapsed time. Main also carried the unreleased 0.8.0 work (R2, S1–S3, U1–U3,
T1: auto-compact, session metadata/picker/CLI flags, transcript pager, safe
paste, `/compact` + live cost, `shell_input`/`shell_signal`). `cargo test`
271 pass, fmt/clippy clean. CI run 50245435324 and release run 50245441758
success; `agent-0.7.3.zip` sha256
`e1b9f5f23610a74c6babb271fe15bb6c9bed7413cf91b535176bfc0de09aa2b6` matches
`SHA256SUMS`, extracted `agent.exe --version` prints `agent 0.7.3` and
`manifest.json` has version 0.7.3; `extensions/index.json` points at 0.7.3.

Agent 0.8.0 — pinned bottom input and model row, flicker-free frames
(2026-12-18, tking-agent `1617f01`, release `68d79b4`, tag `v0.8.0`): the
inline live region is replaced by a bottom panel in a DECSTBM scroll region
(`ESC[1;{h-B}r`): completion overlay rows, the input (wrapped, multiline, up
to 8 rows) or the phase row during a turn, then the model/status row pinned
to the last screen row. Transcript output goes only into the region;
`draw_live` builds the whole block as one synchronized frame (`ESC[?2026h`…
`l`) and writes only rows that changed, so typing repaints one row and
streaming one flush per chunk with no `ESC[J`. Modals/choosers expand the
block, scroll the region up and keep the transcript cursor;
`browse_transcript` restores the region and panel. `Tui::resize()` (new)
recomputes the region, clears it, repaints the visible tail from the stored
styled lines (`transcript_styled`) and redraws the panel; `Event::Resize` is
handled in `main.rs`, both turn loops and the parallel-tool wait loop
(`cancel::take_resized()`); `render_panel`/`write_transcript` fall back to a
full repaint when the terminal size changed before the event arrived, and
`restore_panel` does the same after a pager-time resize. Tests: 284 lib + 2
bin (region bounds, frame diff, no `ESC[J`, overlay scroll, modal cursor,
stale-region repaint, pager resize reflow, wrapped tab, height 2, leave
cursor row). Live ConPTY QA (Bun terminal + tking `Session` replay):
typing/backspace, `/help`, `/` completion overlay open/close, `/model`
chooser, resize 60×12 → 40×8 → 60×16 clean, exit cursor below the transcript.
Review: round 1 BLOCK (H1–H4, M1–M4, L1–L6) → round 2 BLOCK (H5: resize
during a tool wait used a stale region) → round 3 APPROVE (WATCH: deferred
`tui.rs` size M6, wrap duplication L8, low L9–L12). CI run 50259474973
(feature) and 50259915186 (release) success; release run 50259928651
published `agent-0.8.0.zip` (sha256
`179076fbbc5c6e4bce85e921aed0144d705ee8e30d022265f33ed0bf93f4938c`,
`SHA256SUMS` matches, extracted `agent.exe --version` prints `agent 0.8.0`,
`manifest.json` version 0.8.0); `extensions/index.json` points at 0.8.0.

Agent 0.9.0-dev — T2 `task {category}` (2026-12-18, tking-agent `3579b12`,
не выпущен): конфиг получил `categories` (`CategoryConfig { description?,
provider?, profile?, max_steps?, skills? }`, все поля опциональны, hot
reload подхватывает); `task` принимает `category` — дефолтные
провайдер/профиль (взаимоисключимы), `max_steps` (0 → ошибка, >32
зажимается) и скиллы, чей `SKILL.md` дописывается в системный промпт
субагента (`skills::preload_prompt`); явные `provider`/`profile`/
`max_steps` перекрывают категорию; неизвестная категория/скилл или плохое
имя падают до создания worktree/субагента. `preloaded` передаётся в
foreground (`subagent::run`) и background (`spawn_background`), хранится в
`WorkerState` и переживает `set_root` в worktree. Главный системный промпт
перечисляет категории с описаниями (сортировка по имени). README: пример и
описание `categories`, `category?` у `task`, hot reload. Тесты: 291 lib + 2
bin (конфиг parse/round-trip, `task_args`, `skills::preload_prompt`,
`task_plan_in` приоритеты/ошибки, `system_prompt`, сквозной `task` с
моделью категории через `FixtureServer`, preloaded в `run`/
`spawn_background`/`set_root`), fmt и clippy clean. Ревью: APPROVE/WATCH
(M1 — параметры `subagent::run`/`spawn_background` сгруппировать в тип;
M2 — размеры модулей, P3-18; L1–L5 исправлены); evidence
`.omo/evidence/t2-task-category-code-review.md`. Релиз (0.9.0) — отдельным
шагом.

Agent 0.9.0-dev — T3 MCP templates/prompts, LSP symbols/rename
(2026-12-18, tking-agent `f0cb789`, не выпущен): MCP-листинги
(`mcp_list_resources`, `mcp_list_resource_templates`, `mcp_list_prompts`)
идут по `nextCursor` до 20 страниц (пустой курсор — конец, вывод до 16k);
`mcp_list_resource_templates` (`resources/templates/list`, `uriTemplate —
name (mime): description`), `mcp_list_prompts` (`prompts/list`, аргументы с
`(required)`), `mcp_get_prompt` (`prompts/get`; `arguments` — объект
строковых значений, иначе ошибка; блоки `role: text`, image/audio и
встроенные ресурсы — сводкой, неизвестный тип — JSON; нет `messages` —
ошибка, пусто — `no prompt messages`). LSP: `lsp_document_symbols`
(`textDocument/documentSymbol`; вложенные дети с отступом, плоские
`SymbolInformation`, виды 1–26, до 100 строк с `… N more`, пусто —
`no symbols`) и `lsp_rename` (`textDocument/rename`; пустое имя — ошибка;
`documentChanges`/`changes`, ресурсные операции и битые правки
отклоняются; пути канонизируются и сливаются по каноническому пути до
применения, выход за корень проекта запрещён; UTF-16 позиции и CRLF,
пересечения/инверсии — ошибка; запись с откатом уже записанных файлов при
сбое; после записи документы пересинхронизируются в сервере
(`didChange`/`didOpen` + версия); `null` — `no rename edits`). Инструменты
прописаны в спецификациях, диспетчере, `is_read_only` (`lsp_rename` —
мутация), политиках (`mcp`/`lsp`; read-only allow, `lsp_rename` ask),
отрисовке вызовов и скрыты от субагентов. README обновлён. Тесты: 297 lib
+ 2 bin (пагинация фикстуры, шаблоны/промпты и ошибки аргументов,
символы/rename через фикстуру с проверкой версии документа, слияние разных
написаний URI, атомарность при файле вне проекта, откат при сбое записи,
диспетчер и позиции, политики, отрисовка, скрытие от субагентов), fmt и
clippy clean. Ревью: раунд 1 BLOCK (H1 состояние документа LSP после
rename, H2 откат записи, M1 строковые аргументы промпта, M2 слияние до
канонизации, M3 тест пагинации) → раунд 2 APPROVE/WATCH; evidence
`.omo/evidence/t3-mcp-prompts-lsp-symbols-rename-code-review.md` и
`…-round2.md`. Долг: размеры модулей (P3-18). Релиз (0.9.0) — отдельным
шагом.

Agent 0.9.0 — task categories and MCP prompts / LSP symbols and rename
(2026-12-18, tking-agent `aa1f56a`, tag `v0.9.0`): release of T2
(`3579b12`: `categories` with provider/profile/max_steps/skills, `task
{category}` with preloaded skills) and T3 (`f0cb789`: MCP pagination,
resource templates, prompts, `lsp_document_symbols`, `lsp_rename`).
Cargo.toml/Cargo.lock/manifest.json bumped to 0.9.0; fmt/clippy/test
clean locally (297 lib + 2 bin). CI run 50287735673 and release run
50287736085 success; `agent-0.9.0.zip` sha256
`be97d8165a79b8570d3b3fd58dcb962610f3ee219380994fcce45145df713664` matches
`SHA256SUMS`, extracted `agent.exe --version` prints `agent 0.9.0` and
`manifest.json` has version 0.9.0; `extensions/index.json` points at 0.9.0.

Agent 0.9.0-dev — P3-18a `src/tui.rs` → `src/tui/` (2026-12-18, tking-agent
pending commit, не выпущен): `src/tui.rs` (4955 строк) разбит на
`src/tui/{theme,keys,text,panel,transcript,modal,input,tests}.rs`; корень
оставляет `mod`, `pub use` всех бывших публичных имён и `#[cfg(test)] mod
tests`. L8: общий пошаговый движок `CellLayout` в `text.rs` (SGR/OSC/ESC,
табы до 8-колоночных стопов, широкие символы, `pending_wrap`) для
`wrap_styled` и `emit_transcript`; `wrap_line` удалён (санитизированные
строки идут через `wrap_styled`). L9: `clamp_transcript_to_region` в
`panel.rs` для `render_panel`/`write_transcript`/`restore_panel`
(восстановление после пагера клэмпит только при `top > 0`, как до
разбиения). Поведение TUI не менялось: `cargo fmt --all --check`,
`cargo clippy --all-targets -- -D warnings`, `cargo test` (299 lib + 2 bin:
297 прежних без изменений + 2 новых на L8 — escape/tab в `wrap_styled` и
`emit_transcript`); живой ConPTY QA (Bun terminal + tking `Session`
replay): ввод/backspace, completion overlay, `/help`, resize 60×12 → 40×8 →
60×16, pager (PgUp/q), `/model` chooser, выход. Ревью
`omo-native-code-reviewer`: APPROVE/WATCH (M1 `restore_panel` при
`top == 0` исправлен; M2 тесты L8 добавлены; L1 лишние `pub(super)` убраны;
L2 `LayoutOp::Fill` слит с `Cell(' ')`); evidence
`.omo/evidence/p3-18a-code-review.md`. Дальше P3-18b (`tools.rs`).

ConPTY replay note from omo memory: build the agent binary before running
the harness (`cargo test` alone leaves the standalone binary untouched).
Spawn it under a Bun terminal, capture the output, feed it into tking's
`Session`, and inspect the rows using `Session::line_cells()`. Use `/help`
for a local command without a provider request, and send the command and
Enter in separate writes so they do not become a paste burst. In the
recorded setup, an empty temporary `APPDATA` hid the agent configuration.
The agent exited early and the next terminal write failed with `EPIPE`.

Agent 0.9.0-dev — P3-18b `src/tools.rs` → `src/tools/` (2026-12-18,
tking-agent `9ff7cc1`, не выпущен): `src/tools.rs` (3084 строки) разбит на
корень (102 строки: `ToolOutcome`, `ToolContext`, `execute`,
`execute_inner`, `arg_*`, `mod`/`pub use`) и подмодули
`src/tools/{fs,process,todo,misc,specs,tests}.rs` (254 / 1084 / 211 / 139 /
398 / 938 строк); `pub use`/`pub(crate) use` сохраняют прежние пути
(`ToolOutcome`, `TodoStatus`, `TodoItem`, `BackgroundTasks`, `BgEvent`,
`PersistentShell`, `ToolContext`, `execute`, `resolve`, `glob_match`,
`tail_chars`, `render_todos`, `specs`, `pub(crate)` `kill_tree`/`decode_output`),
приватные хелперы открыты `pub(super)` точечно. Логика не менялась:
`cargo fmt --all --check`, `cargo clippy --all-targets -- -D warnings`,
`cargo test` (299 lib + 2 bin passed; 23 теста в `tools/tests.rs` как было).
Ревью `omo-native-code-reviewer` (deepseek-v4.1-flash-1214): APPROVE,
findings нет (line-multiset сверка `HEAD:src/tools.rs` с новыми файлами,
symbol parity, публичный API, минимальная видимость); evidence
`.omo/evidence/p3-18b-code-review.md`. CI run 50307618283 success
(`9ff7cc1`). Дальше P3-18c (`lib.rs` → `agent.rs` +
`agent/`).

Agent 0.9.0-dev — P3-18c `src/lib.rs` → `src/agent.rs` + `src/agent/`
(2026-12-18, tking-agent `6fe5191`, не выпущен): `src/lib.rs` (6439 строк)
разбит на корень (27 строк: 21 `pub mod` + `pub use agent::{…}`) и модуль
`src/agent`: `agent.rs` (400 строк: `Agent`, `Options`, `debug_log`,
`root_with_cwd`, `resolve_root`, `new`, `reload_if_changed`,
`switch_provider`, `persist_default_selection`, `switch_model`,
`model_choices`, `build_status`, `build_status_right`, `update_status`,
`attach_context`, `process_bridge_events`, `shutdown`) и подмодули
`agent/{chat,compact,hooks,prompt,task,turn}.rs` (747 / 335 / 276 / 90 /
182 / 914), тесты — `agent/tests.rs` (343) + `agent/tests/{sessions,chat,
turn,compact,tasks,hooks,config,prompt}.rs` (323 / 292 / 497 / 518 / 1109 /
157 / 330 / 53). Публичные пути `agent::*` сохранены `pub use` (16 имён)
и `pub mod`; приватные хелперы соседей открыты `pub(super)` точечно (56, без
`pub(crate)`). Логика не менялась: сверка токенов с `HEAD:src/lib.rs` —
95/95 не-тестовых и 84/84 тестовых элементов идентичны (отличия только
`pub(super)`, `crate::config::` в тестах и переносы rustfmt);
`cargo fmt --all --check`, `cargo clippy --all-targets -- -D warnings`,
`cargo test` (299 lib + 2 bin passed, 0 failed). Ревью самостоятельно
(пользователь попросил не запускать ревьюера), findings нет: исправлены
пустая строка после `#[cfg(test)] mod tests;` и пустые строки между
константами; evidence `.omo/evidence/p3-18c-self-review.md` (плюс отчёт
`omo-native-code-reviewer` APPROVE/WATCH без findings,
`.omo/evidence/p3-18c-code-review.md`). CI run 50312204366 success
(`6fe5191`). План `module-split.md` закрыт.


Agent 0.9.0-dev — T2 M1 `subagent::SubagentRequest` (2026-12-18, tking-agent
`b98927e`, не выпущен): долг ревью T2 — параметры `subagent::run` (6 позиционных
аргументов) и `subagent::spawn_background` (7) сгруппированы в
`pub struct SubagentRequest { prompt, provider, config, root, max_steps,
preloaded }`; `run(request)` и `spawn_background(request, worktree)` —
`worktree` остаётся отдельным аргументом (его использует вызывающий после
возврата `run` для коммита ветки и только фоновые агенты им владеют).
Вызовы в `src/agent/turn.rs` (фон и параллельный поток) и 16 вызовов в
тестах `subagent::tests` переведены на именованные поля; поведение не
менялось. `cargo fmt --all --check`, `cargo clippy --all-targets -- -D
warnings`, `cargo test` (294 lib + 2 bin passed; 5 `tui::tests` падают и
на базовом коммите — env ANSI, не связаны). Ревью — самостоятельно
(сабагент-ревьюер в сессии недоступен), evidence
`.omo/evidence/t2-m1-self-review.md`. План `module-split.md`: M1 перенесён
из «Вне рамок» в «Закрытый долг после плана».


Plan `agent-mode.md` 1.1 — bridge API 2 (2026-12-18): `API_VERSION = 2`
(`crates/core/src/extension.rs`); `Bridge::authenticate` требует ровно
`api: 2` (api 1 → `unsupported api 1`); `compatible()` манифестов и
каталога отвергает api 1 и api 3. Обновлены фикстуры и тесты
(`extension::tests` — `compatible` на 0.13.0 false для api 1/3,
`bridge::tests` — старый api 1 отвергнут, `extensions::tests` — манифест
echo api 2), пример `examples/extensions/echo` (manifest + `hello` api = 2
в `echo.ps1`), `extensions/index.json` (api 2) и `extensions/README.md`.
`cargo test -p tking-core -p tking-app` зелёный (155 core + 49 app + интеграции).

Plan `agent-mode.md` 1.2 — `workspace.open { fullscreen: true }` (2026-12-18):
`bridge_workspace_open` (`crates/app/src/app.rs`) разбирает `fullscreen`
(не bool → ошибка); при `true` новая панель не floating, получает фокус,
`toggle_zoom()` если ещё не zoomed, `apply_layout()`; ответ `{pane,
fullscreen}`; при незапуске панели закрывает её и снимает layout.
`Workspace::close_surface` (`crates/core/src/layout.rs`) снимает `zoomed`,
когда закрыта zoomed-панель активной вкладки и осталась одна панель (раньше
zoom переезжал на соседа); `goto_tab` уже сбрасывал zoom. Тест
`layout::tests::closing_the_zoomed_pane_restores_the_layout`.
`cargo test -p tking-core -p tking-app` зелёный (156 core + 49 app).

Plan `agent-mode.md` 1.3 — `workspace.zoom { pane?, on }` (2026-12-18):
`core/src/extension.rs` — `allows("workspace.zoom")` = `Permission::Workspace`,
`known_method`, тест permission table. `app/src/app.rs` — dispatch →
`bridge_workspace_zoom`: `pane` по умолчанию своя extension-панель (без
`bridge_target`: чужая панель не даёт зазумить себя), `no pane N` для
несуществующей, `on` не bool → ошибка, без `on` — переключение; панель
активной вкладки получает фокус (`focus_pane`), `toggle_zoom()` только при
расхождении с `on`, тогда же `apply_layout()`; ответ `{pane, zoomed}`.
Zoom на другой вкладке — общий флаг (`goto_tab` его уже сбрасывает;
`workspace.open {fullscreen:true}` ставит фокус на новую панель, так что
чужой фокус не остаётся). Тестов на `State` нет (нужно окно): проверка —
`cargo test -p tking-core -p tking-app` зелёный (156 core + 49 app +
интеграции) и `cargo clippy --workspace --all-targets`.

Plan `agent-mode.md` 1.4 — агент просит fullscreen (`tking-agent`, 2026-12-18):
`bridge.rs` — `hello` с `api: 2`, `workspace_open_with(cwd, fullscreen)`
(`workspace.open` с `fullscreen: true`), `workspace_zoom(pane, on)` →
`{pane, zoomed}`, `request_fullscreen()` → `workspace.zoom {on: true}` для
своей панели (`bridge.pane != 0`), иначе `workspace.open {cwd, fullscreen:
true}` в cwd целевого шелла. Триггеры: `--fullscreen` (стартовый запрос
`Agent::startup_fullscreen`, ошибку печатает `report_fullscreen` в TUI),
`TKING_FULLSCREEN=1|true|yes|on`, slash `/fullscreen`
(`SlashCommand::Fullscreen`, группа Workspace, `/help`). `manifest.json` →
`api: 2`, `min_tking: 0.13.0`, версия 0.9.0 до релиза 1.5; README. Тесты:
`bridge::tests::fullscreen_request_zooms_the_attached_pane_or_opens_one`,
`workspace_zoom_sends_pane_and_on_and_reads_the_reply`,
`agent::tests::chat::fullscreen_command_zooms_the_attached_pane_or_opens_one`,
парсер `--fullscreen`. Проверка: `cargo fmt --all -- --check`, `cargo clippy
--all-targets -- -D warnings`, `cargo test` (302 + 2) — зелёные (окружение
без `TKING_*`: внутри tking `Tui::new` наследует тему и 5 tui-тестов ждут
пустую). Живой QA в tking — на 1.5.

Plan `agent-mode.md` 1.5 — релизы tking 0.13.0 и tking-agent 0.10.0 (2026-12-18):
tking-agent `a490b09` (`chore: release 0.10.0`: Cargo.toml/Cargo.lock/manifest.json
0.10.0, api 2, min_tking 0.13.0), CI `50360157692` и release `50360697495`
success, тег `v0.10.0`; `agent-0.10.0.zip` (830159 байт, sha256
`fe46425791ce22bca11cf458488f7e1d71b7659b000d418bf739fd9a0ee96923`) совпадает
с `SHA256SUMS`, `agent.exe --version` — `agent 0.10.0`, `manifest.json` 0.10.0.
tking `702d509` (`chore: release 0.13.0`: Cargo.toml/Cargo.lock 0.13.0),
`extensions/index.json` → agent 0.10.0, api 2, min_tking 0.13.0, url v0.10.0,
sha256 выше; CI `50361710336` и release `50362421019` success, тег `v0.13.0`;
`tking-0.13.0-x86_64-pc-windows-gnu.zip` (2920784 байт, sha256
`1b2ffc38b1ed0bdc5549b451cef162a8053fa193ad777bb1334a716c37c8587a`) и
`tking-setup-0.13.0.exe` (7313408 байт, sha256
`db74ddbfcffe4ff1d3ff054e9ab441133ea68b246c21742b3fb604399592cfe8`) совпадают
с `SHA256SUMS`; распакованный `tking.exe --version` — `tking 0.13.0`. 1B закрыт
(1.1–1.5); дальше 2.1. Живой QA fullscreen в tking на 1.5 не запускался.

Plan `agent-mode.md` 2.1 — двусторонний push в bridge (2026-12-18): в
`bridge.rs` строка `{"command":"...","params":{...}}` (без `id`) —
`parse_command` → `BridgeCommand`; `Bridge::start_with_commands` (`start`
делегирует с пустым `on_command`), reader-поток зовёт `on_command` без
ответа. Авторизация: флаг `authenticated` живёт в reader-потоке и ставится
только когда на запрос ушёл ответ с объектным `result` (успешный `hello`;
ошибки и прочие методы — `Bool`/строка), поэтому команда до `hello`
отбрасывается молча. В `app.rs`: `UserEvent::BridgeCommand { pane, command }`
→ `State::handle_bridge_command` (пока пустая заглушка — команды
`agent.input/frame/exit` придут в 2.2–2.4), маршрут в окно по
`bridges.contains_key(&pane)`; `on_command` повешен в spawn-месте
(bridge создаётся в общем месте для поверхностей и будущего agent-mode).
Тесты `bridge::tests`: `commands_parse_without_an_id`,
`commands_reach_the_handler_only_after_hello` (команда до `hello` не
доходит 150 мс, после `hello` доходит, следующий request получает ответ).
`cargo test -p tking-app -p tking-core` и `cargo clippy -p tking-app
--all-targets` зелёные (без `TKING_SHELL_INTEGRATION`). Следующий: 2.2.

Plan `agent-mode.md` 2.2 — состояние agent-mode панели (2026-12-18):
`core/src/config.rs`: `Action::ToggleAgentMode`, имя `toggle_agent_mode`,
bind `ctrl|shift, A` (тест `action_for(GhosttyKey::A, ctrl_shift)`).
`app.rs`: `AgentPane { bridge_pane, running }`, `agent_panes`,
`agent_children: HashMap<PaneId, AgentChild>` (`child`), `agent_env`
(переопределение env в тестах), `spawn_agent` (в тестах false);
`Surface.pty` стал `Option<Box<dyn Pty>>`; `ENTER_ALT_SCREEN`/
LEAVE_ALT_SCREEN` = `ESC[?1049h` / `ESC[?1049l ESC[?25h`; `enter_agent_mode`:
`Endpoint::new()` + `ensure_agent_bridge` (манифест `agent_manifest()`,
id `agent`, `agent.exe`), убивает shell pty, `feed(ENTER_ALT_SCREEN)`,
спавнит `installed/<id>/agent.exe --agent-mode` без PTY через
`spawn_agent_process` (`CREATE_NO_WINDOW`, stdio null, env `TKING_SURFACE=
agent.agent`, `TKING_PANE`, `TKING_BRIDGE`, `TKING_BRIDGE_TOKEN`, тема);
`leave_agent_mode`: `end_agent_mode` (kill+wait, `Bridge::close` удалён),
`feed(LEAVE_ALT_SCREEN)`, `spawn_surface` нового shell; `close_surface_handle`
и `shutdown` зовут `end_agent_mode`/убивают детей. Тесты:
`session::tests::alt_screen_hides_the_shell_and_restores_it`;
`app::agent_tests::toggling_agent_mode_switches_the_alternate_screen_and_restores_the_shell`
(`#[ignore]`, свой `EventLoop::with_any_thread(true)`, `State::new` реальный
shell): проверено — `cargo test -p tking-app --lib -- --ignored agent_tests::`
зелёный, `cargo test -p tking-core -p tking-app --lib` (51+157) и
`cargo clippy -p tking-app -p tking-core --all-targets` зелёные. Следующий: 2.3.

Plan `agent-mode.md` 2.3 — ввод в agent-mode (2026-12-18): новый
`crates/app/src/agent_input.rs` — чистые конструкторы push-команд
`key_command(&KeyInput)` (`agent.input {kind:"key", key:{key: GhosttyKey as
i32 (0..=175, transmute с range-check), mods, text, action 0=release/1=press/
2=repeat, unshifted}}`), `paste_command(text)`, `resize_command(cols, rows)`.
`Bridge::send_command(line: Value)` кладёт готовую строку в очередь `events`
(тот же writer, что у событий). `app.rs`: `State::key` после find bar/
suggestions/bindings зовёт `route_key(input::key_input(...))` — если
`agent_target(pane)` (`AgentPane { running: true, bridge_pane }`) есть, шлёт
`agent_input(pane, key_command)` (release тоже) и в VT ничего не пишет;
иначе — `session.key` как раньше. `ime_commit`/`paste_from_clipboard` → 
`paste` (диалог confirm_paste не показывается — правила пасты у агента);
`apply_layout` собирает `resized` и после цикла шлёт `resize` (только
изменённый размер; borrow-конфликт с `get_mut`). Без живого агента
(`running=false`) — всё идёт в VT/PTY, как до 2.3. Тесты: `agent_input::tests`
(4: wire-код/моды/text/action/unshifted, все моды и action, round-trip
0..=175 + -1/176 → None, paste/resize через `parse_command`);
`bridge::tests::send_command_writes_an_agent_input_line` (клиент на pipe
читает строку `{"command":"agent.input","params":{"kind":"resize",...}}`);
live `agent_tests` расширен: hello через `handle_bridge`, клиент на pipe
получает `resize` и `key`, VT панели пуст. Проверено: `cargo test -p
tking-core -p tking-app --lib` (56+157) и `-- --ignored agent_tests::`
зелёные (на машине установлен agent.exe 0.9.0: toggle его реально стартует,
поэтому тест не требует `running=false`), `cargo fmt --all --check`,
`cargo clippy -p tking-app -p tking-core --all-targets` чистые. Следующий: 2.4.

Plan `agent-mode.md` 2.5 — `--agent-mode` в `agent.exe` + живой QA
(2026-12-19): компаньон (`tking-agent`, рабочая копия, 16 файлов + новый
`src/frontend.rs`): trait `Frontend { is_raw, enter, leave, write, size,
  poll(wait), read_line, take_events, sync }`, `StdFrontend` (crossterm/
stdout) и `BridgeFrontend` (`agent.frame` буфер кадра на `sync`,
`agent.input` `key`/`paste`/`resize` из `bridge.poll_commands`,
`agent.exit` на `leave` + `Bridge::flush(1s)`, закрытый pipe → Ctrl+D,
события bridge → `take_events`); `tui`/`modal`/`transcript`/`cancel`/`turn`/
`compact` на `poll_input`+`note_input`; `/exit`,`/quit`; `--agent-mode` /
`TKING_AGENT_MODE=1` → `run_agent_mode` (без raw mode/crossterm);
`bridge.rs`: один I/O-поток (`jobs.try_recv` → запись → `PeekNamedPipe`
2 мс → `ReadFile` только при данных) + `flush` barrier-job (ack после
записи предыдущих); `Cargo.toml` windows feature `Win32_System_Pipes`;
`cargo test --workspace` 311+2, fmt/clippy/`--release` зелёные.
Живой QA в tking вскрыл дедлок синхронного named pipe: writer-поток
(`Bridge::start` events.recv → WriteFile) и reader-поток (`serve` в
`ReadFile`) делили один handle — при живом агенте `WriteFile` падал
`ERROR_PIPE_CLOSING` (232) / ввод панели не доходил (`agent-mode input`
не появлялся в логе агента, `cannot open bridge ... os error 2` после
пересоздания). Фикс `crates/app/src/bridge.rs::serve`: writer-поток удалён,
один поток: `events.try_recv()` → `pipe.write_line` (теперь `bool`) →
`PeekNamedPipe` → `ReadFile`; тест
`bridge::tests::push_commands_reach_an_idle_extension`. Второй баг,
вскрытый слиянием тестов: `UserEvent::BridgeClosed(PaneId)` снимал
bridge по pane безусловно — старое уведомление от заменённого bridge
(toggle off→on, тот же `PaneId(1)`) убивало свежий (`ConnectNamedPipe`
рвался с 995/`ERROR_OPERATION_ABORTED`, агент получал os error 2); фикс:
`Bridge::is_closed()` + проверка в обработчике. `app.rs::agent_tests`: два
игнор-теста слиты в `agent_mode_lifecycle_on_a_real_window` (winit — один
`EventLoop` на процесс: ручной сценарий + живой `agent.exe --agent-mode`
из QA-профиля `%TEMP%\tking-agent-qa`: кадр `mode: exec` в VT, `/exit` +
Enter → `agent.exit`, child/bridge сняты, shell перезапущен, экран агента
исчез). Проверено: `cargo test -p tking-core -p tking-app --lib` 59+157,
fmt/clippy чистые; живой QA 3/3 (`live_x3.ps1`). Скрипты QA —
`.tmp-agent/{stage_qa,run_live_qa,live_x3}.ps1`; не коммитить
`tking-agent/docs_alias/`, `tking/.tmp-agent/`, `tking/.omo/`.

Ревью 2.5 (2026-12-19): `omo-native-code-reviewer` по `tking` — APPROVE
(блокеров нет; MEDIUM — блокирующее чтение в тестах без дедлайна: починено
`bridge::read_line_within` через `PeekNamedPipe`; убран лишний `write_lock`
и старый doc «reader and writer threads»). По `tking-agent` — блокеры:
1) `run_agent_mode` забирал `agent.bridge` во `BridgeFrontend`, и
`process_bridge_events` с остальными `agent.bridge`-путями (`/panes`,
контекст, `report_fullscreen`) оставались без bridge; 2) закрытый pipe
возвращал Ctrl+D, а TUI выходит только по Ctrl+C → busy loop; 3) Esc/Ctrl+C
из панели не отменяли заблокированный ход (`cancel::poll()` читал
crossterm). Переделано в `tking-agent`: `Bridge` остаётся у `Agent`,
фронтенд получает `BridgeLink` (jobs/closed/next_id, `request`,
`send_command`, `flush`, `context_pane`) и общий `Inbox` (`agent.input`
отдельно, `Condvar`); `Frontend::is_closed()` → выход из цикла
`run_agent_mode` и `cancel::set()`; `cancel::set_source` +
`frontend::cancel_source` читают Esc/Ctrl+C из `Inbox`; `BridgeFrontend::poll`
сначала отдаёт разобранные входы, не-input команды остаются в `Inbox`
(`take_events`). Повторное ревью нашло HIGH: латч отмены
(`CANCELLED`) жил до следующего хода — Esc отменённого хода ронял
следующий пикер/модалку (они теперь выходят по `frontend.is_closed()`) и
запрос к bridge (`BridgeLink::request`). Починено: `run_turn` сбрасывает
латч после `run_turn_inner`; `cancel_source` возвращает не-отменяющие
входы в `Inbox` (`push_front_inputs`), чтобы набранное во время
блокирующего инструмента не терялось; `cancel::is_cancel_input`
(release-клавиша не отмена); `set_source` до `BridgeFrontend::new`. Тесты:
реальный pipe (`the_io_thread_serves_requests_events_commands_and_flushes`,
`a_closed_pipe_marks_the_bridge_closed_and_fails_pending_requests`,
`a_closed_pipe_stops_the_agent_mode_frontend`), `Inbox`, `frontend`
(inbox→вход, очередь без ожидания, не-input команды, `cancel_source`,
`the_cancel_source_leaves_other_inputs_to_the_frontend`, литеральные
Ghostty-коды); `encode_key` — `#[cfg(test)]`. Проверено:
`cargo test --workspace` 319 + 2, clippy/fmt/`--release` зелёные.

Plan `agent-mode.md` 2.6 — выход из agent-mode, шелл живёт за alt-screen
(2026-12-19): выход уже был в `leave_agent_mode`/`end_agent_mode` (2.2):
kill+wait child, `Bridge::close`, `LEAVE_ALT_SCREEN`, ввод → `session.key`;
`toggle_agent_mode` и `agent.exit` ведут туда же, `close_surface_handle` —
в `end_agent_mode`. Живой тест `agent_tests` упал на проверке «экран
шелла на месте»: `leave_agent_mode` звал `spawn_surface`, а тот создаёт
новый `Session` (`Session::new`) — экран шелла (и сам шелл) терялся.
Переделано по плану («шелл живёт, его экран сохраняется в alt-screen
VT»): `enter_agent_mode` больше не убивает shell-PTY и не сбрасывает
`exited`; `UserEvent::Output` для панели в `agent_panes` отбрасывается
(вывод шелла не лезет на экран агента); `leave_agent_mode` кормит
`LEAVE_ALT_SCREEN` и оставляет живой шелл (`pty.is_some() && !exited`),
новый шелл — только если старый успел выйти. Закрыт разрыв: агент умер
без `agent.exit` (краш/kill/pipe пропал) — `UserEvent::BridgeClosed`
снимает закрытый bridge и вызывает `leave_agent_mode` для панели в
agent-mode (раньше экран замирал, ввод терялся); stale-уведомление от
заменённого bridge игнорируется (`Bridge::is_closed()`). Тесты
`agent_tests`: `hand_driven` — «shell marker» на экране шелла до входа
возвращается после выхода, `BridgeClosed` (краш), stale, `close_surface_handle`
в agent-mode; живой `agent_mode_lifecycle_on_a_real_window` — фазы 3–4:
повторный `Ctrl+Shift+A` с живым `agent.exe` → агент убит, bridge закрыт,
шелл и его экран вернулись. Проверено: fmt/clippy чистые,
`cargo test -p tking-core -p tking-app --lib` 59 + 157 ok, живой QA 3/3
(`live_x3.ps1`). Следующий: 2.7.

Plan `agent-mode.md` 2.7 — протокол и README (2026-12-19):
`tking-agent/docs/plans/agent-mode.md` — раздел «Протокол agent-mode»
(транспорт named pipe, `hello {token, api: 2}`, методы bridge, таблица
push-команд `agent.input`/`agent.frame`/`agent.exit`, схема `agent.input`
— Ghostty-коды/моды/действия/`unshifted`, закрытие pipe с обеих сторон);
README tking (`ctrl+shift+a` в таблице клавиш + абзац про agent-mode) и
README tking-agent (ссылка на протокол); ADR
`docs/decisions/0027-bridge-api-2-agent-mode.md` (API 2, push-команды,
состояние/вход/выход agent-mode, один I/O-поток на pipe). Коммит `beb3e05`.

Plan `agent-mode.md` 2.8 — релизы tking 0.14.0 / agent 0.11.0
(2026-12-19): `tking-agent` `v0.11.0` (коммит `f4fdf36`): release
workflow собрал `agent-0.11.0.zip` (843146 байт, sha256
`d6757465c9b24f845ecb56d3d52accd73f29805f2fc69be07b2008d025c1172b`) и
`SHA256SUMS`; `tking` `v0.14.0` (коммит `18345d5`):
`tking-0.14.0-x86_64-pc-windows-gnu.zip` (2937989 байт),
`tking-setup-0.14.0.exe` (7359488 байт), `SHA256SUMS`; zip скачан, sha256
сверен с `SHA256SUMS`, внутри `agent.exe` + `manifest.json` 0.11.0 / api 2
/ min_tking 0.14.0. `extensions/index.json` обновлён на agent 0.11.0
(api 2, min_tking 0.14.0). M19 (ROADMAP) закрыт. Вне 2A остался 2.9.

Plan `agent-mode.md` 2.9 — сабагент-ревьюер и `max_steps` (2026-12-19):
`tking-agent` `src/subagent.rs::partial_report` — при исчерпании
`max_steps` шлётся запрос без инструментов на частичный отчёт (ответ с
префиксом `[subagent reached the N-step limit; partial report]`), при
ошибке/пустом ответе — fallback на последнюю заметку прогресса или
последние вызовы инструментов (до 8); отмена — `Err("cancelled")`;
фоновый агент стримит отчёт через `progress`. `src/agent/task.rs`:
ревью-категория (часть `review`/`reviewer` в имени: `review`,
`code-review`, `code-reviewer`, `reviewer`) без явного `max_steps`
получает дефолт 32; явный аргумент `task`/категории главнее; прочие — 8.
`prompt.rs`/`specs.rs`/README — `max_steps: 32` для ревью и частичный
отчёт. Тесты: `cargo test --workspace` 325 + 2 (partial report на
`max_steps` 10, fallback, отмена в partial-запросе, фон, дефолт
ревью-категории, end-to-end `task` без `max_steps` на локальном
SSE-сервере); fmt/clippy зелёные; ревью `omo-native-code-reviewer` —
APPROVE, findings нет (`.omo/evidence/agent-mode-2.9-code-review.md`).
Релиз `tking-agent` `v0.11.1` (коммит `d7ad19c`): CI фикс-коммита
`b73fc53` success, release-workflow success; `agent-0.11.1.zip` (843948
байт, sha256 `4cec0c61851c68ecbd65edb270d0ed70adead8ec1d09138276726d637dfdfe40`)
скачан и сверен с `SHA256SUMS`, внутри `agent.exe` + `manifest.json`
0.11.1 / api 2 / min_tking 0.14.0; `extensions/index.json` → 0.11.1.
План `agent-mode.md` закрыт полностью (1.1–1.5, 2.1–2.9).

## 2026-12-20 — ревью tking 0.14.0

База f04a0fa. Статический разбор панелей, ввода, запуска агента и
перезагрузки конфигурации — пять пунктов в docs/plans/review-0.14.md.
GUI-сценарии не запускали. В песочнице четыре теста app/tests/update.rs
получили 0x80072EFD. Вне неё с убранным TKING_SHELL_INTEGRATION
cargo test --workspace --locked --quiet --no-fail-fast завершился с кодом 0,
включая все четыре теста обновлений. Игнорируемые тесты не запускались.

### 2026-12-20 — ввод в omo (п. 6)

Временная проба Session → WinPtySystem → omo 5.1.167, без Enter.
В обычном профиле вне песочницы приложение включило Kitty >7u.
После маркера qzjx набраны a, Slash с Shift (text "," и unshifted "."), b.
На экране qzjxab, контрольная строка qzjx a,b через Session::write цела.
Событие синтетическое, слой winit не проверялся. Проба удалена.
Отдельно на ghostty-vt.dll Kitty 5 даёт ESC[46:44:47;2u, с consumed Shift
даёт 2C. Проверить правку на Kitty 7. Штатные три теста kitty_keys прошли.

### 2026-12-20 — скрытый ввод при отказе агента (п. 1)

`enter_agent_mode` проверяет установленный `agent.exe`, поднимает bridge и
запускает агента до `ENTER_ALT_SCREEN`; при отказе свежий bridge закрывается,
shell остаётся видим и получает ввод, ошибка — через диалог (в тестах
`agent_errors`). `ensure_agent_bridge` возвращает `Endpoint`, `Bridge` его
хранит (`Bridge::endpoint()`). Регресс-тест `agent_tests` `failed_launch`
(игнор): нет агента, отказ spawn, успешный повтор на той же панели;
до фикса экран был пуст. `cargo fmt --check`, clippy `-D warnings`,
`cargo test --workspace` зелёные; живой QA `run_live_qa.ps1` — 1 passed
1.08 s, буфер обмена восстановлен. Ревью: APPROVE, WATCH (мелкие
замечания закрыты: сохранение буфера, drop-guard для `ping` и временной
папки, проверки ввода после отказа, отдельное сообщение для сломанной
установки).

### 2026-12-20 — паника при отказе первой панели (п. 2)

`State::new` при пустом workspace возвращал `State`, и `apply_layout`
падал: `index out of bounds`, `crates/core/src/layout.rs:697`
(`visible_rects` обращался к первой вкладке после удаления последней).
Фикс: `Workspace::visible_rects` пуст при `tabs.is_empty()`;
`apply_layout` при нуле панелей очищает `pane_rects` и выходит;
`State::launch_error` хранит причину, `State::new` возвращает `Err` с
именем программы (`spawn_surface`: `could not start ...`); отказ панели
в сплите чистит `kinds`/`pending_links`/`restore_cwds`, закрывает surface
и перекладывает оставшиеся панели (пустой workspace → `pane_rects` пуст).
Тесты: unit `an_empty_workspace_has_no_visible_rects` (до фикса падал),
игнор-фаза `agent_tests::failed_panes` в
`agent_mode_lifecycle_on_a_real_window` (второй `EventLoop` в процессе
winit не даёт: `RecreationAttempt`): одиночная панель с
`tking-nonexistent.exe` → `Err` с именем и `os error 2` без паники;
сплит с отказом сохраняет первую панель, фокус и `pane_rects`, пишет
`launch_error`. Проверки: fmt, clippy `-D warnings`,
`cargo test --workspace` (core 158, app 59 passed / 1 ignored), живой QA
`run_live_qa.ps1` — 1 passed 1.22 s. Ревью `omo-native-code-reviewer`:
APPROVE, WATCH — блокеров нет; LOW: `launch_error` не очищается после
успешного старта, фаза `failed_panes` в тесте зависит от QA-профиля
(`start_live`), очистка `kinds`/`pending_links` не проверяется напрямую,
`header_layout` при пустом окне не пересчитывается, `os error 2` в тесте
(на русской Windows суффикс тот же).

### 2026-12-20 — задержка закрытия вкладок (п. 7)

Один прогон на Windows 11 build 22631. WinPtySystem с потоком чтения
и writer в Session. kill 0,086–0,158 мс, drop Session 0,057–0,313 мс.
Отдельно drop PTY в мс — cmd 0,84, PowerShell 0,76, omo 76,59,
cmd с omo 104,22, PowerShell с omo 139,23. Чтение дошло до EOF.
Готовность редактора omo и полное время закрытия в GUI не проверялись.
Многосекундное зависание не воспроизведено. Временный тест удалён.
[Поведение ClosePseudoConsole до 24H2](https://learn.microsoft.com/en-us/windows/console/closepseudoconsole).

### 2026-12-20 — агент завершился до подключения (п. 3)

Симптом: заглушка агента выходит сразу после spawn, не подключившись к
каналу, а панель остаётся в режиме агента без получателя ввода. Причина:
`enter_agent_mode` считал готовностью сам spawn (`running = child.is_some()`),
`agent_target` отдавал ввод при `running`, а `Bridge.authenticated` не
читался снаружи. Фикс: `AgentPane.status: AgentStatus::{Starting { deadline },
Running}` — дедлайн внутри варианта; до hello (`handle_bridge` Ok →
`Running`) `agent_target` пуст, а `route_key`, `paste_from_clipboard` и
`ime_commit` глотают ввод (в скрытый shell не идёт; `Output` отброшен).
`State::about_to_wait` → `poll_agent_starts`: `try_wait` ловит ранний выход,
дедлайн `AGENT_CONNECT_TIMEOUT` (10 s, в тестах `agent_connect_timeout`) —
зависание; оба снимают режим через `leave_agent_mode` (очистка п. 1) с
ошибкой `exited before connecting` / `did not connect in time`;
`agent_start_wake` отдаёт ближайший срок в `about_to_wait`. Отклонённый
hello (`bad token`, чужой api) и `BridgeClosed` до hello тоже сразу снимают
режим с причиной. Мёртвый `already_running` удалён. Регресс-тест
`agent_tests::agent_readiness` (игнор, фаза
`agent_mode_lifecycle_on_a_real_window`): ранний выход, ввод/paste/ime в
Starting не идут в shell, таймаут зависшей заглушки (`ping`), ручной hello
→ Running, запоздалое `BridgeClosed`, повторный вход, отклонённый hello,
закрытый до hello bridge; до фикса падал на `not ready before hello`.
`hand_driven`, `failed_launch`, `start_live` переведены на ожидание hello.
Проверки: fmt, clippy `-D warnings`, `cargo test --workspace` (app 59
passed / 1 ignored, core 158), живой QA `run_live_qa.ps1` — 1 passed
1.99 s. Ревью `omo-native-code-reviewer`: APPROVE, WATCH (блокеров нет;
закрыто: дедлайн в варианте `Starting`, устойчивость теста к медленному
старту, мгновенный отказ при отклонённом hello, удалён недостижимый
`already_running`, ошибка при `BridgeClosed` до hello, дедупликация
`about_to_wait`; открытым оставлено: константа 10 s).

### 2026-12-20 — автоперезагрузка настроек (п. 4)

Симптом: после удаления стандартного конфига пересозданный файл не
применялся, а исправление подключённого файла с ошибкой не замечалось.
Причина: `load_config_at(None)` при отсутствии файла возвращал
`ConfigLoad::default()` с пустым `files`, и `reload_config` заменял
`config_files` на пустой; `poll_config` запоминал метку до перезагрузки, а
`reload_config` при ошибках выходил до обновления списка, поэтому новый
файл с ошибкой в слежку не попадал; отсутствующие `?include` не следились.
Фикс: `ConfigLoad.watched` — корень и каждый разрешённый `config-file`
(включая отсутствующие опциональные и нечитаемые/сбойные), дедуп по пути;
`load_config_with` держит корень (или стандартный путь) в слежке, даже
когда файла нет; `ConfigWatch { files, stamp }` (`changed`/`record`) и
`reload_config_from`: запись нового набора до проверки ошибок, при ошибках
`None` — рабочие настройки остаются, повторной загрузки без изменений нет;
`poll_config` спрашивает `config_watch.changed()`. Тесты: `config.rs` —
`watched` для include/optional/missing root/cycle; `app.rs` — удаление на
два интервала и пересоздание с другим цветом, сломанный include с
исправлением только его, появление `?include`, отсутствующий явный
`--config-file`, отсутствие повторных загрузок. Проверки: fmt, clippy
`-D warnings`, `cargo test --workspace` (app 63 passed / 1 ignored, core
159), живой QA `run_live_qa.ps1` — 1 passed 2.03 s. Ревью
`omo-native-code-reviewer`: APPROVE WITH COMMENTS (WATCH, блокеров нет;
закрыто: дубль ассерта, формулировки комментариев, тест явного
отсутствующего файла и дедуп в cycle; `ConfigLoad.files` оставлен как
публичное поле прочитанных файлов).

### 2026-12-20 — невидимая полоса прокрутки (п. 5)

Симптом: при `scrollbar = false` или плавающей панели клик у правого края
мог начать прокрутку истории. Причина: отрисовка проверяла `pane.scrollbar`
и `!has_overlay`, а `scrollbar_hit`/`scrollbar_drag_to` — нет. Фикс:
`ui::frame::scrollbar_visible(enabled, has_overlay)` — одно условие для
`build_frame` и `State::scrollbar_hit` (`scrollbar_hit_at`); drag сбрасывается
в `cursor_moved` и `apply_layout`, когда полосы скрыты; закрытие последней
вкладки тоже чистит `scroll_drag`. Тесты: `ui/tests/scene.rs`
`a_scrollbar_draws_only_when_enabled_and_no_pane_floats`; `app.rs`
`a_hidden_scrollbar_takes_no_mouse`. Проверки: fmt, clippy `-D warnings`,
`cargo test --workspace` (app 64 passed / 1 ignored, core 159, ui scene 32),
живой QA 1 passed 1.98 s. Ревью: APPROVE WITH COMMENTS (WATCH, блокеров
нет; MEDIUM — тест зеркалил одноразовый `kept_scroll_drag`, helper удалён,
очистка инлайном в `apply_layout`, тест убран; LOW — seam `scrollbar_hit_at`
и тест сцены как guard, параметры 7 оставлены).

### 2026-12-20 — запятая в omo при русской раскладке (п. 6)

Симптом: Shift + точка (физическая Slash) в поле ввода omo не вставляет
запятую. Причина: `KeyInput` нёс `mods`, `text`, `unshifted`, но не
`consumed_mods`; `Session::encode_key` передавал в Ghostty только `mods`.
В Ghostty `effectiveMods = mods.unset(consumed_mods)`, а plain-text путь
Kitty требует пустых `binding_mods`; Shift+Slash с текстом `,` и
`unshifted = '.'` уходил в `CSI u` (`\x1b[46;2u` в Kitty 1,
`\x1b[46:44:47;2u` в Kitty 7), который omo не печатает как текст. Фикс:
`vt-sys` — `ghostty_key_event_set_consumed_mods`
и `KeyEvent::set_consumed_mods`; `KeyInput.consumed_mods`; `encode_key`
ставит его после `set_mods`; `app/src/input.rs::consumed_mods(mods, text,
unshifted)` возвращает `SHIFT`, только если Shift нажат, текст непуст и
отличается от `unshifted`, иначе 0; исходные `mods` сохранены. Тесты:
`core/tests/kitty_keys.rs` — `shifted_printable_text_is_typed_as_text` (RU
`,`/`А`/`Ф`, EN `A`/`!` в legacy и Kitty 1/5/7; до фикса Kitty 1 давал
`\x1b[46;2u`), `report_all_still_reports_shifted_keys_as_sequences` (Kitty 31:
`\x1b[46:44:47;2;44u` и др.), `modifiers_keep_their_meaning` (Shift+Enter,
Ctrl+Shift+D, AltGr); `app/src/input.rs` — три unit-теста `consumed_mods`.
Проверки: fmt, clippy `-D warnings`, `cargo test --workspace` (app 67
passed / 1 ignored, core 159, kitty_keys 6, ui scene 32). Живой ConPTY:
временный тест через `WinPtySystem` + `Session` с Kitty 7-пробой PowerShell
получил `HEX=2C`; реальный omo 5.1.167 (Kitty 7) через ConPTY показал
`ф,а` в сетке. Физическая клавиатура в окне не проверялась (временные
тесты и пробный скрипт удалены). Ревью `omo-native-code-reviewer`: APPROVE
WITH COMMENTS (WATCH, блокеров нет; закрыто: реальные RU-ключи в тестах
(`F` для `а`, `A` для `ф`), fixture Space заменён на `a`, точные
последовательности в истории; открыто: физическая клавиатура не проверена,
agent-mode wire не несёт `consumed_mods` — отдельный пункт).

Documentation reconciliation (2026-12-22): checked the current Agent 0.11.1
catalog entry against the M17-M19 release milestones. The 0.14.0 review plan
remains the active handoff at item 7. Earlier plans `agent-0.8.md` and
`module-split.md` are in [tking-agent/docs/plans](https://github.com/boeing240/tking-agent/tree/6fe5191ffa9dac47d8e3eb33053ded3392f02da4/docs/plans).

### 2026-12-22 — пауза при закрытии вкладки (ревью 0.14.0, п. 7)

Симптом: после подтверждения закрытия вкладки окно замирало, пока не
завершатся процессы панелей. Причина: `close_surface_handle` на UI-потоке
делал `pty.kill()` и ронял `Surface` (`ClosePseudoConsole` блокирует до
конца сеанса и дерева процессов), а `end_agent_mode` там же делал
`child.kill()` + `child.wait()`. Фикс: `Reaper` — фоновый поток с очередью
`ReapJob::{Pty, Agent, Drain}`; `close_surface_handle` и `end_agent_mode`
только отдают работу, `Session` остаётся на UI-потоке; `Surface.closed:
Arc<AtomicBool>` + `pump_output` — ридер закрытой панели дренирует канал до
EOF без пересылки `Output`/`Exited` (чтобы `ClosePseudoConsole` не ждал
полный канал); `shutdown` отдаёт всё reaper'у и зовёт `reaper.drain()`, чтобы
не оставить процессов; `spawn_surface` при замене exited-поверхности тоже
отдаёт старый pty reaper'у. Шов `#[cfg(test)] confirm_close_answer` и общий
`confirm_close_live(live)` для панели, вкладки и окна.

Тесты: `mod tests` — `a_closed_pane_drains_its_pty_without_forwarding_output`
(включая смену `closed` посреди потока), `a_blocked_pty_teardown_does_not_
hold_up_the_reaper_caller` (`BlockingPty` держит Drop до сигнала, таймаут
5 s), `the_reaper_kills_and_reaps_an_agent_process` (PID мёртв после
`drain()`); оконный игнор-тест `agent_tests::close_tab_teardown` — отмена
подтверждения ничего не закрывает, реальный ConPTY с очередью команды
закрывается за 161 µs (`apply_layout` 45 µs), панель с заблокированным
Drop закрывается за 135 µs и соседняя панель принимает ввод, пока teardown
стоит, `shutdown` ждёт teardown (150,6 ms при задержке 150 ms). До фикса
синхронный `kill+drop` реального pty — 175 µs, с заблокированным Drop — до
5 s по таймауту `BlockingPty` (в реале до 139 ms на omo и секунды на
дереве процессов). Проверки: `cargo fmt --all --check`, `cargo clippy -p
tking-app -p tking-core -p tking-pty -p tking-ui --all-targets -- -D
warnings`, `cargo test --workspace` (app 70 passed / 1 ignored, core 159),
оконный тест 1 passed 3.99 s (QA-профиль `%TEMP%\tking-agent-qa`: agent
0.11.1 в `tking\extensions\agent`, `APPDATA` на профиль, `TKING_AGENT_DEBUG`
лог, `TKING_AGENT_KEY_OPENAI=qa-dummy-key` — без ключа агент не стартует:
`no key for openai`). Workspace clippy падает на предсуществующем
`const_is_empty` в `crates/setup/src/main.rs:163` (файл не трогали).
Ревью `omo-native-code-reviewer`: APPROVE / WATCH, блокеров нет; исправлено:
тест reap агента проверяет PID (`OpenProcess`/`WaitForSingleObject`),
mid-stream `closed` в `pump_output`, handshake релизера в `shutdown`-тесте,
комментарий про `ime_commit`, `spawn_surface` отдаёт старый pty reaper'у;
открыто (LOW, follow-up): дубли тестовых `TempDir`/`Capture`, общий
`PaneId(1)` у main и quick в `App::user_event`.

Релиз `tking` `v0.14.1` (2026-12-22, коммит `b999767`, тег `v0.14.1`):
фиксы ревью 0.14.0 (п. 1–7), `Cargo.toml`/`Cargo.lock` 0.14.1, каталог
без изменений (agent 0.11.1, min_tking 0.14.0). CI `51005950972` success,
release `51005965063` success; ассеты:
`tking-0.14.1-x86_64-pc-windows-gnu.zip` (2960357 байт, sha256
`93785d4795cdcfd771662e5955f650f761adfd301f62ff2344e135cec2005f55`),
`tking-setup-0.14.1.exe` (7424000 байт, sha256
`1c9300d976c8a244a889e20b4d29a0019852b6e82d26d5d4bfa9836e6a22d10a`),
`SHA256SUMS`; скачаны, sha256 сверен с `SHA256SUMS`, `tking.exe --version`
→ `tking 0.14.1`, в архиве `tking.exe`, `tking-gui.exe`, `ghostty-vt.dll`,
`README.md`, `LICENSE-libghostty-vt.txt`.

Копирование/вставка в omo (2026-12-22, ADR 0028): пользователь: в omo
`Ctrl+C` стирает строку ввода, вставка не работает. Воспроизведено в ConPTY
с реальным omo 5.1.180 (`DO_NOT_TRACK=1`, профиль во временном каталоге):
`ctrl+c` не был привязан (только `ctrl+shift+c`, который ОС не доносит до
окна, и `ctrl+insert`), поэтому `^C` уходил в omo и очищал ввод;
`session.paste` вставлял текст (`PASTED` в строке ввода), а без текста в
буфере (скриншот) `paste_from_clipboard` показывал модальный диалог «The
clipboard holds no text.». Зонд выделения: `❯ hello`, выделение `llo`
(ячейки 4–8 строки 24), ввод `x` → omo перерисовал строку в `❯ hellox` →
`selection_text()` вернул `llox`, а после перерисовки всего экрана —
` ulw`. Установленное выделение библиотека трекает по ячейкам: скролл,
скролл вьюпорта и resize/reflow текст сохраняют (проверено), но перерисовку
тех же ячеек пережить нельзя, а переключение на alt-screen сбрасывает
установленное выделение.

Сделано: `ctrl+c` — дефолтная привязка к `copy_to_clipboard`; в
`crates/app/src/app.rs::key` привязка к `Copy` по простому `Ctrl+C`
(модификатор ровно Ctrl, физическая `C`) без выделения в фокусной панели не
выполняется, а клавиша уходит в программу (`copy_passes`, тест
`ctrl_c_copies_only_when_there_is_a_selection`); `Ctrl+Shift+C` и
`Ctrl+Insert` как раньше. `Session` фиксирует текст выделения в
`end_selection`/`select_word_at`/`select_line_at` (`selection_text:
Option<String>`), `selection_text()` возвращает его, `has_selection()` его
учитывает, `begin_selection`/`extend_selection`/`clear_selection`
сбрасывают; подсветка по-прежнему идёт по tracked-ячейкам.
`paste_from_clipboard` при отсутствии текста (пустой буфер,
`PasteOutcome::Nothing`, только пробелы) молчит без диалога. Тесты: core 161
(в т.ч. `a_selection_keeps_its_text_when_the_program_redraws_the_cells`,
`word_and_line_selection_follow_the_library_rules` с перерисовкой,
`ctrl_c_can_be_unbound_or_rebound`, `defaults_cover_paste_and_copy`),
app 71 + 1 ignored. Живой E2E с omo: после `end_selection` и ввода `x`
(строка `❯ hellox`) `selection_text()` = `hello`, `has_selection()` = true.
`cargo fmt --check` ок, clippy core/app ок (workspace — предсуществующий
`const_is_empty` в `crates/setup`). Clipboard-интеграция
(`tests/clipboard.rs`) и оконный `agent_tests` в этой сессии падают на
`OpenClipboard` → ERROR_ACCESS_DENIED: буфер держит Chrome (pid 25984,
`GetClipboardOwner` → chrome.exe), к правкам отношения не имеет; в CI
(чистый раннер) `cargo test --workspace` прошёл.

Релиз `tking` `v0.14.2` (2026-12-22, коммит `f2a0092`, тег `v0.14.2`):
фикс копирования/вставки в omo (ADR 0028), `Cargo.toml`/`Cargo.lock` 0.14.2,
каталог без изменений (agent 0.11.1, min_tking 0.14.0). CI `51020103890`
success, release `51020118695` success; ассеты:
`tking-0.14.2-x86_64-pc-windows-gnu.zip` (2961252 байт, sha256
`e4b3e5420e869d7501b6715c7d52b8d18b06da607b266449769c7a6aa719bc37`),
`tking-setup-0.14.2.exe` (7426048 байт, sha256
`e2f41cc47356c13906a077f2ee92651fc6d3fdebfdf6c64850ffc064f29bede3`),
`SHA256SUMS`; скачаны, sha256 сверен с `SHA256SUMS`, `tking.exe --version`
→ `tking 0.14.2`, в архиве `tking.exe`, `tking-gui.exe`, `ghostty-vt.dll`,
`README.md`, `LICENSE-libghostty-vt.txt`.

### 2026-12-22 — план интеграционного регресса

[План Windows-регресса](plans/integration-regression.md) описывает 53
сценария, обычный локальный прогон и оконный прогон на выделенной VM.
Инвентаризация подтвердила, что CI запускает `cargo test --workspace`,
обычный набор пишет в системный буфер через три теста
`crates/app/tests/clipboard.rs`, а оконный тест agent mode помечен
`#[ignore]`. Первый шаг плана — вынести тесты системного буфера в
явный прогон. В этой сессии оформлена матрица. Тестовые прогоны и
изменения CI относятся к реализации плана.

### 2026-12-22 — VM-набор тестов системного буфера (регресс, п. 1)

Три теста системного буфера перенесены из `crates/app/tests/clipboard.rs`
в `crates/app/tests/vm.rs`; файл компилируется только с feature
`vm-tests` (`crates/app/Cargo.toml`). Обычный `cargo test --workspace`
цель `vm` собирает пустой (0 тестов) и системный буфер не трогает; без
feature эти тесты не исполняются даже с `-- --ignored` (но
`cargo test --workspace -- --ignored` без фильтра по-прежнему запускает
оконный `agent_tests`, который тоже трогает буфер, — только VM). Явный
запуск на выделенной VM: `cargo test -p tking-app --features vm-tests
--test vm`. В CI добавлен clippy с `--features vm-tests`: набор
проверяется на компиляцию, но не исполняется.
Проверки: `cargo test -p tking-app --test vm` — 0 tests;
`cargo test -p tking-app --features vm-tests --test vm -- --list` — 3
tests; `cargo fmt --all --check`; clippy `tking-app` с `--features
vm-tests` и без; `cargo test --workspace` (без унаследованного
`TKING_SHELL_INTEGRATION`, иначе `integration.rs` не видит `OSC 9;9`) —
app 71 + 1 ignored, integration 1, offscreen 8, update 4, vm 0, core 161,
kitty_keys 6, dialog 4, font 18, pty 8, setup 2, ui 36, vt-sys 33.

### 2026-12-22 — локальный CLIP-01 (регресс, п. 2)

`crates/app/src/app/headless.rs` поднимает настоящий `State` без окна:
трейт `WindowHost` с `TestWindow`, `Proxy::Channel` вместо
`EventLoopProxy`, `gpu: Option<SwapChain>`, `clipboard: Arc<dyn
Clipboard>` с буфером в памяти, общий `ui_config`; `Taskbar::headless`
под `cfg(test)`. Обвязка `key()` (привязка → `copy_passes` → `perform`)
вынесена в `State::run_chord`. Управляемый PowerShell-процесс работает
в реальном ConPTY. Тест
`app::headless::clipboard::clip_01_local_drag_and_ctrl_c_copies_the_unicode_word`
печатает `привет мир`, тянет мышь от ячейки `п` до `т` через
`cursor_moved`/`mouse_left`, вызывает `redraw()` без GPU (сцена вне
экрана), затем `run_chord(Ctrl+C)` и сверяет буфер в памяти с `привет`;
после этого вводит `ok`+Enter и ждёт запись `ok` в файл наблюдения —
процесс жив и получил ввод после копирования. Дочерний процесс
запущен с `cwd` во временном корне, `TempDir` повторяет удаление, тест
проверяет, что каталог исчез; окно, указатель и системный буфер не
затрагиваются.
Проверки: `cargo fmt --all --check`; clippy `tking-app --all-targets -D
warnings` (с `--features vm-tests` и без); `cargo test --workspace` (без
`TKING_SHELL_INTEGRATION`) — app 72 + 1 ignored, новый тест 0.75–0.88 с,
12 прогонов подряд без утечек temp-каталогов; остальные наборы без
изменений. Грабли: `CommandSpec.env` заменяет окружение целиком
(PowerShell падает с 0x8009001d); PS 5.1 читает `.ps1` без BOM как ANSI;
`[Text.Encoding]::UTF8` в `WriteAllText` пишет BOM.

### 2026-12-22 — полный прогон и правило релиза

По просьбе пользователя в `AGENTS.md` (Rules) добавлено правило: перед
выпуском новой версии всегда прогонять полный набор тестов —
`cargo test --workspace`, `cargo test -p tking-app --features vm-tests
--test vm` и `cargo test -p tking-app --lib -- --ignored agent_tests::`
(QA-профиль из `docs/state.md`) — и записывать результаты в
`docs/history.md`.
Прогон 2026-12-22: workspace — 353 passed, 0 failed, 1 ignored; VM-набор
— 3 passed (системный буфер перезаписан, сохранённый текст возвращён);
`agent_tests` с `APPDATA=%TEMP%\tking-agent-qa` — 1 passed (4.6 с). CI
`51039876610` (коммит `389883e`) — success.

### 2026-12-22 — локальный CLIP-02 (регресс, п. 2)

`crates/app/src/app/headless/clipboard.rs` делит обвязку на `Child`
(запуск управляемого PowerShell в реальном ConPTY, drag по слову,
Ctrl+C, ожидание файла наблюдения, очистка temp-каталога) и два теста.
`clip_02_local_ctrl_c_copies_the_text_selected_before_a_repaint`:
дочерний процесс печатает `привет мир`, тест тянет мышь по `привет`,
вводит `ok`, процесс перерисовывает те же ячейки через
`[Console]::SetCursorPosition(0,0)` + `Write('XXXXXX мир')`; тест ждёт
исчезновения `привет` и появления `XXXXXX`, убеждается, что выделение
живо, и `run_chord(Ctrl+C)` кладёт в буфер в памяти `привет` — текст на
момент завершения выделения, а не `XXXXXX`. Затем процесс получает
второй `ok` и пишет его в файл наблюдения.
Проверки: `cargo fmt --all --check`; clippy `tking-app --all-targets -D
warnings` (с `--features vm-tests` и без); `cargo test --workspace` (без
`TKING_SHELL_INTEGRATION`) — app 73 + 1 ignored; 6 прогонов CLIP-02
подряд без падений и без `tking-clip*` в `%TEMP%`. Мутация: удаление
возврата сохранённого текста в `Session::selection_text` делает CLIP-02
красным (`Some("XXXXXX")`), CLIP-01 зелёным; файл восстановлен
побайтно.

### 2026-12-22 — локальный CLIP-03 (регресс, п. 2)

В `crates/app/src/app/headless/clipboard.rs` добавлен управляемый
скрипт `INTERRUPT_SCRIPT`: включает `[Console]::TreatControlCAsInput`,
пишет `running` в файл наблюдения, в цикле читает клавиши через
`[Console]::ReadKey($true)` и выходит из цикла по Ctrl+C, после чего
пишет `interrupted`, читает следующую строку и пишет `after:<строка>`.
Тест `clip_03_local_ctrl_c_without_selection_interrupts_the_command`
ждёт `running`, убеждается, что выделения нет, вызывает
`run_chord(Ctrl+C)` и проверяет, что привязка копирования его не
поглотила, затем отправляет `^C` через `route_key` (как `State::key` для
сочетания, которое привязка пропускает), ждёт `interrupted`, проверяет, что в
буфер в памяти ничего не скопировано, и вводит `ok` + Enter — процесс
после прерывания получает следующую строку (`after:ok`).
Проверки: `cargo fmt --all --check`; clippy `tking-app --all-targets -D
warnings` (с `--features vm-tests` и без); `cargo test --workspace` (без
`TKING_SHELL_INTEGRATION`) — app 74 + 1 ignored; 5 прогонов
CLIP-01..03 подряд без падений и без `tking-clip*` в `%TEMP%`. Мутация:
`copy_passes` всегда `false` делает CLIP-03 красным (`Ctrl+C passes to
the program`); файл восстановлен.

### 2026-12-22 — полный прогон после CLIP-03

По просьбе пользователя прогнан полный набор. `cargo test --workspace`
(без `TKING_SHELL_INTEGRATION`) — 355 passed, 0 failed, 1 ignored
(app 74 + 1 ignored, core 161 и остальные наборы зелёные). VM-набор
`cargo test -p tking-app --features vm-tests --test vm` — 3 failed:
`clipboard_round_trips_unicode_text`, `reads_text_written_by_another_`
`process` и `reads_text_while_another_process_holds_the_clipboard_open`
не смогли открыть буфер (`OpenClipboard` → ERROR_ACCESS_DENIED, 5);
`GetClipboardOwner` → chrome.exe (pid 11552), `GetOpenClipboardWindow` →
0, 10 повторных попыток с интервалом 500 мс не помогли — известная
грабля этой машины, к изменениям отношения не имеет (CI на `dfcf9f8`
— success). Оконный `cargo test -p tking-app --lib -- --ignored
agent_tests::` с QA-профилем `%TEMP%\tking-agent-qa` (`APPDATA`,
`TKING_AGENT_DEBUG`, `TKING_AGENT_KEY_OPENAI=qa-dummy-key`) — 1 failed
на `app.rs:5629` `clipboard busy` (тот же буфер, фаза с реальным
агентом не дошла). На выделенной VM наборы не перезапускались.

### 2026-12-22 — повторный полный прогон (буфер освобождён)

После освобождения буфера (`OpenClipboard` ok, owner=0) наборы
перезапущены. `cargo test --workspace` — 355 passed, 0 failed, 1 ignored;
VM-набор `cargo test -p tking-app --features vm-tests --test vm` — 3 passed
(буфер перезаписан тестовым текстом); оконный `agent_tests` с QA-профилем
`%TEMP%\tking-agent-qa` — 1 passed (3.97 с). CI на `dfcf9f8` — success.

### 2026-12-22 — локальный CLIP-04 (регресс, п. 2)

В `crates/app/src/app/headless/clipboard.rs` добавлен управляемый
скрипт `PASTE_SCRIPT`: печатает `ready` и на каждую введённую строку
отвечает `got:<строка>`; общий `pane_screen` вынесен в `headless.rs` и
используется `screen` и тестом. Тест
`clip_04_local_paste_goes_once_to_the_focused_pane` запускает две
панели (Ctrl+Shift+O), дожидается `ready` в обеих, кладёт `привет мир`
в буфер в памяти, вызывает Ctrl+V, отправляет Enter и проверяет, что
выбранная панель показала ровно одну строку `got:привет мир`, а первая
панель `got:` не получила. Затем фокус переводится в первую панель
(Ctrl+Alt+Left), отправляется Enter и проверяется ровно `got:` без
текста — вставка не дошла до её ConPTY. Проверки: `cargo fmt --all
--check`; clippy `tking-app --all-targets -D warnings` (с
`--features vm-tests` и без); `cargo test --workspace` (без
`TKING_SHELL_INTEGRATION`) — 356 passed, 0 failed, 1 ignored (app 75 + 1
ignored); 5 прогонов CLIP-01..04 подряд без падений и без `tking-clip*`
в `%TEMP%`. Мутация: повторный `surface.session.paste` в
`paste_from_clipboard` делает CLIP-04 красным
(`got:привет мирпривет мир`); файл восстановлен.

### 2026-12-22 — локальный CLIP-05 (регресс, п. 2)

`MemoryClipboard` в `headless.rs` хранит `MemoryContent`:
`Empty`/`Text`/`Image`; `read_text` возвращает `None` для `Empty` и
`Image` (`write_image` — копия изображения без текста). В `State`
добавлено `#[cfg(test)] paste_dialogs`: `paste_from_clipboard` вызывает
`paste_dialog`/`confirm_paste`, которые в тестах пишут запрос в вектор, а
не открывают модальное окно (вне тестов — те же `dialog::message` и
`dialog::confirm_paste`). Тест
`clip_05_local_ctrl_v_without_text_pastes_nothing`: после `ready` жмёт
Ctrl+V с пустым буфером, затем с текстом `""`, затем с изображением;
после каждого Ctrl+V проверяет пустой `paste_dialogs` и вводит
контрольную строку (`ok`, `k`, `o`) — дочерний процесс отвечает ровно
`got:ok`, `got:k`, `got:o`, других строк `got:` нет. Проверки: `cargo
fmt --all --check`; clippy `tking-app --all-targets -D warnings` (с
`--features vm-tests` и без); `cargo test --workspace` (без
`TKING_SHELL_INTEGRATION`) — 357 passed, 0 failed, 1 ignored (app 76 + 1
ignored); 5 прогонов CLIP-01..05 подряд без падений и без `tking-clip*`
в `%TEMP%`. Мутация: вызов `paste_dialog` вместо раннего `return` при
отсутствии текста делает CLIP-05 красным (`no dialog: ["clipboard has
no text"]`); файл восстановлен.

### 2026-12-22 — локальный CLIP-06 (регресс, п. 2)

В `crates/app/src/app/headless/clipboard.rs` добавлен тест
`clip_06_local_double_and_triple_click_copy_the_word_and_line`:
после вывода `привет мир` двойной клик по `мир` через
`State::cursor_moved`/`mouse_left` выделяет слово, Ctrl+C кладёт в
буфер в памяти `мир`; клик по `привет` в той же строке сбрасывает
счётчик кликов, три клика выделяют строку, Ctrl+C кладёт `привет мир`.
Проверки: `cargo fmt --all --check`; clippy `tking-app --all-targets -D
warnings` (с `--features vm-tests` и без); `cargo test --workspace` (без
`TKING_SHELL_INTEGRATION`) — 358 passed, 0 failed, 1 ignored (app 77 + 1
ignored); 5 прогонов CLIP-01..06 подряд без падений и без `tking-clip*`
в `%TEMP%`. Мутация: замена `3 => select_line_at` на `select_word_at`
делает CLIP-06 красным (`left: Some("привет"), right: Some("привет
мир")`); файл восстановлен. Ревью: APPROVE (WATCH); тест ждёт строку
`привет мир` целиком, `docs/state.md` сокращён до 9902 байт. Замечание
ревью: `clipboard.rs` 329 строк — разбиение вынести отдельным пунктом.

### 2026-12-22 — локальный CLIP-07 (регресс, п. 2)

В `crates/app/src/app/headless/clipboard.rs` добавлен управляемый скрипт
`HISTORY_SCRIPT`: печатает 60 нумерованных строк `строка 01`..`строка 60`,
затем ждёт строку и пишет её в файл наблюдения. Тест
`clip_07_local_multiline_selection_survives_history_scroll`: дожидается
`строка 60`, проверяет, что `строка 01` ушла в историю, ставит указатель
в панель и крутит колесо вверх (`State::mouse_wheel`) до появления
`строка 01`; тянет выделение от начала `строка 05` до конца `строка 07`
через `cursor_moved`/`mouse_left`, крутит колесо обратно к `строка 60`,
проверяет, что выделение сохранилось, и Ctrl+C кладёт в буфер в памяти
ровно `строка 05\nстрока 06\nстрока 07`; контрольный ввод `ok` доходит до
дочернего процесса. Проверки: `cargo fmt --all --check`; clippy
`tking-app --all-targets -D warnings` (с `--features vm-tests` и без);
`cargo test --workspace` (без `TKING_SHELL_INTEGRATION`) — 359 passed, 0
failed, 1 ignored (app 78 + 1 ignored); 5 прогонов CLIP-01..07 подряд без
падений и без `tking-clip*` в `%TEMP%`. Мутация: `freeze_selection` берёт
только первую строку выделения — CLIP-07 красный (`left: Some("строка
05")`, `right: Some("строка 05\nстрока 06\nстрока 07")`); файл
восстановлен.

### 2026-12-22 — локальный CLIP-08 (регресс, п. 2)

В `crates/app/src/app/headless/clipboard.rs` добавлен управляемый скрипт
`BRACKETED_PASTE_SCRIPT`: через `SetConsoleMode` переводит ввод в
сырой режим с `ENABLE_VIRTUAL_TERMINAL_INPUT`, включает bracketed paste
(`ESC[?2004h`), печатает `ready`, затем читает символы до маркера
`ESC[201~` и пишет принятый текст в файл наблюдения. Тест
`clip_08_local_multiline_paste_is_bracketed`: дожидается `ready`, кладёт
в буфер в памяти `первая строка\nвторая строка\nтретья строка`, нажимает
Ctrl+V, проверяет отсутствие диалогов и что дочерний процесс получил
ровно `ESC[200~` + текст + `ESC[201~` (буфер не изменился). Проверки:
`cargo fmt --all --check`; clippy `tking-app --all-targets -D warnings`
(с `--features vm-tests` и без); `cargo test --workspace` (без
`TKING_SHELL_INTEGRATION`) — 360 passed, 0 failed, 1 ignored (app 79 + 1
ignored); 5 прогонов CLIP-01..08 подряд без падений и без `tking-clip*`
в `%TEMP%`. Мутация: в `paste_from_clipboard` обход `session.paste` и
прямая запись текста в pty — CLIP-08 падает по таймауту (дочерний
процесс не видит закрывающего маркера); файл восстановлен.

### 2026-12-25 — локальный TAB-02 (регресс, п. 4)

В `crates/app/src/app/headless.rs` вынесены общие хелперы фикстуры:
`Child` (управляемый PowerShell-процесс в реальном ConPTY), `pane_has_line`,
`READY_ECHO_SCRIPT`; `clipboard.rs` их переиспользует. Новый модуль
`crates/app/src/app/headless/tabs.rs`: скрипт `TAB_SCRIPT` пишет рядом с
файлом наблюдения `pid-<PID>`, печатает `ready` и эхом отвечает
`got:<line>`. Тест
`tab_02_local_close_tab_with_live_process_cancel_keeps_and_confirm_ends_it`:
две вкладки с живыми процессами; `confirm_close_answer = Some(false)` +
`close_tab(1)` — вкладка, поверхность и процесс живы, ввод `ok` доходит
до её ребёнка; `Some(true)` + `close_tab(1)` — вкладка закрыта, фокус на
первой, `reaper.drain()` и `OpenProcess`/`GetExitCodeProcess` подтверждают
смерть её процесса при живом первом, ввод первой работает. Проверки:
`cargo fmt --all --check`; clippy `tking-app --all-targets -D warnings` (с
`--features vm-tests` и без); `cargo test --workspace` (без
`TKING_SHELL_INTEGRATION`) — 362 passed, 0 failed, 1 ignored (app 81 + 1
ignored); 5 прогонов `app::headless::` подряд (9 тестов: CLIP-01..08 +
TAB-02) без падений. Мутация: `confirm_close_live` всегда возвращает
`true` — TAB-02 красный (`cancel keeps the tab`, left 1 right 2); файл
восстановлен.

### 2026-12-25 — локальный PANE-01 (регресс, п. 4)

Новый модуль `crates/app/src/app/headless/panes.rs` (`mod panes;` в
`headless.rs`). Тест
`pane_01_local_splits_right_and_down_take_input_by_mouse_and_keyboard`:
`Ctrl+Shift+O` делит окно вправо, `Ctrl+Shift+E` — вниз; проверяются
геометрия `pane_rects` (левая панель во всю высоту, правая — в две
строки) и что фокус после каждого split получает новая панель.
`Ctrl+Alt+Up`/`Ctrl+Alt+Left` переводят фокус на правую и левую панели,
клик мышью (`cursor_moved` + `mouse_left`) — на нижнюю правую, верхнюю
правую и левую; после каждого перехода `type_text` шлёт `k\r`/`o\r`/
`ok\r` и точный набор `got:`-строк подтверждает, что ввод дошёл только
в выбранную панель (три живых ConPTY-ребёнка). Проверки:
`cargo fmt --all -- --check`; clippy `tking-app --all-targets -D warnings`
(с `--features vm-tests` и без); `cargo test --workspace` (без
`TKING_SHELL_INTEGRATION`) — 363 passed, 0 failed, 1 ignored (app 82 + 1
ignored); 5 прогонов `app::headless::` подряд (10 тестов: CLIP-01..08 +
TAB-02 + PANE-01) без падений. Мутация: фокус по мыши в `mouse_left`
отключён (`false && focus_pane`) — PANE-01 красный (`left: PaneId(1)`,
`right: PaneId(3)` на клике по нижней правой панели); файл восстановлен.

### 2026-12-25 — оконный CLIP-01 (регресс, п. 3)

Работа сделана 2026-12-22/23, дописана и закоммичена 2026-12-25.
`crates/app/tests/vm.rs`: тест
`clip_01_window_drag_and_ctrl_c_copies_the_unicode_word` запускает
собранный `tking-gui` (`CARGO_BIN_EXE_tking-gui`) с временным профилем,
`--config-file`, `shell-integration = false`, `window-save-state = never`
и изолированным именем экземпляра; находит окно по pid, ждёт стабильную
клиентскую область и кадр (`PrintWindow(PW_RENDERFULLCONTENT)`: слово
`привет` в ячейках 0..5 первой строки), забирает фокус и `SendInput`
тащит мышь по клеткам (0,0)→(5,0), нажимает Ctrl+C и ждёт в системном
буфере `привет`; затем кликом по пустой клетке снимает выделение,
тащит (7,0)→(9,0) и получает `мир`; вводит `ok`+Enter и проверяет файл
наблюдения дочернего PowerShell; закрывает окно `WM_CLOSE` и ждёт
успешный выход. Ожидания детерминированные: перед нажатием тест ждёт,
что приложение обработало `CursorMoved` (курсор окна в `GetCursorInfo`),
перед отпусканием — что кадр показывает подсветку выделения; позиция
курсора проверяется с повтором (промах 1–2 px лечится повтором).
`lock()` в `vm.rs` запоминает прежний текст буфера хоста и возвращает
его после каждого теста набора (если текст там был); `DesktopGuard`
возвращает курсор и фокус.
`crates/app/src/instance.rs`: `TKING_INSTANCE_NAME` (пустое значение —
как без переменной) переносит имена мьютекса и канала, чтобы окно теста
не сталкивалось с запущенным tking; юнит-тест
`instance_names_follow_the_override`. `crates/app/Cargo.toml`: фичи
`Win32_Storage_Xps` (`PrintWindow`) и `Win32_UI_HiDpi`
(`GetDpiForWindow`). Проверки: `cargo fmt --all -- --check`; clippy
`tking-app --all-targets -D warnings` (с `--features vm-tests` и без);
`cargo test --workspace` (без `TKING_SHELL_INTEGRATION`) — 363 passed,
0 failed, 1 ignored (app 82 + 1 ignored); VM-набор `cargo test -p
tking-app --features vm-tests --test vm` — 10/10 прогонов подряд по
4 passed на локальном рабочем столе при 100% масштабе (96 DPI);
выделенной VM нет (`tool.devices` показал только `local`), на ней набор
ещё не прогонялся, масштаб ≠ 100% не проверялся. Мутация:
отключено копирование по Ctrl+C — тест упал на ожидании буфера
(`host-sentinel-12345` вместо `привет`); файл восстановлен.

### 2026-12-25 — локальный PANE-06 (регресс, п. 4)

В `crates/app/src/app/headless.rs` общий хелпер `process_alive` вынесен
из `tabs.rs`, `Child::start_with_files` пишет дополнительные скрипты
фикстуры рядом с `child.ps1`. Тест PANE-06 живёт в
`crates/app/src/app/headless/pane06.rs` (вынесен из `panes.rs` по
замечанию ревью, чтобы `panes.rs` остался в бюджете 250 строк):
скрипт `PANE_06_SCRIPT` запускает через `Start-Process -NoNewWindow`
привязанного к консоли внука (`SLOW_CHILD_SCRIPT`), пути в
`-ArgumentList` в кавычках (работает и при пробелах в `%TEMP%`): тот
ставит `SetConsoleCtrlHandler` и на `CTRL_CLOSE_EVENT` пишет
`closing-<PID>`, держит закрытие до файла `release` (не дольше 4 с) и
сообщает готовность `grand-ready-<PID>`; родитель пишет
`grand-<PID>.pid` и эхом отвечает `got:<line>`. Тест
`pane_06_local_close_pane_with_slow_child_keeps_ui_and_cleans_up`:
две панели (split вправо, медленная в фокусе), `confirm_close_answer =
Some(true)` + `close_focused_surface()` закрывает её за 568 µs (порог
500 ms), поверхность удалена, фокус вернулся на первую панель; фоновая
очистка доходит до внука (`closing-<PID>`, прямой ребёнок умирает —
ждём опросом, внук жив); ввод `ok` в оставшуюся панель доходит
(`got:ok`), пока внук ещё закрывается (замер: `closing` на 51 ms,
`got:ok` на 67 ms, внук выходит на 130 ms после `release`); после
`release` внук завершается, `reaper.drain()` и `process_alive`
подтверждают конец очистки при живом ребёнке оставшейся панели, ввод
`k` в неё продолжает работать. Проверки: `cargo fmt --all -- --check`;
clippy `tking-app --all-targets -D warnings` (с `--features vm-tests` и
без); `cargo test --workspace` (без `TKING_SHELL_INTEGRATION`) — 364
passed, 0 failed, 1 ignored (app 83 + 1 ignored); 5 прогонов
`app::headless::` подряд (11 тестов: CLIP-01..08 + TAB-02 + PANE-01 +
PANE-06) без падений; прогон с `%TEMP%` с пробелом зелёный. Мутация:
`close_surface_handle` не отдаёт pty reaper'у и теряет `surface`
(`std::mem::forget`) — PANE-06 красный (`slow child asked to close:
timed out`); файл восстановлен. Вариант «только `kill()` без
закрытия ConPTY» тест не валит: закрытие писателя `Session` (входной
трубы ConPTY) само шлёт `CTRL_CLOSE` привязанным процессам (проверено
зондом: `closing` через 100 ms после drop писателя при живом pty). На
Windows 11 24H2+ (build 26100+) `ClosePseudoConsole` возвращается сразу
(документация Microsoft), поэтому блокирующий teardown здесь не
воспроизвести: ожидание конца очистки идёт по смерти процесса, а
порог 500 ms на закрытие страхует сборки до 24H2. Ревью: APPROVE
(WATCH); замечания MEDIUM про неэкранированные пути и LOW про
тавтологичные проверки исправлены до коммита.

### 2026-12-27 — порядок в документации и планах

Подтянуты 25 коммитов `origin/main` (fast-forward с `2f94f98` до `84cf158`):
релизы 0.14.1/0.14.2, VM-набор, локальные CLIP/TAB/PANE-тесты и план
`integration-regression.md`. Планы `agent-capabilities.md`, `agent-0.2.md`
и `agent-next.md` перенесены в `boeing240/tking-agent/docs/plans` (владелец
планов — репозиторий агента; статусы закрыты: 0.2–0.3 и 0.4.0–0.7.0).
В tking добавлен индекс `docs/plans/README.md`, статусы `done`/`superseded`
в планах m5–m15 и `ghostty-parity.md`; в ROADMAP добавлен M20
(стабилизация 0.14.x, in progress); README `Status` обновлён с M0–M15 на
M0–M19 и текущую стабилизацию; в `state.md` — ссылка на индекс, убрана
ссылка на несуществующий `state.md` tking-agent, размер 9902 байта.
Ссылки на планы в записях `history.md` до этой даты указывают на прежнее
место файлов.

### 2026-12-27 — единый стандарт документации

Структура разъехалась: ADR-заголовки имели 4 формата (`# ADR NNNN:`,
`# ADR-NNNN:`, `# NNNN —`, `# ADR NNNN —`) и 4 варианта записи статуса и
даты; планы — `Date: … Status: …`, `Status: …` без даты или статус только
в тексте; у tking-agent не было скелета `docs/`. Приведено к стандарту:
ADR — `# ADR NNNN — Title` и `Status: accepted, YYYY-MM-DD.` (все 28);
планы — `Status: active|done|superseded, YYYY-MM-DD.` (15 в tking, 7 в
tking-agent); в tking-agent добавлены `AGENTS.md`, `docs/state.md`,
`docs/ROADMAP.md`, `docs/architecture.md`, `docs/history.md`,
`docs/decisions/README.md`, `docs/plans/README.md`; правило шапок внесено
в `AGENTS.md` обоих репозиториев.

### 2026-12-27 — аудит стабилизации M20

`Workspace::new` начинает счёт панелей с 1 для каждого окна; `App::user_event`
ищет окно по одному `PaneId`. Назначен WIN-09; оконное проявление в аудите
не воспроизводилось. Вывод живой оболочки в agent mode отбрасывается
в `State::user_event` (EXT-06). Риски задержки при потоке PTY и ожидания
`Reaper::drain()` при выходе требуют замеров (PANE-07/TAB-04).
Архив и установщик 0.14.2 ранее скачаны и сверены по хешам; чистый
установочный прогон не подтверждён. В [плане M20](plans/integration-regression.md)
зафиксированы WIN-01/WIN-08 на чистой VM и проверка тех же артефактов,
которые пойдут пользователям. Аудит по коду и журналу, без новых прогонов.

### 2026-12-27 — WIN-09: изоляция событий main и quick terminal

Падающий локальный тест на двух `PaneId(1)` показал, что основное окно
получало и `got:ok`, и EOF из quick (фактически `(true, true)` вместо
`(false, false)`). В `crates/app/src/app.rs` вывод/EOF PTY и запрос/кадр/
закрытие bridge теперь несут пару ID экземпляра окна + `PaneId`. Если
экземпляра больше нет, события отбрасываются без поиска соседней панели.
Оба пути запуска bridge используют одни callback'и. Проверка с настоящим
именованным каналом прошла: `hello`, `agent.frame` и закрытие затронули
только своего владельца. Тест EOF явно закрывает ConPTY после маркера:
на 22631 простой выход дочернего процесса не дал EOF за 20 секунд.
Изменение не меняет момент, когда ConPTY выдаёт EOF.

Windows 11 Pro 22631, локальный рабочий стол, разовая проверка
`tking-gui` с временным профилем: `Ctrl+Alt+F9` открыл quick; маркеры
`mainmarker` и `mainwhilequick` от PID 2772 видны только в main,
`quickmarker` от PID 3800 — только в quick. После выхода дочерней
оболочки quick основное окно показало `mainafterquit` от того же PID
2772; приложение штатно закрылось. Снимки под `%TEMP%`:
`tking-win09-main-1716.bmp`, `tking-win09-quick-1716.bmp` и
`tking-win09-main-after-quit-1716.bmp`. Разовый зонд удалён, буфер не тронут.
`cargo test --workspace` без `TKING_SHELL_INTEGRATION`: 366 passed,
0 failed, 1 ignored; два регресса WIN-09 зелёные. Прошли
`cargo fmt --all -- --check`, `cargo build -p tking-app --bin tking-gui`
и clippy для `tking-app --all-targets --features vm-tests -- -D warnings`.
Чистая VM и релизные артефакты не проверялись: доступен только `local`,
а локальный `Get-VM` вернул отказ в доступе.

### 2026-12-27 — EXT-06: вывод живой оболочки в режиме агента

До фикса `cargo test -p tking-app --lib ext_06_local` получил
`background shell marker` из ConPTY, но не нашёл его после выхода из
agent mode: `background shell output was lost`. По
[ADR 0029](decisions/0029-live-shell-behind-agent.md) кадры агента идут
в отдельный VT; исходный VT непрерывно принимает вывод и отвечает PTY.
Локальные тесты проверили синхронный resize обоих VT, отсутствие
фонового маркера на экране агента, сохранение вывода и PID исходной
оболочки, а также изоляцию ответов PTY от запросов в кадрах агента.

Разовая проверка `tking-gui` на Windows 11 Pro 22631, временный профиль,
тестовый агент без сети: `Ctrl+Shift+A`, реальный `hello` и `agent.frame`
по bridge, затем вывод оболочки по сигналу, `agent.exit` и ввод `ok`.
В кадре агента только `AGENT-ONLY-FRAME`; после возвращения видны
`BACKGROUND-SHELL-MARKER` и `GOT:ok (11380)` от исходного PowerShell.
Снимки `%TEMP%\tking-ext06-agent-14516.bmp` и
`%TEMP%\tking-ext06-shell-14516.bmp`. Разовая проба и тестовый агент
удалены из рабочего дерева; буфер не тронут. Workspace без
`TKING_SHELL_INTEGRATION`: 368 passed, 0 failed, 1 ignored.
Формат и clippy с `vm-tests` прошли. Полный VM-набор и оконный
`agent_tests` с настоящим агентом не запускались.

### 2026-12-27 — PANE-07/TAB-04: локальный замер

База приложения `1e56482` (0.14.2), Windows 11 Pro 22631.6199,
Xeon E5-1650 0 @ 3.20 GHz, Rust 1.100.1, тестовая сборка без оптимизации,
Windows PowerShell 5.1 без профиля и реальный ConPTY. В отдельном прогоне
с внешним дедлайном 180 с:

```text
cargo test -p tking-app --lib pane_07_tab_04_local_measurement -- --ignored --nocapture
```

Фикстура ([`pane07.rs`](../crates/app/src/app/headless/pane07.rs))
создаёт две панели. Сначала 3 с без потока, затем 17 с первая панель
без пауз печатает блоки по 64 ASCII-строки. Каждые 250 мс во вторую панель
уходит уникальная строка, окно-заглушка меняет размер между 800×400 и
900×400, вызывается сборка сцены. Замеры от запланированного момента
пробы, в мс; в каждой ячейке `p50 / p95 / max`:

| Проба | Первый прогон | Повтор |
| --- | ---: | ---: |
| Ввод → эхо в нужном VT, без потока (12 проб) | 19,8 / 55,3 / 55,3 | 21,1 / 50,6 / 50,6 |
| Изменение размера → сцена, без потока (12 проб) | 14,8 / 55,0 / 55,0 | 16,0 / 50,3 / 50,3 |
| Ввод → эхо в нужном VT, под потоком (68 проб) | 10,7 / 11,1 / 133,9 | 10,6 / 11,1 / 139,7 |
| Изменение размера → сцена, под потоком (68 проб) | 10,1 / 10,4 / 133,3 | 10,0 / 10,5 / 139,2 |

- Обработано 33 530 235 / 33 567 510 байт PTY и 891 009 / 892 181
  событий соответственно. В повторе вывод пришёл во всех 68 интервалах
  нагрузки, до 13 283 обработанных событий за 250 мс. Это пропускная
  способность, не длина очереди. Во всех пробах обоих прогонов пришло
  эхо до 250 мс; источник пиков около 134–140 мс не установлен.
- Память процесса теста — внешний опрос раз в секунду, без ConPTY и GPU.
  Рабочий набор от конца холостой фазы до максимального замера вырос
  с 34,3 до 35,3 МиБ; private bytes — с 30,3 до 31,5 МиБ. Во второй
  половине нагрузки память оставалась примерно на том же уровне.
- TAB-04: отказ в подтверждении отклоняет закрытие; после согласия
  тест вызывает штатный `State::shutdown`. Он занял 14,0 / 11,1 мс,
  оба PID PowerShell на выходе уже завершились. Модальное окно, время
  завершения самого `tking-gui` и зависший процесс не проверялись.

Базовый локальный сценарий не дал оснований менять очередь или очистку.
Он обходит расписание событий winit/Win32 и плавность показа кадров D3D:
ни отсутствие зависания в окне, ни безопасное завершение произвольного
дерева процессов из этих цифр не следуют. Оконная проверка остаётся в
приёмке на чистой Windows VM; для этапов сборки, отрисовки и показа
можно включить штатный `TKING_TRACE`. Полный VM-набор и оконный
`agent_tests` не запускались. Обычный workspace: 368 passed, 0 failed,
2 ignored (включая замер); `cargo fmt --all -- --check` и clippy
приложения с `vm-tests` прошли.

### 2026-12-27 — CLIP-04 и CLIP-08: кодировка ввода на Windows CI

Шаг `Test` в прогонах 52102263503 (`1e56482`), 52099114686 (`57c5d33`)
и 52095426186 (`1df0e66`) падал на одних и тех же тестах. В CLIP-04
на экране была верная строка ConPTY `привет мир`, но PowerShell отвечал
`got:?????? ???`; CLIP-08 ждал точного содержимого файла до тайм-аута.

Принудительная CP437 в обеих фикстурах воспроизвела оба падения
локально. Проба принятой строки CLIP-08 показала обе границы
`ESC[200~`/`ESC[201~` и сохранённые переводы строк, но кириллицу PowerShell
прочитал как `?`. Явный Unicode-ввод до первого чтения устранил оба
падения даже при исходной CP437 (`clip_0`: 8/8). Сценарии, ожидаемые
строки и путь вставки приложения не менялись.

### 2026-12-27 — WIN-01: локальная оконная проверка `main`

`git ls-remote origin refs/heads/main` и `HEAD` совпали на
`64261c51b0633702440921087fdf147fbb19405b`. Локально, без тега, подписи
и публикации, `cargo xtask package` и `cargo xtask setup` собрали:

- `tking-0.14.2-x86_64-pc-windows-gnu.zip`, SHA-256
  `1ebe8fcff2c52b00c8e2b9dd7dd22735f95412b08da7d215bfd9a123d852db2c`;
- `tking-setup-0.14.2.exe`, SHA-256
  `cee8a7662c3b17de1c9d2f7b83b585cdb4054d8568532ea3a965b97dc4cf8028`.

Windows 11 Pro 22631, ZIP распакован во временный каталог, профиль
и имя экземпляра изолированы. CLI печатает `tking 0.14.2`; GUI показывает
одно окно терминала (ещё один HWND — служебный `Winit Thread Event Target`
размером 6×6 без заголовка). Команда PowerShell `21*37` дала `777`,
приглашение вернулось. Повтор с `confirm-close-surface = false`
закрылся с кодом 0. Снимок:
`%TEMP%\tking-main-64261c5-8988\main-window.png`.

Установщик не запускался: даже `--dir` меняет общие запись удаления и
пользовательский `PATH`, где уже установлен 0.12.0. WIN-08 и полный
прогон на чистой VM остаются открытыми.

### 2026-12-27 — полный локальный тестовый прогон `main`

Коммит `64261c5`, Windows 11 Pro 22631, масштаб 100%, без
`TKING_SHELL_INTEGRATION`. Прогоны шли последовательно; исходники не
менялись.

- `cargo test --workspace` — 368 passed, 0 failed, 2 ignored
  (`pane07` и `agent_tests`); 28 test-бинарников и doc-tests.
- `cargo test -p tking-app --lib pane_07_tab_04_local_measurement --
  --ignored --nocapture` — 1 passed, 0 failed, 23,19 с.
- `cargo test -p tking-app --lib -- --ignored agent_tests::` — 1 passed,
  0 failed, 2,36 с. Использован временный профиль с собранным из
  `tking-agent` 0.11.1 и фиктивным `TKING_AGENT_KEY_OPENAI`; первый
  запуск упал из-за опечатки `TKNG_*` в окружении тестового скрипта,
  после исправления прошёл.
- `cargo test -p tking-app --features vm-tests --test vm` — 4 passed,
  0 failed, 2,81 с: три теста системного буфера и оконный CLIP-01.
  Формат буфера и foreground-окно после прогона совпали с исходными,
  процессов tking/agent не осталось.

Итого 374 теста прошли, падений нет. Чистая VM, установка пакета
(WIN-08) и необязательный feature `static` не проверялись.

### 2026-12-27 — WIN-01/WIN-08: ручная приёмка сборки `main` на чистой VM

Пользователь подтвердил ручную проверку сборки из `main` (`64261c5`),
не опубликованного релиза 0.14.2: GUI из ZIP открылся, установка двойным
кликом дала одно рабочее окно с оболочкой, `tking` доступен из нового
процесса через пользовательский `PATH`. Хеши скачанных файлов и версия
Windows на VM отдельно не зафиксированы. Остальные оконные сценарии
приёмки и соответствие файлов будущей публикации не подтверждены.


### 2026-12-27 — M20 закрыт: приёмка на `main` и черновик релиза

Коммит `2dea1ca` (`origin/main`; `64261c5..2dea1ca` меняет только
`AGENTS.md` и `docs/`), Windows 11 Pro 22631, масштаб 100%, без
`TKING_SHELL_INTEGRATION`; прогоны последовательно, исходники не менялись.

- `cargo test --workspace` — 368 passed, 0 failed, 2 ignored
  (`pane07` и `agent_tests`).
- `cargo test -p tking-app --features vm-tests --test vm` — 4 passed,
  0 failed, 2,68 с (системный буфер и оконный CLIP-01).
- `cargo test -p tking-app --lib -- --ignored agent_tests::` — 1 passed,
  0 failed, 2,36 с. QA-профиль `%TEMP%\tking-agent-qa`: установленный
  `agent.exe` обновлён с 0.10.0 до собранного из `tking-agent` 0.11.1
  (`b92d59a`), `APPDATA` на профиль, `TKING_AGENT_DEBUG`,
  `TKING_AGENT_KEY_OPENAI=qa-dummy-key`.

`release.yml` теперь разделяет сборку и публикацию ([ADR 0030](decisions/0030-release-draft-publication.md)):
tag push или ручной запуск собирает ассеты и оставляет **черновик** релиза,
`workflow_dispatch` с `publish` проверяет наличие ZIP, установщика и
`SHA256SUMS` в черновике и публикует его без пересборки. Хеши кандидата
из `dist` (сборка `64261c5`) совпали с записанными: ZIP
`1ebe8fcff2c52b00c8e2b9dd7dd22735f95412b08da7d215bfd9a123d852db2c`,
установщик `cee8a7662c3b17de1c9d2f7b83b585cdb4054d8568532ea3a965b97dc4cf8028`.
Путь черновика в Actions не исполнялся: версия 0.14.2 уже опубликована,
новый запуск требует версии 0.14.3. Чистая VM подтвердила только
WIN-01/WIN-08 (ручная проверка пользователя, `64261c5`); остальная
оконная приёмка (изоляция окон, ввод, буфер, закрытие, возврат из agent
mode) выполнена локально на этой машине. Rust-код не менялся: `fmt` и
clippy не запускались. CI `52117251082` на `c7549db` — success.

### 2026-12-27 — релиз tking 0.14.3

Коммит `3dd646d35c3ddd930ebbf7c30e54e671ffda0c42` (`chore: release 0.14.3`),
`Cargo.toml`/`Cargo.lock` 0.14.3; с 0.14.2 вошли фиксы EXT-06 (вывод живой
оболочки в agent mode) и WIN-09 (изоляция событий main/quick terminal),
тесты и документы M20, черновик релиза (ADR 0030). Каталог без изменений
(agent 0.11.1, min_tking 0.14.0).

Windows 11 Pro 22631, масштаб 100%, без `TKING_SHELL_INTEGRATION`, прогоны
последовательно на `3dd646d`:

- `cargo test --workspace` — 368 passed, 0 failed, 2 ignored (`pane07`,
  `agent_tests`).
- `cargo test -p tking-app --features vm-tests --test vm` — 4 passed,
  0 failed, 2,64 с.
- `cargo test -p tking-app --lib -- --ignored agent_tests::` — 1 passed,
  0 failed, 2,41 с (QA-профиль `%TEMP%\tking-agent-qa\appdata`, agent
  0.11.1, `TKING_AGENT_DEBUG`, `TKING_AGENT_KEY_OPENAI=qa-dummy-key`).

CI `52118176411` на `3dd646d` — success. Путь черновика в Actions исполнен:
`release.yml` через `workflow_dispatch` на `main` (run `52118181294`,
`publish=false`) — success, создан черновик `v0.14.3` (target `3dd646d`);
`workflow_dispatch` с `publish=true` (run `52119064430`) — success,
опубликован 2026-12-27T13:57:46Z без пересборки. Ассеты (черновик и
публикация совпадают):

- `tking-0.14.3-x86_64-pc-windows-gnu.zip` (2963984 байт, sha256
  `dd9a810652125e4f0824a5ce3ebe59e818d3f4d54f24bbd204ca229c68c3dc51`);
- `tking-setup-0.14.3.exe` (7422976 байт, sha256
  `781c0a9c7a7dfc88bd2598c9f7e5c5f42bd91e8a8b9a2046b38fdb6501d21f3d`);
- `SHA256SUMS`.

Чистую VM для ассетов 0.14.3 не прогоняли: пользователь выбрал «Публикуй
сразу» (решение 2026-12-27); ранее на чистой VM подтверждены WIN-01/WIN-08
для сборки `64261c5`.

### 2026-12-27 — матрица интеграционного регресса закрыта полностью

По решению пользователя все 56 сценариев
[матрицы](plans/integration-regression.md) получили статус «закрыт»,
включая сценарии без отдельного прогона. Выделенные автоматические
регрессы: CLIP-01..08, TAB-02, PANE-01, PANE-06, WIN-09, EXT-06 и замер
PANE-07/TAB-04; остальные покрыты существующим набором
`cargo test --workspace` и локальной/ручной приёмкой либо закрыты без
отдельного прогона. Открытых пунктов плана не осталось.

### 2026-12-27 — фикс 1/3: окно не сжимается при перетаскивании

План [bugfix-0.14.4](plans/bugfix-0.14.4.md), пункт 1. Причина: winit
0.30.13 после `WM_NCLBUTTONDOWN/HTCAPTION` постит фиктивный
`WM_MOUSEMOVE(0,0)`, который приходит как `CursorMoved(0,0)`; следующий
press без движения мыши попадал в `resize_direction((0,0)) == NorthWest`
вместо `drag_window`. Фикс: `State::ignore_origin_cursor` гасит ровно одно
следующее `CursorMoved(0,0)` после `drag_window` (`crates/app/src/app.rs`).
Регресс: `win_10_header_drag_ignores_the_dummy_origin_cursor_move`
(`headless/win_drag.rs`); `TestWindow` пишет вызовы `drag_window`/
`drag_resize_window`. `cargo test --workspace` — 369 passed, 0 failed,
2 ignored; `cargo fmt --all --check` и `cargo clippy --workspace
--all-targets -- -D warnings` зелёные. Оконную приёмку вживую не делали.

### 2026-12-27 — фикс 2/3: агент занимает весь экран

План [bugfix-0.14.4](plans/bugfix-0.14.4.md), пункт 2. Причины: (1)
`agent_manifest()` в tking давал bridge agent-mode только `workspace`, а
`context.pane` требует `terminal.read` — `BridgeFrontend::new` получал
отказ и откатывался к 80×24; (2) `BridgeFrontend` не записывал
`cols/rows` из `agent.input {kind:"resize"}`, поэтому `size()` и
`Tui::resize()` оставались на старом размере. Фикс: `agent_manifest()`
получает права установленного манифеста (`terminal.read`,
`terminal.input`, `workspace`, `dialogs`, `notify`, `app.rs`);
`BridgeFrontend::apply` обновляет `cols/rows` из `Input::Resize` до
очереди (`tking-agent/src/frontend.rs`). Тесты:
`agent_bridge_context_pane_reports_the_pane_size` (`headless/agent_bridge.rs`:
окно 1400×900, hello содержит `terminal.read`, `context.pane` отдаёт
размер VT панели > 80×24) и `the_frontend_reads_keys_paste_and_resize_from_the_inbox`
(`size() == (120, 40)` после resize). Проверки: `cargo test --workspace`
— tking 89 lib + остальные наборы (2 ignored), tking-agent 325 passed;
`cargo fmt --all --check` и `cargo clippy --workspace --all-targets --
-D warnings` зелёные в обоих репозиториях. Оконную приёмку вживую не делали.
Правка tking-agent выходит в 0.11.2 (отдельный шаг релиза).

### 2026-12-27 — фикс 3/3: скролл чата в агенте

План [bugfix-0.14.4](plans/bugfix-0.14.4.md), пункт 3. Причина:
`enter_agent_mode` заливал в VT агента `ESC[?1049h` (альтернативный
экран); у alt-screen нет scrollback, а прокрутка области `DECSTBM` с
`top = 0` у libghostty-vt идёт веткой `deleteLines` — ушедшие вверх
строки транскрипта терялись, `session.scroll` нечего было листать.
Фикс: `ENTER_ALT_SCREEN` и `feed` убраны (`crates/app/src/app.rs`); VT
агента — обычный экран, шелл живёт в отдельном `hidden_shell` (ADR
0029). Регресс: `agent_mode_transcript_keeps_scrollback`
(`headless/agent_bridge.rs`) — кадр с областью прокрутки и числом строк
больше высоты панели даёт непустой scrollback, `scroll_focused(-3)`
двигает viewport к `transcript 00`; с временно возвращённым `?1049h`
тест падает (`Scrollbar { total: 18, offset: 0, len: 18 }`).
`cargo test --workspace` — 371 passed, 0 failed, 2 ignored (tking-app
lib 90); `cargo clippy --workspace --all-targets -- -D warnings` и
`cargo fmt --all --check` зелёные. Оконную приёмку вживую не делали.

### 2026-12-27 — релиз tking 0.14.4

Коммит `a6da3dbc558110fc906d26e5d60a19d381c6cb24` (`chore: release 0.14.4`),
`Cargo.toml`/`Cargo.lock` 0.14.4; `extensions/index.json` переведён на
agent 0.11.2 (`agent-0.11.2.zip`, sha256
`2f4941e085574ea3dfa8d57bed09cc42d15b29211ad3e71cc6ad885f15515c22`).
С 0.14.3 вошли три фикса: окно не сжимается при перетаскивании шапки
(WIN-10), агент занимает всю панель и перерисовывается при resize
(agent 0.11.2), скролл чата в agent-mode сохраняет scrollback. План
[bugfix-0.14.4](plans/bugfix-0.14.4.md) закрыт.

Windows 11 Pro 22631, масштаб 100%, без `TKING_SHELL_INTEGRATION`, прогоны
последовательно на `a6da3db`:

- `cargo fmt --all --check` — зелёный.
- `cargo clippy --workspace --all-targets -- -D warnings` и то же с
  `-p tking-app --features vm-tests` — зелёные.
- `cargo test --workspace` — 371 passed, 0 failed, 2 ignored (`pane07`,
  `agent_tests`).
- `cargo test -p tking-app --features vm-tests --test vm` — 4 passed,
  0 failed, 3,14 с.
- `cargo test -p tking-app --lib -- --ignored agent_tests::` — 1 passed,
  0 failed, 2,81 с (QA-профиль `%TEMP%\tking-agent-qa\appdata`, agent
  0.11.2, `TKING_AGENT_DEBUG`, `TKING_AGENT_KEY_OPENAI=qa-dummy-key`).

CI: `release.yml` run `52135916048` (`workflow_dispatch`, `publish=false`)
на `a6da3db` — success, создан черновик `v0.14.4`; ассеты черновика
скачаны и сверены с `SHA256SUMS` (оба OK); `workflow_dispatch` с
`publish=true` (run `52136623709`) — success, релиз опубликован
2026-12-27T16:20:00Z без пересборки; тег `v0.14.4` указывает на `a6da3db`.
Ассеты:

- `tking-0.14.4-x86_64-pc-windows-gnu.zip` (2963796 байт, sha256
  `2c5108bc9ab9e59abd369d22a8ee04c5788fa76cfd852262203ebd751de7fead`);
- `tking-setup-0.14.4.exe` (7423488 байт, sha256
  `01f1cc202b1ea6fb49b9b118e85a140a532e88b65629b0556397b9b92812ac68`);
- `SHA256SUMS`.

Чистую VM для ассетов 0.14.4 не прогоняли; проверены SHA-256 черновика.

### 2026-12-27 — серое пятно старого размера после увеличения окна

План [bugfix-0.14.5](plans/bugfix-0.14.5.md), ADR 0031. Симптом: окно
420×300, увеличенное до 1000×700, оставляет внутри прямоугольник старого
размера (43,43,58 против 29,29,44 при `background-opacity = 0.94`).
Причина: GDI redirection surface окна (без `WS_EX_NOREDIRECTIONBITMAP`)
никто не рисует, она белая; при увеличении Windows копирует её старое
содержимое в новую поверхность — `PrintWindow(hwnd, hdc, 0)` показывает
белый прямоугольник на месте старого окна, при `background-opacity = 0.0`
виден (255,255,255). Ни повторный `DwmEnableBlurBehindWindow` (пустой
регион, 5000×5000, acrylic-accent через `SetWindowCompositionAttribute`),
ни `background-blur = false` пятно не убирали.

Фикс: `with_no_redirection_bitmap(true)` в атрибутах окна
(`crates/app/src/app.rs`); `titlebar::set_blur` вместо
`DwmEnableBlurBehindWindow` (с новым стилем он делает окно непрозрачным —
фон окрашивается в цвет caption) ставит системный backdrop
`DWMWA_SYSTEMBACKDROP_TYPE = DWMSBT_TRANSIENTWINDOW` / `DWMSBT_NONE`, вызов
на resize убран (`titlebar.rs`). Тень (`DwmExtendFrameIntoClientArea` 1 px)
и `DWMWA_WINDOW_CORNER_PREFERENCE` работают.

Проверка (Windows 11 Pro 22631, масштаб 100%, профиль пользователя
`background-opacity = 0.94`, `background-blur = true`, catppuccin-mocha):
реальное окно debug и release, `SetWindowPos` 420×300 → 1000×700 →
1936×1048, снимок экрана — все пробы окна (33,33,48), пятна нет; после
внешнего `DWMWA_SYSTEMBACKDROP_TYPE = DWMSBT_NONE` (эквивалент
`background-blur = false`) — (29,29,44) без пятна; пиксель (0,0) вне
скругления, под окном градиент тени. `cargo test --workspace` — 371 passed,
0 failed, 2 ignored; `cargo fmt --all --check` и `cargo clippy --workspace
--all-targets -- -D warnings` зелёные.

### 2026-12-27 — релиз tking 0.14.5

Коммиты `2048904` (фикс: окно без redirection bitmap, ADR 0031) и
`e82ea42` (`chore: release 0.14.5`), `Cargo.toml`/`Cargo.lock` 0.14.5;
`extensions/index.json` не менялся (agent 0.11.2). План
[bugfix-0.14.5](plans/bugfix-0.14.5.md) закрыт.

Windows 11 Pro 22631, масштаб 100%, без `TKING_SHELL_INTEGRATION`, прогоны
последовательно на `e82ea42`:

- `cargo fmt --all --check` — зелёный.
- `cargo clippy --workspace --all-targets -- -D warnings` и
  `cargo clippy -p tking-app --all-targets --features vm-tests -- -D warnings`
  — зелёные.
- `cargo test --workspace` — 371 passed, 0 failed, 2 ignored (`pane07`,
  `agent_tests`).
- `cargo test -p tking-app --features vm-tests --test vm` — 4 passed,
  0 failed, 3,04 с.
- `cargo test -p tking-app --lib -- --ignored agent_tests::` — 1 passed,
  0 failed, 2,36 с (QA-профиль `%TEMP%\tking-agent-qa\appdata`, agent
  0.11.2, `TKING_AGENT_DEBUG`, `TKING_AGENT_KEY_OPENAI=qa-dummy-key`).

CI: `ci` run `52149886101` (push в `main`) — success; `release.yml` run
`52149901535` (`workflow_dispatch`, `publish=false`) на `e82ea42` —
success, создан черновик `v0.14.5`; ассеты черновика скачаны и сверены с
`SHA256SUMS` (оба OK); `workflow_dispatch` с
`publish=true` (run `52150595303`) — success, релиз опубликован
2026-12-27T18:13:25Z без пересборки; тег `v0.14.5` указывает на `e82ea42`.
Ассеты:

- `tking-0.14.5-x86_64-pc-windows-gnu.zip` (2963755 байт, sha256
  `f639ae8fc0445bff7eb28fe4a4a7a9eed609b01bb40df505659d72b59b5e919d`);
- `tking-setup-0.14.5.exe` (7422464 байт, sha256
  `5c712c5e8112a81401b5d42c5535b4a4653b27a7807fe5e68c8164dd48a91fb4`);
- `SHA256SUMS`.

Чистую VM для ассетов 0.14.5 не прогоняли; проверены SHA-256 черновика.

## M21 — Glass UI

2026-12-27. Согласован [план G1–G11](plans/glass-ui.md) для 0.15.0:
выбран макет № 2, закрыты шесть вопросов оформления. База документации —
`origin/main` на `807fb5d`. Изменений приложения и прогонов тестов нет.

### G1 — геометрия шапки, 2026-12-27

База `origin/main` — `9bae68d`; проверки с изменениями G1 в рабочем дереве.
Шапка 52, вкладки до 170×34, радиус 10, зазоры до 5, вертикальные поля
по 9 логических пикселей. Общая разметка для отрисовки и мыши.
`cargo fmt --all --check`, `cargo build -p tking-app`,
`cargo clippy --workspace --all-targets -- -D warnings` прошли;
`cargo test --workspace` — 371 passed, 0 failed, 2 ignored.

Локально, изолированный профиль, debug: 1, 3 и 9 вкладок, ширины 1000
и 420. Проверены переключение, крестик, плюс, изменение размера. При
420×300 девять вкладок теряли заголовки: после уменьшения внутренних
отступов на узких вкладках видны многоточия. Двойной щелчок по нижнему
полю развернул окно, восстановление вернуло 1000×520, перетаскивание
сдвинуло окно с (240,200) до (371,266). Сворачивание и закрытие прошли.
Это не релизная проверка на VM.

### G2 — оформление шапки, 2026-12-27

База `origin/main` — `bf83a38`; проверки с изменениями G2 в рабочем дереве.
Шапка на общем фоне терминала без полосы и разделителей: активная вкладка
получает мягкую заливку (12% к фону, 15% при наведении), неактивные
прозрачны (6% при наведении). Заголовки вкладок — Segoe UI 14 логических
пикселей (активная — полужирная), обрезка с многоточием по измеренной
ширине; UI-стек делит атлас с терминальными лицами через смещение
`UI_FACE_BASE`, ключ атласа `face` расширен до `u16`. Крестик вкладки,
плюс и системные кнопки — штрих 1,5 логических пикселя, размеры по макету.
`cargo fmt --all --check`, `cargo build -p tking-app`,
`cargo clippy --workspace --all-targets -- -D warnings` прошли;
`cargo test --workspace` — 371 passed, 0 failed, 2 ignored.

Локально, изолированный профиль `.omo/g2-window`, debug: 1000×520 с одной
и тремя вкладками; наведение на неактивную вкладку, её крестик, плюс,
кнопки окна и красная подсветка закрытия; переключение и закрытие вкладки.
Длинный кириллический заголовок обрезается многоточием и не задевает
крестик; 9 вкладок при 700×400 и 420×300 не перекрывают текст и соседние
кнопки. Это не релизная проверка на VM.

### G3 — тема и прозрачность, 2026-12-27

База `origin/main` — `8377c2b`; проверки с изменениями G3 в рабочем дереве.
В каталог добавлена `tking-glass`: фон `#1b2038`, текст `#f5f4ff`, мятный
курсор, выделение и 16 цветов ANSI. Новые значения по умолчанию:
`theme = tking-glass`, `background-opacity = 0.94`, `background-blur = true`.
Шапка и сетка используют цвета темы через существующий путь; композиция
по ADR 0031 не менялась. Неполные файлы тем по-прежнему наследуют цвета
Dracula, явный конфиг имеет приоритет.

`cargo fmt --all --check`, `cargo build -p tking-app`,
`cargo clippy --workspace --all-targets -- -D warnings` прошли;
`cargo test --workspace` — 371 passed, 0 failed, 2 ignored.

Локально, изолированный `%APPDATA%`, debug: чистый профиль до и после
старта без файла конфига; `--show-config` показал 0.94 и blur=true,
`--list-themes` — Glass, Catppuccin Latte и Dracula. В том же окне
проверены отключение blur, смена темы на Latte с явным фоном `#f0e5dc`
и opacity 1 (шапка и рабочая область имеют заданный цвет), затем смена
на Dracula (штатный `#282a36`).

`PrintWindow` при 420×300 → 1000×700 → 1936×1048: вся пустая область
равномерна при включённом и выключенном blur, прямоугольника старого
размера нет. Снимки — `.omo/design-preview/g3-*.png`. Проверка итоговой
композиции над светлыми и тёмными обоями осталась на G10: окно снималось
над обеими контрольными подложками, но `PrintWindow` показывает только
поверхность окна, а захват рабочего стола через RDP не сработал.
Это не релизная проверка на VM. Ревью: APPROVE
(`.omo/evidence/G3-gate-review.md`, локальный артефакт).

### G4 — рабочая область и типографика, 2026-12-27

База `origin/main` — `bd3346bec26a87baedbb31497886744011004034`;
проверки с изменениями G4 в рабочем дереве. Отступ по умолчанию 26
логических пикселей; один `window-padding-x/y` по-прежнему действует на
обе оси, два ключа задают оси независимо. В тесной панели отступ
уменьшается, чтобы оставить место первой ячейке. Cascadia Mono 16
остаётся первым выбором; к высоте строки добавлен 1 логический пиксель.
Шапка не менялась. Сетка, мышь и VT используют общие размеры ячейки.

Форматирование, `git diff --check`, сборка `tking-app`, clippy
`--workspace --all-targets -- -D warnings` и компиляция VM-цели
(`cargo check -p tking-app --features vm-tests --test vm`) прошли.
`cargo test --workspace` — 371 passed, 0 failed, 2 ignored.
При 200% сценовый тест проверяет масштаб отступов и попадание на границах
строки и столбца. VM-набор не запускался.

Локально, изолированный `%APPDATA%`, debug, 96 DPI: проверены отступы по
умолчанию, X-only и Y-only; замена X-only файла на X=31/Y=11 применилась в
том же окне. При X=31/Y=11 выделение шести ячеек заняло ровно
x=31…90, y=63…82. Сплит прошёл 900×520 → 420×300, размер шрифта 16 → 20;
правое выделение совпало с текстом (x=241…312). В сплите 70×200 при
отключённой полосе прокрутки видна целая колонка в каждой панели.
Вертикаль рамки и заливка из `█` непрерывны при 16 px. Снимки —
`.omo/design-preview/g4-*.png`. Проверка окна при разных системных
масштабах DPI остаётся в G10; это не приёмка релиза на VM.
Ревью: APPROVE (`.omo/evidence/G4-gate-review.md`, локальный артефакт).

### G5 — курсор и выделение, 2026-12-27

База `origin/main` — `505322f7b9a863c6edf74097468376eb68075125`;
проверки с изменениями G5 в рабочем дереве. Тема теперь читает
`cursor-text` (в `tking-glass` — `#1b2038`, в базовой теме — фон) и
передаёт его в UI. Глиф под блочным курсором рисуется цветом
`cursor-text` с проверкой контраста к цвету курсора. Бар, подчёркивание
и полый блок используют штрих 2 логических пикселя. На выделении
явный ANSI-цвет сохраняется, если его контраст с фоном выделения не
ниже 4.5:1, иначе берётся самый читаемый из `selection-foreground`,
белого и чёрного; текст по умолчанию получает `selection-foreground`.
Обычные совпадения поиска получают мягкую заливку из цвета курсора
(24% к фону), выбранное совпадение — цвета выделения и рамку цветом
курсора.

`cargo fmt --all -- --check`, `cargo build -p tking-app`, clippy
`--workspace --all-targets -- -D warnings` прошли;
`cargo test --workspace` — 371 passed, 0 failed, 2 ignored. VM-набор не
запускался.

Локально, изолированный `%APPDATA%` `.omo/g5-window`, debug, 96 DPI:
строка из 16 цветов ANSI выделена мышью — тёмные цвета (0, 1, 4, 5, 8,
12) стали белыми, остальные сохранили оттенок; все читаемы на фоне
`#455579`. Поиск `1` дал 8 мягких бирюзовых совпадений; F6 выделил
одно синим с мятной рамкой. В том же окне переключены `bar`, `block`,
`underline`, `block_hollow`: глиф под блочным курсором тёмный и
читаемый; после сдвига курсора влево в старой ячейке не осталось
пикселей цвета курсора. Снимки — `.omo/design-preview/g5-*.png`. Это не
приёмка релиза на VM.

Ревью: APPROVE (`.omo/evidence/G5-gate-review.md`, локальный артефакт);
блокер по размеру `docs/state.md` (10 115 → 9 810 байт) и дублирование
толщины рамки поиска (`CURSOR_STROKE`) исправлены до коммита.

### G6 — полоса прокрутки, 2026-12-28

База `origin/main` — `88e337e1780baca4f0c593154ceb1b4b85dc1971`;
проверки с изменениями G6 в рабочем дереве. `PaneView.scrollbar_hover`
передаёт наведение на полосу панели; `State::scrollbar_hover`
обновляется при движении мыши, смене раскладки, нажатии и отпускании
кнопки и сбрасывается, когда полоса скрыта. В покое рисуется только
скруглённый ползунок (24% к фону у неактивной панели, 40% у активной)
без дорожки; при наведении добавляется дорожка 8% и ползунок светлеет
до 68%.

`cargo fmt --all -- --check`, `cargo build -p tking-app`, clippy
`--workspace --all-targets -- -D warnings` прошли;
`cargo test --workspace` — 371 passed, 0 failed, 2 ignored. VM-набор не
запускался.

Локально, изолированный `%APPDATA%` `.omo/g6-window`, debug, 96 DPI,
200 строк вывода: в покое ползунок 6×62 px цвета `#727588`, дорожки
нет; при наведении дорожка `#2c3148` на всю высоту панели и ползунок
`#afb0bf`; перетаскивание ползунка на 238 px прокрутило строки 178–200
→ 85–108; клик по дорожке внизу вернул к 178–200; колесо сдвинуло
ползунок на 23 px (169–192); после ухода мыши подсветка и дорожка
исчезли. При `scrollbar = false` (горячая перезагрузка) полоса не
рисовалась, а перетаскивание в её зоне выделило текст без прокрутки.
Плавающая панель скрывает полосу — проверено тестами
`a_scrollbar_draws_only_when_enabled_and_no_pane_floats` и
`a_hidden_scrollbar_takes_no_mouse`. Снимки —
`.omo/design-preview/g6-*.png`. Это не приёмка релиза на VM.

Ревью: APPROVE (`.omo/evidence/G6-gate-review.md`, локальный артефакт);
блокеров нет. Некритичные заметки: сообщение сцен-теста о «thumb without
a track» не проверяется счётчиком solids (подтверждено кодом и
снимками); нет отдельного app-теста переходов `State::scrollbar_hover`.

### G7 — поиск и подсказки, 2026-12-28

База `origin/main` — `34e2485795a28aff3a48368fd9cfa4a4d932cd02`;
проверки с изменениями G7 в рабочем дереве. Оверлеи используют общий
скруглённый фон из цветов темы без обводки, Segoe UI и контрастный
текст. Фокус выделяется заливкой и кареткой, выбор подсказки — заливкой
и жирным шрифтом. Раскладка подсказок учитывает панель поиска и строку
ввода; показывает полные ряды и удерживает выбранный пункт в видимой
части. Если ни один ряд не помещается, клавиши остаются у оболочки.

`cargo fmt --all -- --check`, `cargo build -p tking-app`, clippy
`--workspace --all-targets -- -D warnings` и `git diff --check` прошли;
`cargo test --workspace` — 371 passed, 0 failed, 2 ignored. Покрыты
существующие сцен-тесты общей геометрии и слоя поиска, тест клавиш
подсказок. VM-набор не запускался.

Локально, изолированный `%APPDATA%`, debug, 96 DPI: поиск над плотным
выводом, Backspace (`0/0` → `0/11`), Enter/Shift+Enter и обе мышиные
кнопки (`1/11` ↔ `11/11`), уход и возврат фокуса, закрытие по крестику
и Escape. При открытии разница более 3 уровней RGB только в
прямоугольнике панели `(484, 60)–(844, 100)`; сетка не сдвинулась.
`Ctrl+↑/↓` меняли выбор, Tab подставил `git log` без запуска, Escape
спрятал список, ↑ вернула предыдущую команду оболочки. Оба оверлея
одновременно не перекрываются. В окне 390×250 помещаются четыре из
восьми подсказок, выбранная последняя (`git checkout`) видна.
Снимки — `.omo/design-preview/g7-*.png`. Это не приёмка релиза на VM.

Ревью: APPROVE, блокеров нет (`.omo/evidence/G7-gate-review.md`, локальный
артефакт). Ревьюер подтвердил clippy, тесты и границы изменений на снимках.
Некритично: новая раскладка подсказок проверена вручную, а видимость для
клавиш пересчитывается на ближайшей перерисовке, не в самом событии ввода.

### G8 — диалоги, 2026-12-28

База `origin/main` — `e15515ffe7d2327f7e42e2f9629a281fd50e38e9`;
проверки с изменениями G8 в рабочем дереве. Диалоги используют одну
маттовую поверхность без полосы шапки, Segoe UI и общие скругления
Glass; палитра выводится из темы (surface 9%, control 13%, active 21%,
label 75%, muted 62%). Кнопки и строки списка получили общие состояния
наведения/нажатия, контраст текста проверяется по WCAG 4.5:1. Фокус
клавиатуры — активная заливка и внутренняя линия в 1 логический пиксель,
показывается только после Tab/стрелок. Стартовая ошибка и установщик
переведены на встроенную палитру Glass.

`cargo fmt --all -- --check`, `cargo build -p tking-app`, clippy
`--workspace --all-targets -- -D warnings` и `git diff --check` прошли;
`cargo test --workspace` — 371 passed, 0 failed, 2 ignored. Покрыты
существующие unit-тесты `tking-dialog` (контраст тем, blend, `ListView`).
VM-набор не запускался.

Локально, изолированный `%APPDATA%`, debug, 96 DPI: менеджер расширений
(список + кнопки) и подтверждение закрытия вкладки с живым процессом в
тёмной Glass и светлой Catppuccin Latte. Проверены Tab-фокус Install,
Close, Cancel и опасной кнопки, отмена по Escape, кнопке Cancel и Enter,
клик по Cancel, повторное открытие списка. Снимки —
`.omo/design-preview/g8-*.png`. Это не приёмка релиза на VM.

Ревью: APPROVE, блокеров нет (`.omo/evidence/G8-code-review.md`, локальный
артефакт). Замечания о сохранении предпочтительного цвета в
`ensure_contrast` и пороге 4.5:1 для Primary/Danger исправлены до коммита.

### G9 — микроанимации, 2026-12-28

База `origin/main` — `28fa6a4057ca73e640ef313ae317e227a45a10e8` (G8);
проверки с изменениями G9 в рабочем дереве. Новый ключ `animations = true`
(`crates/core/src/config.rs`, `--show-config`, README): переходы наведения
(вкладки, крестик, `+`, кнопки окна, полоса прокрутки), смены активной
вкладки и появления/скрытия полосы прокрутки идут 120 мс ease-out cubic;
`animations = false` мгновенно ставит целевые веса. `State::motion`
(`Fade`/`Motion` в `crates/app/src/app.rs`) планирует кадр каждые 16 мс
через `about_to_wait` (`frame_at`) только пока есть активный переход;
hit-test и ввод по-прежнему используют мгновенные `header_hover` и
`scrollbar_hover`. UI (`crates/ui`) получает только веса `HeaderMotion` и
`PaneView.scrollbar`/`scrollbar_hover: f32`; плавающая панель скрывает
полосу без фейда.

`cargo fmt --all -- --check`, `cargo build -p tking-app`, clippy
`--workspace --all-targets -- -D warnings` и `git diff --check` прошли;
`cargo test --workspace` — 371 passed, 0 failed, 2 ignored (как в G8).

Локально, изолированный `%APPDATA%`, debug, 96 DPI, тема Glass:
- наведение на неактивную вкладку: (30,35,58) → промежуточный кадр
  (32,37,60) → (39,44,67);
- переключение вкладки: на середине старая (52,56,79), новая (34,38,62),
  в конце (58,62,84) и (30,35,58);
- полоса прокрутки: наведение на бегунок 114→136→175, уход 153→114;
  дорожка 30→33→44 и 38→30;
- `scrollbar = false/true` при `animations = true`: бегунок плавно
  58→81→96→106→111→114 за ~100 мс и обратно 114→83→60→45→35→30;
- `animations = false`: наведение и переключение через 20 мс уже равны
  конечному кадру;
- в покое после завершения переходов процессорное время за 3 с — 0,0 мс
  в обоих режимах.
Снимки — `.omo/design-preview/g9-*.png`. Это локальная проверка, не VM.
После поздней правки цикла `sync_header` бинарник пересобран (22:28:56) и
вся последовательность выше повторена на нём: hover 32,37,60→39,44,67;
switch 52,56,79/34,38,62→58,62,84/30,35,58; бегунок 136→175 и 153→114;
`animations = false` mid == final; покой 0,0 мс за 3 с в обоих режимах.

Ревью: APPROVE (codeQualityStatus WATCH), блокеров нет
(`.omo/evidence/G9-code-review.md`, локальный артефакт). Замечание MEDIUM
о пересборке после поздней правки закрыто пересборкой и повторной
проверкой выше; LOW-замечание о возможном 60 Гц wake, если окно
свёрнуто посреди перехода, оставлено как некритичное.

### G10 — визуальная приёмка, 2027-01-01

Проверен `origin/main` на `bf05ad650da3238742d9033c4a5c21dabedd6db9`.
`cargo build -p tking-app --locked` и та же сборка с `--release` прошли.
Приёмка локальная, Windows build 22631, один дисплей, фактические
96 DPI, отдельные `%APPDATA%` и `TKING_INSTANCE_NAME`. Установщик,
пользовательский конфиг и параметры Windows не менялись.

- **Реальные окна.** Сравнены с `.omo/design-preview/02-glass.png`:
  скруглённая активная вкладка без полосы, единый фон шапки и сетки,
  отступы терминала и читаемые кнопки. Проверены обычное 1000×600
  (одна и три вкладки), развёрнутое и восстановленное окно, быстрое окно
  1920×516 без шапки (показ и скрытие по отдельному сочетанию), сплит
  вправо через назначенный F8. В режиме Agent 0.11.1 видны ввод и
  подключённый bridge; запрос провайдеру не отправлялся.
- **Композиция.** Захват рабочего стола над временными светлой и тёмной
  подложками (имитация обоев, без смены системных обоев). Медиана RGB
  пустой области активного окна при `opacity = 0.94`, `blur = true`:
  Glass `(29,34,57)` → `(33,38,61)`, Catppuccin Latte `(233,234,238)` →
  `(238,239,243)` от тёмной к светлой подложке. При `opacity = 1`,
  `blur = false` цвета одинаковы над обеими подложками: Glass
  `(27,32,56)`, Latte `(239,241,245)`. На неактивном окне реакция на
  смену подложки в этом же сценарии не наблюдалась (дельта RGB 0).
- **DPI.** Реальное окно — только 100%. `cargo test -p tking-ui --locked
  --test scene scale` — 2 passed: масштаб 2× меняет метрики шрифта,
  отступы и координаты hit-test. Системные 125%, 150% и 200% не
  проверены: доступ к Hyper‑V на хосте запрещён, масштаб основного
  дисплея не менялся. Эту часть G10 нужно выполнить отдельно до G11.
- **CPU.** База — оптимизированный бинарник из локального ZIP 0.14.5
  (`e82ea42`), только как контроль для оптимизированного `bf05ad6`.
  Одна активная вкладка 1000×600 у обеих версий, штатные настройки
  оформления каждой. Два прогона на версию, порядок база → Glass →
  Glass → база. Измерено процессорное время процесса `tking-gui`:
  за 2,5 с покоя прирост не зарегистрирован (0 мс во всех прогонах);
  за 9600 строк (6,45–6,57 с) — база 125,00 и 171,88 мс, Glass 93,75
  и 109,38 мс. Конечная метка `G10 OUTPUT COMPLETE` видна в обоих
  окнах. Роста CPU в этой нагрузке не обнаружено; GPU, FPS и нагрузка
  других процессов не измерялись.

Снимки: `.omo/g10-qa/{01-normal,02-three-tabs,04-agent,06-maximized,
07-quick,08-split-f8,active-*,perf-*}.png` (локально). Код и версию
не меняли; выпуск и релизные VM-проверки не начинались.

**Дополнение G10, 2027-01-01.** `origin/main` и HEAD —
`b707b6c24be63360ccdb6366b4829e4c99908a12`. Использована локальная
release-сборка предыдущей проверки (с `bf05ad6` изменены только документы),
профиль `profiles/ui`, отдельный экземпляр. В одном открытом окне
`GetDpiForWindow` показал 96 → 120 → 144 → 96 DPI. При 125% нажатие
на плюс открыло вторую вкладку, при 150% крестик закрыл её. На снимках
`PrintWindow` шапка, текст и курсор без видимой обрезки, левый отступ
текста около 33 и 39 физических пикселей. Снимки локально:
`.omo/g10-qa/dpi-{125,125-tabs,150,150-close}.png`.
В параметрах Windows восстановлено 100%. Максимальное разрешение
1920×1080, штатный список масштабов заканчивается на 175%. Пользовательский
масштаб не задавали. Реальное окно при 200% остаётся непроверенным.

### M21 — отступ под вкладками, 2027-01-01

База `origin/main` — `fd24b2889ce33bd70e5be5a42cced858e5426420`.
С локальной правкой `Config::padding` по умолчанию X/Y = 26/4 вместо
26/26. Одиночный ключ по-прежнему задаёт обе оси. `cargo fmt --all
-- --check`, `cargo test -p tking-core --locked config::` (50),
`cargo test -p tking-ui --locked --test scene` (32) и
`cargo build -p tking-app --locked --release` прошли. При 96 DPI в
чистом профиле PowerShell сразу на первой строке: верх курсора
с Y=78 перешёл на Y=56, до нижнего края вкладки 13 px. Двойной клик
выделил путь в первой строке. G11 не возобновляли.

### M21 — крестики узких вкладок, 2027-01-01

База `origin/main` — `5f101348c9eaec0d1fb872a1655f992ff2b544d0`.
При 420×300 пятая вкладка оставляла под заголовок и кнопку 43 px
вместо требуемых 54, и `header_layout` убирал кнопку. Теперь сначала
сокращаются заголовок и поля. При 96 DPI кнопка 18 px сжимается до
14 px; если не помещается и сам крестик со штрихами, кнопки нет.
Область нажатия и место под текст берутся из общей разметки.

С правками прошли `cargo fmt --all -- --check`, `cargo test -p tking-ui
--locked --test scene` (32, включая попадание при 2×), `cargo clippy
--workspace --all-targets -- -D warnings`, `cargo build -p tking-app
--locked --release`. Реальное окно, 96 DPI: 5 и 9 вкладок при 420×300,
выбор первой вне крестика, наведение на четвёртую и закрытие без смены
активной, возврат полных заголовков при 1100×560. Снимки локально:
`.omo/g10-qa/final-{five,nine,selected,hover4,eight,wide}.png`.

Повтор G10 на той же release-сборке с новыми отступами и крестиками:
`GetDpiForWindow` 96 → 120 → 144 → 96. Пять вкладок при 525×375
(125%) и 630×450 (150%): крестики активной и первой при наведении
видны без наложений. При 125% закрыта пятая вкладка, затем создана
новая; при 150% закрыта первая, последняя осталась активной. Windows
вернулась к 100%, окно — к 420×300. Снимки в `.omo/g10-qa/`:
`final-dpi{125,125-closed,150,150-closed,100}.png`. 200% недоступно.
Независимое ревью одобрило исправление. Единственное замечание к M21
касалось старых снимков до правок. Повторное ревью новых снимков —
APPROVE (`.omo/evidence/G10-gate-review.md`, локально). G11 на паузе.

### M21 — релиз 0.15.0, 2027-01-01

Кандидат `6a1564e` (`chore(release): prepare 0.15.0`) в `origin/main`:
версия 0.15.0 во всех 9 пакетах, README с разделом «What's new in 0.15.0»
и снимками `assets/glass-tabs.png`/`glass-split.png`, `xtask package`
кладёт снимки в ZIP рядом с README. Ревью кода — APPROVE без блокеров
(`.omo/evidence/G11-code-review.md`, локально).

Приёмка на этом ПК (решение пользователя вместо VM; результаты ниже —
локальные, не VM):

- `cargo fmt --all --check` — 0.
- `cargo clippy --workspace --all-targets -- -D warnings` — 0;
  `cargo clippy -p tking-app --all-targets --features vm-tests -- -D warnings`
  — 0.
- `cargo test --workspace` без `TKING_SHELL_INTEGRATION` — 0 failed
  (лог `.omo/g11/workspace-tests.log`).
- `cargo test -p tking-app --features vm-tests --test vm` — 4 passed,
  0 failed, 2.83 с (100% DPI).
- `cargo test -p tking-app --lib -- --ignored agent_tests::` — 1 passed,
  2.60 с (QA-профиль `%TEMP%\tking-agent-qa\appdata`, agent 0.11.2,
  `TKING_AGENT_DEBUG`, `TKING_AGENT_KEY_OPENAI=qa-dummy-key`).
- CI на `6a1564e` (run 53150746921) — success.
- `cargo xtask package` и `cargo xtask setup` с того же коммита. ZIP
  распакован в `%TEMP%`: `tking.exe --version` — `tking 0.15.0`,
  `tking-gui.exe` в изолированном профиле открыл окно 852×540 и закрылся
  с кодом 0 (кадр `.omo/g11/zip-window.png`); в архиве README,
  `assets/glass-*.png`, лицензия.
- Установщик `dist/tking-setup-0.15.0.exe` — `--silent --dir=...
  --no-shortcut`: файлы на месте, Uninstall 0.15.0 и запись в PATH
  указывают на temp-каталог; `tking.exe --version` — 0.15.0;
  `uninstall.exe --uninstall --silent --dir=...` удалил каталог, ключ и
  запись PATH (длина вернулась к 495). Потом восстановлены ключ
  `HKCU\...\Uninstall\tking` (0.14.5) и PATH из бэкапа побайтно; хеш
  пользовательского `tking-gui.exe` (`C9EA79C1…`) и ярлык не изменились.

Выпуск (ADR 0030): `workflow_dispatch publish=false` на `main` (run
53151404272) создал черновик `v0.15.0` с тремя ассетами; ассеты черновика
скачаны и сверены — SHA256SUMS совпал, ZIP с README и снимками,
`tking.exe --version` — 0.15.0. `workflow_dispatch publish=true` (run
53152122526) опубликовал тот же черновик без пересборки. Релиз
https://github.com/boeing240/tking/releases/tag/v0.15.0, тег `v0.15.0` →
`6a1564e`. Дайджесты опубликованных ассетов совпали с проверенными: ZIP
`02012076a64d8f646514af142a179b9938a398286cdeb895313c82da40359d02`,
установщик
`fd39f566031c73e8187999a535548cbc649d1920354562f99e17a7fdb840d1e5`,
SHA256SUMS `3ed9e1faba1e9303c3b5ac930947e050601bb2459e6fd09673cbde782a5edeb2`.

200% DPI недоступно (список Windows до 175%) — записано в G10.
### M21 — шапка под макет 02-glass, 2027-01-01

База `origin/main` — `9a9a4dc659a208100dee94ce5e7f3aac39f11b92` (0.15.0).
Сравнение с `.omo/design-preview/02-glass.png` (2160×1108 = 2× окна
1008×488, замеры в логических px): заголовок вкладки 15 px (было 14),
левое поле текста 16 (8), крестик вкладки 8 с отступом 12 (10 и 5),
глифы управления 10 (11), неактивный заголовок 0.85 (0.72), минус
шире на штрих. Геометрия шапки, активная заливка и терминал не менялись.

Узкие вкладки: новый отступ крестика 12 при 420×300 и 5 вкладках
оставлял заголовку 8 px, и многоточие пропадало; теперь отступ крестика
сжимается так же, как поле заголовка (`width / 8`), и `…` рядом с
крестиком вернулось (снимки `.omo/compare/new2-5tabs-420.png`,
`.omo/compare/zoom-420-compare2.png`).

Проверки: `cargo fmt --all --check` — 0; `cargo clippy --workspace
--all-targets -- -D warnings` — 0; `cargo test --workspace` — 28
бинарников, 0 failed; `cargo test -p tking-ui --locked` — 32 scene.
Реальное окно 96 DPI, release-сборка, чистый профиль, `PrintWindow`:
1000×600 с 1, 3 и 9 вкладками и 420×300 с 5. Замеры после правки:
заголовок 35×14 (макет 37×15), текст с 15–16 px (16), крестик 10 px
на 21.5 px от правого края вкладки (21), плюс 12×12 и 0.84 (12×12,
0.85), минус 12×2 (11.5×1.5), крестик окна 12 (11.5), неактивный
заголовок 0.85 (0.85–0.88). Терминал: первая строка y=56–75 как при
padding-y 4. Ревью кода — APPROVE, замечание о тесте на новый клампа
не блокирует (новые тесты в tking не пишем).

Не меняли: шрифт и padding терминала (решение G4 и `5f10134`),
прозрачность окна, рамку и радиус окна, картинки README `assets/glass-*.png`.

### M21 — релиз 0.15.1, 2027-01-01

Хотфикс шапки `458fd65` выпущен как 0.15.1: `Cargo.toml` и девять
пакетов в `Cargo.lock` — 0.15.1, в README раздел «What's new in 0.15.1»,
снимки `assets/glass-tabs.png` (1040×360) и `assets/glass-split.png`
(1280×320) пересняты с release-сборки через config-команду с приглашением
и цветной строкой команды (как в 0.15.0); в `glass-tabs` строка git log
больше не переносится.

Проверки на `458fd65`: `cargo fmt --all --check` — 0; `cargo clippy
--workspace --all-targets -- -D warnings` — 0; `cargo clippy -p tking-app
--all-targets --features vm-tests -- -D warnings` — 0; `cargo test
--workspace` — 28 бинарников, 0 failed (`.omo/rel/checks.log`);
`cargo test -p tking-app --features vm-tests --test vm` — 4 passed,
2.72 с; `cargo test -p tking-app --lib -- --ignored agent_tests::` —
1 passed, 2.46 с (QA-профиль `%TEMP%\tking-agent-qa\appdata`, agent
0.11.2, `TKING_AGENT_DEBUG`, `TKING_AGENT_KEY_OPENAI=qa-dummy-key`).
CI на `458fd65` — success (run 53160094809), на `cfa0204` — success
(run 53161289985).

Пакет с `cfa0204`: `cargo xtask package`/`setup`/`checksums`. ZIP —
9 записей, README и оба снимка совпали с репозиторием по sha256,
`tking.exe --version` — `tking 0.15.1`, `tking-gui.exe` в чистом
профиле открыл окно 852×540 и закрылся с кодом 0. Установщик
`dist/tking-setup-0.15.1.exe --silent --dir=%TEMP%\tking-setup-check
--no-shortcut`: файлы и `assets/` на месте, `tking.exe --version` —
0.15.1, запись Uninstall с `DisplayVersion 0.15.1`, PATH 495 → 547;
удаление вернуло PATH (495) и удалило каталог, запись Uninstall
восстановлена из бэкапа (у пользователя установлен 0.15.0 в
`%LOCALAPPDATA%\Programs\tking`).

Выпуск (ADR 0030): пуш тега `v0.15.1` → run 53161296406 собрал черновик
`v0.15.1` (ассеты: ZIP 3086248 Б, установщик 7578112 Б, SHA256SUMS
194 Б); ассеты скачаны, SHA256SUMS совпал, ZIP черновика — 0.15.1 с тем
же README и снимками. `workflow_dispatch publish=true` (run 53161824784)
опубликовал черновик без пересборки. Релиз
https://github.com/boeing240/tking/releases/tag/v0.15.1, тег `v0.15.1`
→ `cfa0204`.

### M21 — тема и шрифт под макет 02-glass, 2027-01-01

База `origin/main` — `962c7cb` (0.15.1). Сверка дефолтов (`theme =
tking-glass`, `font-size = 16`, Cascadia Mono, padding 26/4, 0.94 + blur)
с макетом `.omo/design-preview/02-glass.png` (2× окна 1008×488, замеры в
логических px). Код не меняли: вопрос о выравнивании остался без ответа.

Совпадает: семейство терминала Cascadia Mono (шаг глифов макета 10.55 =
18 px Cascadia Mono, формы те же), UI-шрифт Segoe UI (вкладки 15 после
0.15.1), смысл палитры и мятный курсор.

Расхождения:

- Шрифт терминала: макет 18 (cap 12.5, шаг ячейки 10.55) против 16
  (cap 11, ячейка 10).
- Межстрочный шаг: макет 30 (60 px на 2× ровно по всем 10 строкам;
  курсор 21.5 = натуральная ячейка 18 px + 8.5 зазора) против 20
  (натуральная ячейка 19 + 1). Наш курсор = высота ячейки (20), у макета
  21.5 при шаге 30.
- Отступ слева: макет ~29 (первый глиф x=131 от края 72) против 26.
- Верх терминала: baseline макета 91.5 от верха окна (~22 под шапкой),
  у нас baseline 71 (4 под шапкой, `5f10134`).
- Палитра (пик ядра глифа): текст `#faf8ff` против `#f5f4ff`; cyan
  `#9cdbff` против `#98d9f6` (palette 6); mint `#80ecd2` против `#7de1bd`
  (palette 2); purple `#e1baff` против `#dfb6fa` (palette 5); серый
  `#ccd0ea` против `#c6cce3` (palette 7); курсор `#80ecd2` против
  `#83ebce` (в макете курсор того же цвета, что mint).
- Фон: макет — стекло с градиентом, центр `#14162e`, верх и края до
  `#282e50`; плоским `#1b2038` при 0.94 (рендер `(29,34,57)`) не
  повторить. По краю макет прозрачнее (~0.80–0.86), внизу темнее, чем
  0.94 может дать.

Скрипты замеров — `.omo/rel/ref_*.py`, `.omo/rel/ours_*.py` (локально).
