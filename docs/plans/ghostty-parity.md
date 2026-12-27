# Ghostty parity — what tking lacks and in which order to add it

Status: superseded, 2026-12-12. Proposal: the gap table is the snapshot of
that date. M8–M15 shipped (see `docs/ROADMAP.md`); what remains is in the
ROADMAP backlog. Grounded in
<https://ghostty.org/docs/features> and <https://ghostty.org/docs/config/reference>
(read 2026-12-12) plus the state of `crates/*` at the time.

Ghostty is liked for four things: it looks and feels like a native app, it is
fast and correct (GPU rendering, Unicode, ligatures), it has the daily-use
ergonomics (tabs, splits, search, shell integration, quick terminal), and its
configuration is small but complete (themes, keybinds, hot reload). tking has
the rendering core and the release pipeline; it is missing most of the
ergonomics.

## What tking has today

- One window, D3D11 rendering, reflow on resize, DPI scaling.
- Themes (8 built-in), font family/size, padding, cursor style/blink, dark
  title bar.
- Keyboard through the library's `KeyEncoder` (layout text, IME commits,
  Kitty keyboard protocol on the encoder side), a small keybind set
  (paste/copy/scroll/font size/quit).
- Selection with word/line gestures, copy/paste, scrollback (10k lines).
- Config: Ghostty syntax, a subset of keys; startup only.
- Installer, PATH, update *check* (no download), CI and tagged releases.

## The gap, by area

Legend: **no** = missing, **part** = partial, **yes** = done.

### Window, app identity, desktop

| Ghostty feature | tking | Notes |
|---|---|---|
| App icon (window, taskbar, exe) | **no** | title bar shows the shell exe path today |
| App name in the title / title policy | **part** | title comes from the shell's OSC title |
| Themed frame: caption colors, rounded corners | **part** | dark mode only |
| Tabs (new/close/move, titles, per-tab cwd) | **no** | biggest daily-use gap |
| Splits (right/down, focus, resize, zoom) | **no** | |
| Multiple windows | **no** | one window per process |
| Background opacity / blur / image | **no** | |
| Scrollbar UI | **no** | wheel and keys only |
| Window size/position persistence, session restore | **no** | |
| Quick terminal (global hotkey drop-down) | **no** | macOS-first in Ghostty, useful on Windows too |
| Auto-update (download + install) | **no** | check only |
| Single instance / taskbar jumplist | **no** | |

### Terminal ergonomics

| Ghostty feature | tking | Notes |
|---|---|---|
| Scrollback search (find bar, next/prev, highlights) | **yes** | find bar overlay, incremental scan |
| Shell integration (OSC 133): prompt marks, jump to prompt, command status, click-to-move cursor | **yes** | PowerShell integration; any shell that emits OSC 133 works |
| Hyperlinks (OSC 8) + Ctrl+Click open | **yes** | |
| Notifications (OSC 9/777, command finished) | **yes** | tray balloon |
| Progress bar (OSC 9;4) | **yes** | taskbar progress on Windows |
| Clipboard OSC 52 with read/write policy | **yes** | write allowed, read denied by default |
| Selection extras: block selection, copy-on-select, clear-on-typing, select-all, word chars | **part** | word/line gestures and copy only |
| Scroll-to-bottom on keystroke/output, wheel multiplier | **part** | keystroke only |
| Mouse: hide while typing, reporting toggle, shift override | **no** | |
| Bell / visual bell | **part** | `bell = audible|none` plays the system sound; no visual bell |

### Typography and graphics

| Ghostty feature | tking | Notes |
|---|---|---|
| Ligatures | **no** | shaper draws one glyph per cell |
| Bold/italic faces, synthetic styles | **part** | bold is a 1 px offset copy, no italic |
| Font features / variations | **no** | |
| Font fallback list, per-codepoint fonts | **no** | one face for everything |
| Emoji fonts, grapheme clustering (ZWJ, flags, skin tones) | **no** | wide cells only |
| Kitty graphics protocol | **no** | backlog item |
| Synchronized rendering (DEC 2026) | **part** | depends on the library snapshot; not verified |

### Configuration and CLI

| Ghostty feature | tking | Notes |
|---|---|---|
| Hot reload (`ctrl+shift+,`) | **yes** | 1 s stat poll, diffed into the window |
| `config-file` includes, `?optional` | **yes** | relative paths, `~`, `%VAR%`, cycle and depth guards |
| Every key as a CLI flag (`--theme=…`) | **yes** | `--name=value` through the same parser |
| Custom theme files, `+list-themes` | **yes** | 75 built-in Ghostty themes plus `%APPDATA%\tking\themes` |
| Light/dark auto theme by system setting | **yes** | `theme = light:X,dark:Y`, live switch |
| Full keybind action set (tabs, splits, search, reload, …) | **part** | 11 actions |
| `+show-config`, `+list-fonts` style CLI tools | **part** | `--show-config`; no font list |

Not applicable on Windows for now: AppleScript, proxy icon, Quick Look,
secure keyboard entry, native macOS tabs.

## Proposed order

Each milestone is a version (minor bump; fixes inside it bump patch), and each
ends with tests, a manual check and a release.

### M8 — Window chrome and identity (`0.3.0`)

App icon everywhere, `tking` in the title instead of the shell's exe path,
themed caption colors and rounded corners. Plan: `docs/plans/m8-window-chrome.md`.

### M9 — Tabs and splits (`0.4.0`)

A tab strip and a split tree, per-surface PTY and session, focus and resize,
close confirmation, tab titles from the shell, `new_tab`/`new_split`/`close`/
`goto_tab`/`resize_split`/`toggle_split_zoom` keybinds. This is the largest
single item and the one Ghostty users name first.

### M10 — Search, links, clipboard (`0.5.0`)

Find bar over the scrollback with match highlight and next/prev; OSC 8
hyperlinks with Ctrl+Click and a URL regex; OSC 52 read/write behind an
explicit consent policy (default: write allowed, read denied).

### M11 — Shell integration and notifications (`0.7.1`)

PowerShell (5.1 and 7) integration that emits OSC 133 prompt marks: jump to
previous/next prompt, command exit status, current directory in the tab title,
click-to-move cursor; command-finished notifications (toast) and bell; OSC 9;4
progress in the taskbar.

### M12 — Typography and graphics (`0.8.0`)

Ligatures and font features in the shaper, real bold/italic faces with
synthesis fallback, font fallback list per codepoint, emoji and grapheme
clustering, Kitty graphics protocol for images.

### M13 — Configuration depth (`0.9.0`)

Hot reload, `config-file` includes, every key as a CLI flag, custom theme files
plus a bundled catalog, `+list-themes`/`+show-config`, light/dark auto theme.

### M14 — Desktop extras (`0.10.0`)

Background opacity/blur/image, scrollbar, window geometry persistence,
session restore (tabs + cwd), quick terminal on a global hotkey, single
instance and taskbar jumplist, auto-update with download and install.

Accessibility (UI Automation exposure for screen readers) is not a milestone
of its own; it starts with M9 because a custom-drawn tab strip must expose
names and actions.

## Open questions for the owner

1. **Tabs before search?** Ghostty users usually name tabs/splits first, but
   search is cheaper. The plan above does tabs first.
2. **Custom title bar or native frame?** Decided in M8: the native frame keeps
   drag, snap and resize for free; a custom one is needed for a tab strip in
   the caption (Ghostty-style). The recommendation is native frame in M8, tab
   strip under it in M9, revisit a custom caption afterwards.
3. **Theme catalog size.** Ghostty ships hundreds of themes. tking can bundle
   a generated catalog from the Ghostty theme files (MIT) in M13; until then
   8 built-ins are enough.
