# tking

Cross-platform terminal emulator with a Rust frontend built on
[`libghostty-vt`](https://ghostty.org/docs/vt) (the terminal core extracted from
Ghostty). Windows first, with macOS and Linux planned.

![Glass tabs with a colour Git history in PowerShell](assets/glass-tabs.png)

## What's new in 0.15.1

The Glass header now matches its design: the tab title is 15 px with a wider
left inset, the close cross is smaller and sits further from the tab edge,
inactive titles are brighter and the window controls are 10 px. Narrow tabs
keep an ellipsis beside the cross. The terminal, its font and padding are
unchanged from 0.15.0.

## What's new in 0.15.0

Glass brings the tabs and terminal onto one surface. The active tab has a
rounded background. On narrow tabs the title shortens first to leave room
for the close button. The search bar, command suggestions and dialogs use
the current theme. Set `animations = false` to turn off the transitions.

The default grid now starts 4 logical pixels below the header, with 26 on
each side. Existing padding settings still take precedence.

![Two PowerShell panes in the Workspace tab](assets/glass-split.png)

## Status

M0–M19 are complete: a usable Windows terminal with an installer, an
update check with silent auto-update, themes, a window icon, tabs and splits,
scrollback search with links and clipboard policy, PowerShell shell
integration (prompt marks, command status, notifications, taskbar progress),
the typography work — real and synthesized bold/italic faces, a font fallback
chain, programming ligatures with `font-feature`, colour emoji with grapheme
clusters, and Kitty graphics images — the desktop extras: scrollbar,
translucency/blur/background picture, saved geometry and session restore,
single instance and a quick terminal — the command-suggestion popup, the
optional `agent` extension in its own repository (tking-agent 0.2–0.11.2:
instructions, memory, compaction, persistent shell, interactive TUI, plan
mode, subagents, bridge API 2) and agent mode inside a shell pane
(`ctrl+shift+a`, 0.14.0). Version 0.14.5 dropped the window
redirection bitmap so an enlarged window keeps no grey rectangle of its old
size, and moved background blur to the Windows 11 system backdrop; 0.14.4
fixed header dragging, agent pane sizing and chat scrollback, and ships
agent 0.11.2 in the catalog; 0.14.3 fixed live shell output in agent mode
and window pane isolation. The Windows integration regression is closed
(M20).
See [`docs/ROADMAP.md`](docs/ROADMAP.md),
[`docs/state.md`](docs/state.md), [`docs/plans/`](docs/plans/README.md) and
the per-milestone evidence in [`docs/history.md`](docs/history.md).

## Install (Windows)

Run `tking-setup-<version>.exe`. It installs for the current user only — no
administrator rights — into `%LOCALAPPDATA%\Programs\tking`, adds a Start Menu
shortcut, puts that directory on the user `PATH` (new shells pick it up) and
registers an uninstall entry.

```
tking-setup.exe                 install
tking-setup.exe /S              install silently
tking-setup.exe --dir=PATH      install elsewhere
tking-setup.exe --no-shortcut   skip the Start Menu shortcut
tking-setup.exe --wait-pid=N    wait for process N to exit before copying
tking-setup.exe --launch        start tking after installing
tking-setup.exe --uninstall     remove the installation
```

A portable `tking-<version>-x86_64-pc-windows-gnu.zip` with `tking.exe`,
`tking-gui.exe`, `ghostty-vt.dll`, `README.md`, `assets/` and the
libghostty-vt license is published next to the installer;
unpack and run `tking-gui.exe`. `tking.exe` is the console CLI and launcher:
`tking ...` commands run in the shell, and a bare `tking` starts
`tking-gui.exe` detached.

## Command line

```
tking [--config-file=PATH] [--KEY=VALUE ...]   open the terminal
tking --new-tab         open a tab in the running window
tking --check-update    ask the update endpoint for a newer release
tking --show-config     print the effective configuration
tking --list-themes     print the theme names a config may use
  tking extension list [--installed]      list catalog entries or installed extensions
  tking extension search <text>           search the catalog
  tking extension install <id> [--yes]    install from the catalog
  tking extension remove <id>             remove an installed extension
  tking extension update [<id>]           update installed extensions
tking --version         print the version
tking --help            print usage
```

Every config key is also a flag: `tking --font-size=18 --theme=nord` opens one
window with those values, and an override wins over the file.
`--config-file=PATH` reads another file, and `--show-config` prints what the
file, the includes and the flags add up to in the same `key = value` syntax.

tking is single-instance: a second launch activates the running window and
exits; `tking --new-tab` asks it to open a tab instead.

The app checks for a newer release on startup in the background and appends
`— update X available` to the window title. With `auto-update = true` it
also downloads the release installer (`tking-setup-<version>.exe`), verifies
its SHA-256 against the release's `SHA256SUMS`, asks with a themed dialog and
installs silently, then restarts into the new version. Configure it in
`%APPDATA%\tking\config`:

```
update-check = true
auto-update = false
update-url = https://api.github.com/repos/boeing240/tking/releases/latest
```

## Appearance

The config file also sets the look; the default is Tking Glass, with
Cascadia Mono at 16 px when installed, 26 px horizontal and 4 px vertical
padding, and a bar cursor:

```
theme = tking-glass             # any name from `tking --list-themes`
theme = light:catppuccin-latte,dark:catppuccin-mocha   # follow Windows
font-family = Cascadia Mono, Consolas   # tried in order; defaults when missing
font-family-bold = Cascadia Code       # optional per-style overrides
font-family-italic = Cascadia Code
font-family-bold-italic = Cascadia Code
font-feature = -calt           # liga/calt/clig are on; -tag turns one off
kitty-image-protocol = detect  # detect, enabled or disabled
font-size = 16
window-padding-x = 26
window-padding-y = 4
cursor-style = bar              # bar, block, underline, block_hollow
cursor-blink = false
```

Padding is measured in logical pixels: X sets the left and right sides,
Y sets the top and bottom. When only one key is set, its value applies to
both axes, as in older configs. With both keys present, each sets its own
axis independently.

Individual colors override the theme: `background`, `foreground`,
`cursor-color`, `selection-background`, `selection-foreground` (any
`#rgb`/`#rrggbb`) and `palette = 0=#rrggbb` for the 16 ANSI slots. A
`font-family` line takes a comma-separated list and repeated lines append to
it; the terminal uses the first installed family, and a codepoint that family
lacks falls through the rest of the list. A family with no bold or italic
face gets a synthesized one. `font-feature` sets OpenType features on top of
the built-in `liga`, `calt` and `clig`: `-calt` turns ligatures off, `+ss01`
turns a stylistic set on, `zero=2` passes a value. `kitty-image-protocol`
gates Kitty graphics images (`disabled` stores nothing). On Windows the
images reach the terminal only where ConPTY forwards the program's control
strings: Windows 11 24H2 and later. The
window frame takes the theme colors too: border and header, with rounded
corners on Windows 11.

`tking --list-themes` prints `tking-glass`, the 75 Ghostty themes vendored
from iTerm2-Color-Schemes (MIT), and any theme in `%APPDATA%\tking\themes`. A user
theme is a file named `my-theme.conf` (or `my-theme`) holding `background`,
`foreground`, `cursor-color`, `cursor-text`, `selection-background`,
`selection-foreground` and `palette = N=#rrggbb`; keys it omits come from
Dracula, and the file name is the theme name. `theme = light:X,dark:Y` picks
the member that matches the Windows app theme and switches when that setting
flips.

`config-file = path` includes another file. `?path` keeps a missing file
silent, a relative path resolves against the including file, `~` and `%VAR%`
expand, and a cycle or a chain deeper than 16 files is an error.

The file is re-read about once a second while the window runs: font size,
families, features, padding, theme and colors, background opacity, image and
blur, scrollbar, cursor, scrollback, clipboard policy, Kitty images,
notifications and keybindings apply without a restart, and `ctrl+shift+,`
forces a reload. A line that does not parse keeps the
running config and prints `file:line: message` to stderr. `command`,
`shell-integration` and the config path itself only affect new panes.

## Window header

The window draws its own header instead of a Windows caption: the tabs, a `+`
button for a new tab and the minimize/maximize/close controls share one row in
the theme colors; the active tab has a rounded background that stands out from
that surface, and its title shortens first on narrow tabs so the close button
stays reachable. Drag
the window by empty header space, double-click the header to maximize, and
resize from the window edges; the pointer changes shape over tabs, the
buttons and the edges. The close control asks before it kills a running
child.

## Window title

The window is called `tking` by default instead of showing the shell's exe
path. Set another title, or let the running program name the window through
OSC 0/2:

```
title = my shell
title-from-shell = true
```

With `title-from-shell = true` an OSC title wins and `title` is the fallback
when the program sets none. The title names the tab and the taskbar entry;
the header shows the tab titles instead.

The icon ships in `tking-gui.exe` and `tking.exe` (window, taskbar, Start Menu
and Explorer) and in the window itself; it is drawn once by
`assets/make-icon.ps1` into `assets/tking.ico`.

## Window and desktop

The window background can be translucent, blurred or carry a picture behind
the grid, and a scrollbar appears at the right edge of a pane with
scrollback (drag the thumb or click the track):

```
background-opacity = 0.94     # 0.0..1.0, use 1.0 for an opaque background
background-blur = true        # system acrylic where Windows provides it
background-image = C:\Pictures\bg.png   # cover-fitted picture behind the grid
background-image-opacity = 1.0
scrollbar = true
animations = true            # 120 ms hover, tab and scrollbar transitions
```

Geometry and the session — tabs, splits and each pane's working directory —
are saved to `%APPDATA%\tking\state` on a clean exit and restored on the
next start. A saved window that no longer fits its monitor falls back to the
default placement, and a restored pane whose directory is gone starts in the
default one:

```
window-save-state = always    # always or never
session-restore = true
```

The quick terminal is a borderless drop-down docked to the top half of the
monitor under the pointer, with its own shell and no header. `ctrl+backquote`
toggles it from any application; the chord is registered with Windows, so
only `toggle_quick_terminal` may carry the `global:` prefix:

```
keybind = global:ctrl+backquote=toggle_quick_terminal
keybind = global:alt+grave=toggle_quick_terminal
quick-terminal-autohide = true   # hide when it loses focus
```

Closing the quick terminal hides it and the process keeps running. A second
`tking` launch activates the running window; `tking --new-tab` adds a tab
there.

## Shell

tking starts Windows PowerShell (`powershell.exe`) in your home directory, so
`ls`, `cat`, `rm` and the other PowerShell aliases work out of the box. Pick
another shell with `command` in the same config file:

```
command = pwsh -NoLogo
command = cmd.exe
command = "C:\Program Files\PowerShell\7\pwsh.exe" -NoLogo
```

The value is a command line; double quotes keep a path with spaces together.
If PowerShell cannot start and no `command` is set, tking falls back to
`cmd.exe`.

## Shell integration and notifications

PowerShell 5.1 and 7 start with a small integration that tells tking where
prompts are, which command ran and how it ended. Every prompt gets a thin
bar in the left padding — grey while it waits, red when the command that
started there failed — and `ctrl+shift+up`/`down` jump to the previous and
next prompt in the scrollback. The tab is named after the directory instead
of `powershell.exe`, and a plain click inside the command line moves the
shell's cursor to the clicked column.

Programs can also talk to the window: OSC 9 / OSC 777 raise a Windows
notification, OSC 9;4 drives the taskbar progress bar, and a command that
ran for a while reports how it finished. BEL rings the system sound.

```
shell-integration = true            # inject the PowerShell integration
bell = audible                      # or none
notify-on-command-finish = unfocused # never, unfocused or always
notify-on-command-finish-after = 5s  # shorter commands stay quiet
desktop-notifications = true        # OSC 9 / OSC 777
progress-style = true               # OSC 9;4 on the taskbar
```

The marks are plain OSC 133 sequences, so any shell that emits them — fish,
zsh, bash with the Windows Terminal script — gets the bars and the jumps
with nothing from tking. tking only injects its own script into PowerShell,
and never when the command line already runs one of your own.

## Tabs and splits

`ctrl+shift+t` opens a tab and `ctrl+shift+w` closes the focused surface: its
pane first, then its tab, then the window. `ctrl+shift+o` splits right,
`ctrl+shift+e` splits down, `ctrl+alt+arrows` moves focus between panes and
`alt+shift+arrows` resizes the split. `ctrl+shift+enter` zooms the focused
pane and back.

| Keys | Action |
|---|---|
| `ctrl+shift+t` | new tab |
| `ctrl+shift+w` | close surface |
| `ctrl+shift+o` / `ctrl+shift+e` | split right / down |
| `ctrl+alt+left/right/up/down` | focus a split |
| `alt+shift+left/right/up/down` | resize a split |
| `ctrl+shift+enter` | toggle split zoom |
| `ctrl+shift+a` | toggle agent mode in the focused pane |
| `ctrl+tab` / `ctrl+shift+tab` | next / previous tab |
| `ctrl+shift+right` / `ctrl+shift+left` | next / previous tab |
| `ctrl+shift+up` / `ctrl+shift+down` | previous / next prompt |
| `alt+1` … `alt+8`, `alt+9` | tab N, last tab |

A tab is named after the shell's OSC title (truncated to the tab width); a
title that is only the shell's own executable path is ignored in favour of
the working directory, and a surface whose process exited shows `(exited)`. Closing a surface whose
process still runs asks first; turn that off with
`confirm-close-surface = false`. Every action is also a `keybind` action
under Ghostty's name, e.g. `keybind = ctrl+shift+o=new_split:right` or
`keybind = alt+shift+right=resize_split:right,10`. Search actions are
`search`, `navigate_search:next|previous` and `end_search`.

## Search, links and clipboard

`ctrl+shift+f` opens the find bar in the top-right of the focused pane and
focuses it; it never resizes the grid. Typing searches the scrollback and
the screen incrementally — the counter reads `…` while a large history is
still being scanned — and every match is highlighted, with the selected one
boxed. `Enter` steps toward older matches, `Shift+Enter` toward newer ones,
and `Escape` closes the bar and drops the highlights. A click in the pane
moves typing back to the shell and leaves the bar open; `ctrl+shift+f`
focuses it again.

| Keys | Action |
|---|---|
| `ctrl+shift+f` | open, close or focus the find bar |
| `ctrl+shift+g` / `ctrl+shift+p` | next / previous match |
| `enter` / `shift+enter` in the bar | next / previous match |
| `escape` in the bar | close the bar |

`Ctrl+Click` on an OSC 8 hyperlink opens it in the default browser, and the
same works for a plain `https://…`, `http://…` or `mailto:…` printed as
text. The pointer becomes a hand over a link while Ctrl is held. Only those
three schemes are ever opened: anything else in terminal output is ignored.

Programs may write the clipboard with OSC 52 by default; reading it is
denied unless the config allows it. A denied request is answered `DENIED`,
so the program knows.

```
clipboard-write = allow   # or deny
clipboard-read = deny     # or allow
```

`ctrl+c` copies the selection when there is one and otherwise goes to the
program as `^C`; `ctrl+shift+c` and `ctrl+insert` always copy. `ctrl+v`,
`ctrl+shift+v` and `shift+insert` paste. A multi-line paste into a program
without bracketed paste asks first, and trailing whitespace is trimmed before
pasting. A clipboard without text (a screenshot, say) does nothing on
`ctrl+v`: omo pastes images with its own `alt+v`. A default binding can be
dropped with `keybind = ctrl+v=unbind`.

## Extensions

Extensions are native programs installed under
`%APPDATA%\tking\extensions\<id>\` with a `manifest.json` and one or more
surfaces; nothing is installed by default. `ctrl+shift+x` opens the manager,
which fetches the catalog `extensions/index.json` from the tking repository
and lists every entry with its installed state and `Install`, `Remove`,
`Update` and `Close` actions. Installing asks for consent to the extension's
documented permissions (`terminal.read`, `terminal.input`, `workspace`,
`dialogs`, `notify`), downloads the zip, checks its SHA-256, validates the
manifest and unpacks it into place. The same operations are available from
the command line:

```
tking extension list [--installed]
tking extension search <text>
tking extension install <id> [--yes]
tking extension remove <id>
tking extension update [<id>]
```

An extension surface is a floating pane with a kind: the action
`extension:<id>[.<surface>]` focuses a matching pane in the active tab or
opens an overlay pane on the right and links the new pane to it; the
terminal underneath keeps its grid and is never resized (ADR 0024). The
surface program receives `TKING_SURFACE`, `TKING_PANE`, `TKING_BRIDGE`,
`TKING_BRIDGE_TOKEN` and the theme colors, and talks to tking over a private
named pipe (context of the linked pane, typing into it, opening panes, themed
dialogs, notifications and events). A manifest's `default_keybind` adds a
second binding layer when the action and chord are free, and extension panes
survive a restart through an `ext "<id>.<surface>"` token in the saved state;
if the extension is removed the pane falls back to the shell. Point tking at
another catalog with `extension-catalog = URL` in the config or
`--extension-catalog=URL`.

### Agent extension

The `agent` extension ([`boeing240/tking-agent`](https://github.com/boeing240/tking-agent))
is an AI agent in a tking pane: install it from the manager or with
`tking extension install agent --yes`, then press `ctrl+shift+a` to open it
as an overlay pane on the right without resizing the terminal. It reads the
linked pane's working directory,
viewport and selection, calls OpenAI-compatible or Anthropic endpoints, and
works through tools — files, search, shell, subagents, skills, memory, MCP
servers and LSP diagnostics — with a permission dialog in tking for
mutating tools. Configure providers, permissions, MCP and LSP servers in
`%APPDATA%\tking-agent\config.json` and store API keys in Windows Credential
Manager with `agent --set-key openai` (or `TKING_AGENT_KEY_<PROVIDER>`). The
agent is optional and never installed automatically.

Press `ctrl+shift+a` in a plain shell pane to switch that same pane to
**agent mode**: tking keeps the shell behind the alternate screen and starts
`agent.exe --agent-mode` as the pane's bridge child. The agent draws its TUI
as `agent.frame {ansi}` commands fed into the pane's VT and receives keys,
paste and resizes as `agent.input` commands (`key` carries the numeric
Ghostty key code, modifier bits, layout text, action and unshifted char).
Pressing `ctrl+shift+a` again, the agent's `agent.exit` or a closed pipe kills
the agent, leaves the alternate screen and hands the pane back to the shell
with its screen and input; closing the pane or tab kills the agent too.

## Layout

```
crates/core    platform-independent session logic (no OS APIs)
crates/vt-sys  hand-written FFI bindings to libghostty-vt + build script
crates/font    font discovery, shaping, glyph rasterization
crates/ui      render state -> scene (quads, glyphs), OS-free
crates/app     winit window, D3D11 renderer, PTY wiring, clipboard, update check
crates/dialog  themed modal dialogs shared by the app and the installer
crates/setup   per-user Windows installer
crates/pty     ConPTY shell launcher
xtask          cargo-xtask: vendor / build-vt / dist / package / icon / setup / sign
vendor         versions.toml (pins); dist/ and build/ are generated
docs           state, roadmap, architecture, decisions (ADRs)
```

## Development

Requirements:

- Rust: any recent `rustup`; `rust-toolchain.toml` pins the GNU host
  (`x86_64-pc-windows-gnu`) — no Visual Studio needed.
- Zig **0.17.x** for building `libghostty-vt` from source (found on `PATH`,
  via `TKING_ZIG`, or in `%LOCALAPPDATA%\zig\zig-x86_64-windows-0.17.0`).
- `curl` and `tar` (both ship with Windows 10+).

```sh
cargo xtask vendor       # download + verify + unpack libghostty-vt 1.1.0
cargo xtask build-vt     # zig build into vendor/build/libghostty-vt
cargo test               # links against the vendored library
cargo run -p tking-app   # debug build with the window
```

`cargo xtask dist` installs the official prebuilt Windows archive instead of
building from source; `cargo xtask vendor-status` shows what is in place.

## Release

```sh
cargo xtask release      # release build -> dist/*.zip, dist/tking-setup-*.exe, SHA256SUMS
cargo xtask sign --strict dist/*.exe
```

Signing needs `TKING_PFX` + `TKING_PFX_PASSWORD`, `TKING_CERT_SHA1` or
`TKING_CERT_SUBJECT`; without a certificate the command reports that signing
was skipped. `signtool.exe` is used when available, otherwise PowerShell's
`Set-AuthenticodeSignature`. The release workflow builds a draft on a `v*`
tag or a manual run. After verifying the draft ZIP, installer and checksums,
run the same workflow with `publish=true` to publish without rebuilding.

## Licensing

`tking` is an independent project. It is not affiliated with or endorsed by the
Ghostty project and does not use Ghostty branding. `libghostty-vt` is MIT
licensed; its license is redistributed with the vendored sources and in the
release archive.
