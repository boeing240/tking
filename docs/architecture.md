# Architecture

## Overview

```
+-----------------------------------------------------------+
| crates/app      platform adapters (Win32 now, macOS/Linux) |
|   winit window, D3D11 renderer, clipboard, IME, config,    |
|   WinHTTP update/catalog, extension manager and bridge     |
+-----------------------------------------------------------+
| crates/dialog   themed modal dialogs (Win32 GDI)           |
+-----------------------------------------------------------+
| crates/ui       render-state -> scene (quads, glyphs)      |
|   OS-free; no GPU calls, testable headlessly               |
+-----------------------------------------------------------+
| crates/core     session logic, no OS APIs                  |
|   terminal session, input encoding, selection, scrollback, |
|   split tree and tab workspace, version comparison,        |
|   JSON and the pure extension model                        |
+-----------------------------------------------------------+
| crates/font     discovery, shaping, glyph atlas            |
| crates/vt-sys   FFI to libghostty-vt (C ABI)               |
+-----------------------------------------------------------+
| vendor/libghostty-vt   built with Zig from the vt-1.1.0 tag |
+-----------------------------------------------------------+
| crates/setup    per-user installer (not part of the app)   |
+-----------------------------------------------------------+
```

## Rules

- `crates/core` must compile for any target and must not import OS crates.
  Platform behaviour enters through traits defined there.
- The only libghostty-vt FFI is `crates/vt-sys`. Platform crates may call
  Win32 through `windows-sys` (`crates/pty` does); everything above them is
  safe Rust.
- The renderer draws from a **render state** snapshot
  (`ghostty_render_state_*`), never from the live terminal, so rendering can
  run on its own thread later.
- `crates/ui` turns that snapshot into a scene of pixel-space quads and atlas
  entries; `crates/app` uploads the scene to D3D11. No GPU type crosses the
  boundary.
- `crates/core` must not import OS crates; the `Session` lives on the UI
  thread because its callbacks are `!Send`.
- Input is encoded by the library (`ghostty_key_encoder_*`,
  `ghostty_mouse_encoder_*`, `ghostty_terminal_paste`), which keeps key/mouse
  protocol support (Kitty, modifyOtherKeys, SGR mouse, bracketed paste)
  in sync with the core instead of reimplementing it.

## Fonts

`crates/font` owns the font pipeline and stays free of windowing/GPU code:

- `FontDatabase` wraps `fontdb`: it scans the system font directories and
  resolves the default family order (Cascadia Mono, Cascadia Code, Consolas,
  Lucida Console, Courier New, then any monospaced face).
- `FontStack` loads the faces one grid needs: the configured families in
  order, four styles each (regular, bold, italic, bold-italic) picked with
  `fontdb`'s weight and slant matching, and a per-codepoint cache that maps a
  character to the first face in the chain that has it. A family without a
  bold or italic face gets a synthesized one: the rasterizer emboldens or
  shears the outline, and the synthesized face keeps its own atlas slot.
- `Font` owns the font file and exposes `CellMetrics`:
  `cell_width = ceil(advance('0'))`,
  `cell_height = ceil(ascent + descent + leading)`,
  `baseline = ceil(ascent)`. Width and height are ceiled to whole pixels so
  the grid stays pixel-aligned. The stack takes its cell metrics from the
  regular face of the first family.
- `Ui` adds 1 logical pixel of leading to terminal rows, rounded to
  physical pixels, and shifts the baseline by half the added space,
  rounded down. Rendering, pane sizing, VT pixel metrics and mouse
  hit-testing use these same cell dimensions; the header font is unchanged.
- `Shaper` and `Rasterizer` hold the reusable `swash` contexts; keep one of
  each per thread. Shaping is one run at the font's size, always inside one
  face; itemization by script/direction belongs to the row renderer. The
  shaper turns `liga`, `calt` and `clig` on by default and applies whatever
  `font-feature` adds; a monospaced ligature is usually a pair of substituted
  glyphs, one per cell, not one wide glyph.
- `GlyphAtlas` packs 8-bit alpha masks with shelf packing and 1 px padding;
  entries are keyed by `GlyphKey { face, glyph }`, so the same glyph id from
  two faces never shares a slot. One atlas belongs to one stack at one size.
  The scene builder bumps an atlas generation whenever the pixels change, and
  the D3D11 backend re-uploads the `R8_UNORM` texture on that generation.

## Data flow

1. Every surface has its own PTY and its own reader thread; bytes arrive as
   `UserEvent::Output(PaneId, bytes)` and go to that pane's session.
2. Library callbacks (`write_pty`, `bell`, `title_changed`, `pwd_changed`,
   `clipboard_write`) are forwarded to the session.
3. The frame loop calls `ghostty_render_state_update` on every visible pane
   and checks the dirty flag; a clean frame skips the swap chain.
4. `crates/ui` groups each row's cells into style runs, shapes each run with
   `Shaper`, rasterizes new glyphs into `GlyphAtlas`, and emits a `Scene`:
   background color, solid quads (cell backgrounds, cursor, decorations) and
   glyph quads `(x, y, u, v, w, h, color)` in physical pixels. A cell carries
   its whole grapheme cluster (`StyledCell::cluster`) when the library joins
   one, and the run text takes the cluster instead of the base character.
   The run builder also joins what the core splits (an emoji modifier, the
   emoji after a ZWJ) and every glyph is placed by the grid column of the
   cluster that produced it, so a composed cluster never shifts the row.
   Panes are
   translated into their rectangles and the window header is drawn from the
   same font and atlas. The renderer paints one layer at a time — solids then
   glyphs — so the find bar and command suggestions paint in the overlay
   layer above the grid text they cover. Search uses the same layout for
   paint and hit-testing. Suggestions stay clear of search and the input row
   and show as many full rows as fit, keeping the selected item visible.
5. `crates/app` uploads the atlas when its version changes, maps the scene
   into vertex buffers and presents the swap chain. Kitty graphics images
   travel the same way: the `Ui` caches decoded pixels by
   `(image_id, generation)`, the scene carries image quads with their source
   rect, and the backend keeps one RGBA texture per image, drawing the
   below-background, below-text and above-text layers around the solids and
   glyphs.
6. Window events (keys, mouse, focus, paste) are encoded and written to the
   focused pane's PTY; actions (tabs, splits, paste, scroll, …) are handled by
   `crates/app` against the `Workspace`.
## Tabs and splits

`crates/core/src/layout.rs` holds the pane tree: a `SplitTree` of leaves and
binary splits (axis, ratio), and a `Workspace` of `Tab`s with a focused pane
and a pane-id allocator. It computes pane rectangles for an area with a
minimum size, geometric focus, split resizing (the nearest ancestor on the
matching axis, clamped by the minimum) and the zoomed view. A floating pane
(extension surfaces, ADR 0024) overlays its sibling: it takes its side of
the split on top while the sibling keeps the whole area, so opening or
closing it never resizes the terminal; `SplitTree::rects` returns floating
panes last. `crates/app` maps
`PaneId` to a `Surface { Session, Pty, closed, exited }` and owns the geometry pass:
one layout pass divides the area below the header and resizes every visible
pane's session and pty. Closing a pane keeps the `Session` on the UI thread
but hands the pty (kill and drop) and an agent child to a background
`Reaper`, so a blocking `ClosePseudoConsole` never holds the UI; the closed
pane's reader drains to EOF without forwarding, and shutdown drains the
reaper.

## Window header

The window has no native caption (ADR 0015): `crates/app` creates it with
`with_decorations(false)` and lets DWM extend a 1 px frame for the shadow.
`crates/ui::frame::header_layout` splits the top `52 * scale` px into tabs, the
new-tab button and the minimize/maximize/close controls. Tabs are centred
vertically (34 logical px tall, up to 170 wide, radius 10); each slot
includes a trailing gap of up to 5 logical px that shrinks under pressure.
The header shares the terminal background: no band or rule. Only the active
tab gets a soft fill, inactive tabs stay transparent and show a subtle fill
on hover. Tab titles use the interface stack (`Segoe UI`, 14 logical px,
bold on the active tab) and truncate with an ellipsis by measured width; the
interface stack shares the glyph atlas with the terminal faces through a
face-index offset (`UI_FACE_BASE`). Plus, tab close and window-control glyphs
are thin 1.5 logical px strokes; the active tab always shows its close mark,
other tabs only on hover.
`HeaderLayout::hit` is the one hit-test the app uses for clicks, hover and the
pointer shape. The app turns those hits into workspace actions, drags the
window from empty header space (`Window::drag_window`), resizes from its own
edge band (`Window::drag_resize_window`) and toggles maximize on a double
click, because a frameless winit window answers `HTCLIENT` everywhere.

## Dialogs

Modal confirmations and installer prompts use `crates/dialog` (ADR 0021):
a frameless Win32 window painted with GDI in the palette it is given — a
36 px caption area with the title and a close mark, wrapped message text
and rounded buttons (`Secondary`, `Primary`, `Danger`). The body and caption
share one matte surface; the title, body and buttons use Segoe UI, and the
palette derives its fills and labels from the active theme. Keyboard focus
is an inset hairline plus the active fill, shown only after Tab/arrows.
`Dialog::show` disables the owner, centres the window, runs its own modal
message loop and returns the chosen button index; Enter picks the default
button, Escape and the close mark pick cancel, Tab/arrows move the focus and
Space activates. The app maps its active theme (`background`, `foreground`,
`ansi[4]`, `ansi[1]`); the installer and startup errors use Glass. The app
asks through the same dialog before closing a live terminal and before
installing a downloaded update.
`ListDialog` adds a scrollable list with title/subtitle/status rows and
role buttons (the extension manager's Install/Remove/Update/Close); its
selection and scroll math is pure and unit-tested.
The header separates from the panes by shade alone — there is no bottom rule.

## Extensions and the bridge

`crates/core/src/json.rs` is a strict JSON value/parser used by manifests,
the catalog and the bridge; `crates/core/src/extension.rs` holds the pure
extension model (`Manifest`, `Surface`, `Permission`, `Catalog`, `Entry`,
`SurfaceRef`, `allows`, `known_method`, `parse_surface_name`, validation).
`crates/core` keeps no AI or OS code.

`crates/app/src/extensions.rs` scans `%APPDATA%\tking\extensions\<id>`,
fetches the catalog (`extension-catalog`, default the GitHub raw
`extensions/index.json`), downloads a zip with the WinHTTP helpers in
`crates/app/src/http.rs`, checks SHA-256, extracts it safely into
`%LOCALAPPDATA%\tking\extensions\tmp` and validates the manifest against
the entry before moving it into place. The CLI (`tking extension ...`) and
the manager (`show_extensions`, `ctrl+shift+x`) share those functions;
catalog fetches and downloads run on background threads and report through
the proxy (`UserEvent::Catalog`, `ExtensionOp`).

An extension surface is a pane whose kind is `SurfaceRef::Extension { id,
surface }`: `spawn_surface` resolves the program inside the extension folder,
skips shell integration and passes `TKING_SURFACE`, `TKING_PANE`,
`TKING_BRIDGE`, `TKING_BRIDGE_TOKEN` and `TKING_THEME_*`. The
`extension:<id>[.<surface>]` action focuses an existing pane, returns to its
linked pane when focused, or opens a floating overlay pane to the right
(ADR 0024) and links the new pane to it; manifest `default_keybind`s form a
binding layer after
the config's. The saved state adds `ext "<id>.<surface>"` to a pane and
restore spawns the extension or falls back to the shell when it is missing.

`crates/app/src/bridge.rs` gives each surface a private named pipe
`\\.\pipe\tking-ext-<pid>-<n>` with a 32-hex token: line-delimited JSON
requests `{"id":N,"method":"...","params":{...}}`, replies
`{"id":N,"result":{...}}` / `{"id":N,"error":"..."}` and events
`{"event":"...","params":{...}}`. The first request must be
`hello { token, api }`; `authorize` checks `known_method` and `allows`
against the manifest permissions. The bridge I/O thread frames lines and
posts pane events with the window lifetime ID and `PaneId` to the UI
thread (the owner of `Session`), which answers and sends the reply back.
The same I/O thread sends queued events. Methods:
`context.pane`, `pane.type`, `pane.run`, `pane.keys`, `workspace.list`,
`workspace.open`, `workspace.focus`, `workspace.close`, `workspace.zoom`,
`dialog.confirm`, `dialog.message`, `notify`, `events.subscribe`
(`command_finished`, `focus_changed`, `pane_closed`, `theme_changed`).
`workspace.close` only closes panes the extension opened.

The agent (`boeing240/tking-agent`) is a separate Rust crate installed as
an extension: inline TUI, OpenAI/Anthropic SSE providers over WinHTTP, tools,
permissions through `dialog.confirm`, JSONL sessions, MCP and LSP stdio
clients, subagents, skills and memory. Its bridge client keeps all pipe I/O
in one thread because a synchronous Windows named pipe serializes reads and
writes per file object.

During agent mode the pane shows a separate VT for agent frames while the
original shell VT continues to receive its PTY output and answer queries.
The shell screen becomes visible again when the agent leaves
([ADR 0029](decisions/0029-live-shell-behind-agent.md)).

## State, scrollbar and translucency

- `crates/core/src/state.rs` owns the `%APPDATA%\tking\state` format
  (version 1, line-based `key = value`, atomic write): window geometry and
  the workspace snapshot (`active-tab`, `tab = <focused> <tree>` with
  `leaf "cwd"` and `[H|V ratio first second]`). `fit_to_work_area` validates
  a saved rectangle against the monitor's work area on restore. The app
  saves on a clean exit (`State::save_state`) and restores geometry,
  workspace and per-pane cwds in `State::new`; `window-save-state` and
  `session-restore` gate the two halves.
- `SplitTree::shape`/`from_shape` and `Workspace::snapshot`/`restore`
  (`TreeShape`, `TabSnapshot`, `WorkspaceSnapshot`, `RestoredWorkspace`)
  keep `crates/core` OS-free.
- The scrollbar is a pure layout in `crates/ui/src/frame.rs`
  (`scrollbar_layout`, `ScrollbarLayout::hit` with `Thumb` and
  `Track(fraction)`), drawn in the overlay layer as a rounded translucent
  thumb with no track at rest; hovering the bar adds a faint track and
  brightens the thumb (`PaneView.scrollbar_hover`, `State::scrollbar_hover`).
  The app turns drags into `Session::scroll_to(row)` (a `vt-sys` wrapper over
  `ghostty_terminal_scroll_viewport`).
- Hover, tab-switch and scrollbar transitions are eased in the app's
  `Motion` (`crates/app/src/app.rs`, 120 ms ease-out, 16 ms frames while a
  transition runs; `about_to_wait` returns the next frame deadline and none
  at rest). `animations = false` snaps every weight to its target. The UI
  crate only receives the 0..=1 weights (`HeaderMotion`,
  `PaneView.scrollbar`/`scrollbar_hover`); mouse hit-testing keeps using
  the immediate hover state.
- The window is `with_transparent(true)` and
  `with_no_redirection_bitmap(true)` (ADR 0031: no GDI surface, so an
  enlarged window keeps no stale white rectangle) and presents through
  DirectComposition (`CreateSwapChainForComposition`, premultiplied alpha,
  `FLIP_SEQUENTIAL`). The clear color carries `background-opacity`; shaders
  output premultiplied colors and the blend is `ONE / INV_SRC_ALPHA`; base
  solids scale by opacity, overlay solids stay opaque. `background-image` is
  decoded by WIC (`crates/app/src/background.rs`) and cover-fitted into a
  quad with `background-image-opacity`; `background-blur` sets the Windows 11
  system backdrop (`DWMWA_SYSTEMBACKDROP_TYPE = DWMSBT_TRANSIENTWINDOW`).
  `apply_config` diffs opacity, image and blur for hot reload.

## Quick terminal and single instance

- `App` keeps `HashMap<WindowId, State>` with `Role::Main` and `Role::Quick`;
  output events are routed by pane, instance and update events to the main
  window, and `about_to_wait` takes the earliest deadline of every window.
  The quick window is a skip-taskbar, undecorated window hidden at creation,
  placed in the top half of the work area of the monitor under the pointer,
  with `Ui::set_header_height(0)` and `Frame.header = None`. It never saves
  or restores state, ignores `new_tab`, hides on close and hides on focus
  loss when `quick-terminal-autohide` is on.
- `crates/app/src/hotkey.rs` registers the `global:` binding with
  `RegisterHotKey(None, …)` on its own message-loop thread and turns
  `WM_HOTKEY` into `UserEvent::ToggleQuickTerminal`; a config reload sends
  the new chord and wakes the thread with `PostThreadMessageW(WM_APP)`.
- `crates/app/src/instance.rs` claims a `Local\boeing240-tking` mutex; the
  loser writes `Activate` or `NewTab` to `\\.\pipe\boeing240-tking` and
  exits 0. The first instance listens on a thread and forwards the command
  through the event-loop proxy.

## Input

- The app turns a winit `KeyEvent` into a `tking_core::KeyInput`: physical key
  (with a logical fallback when the platform reports no scan code, and numpad
  navigation keys when NumLock is off), modifiers, press/release/repeat, and
  the layout text from `event.text` with control characters dropped.
- `Session::key` syncs the `KeyEncoder` from the terminal and encodes, so the
  program's cursor-key, `modifyOtherKeys` and Kitty keyboard state decide the
  bytes. Bindings from the config are resolved before encoding; a bound chord
  never reaches the program, and keys go to the focused pane only. A plain
  `Ctrl+C` is the exception: with a selection it copies, without one it
  reaches the program as `^C` (ADR 0028).
- A left click focuses the pane under the pointer before starting a selection;
  the tab strip is hit-tested first (left activates, middle closes). The wheel
  scrolls the pane under the pointer.
- IME composition is enabled with `set_ime_allowed(true)`; `Ime::Commit` text
  is written to the pty as literal input.
- Paste reads the clipboard in `crates/app` (opening it with a doubling
  retry delay while another process holds it) and goes through
  `ghostty_terminal_paste`, which applies bracketed paste and refuses text
  that could inject commands unless the caller allows it. On `Unsafe` the
  app trims trailing whitespace and retries, because a copied line often
  ends with a line break; still unsafe text asks `dialog::confirm_paste`
  and pastes only after consent. A clipboard without text (a screenshot, say)
  does nothing rather than raising a dialog: omo pastes images on its own
  `Alt+V` binding, and `Ctrl+V` with nothing to paste stays silent.
- The find bar, when focused, takes bare printable text, `Backspace`,
  `Enter`/`Shift+Enter` and `Escape` before popup shortcuts and bindings.
  Chords with Ctrl, Alt or Super bypass search input.
- A visible command popup uses `Ctrl+Up`/`Ctrl+Down` for selection, `Tab` to
  replace the input without running it, and `Escape` to dismiss. If the
  layout cannot display a row, popup shortcuts do not capture shell input.

## Selection and scrollback

- A mouse press tracks the anchor as a `GhosttyTrackedGridRef`, so it survives
  output arriving during the drag; drags install a `GhosttySelection` with
  `GHOSTTY_TERMINAL_OPT_SELECTION`; double and triple clicks select a word or
  a line through the library. The library keeps the installed selection as
  tracked cells, so it follows the text across output, scrollback and
  resize/reflow.
- Finishing a selection (drag release, word or line click) captures its text
  in the session; `selection_text()` returns that capture, so a TUI that
  repaints the selected cells in place (omo redraws its input row on every
  keystroke) does not change what Copy returns. A drag still in progress
  formats the live cells.
- Copy formats the selection with the library formatter (plain text,
  trimmed), and the clipboard write is a platform concern.
- The scene builder asks the session which viewport cells are inside the
  selection: it paints the selection background and switches default text to
  the selection foreground. Explicitly colored text keeps its hue while its
  contrast on the fill is at least 4.5:1; otherwise it takes the most readable
  of the selection foreground, white and black. Search matches use a softer
  cursor-tinted fill, and the selected match uses the selection pair plus a
  cursor-colored box. A block cursor draws the glyph under it in `cursor-text`
  (contrast-guarded), so the character stays readable; bar, underline and
  hollow cursors use a 2 logical px stroke.
- The wheel, `Shift+PageUp/PageDown` and `Ctrl+Shift+Home/End` move the
  viewport with `ghostty_terminal_scroll_viewport`; input returns it to the
  active area.

## Search, links and clipboard

- `crates/vt-sys::search::Search` wraps `GhosttySearch`. `Session` owns one
  and exposes `search_set` (needle + one feed), `search_step` (up to N ticks,
  feeding when the library asks), `search_progress`, `search_navigate` and
  `search_clear`. The app spends at most 2 ms per frame on `search_step` and
  keeps asking the loop back with `WaitUntil` while the status is not
  `COMPLETE`, so a 10k-line scrollback is scanned over several frames.
- `Session::search_cells` turns `VIEWPORT_MATCHES` and the selected match
  into a `Vec<u8>` of 0/1/2 per viewport cell; the scene builder gives 1 the
  soft cursor-tinted fill and 2 the selection colors with a cursor-colored
  box. The selected match is captured as viewport coordinates right after
  a selection or a feed, because a `GhosttySelection` snapshot dies on the
  next mutating terminal call.
- `ui::frame::find_bar_layout` owns the bar's geometry (360 × 30 logical px,
  inset 8 px in the top-right of the focused pane) and `hit` is the one
  hit-test for clicks. The bar is an overlay: it never resizes the grid, and
  it is drawn after the pane loop.
- Links: `Session::hyperlink_at` reads `HAS_HYPERLINK` and
  `ghostty_grid_ref_hyperlink_uri` (capped at 2 KiB) first, then scans the
  row with `core::links::url_at`. Only `http`, `https` and `mailto` pass
  `core::links::openable`; the app checks again before `ShellExecuteW`, and
  the pointer becomes a hand while Ctrl is held over a link.
- OSC 52: `core::clipboard::{Clipboard, ClipboardPolicy}` decide, the app
  implements the trait with Win32. `clipboard-write` defaults to `allow`,
  `clipboard-read` to `deny`; a denied request is answered `DENIED`.

## Shell integration and notifications

- `crates/vt-sys` wraps the library's shell-integration callbacks:
  `semantic_prompt` (OSC 133 `A`/`B`/`C`/`D`, with the exit code, the command
  line, and the cursor `(x, y)` and scroll offset at the moment of the mark),
  `desktop_notification` (OSC 9 / 777), `progress` (OSC 9;4) and `reset`
  (RIS). `Terminal::cursor_at_prompt()` reads the library's cursor state.
- `Session` drains those callbacks into `SessionEvent`s (`Bell`, `Reset`,
  `Notification`, `Progress`, `CommandFinished`) and keeps the shell's
  bookkeeping: `prompt_rows` (absolute rows where `A`/`B` arrived),
  `exit_marks` (absolute row of the input start → exit code),
  `input_abs_row`/`input_start_col` (from `B`) and the running command
  (from `C`, with its start time). `prompt_marks()`, `working_dir()`,
  `cursor_at_prompt()`, `move_cursor_to()` and `jump_to_prompt()` read that
  state; nothing in `crates/core` touches Windows.
- The marks are session state rather than cell state on purpose: Windows
  PowerShell clears the screen on its first prompt after sending the marks
  for it, which erases the cells' semantic content. A marked row whose first
  cell is blank is skipped, so a `cls` leaves no bars behind.
- `crates/app` reacts: a gutter bar per prompt row (neutral or red), a tray
  balloon for OSC 9 / 777 and for a command that outlived
  `notify-on-command-finish-after`, `ITaskbarList3` progress for the focused
  pane, `MessageBeep` for BEL, click-to-move through `Home`/arrows, and a tab
  title that ignores a title that is only the shell's executable path.
- `shell::inject` appends `-NoExit -EncodedCommand <base64 UTF-16LE>` with the
  embedded PowerShell integration to a `powershell`/`pwsh` command that has
  none of its own; the script writes `9;9` and `133;A` from the prompt
  function before the prompt text and `133;D`/`133;B` from a
  `PSConsoleHostReadLine` wrapper after it, because `133;A` starts a fresh
  line. See ADR 0018.

## Config

`crates/core/src/config.rs` parses a Ghostty-syntax subset into a `Config`.
One function, `Config::set(name, value)`, serves every source — the file, an
included file and a `--name=value` flag — so a new key needs neither CLI code
nor a second parser. `ConfigLoad::load(path)` reads the file and every
`config-file` it includes (`?path` optional, a relative path against the
including file, `~` and `%VAR%` expanded, a visited set for cycles and a
depth cap of 16) and returns the config, `ConfigError { file, line, message }`
and the files it touched. `Config::to_text` prints the same syntax back and
round-trips through `parse`.

`window-padding-x` defaults to 26 logical pixels and `window-padding-y` to 4.
An unset axis inherits the other axis when it is set, preserving older
single-key configs. The UI scales these values, then uses them for pane
minimums, grid origins, hit-testing and popup placement. If a pane is too
small to fit its first cell with the configured padding, it uses less padding.

Later lines win, the theme included: `theme = X` resolves and replaces the
whole theme at its line, so a `background` after it overrides the theme and
one before it does not. `theme = light:X,dark:Y` is kept as
`Config::theme_pair`; `crates/app/src/system_theme.rs` reads
`HKCU\...\Themes\Personalize\AppsUseLightTheme` (the one registry read in the
app layer, since `crates/core` must not touch OS APIs) and
`Config::resolve_system_theme` picks the pair member and re-applies the color
lines kept in `ThemeOverrides`.

Themes are files. `build.rs` compiles `crates/core/themes/*.conf` into a
table: tking's default `tking-glass` and 75 Ghostty themes vendored from
iTerm2-Color-Schemes (MIT, commit recorded in the catalog README).
`%APPDATA%\tking\themes` holds user themes,
resolved first and named by file name. `theme::parse_theme` understands
`background`, `foreground`, `cursor-color`, `cursor-text`, `selection-*` and
`palette = N=#rrggbb`, and takes omitted keys from Dracula.

`crates/app` reads `%APPDATA%\tking\config` (or `--config-file`), prints
`file:line: message` for bad lines and keeps the running config. While the
window runs, `about_to_wait` stats the recorded files once a second and
`State::reload_config` diffs the new `Config` against the old one: font,
padding and colors go to `Ui`, the theme to `Ui`, the caption and every
`Session::apply_theme`, cursor/scrollback/clipboard/Kitty to the session
setters. `command`, `shell-integration` and the config path affect new panes
only. `ctrl+shift+,` forces the reload.

## Release and updates

- `tking.exe` is the console-subsystem CLI and launcher: `--version`,
  `--help`, `--show-config`, `--list-themes`, `--check-update` and
  `tking extension ...` run in the shell (which waits for them, and the
  interactive `[y/N]` reads the console), while opening the window spawns
  `tking-gui.exe` next to it with `DETACHED_PROCESS` and returns at once.
  `tking-gui.exe` is the window-subsystem application; the Start Menu
  shortcut, `tking-setup --launch` and `--new-tab` all reach it, so no
  console window ever appears next to the terminal.
- `cargo xtask package` builds `tking-app` in release mode, stages
  `dist/tking-<version>-x86_64-pc-windows-gnu/` (both exes, DLL, README,
  `libghostty-vt` license) and zips it; `cargo xtask setup` builds
  `crates/setup` with `TKING_SETUP_PAYLOAD` pointing at that stage, which
  embeds the files with `include_bytes!`; `cargo xtask checksums` writes
  `dist/SHA256SUMS`. `cargo xtask release` runs all three.
- `crates/setup` is a separate binary: it copies the payload to
  `%LOCALAPPDATA%\Programs\tking`, creates a Start Menu shortcut to
  `tking-gui.exe` through `IShellLinkW`, registers `HKCU\...\Uninstall\tking`, and installs
  `uninstall.exe`. Uninstall spawns a temporary helper in `%TEMP%` that
  deletes the installation after the original process exits, so the running
  executable never blocks removal. No administrator rights are needed.
- `cargo xtask sign` signs artifacts with `signtool.exe` when present and
  falls back to PowerShell's `Set-AuthenticodeSignature`. It is skipped (or
  fails with `--strict`) when no certificate is configured.
- `cargo xtask icon` rewrites the icon group of the built executables with
  `UpdateResourceW` from `assets/tking.ico`; `package` runs it on both staged
  binaries, so the zip, the installer and the shortcut carry the icon. The
  runtime window icon is embedded separately (`crates/app/src/icon.rs`).
- The update check is split: `tking_core::Version`, `parse_release`,
  `Release::installer`/`checksums` and `checksum_for` parse and compare the
  release; `crates/app::update` performs the WinHTTP GET on a background
  thread. The result changes the window title; errors are silent.
  `tking --check-update` runs the same code synchronously.
- With `auto-update = true`, `update::prepare` downloads `SHA256SUMS` and the
  `tking-setup-<version>.exe` asset with WinHTTP streaming (redirects
  enabled, 128 MB cap) into `%LOCALAPPDATA%\tking\updates`, checks SHA-256
  with `sha2` and reuses a cached file whose hash already matches. The app
  asks through `dialog::confirm_update`; accepting spawns the installer with
  `/S --wait-pid=<pid> --launch` and quits. `crates/setup` waits up to 30 s
  for `--wait-pid` before copying and `--launch` starts the installed
  `tking-gui.exe` without the interactive prompt.
- CI mirrors the local flow on `windows-latest` with the GNU host and
  MinGW, installing `libghostty-vt` through `cargo xtask dist` (no Zig), and
  publishes the zip, the installer and the checksums on a `v*` tag.

## Renderer

Windows draws with Direct3D 11 through the `windows` 0.58 bindings (ADR 0008);
wgpu is not used because it has no D3D11 backend and its DX12 path needs
`windows-link`, which cannot link on this GNU host. The renderer keeps two
pipelines — solid quads and atlas-sampled glyph quads — plus a WARP fallback
for machines without a hardware device, and presents a premultiplied
alpha DirectComposition swap chain so the window can be translucent.
`crates/ui` stays OS-free, so a macOS/Linux backend (M7/M8) consumes the same
`Scene`.

## Threading

- UI thread: window events, every `Session` (their callbacks are `!Send`),
  scene building and the D3D11 device.
- PTY reader thread: one per surface; it forwards output chunks tagged with
  the pane id to the UI thread through the winit event-loop proxy, and for a
  closed pane keeps draining the pipe to EOF without forwarding.
- Pane reaper thread: kills and drops closed panes' ptys (`ClosePseudoConsole`
  blocks until the console session is gone) and kills and waits agent
  children; `State::shutdown` drains it before exit.
- Single-instance listener thread: reads pipe commands and sends them through
  the proxy.
- Hotkey thread: owns the `RegisterHotKey` message loop and wakes on
  `WM_APP` when a reload changes the chord.
- Update thread: the startup check and installer download (WinHTTP) run off
  the UI thread and report through the proxy.
- Extension threads: one bridge reader and one writer per extension surface,
  plus catalog fetch and install/remove workers; all requests reach the
  sessions only through `UserEvent` on the UI thread.
- A render thread can be added later; the render-state snapshot is the seam.

## Vendor strategy

`libghostty-vt` is built from the official `vt-1.1.0` source tarball with
Zig 0.17.x, pinned by SHA-256 in `vendor/versions.toml`, and placed under
`vendor/` (git-ignored). Rebuild with `cargo xtask vendor` then
`cargo xtask build-vt`; `cargo xtask dist` installs the official prebuilt
Windows archive instead. `crates/vt-sys/build.rs` links the DLL import
library and stages `ghostty-vt.dll` next to the cargo output. See ADR 0004.
