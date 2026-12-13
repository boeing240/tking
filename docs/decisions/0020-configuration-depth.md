# 0020 — Configuration depth: one parser, includes, theme files, hot reload

Date: 2026-12-13
Status: accepted

## Context

M12 left the config read once by `app::load_config` from one file, so a
change needed a restart. The parser knew 27 keys and no `config-file`, the CLI
was `--version`, `--help` and `--check-update`, themes were eight hand-written
structs in `theme.rs`, and nothing followed the Windows light/dark setting.
The parity table listed all five as gaps.

## Decision

**One parser serves files, includes and the CLI.** The per-line `match` in
`Config::parse` became `Config::set(&mut self, name, value)`. `Config::parse`
stays as the in-memory wrapper the tests use; `ConfigLoad::load(path)` adds
the file walk and returns `ConfigLoad { config, errors, files }` with
`ConfigError { file, line, message }`. `config-file` is expanded and resolved
relative to the including file; `?` marks it optional, `~` and `%VAR%`
expand, a canonical-path stack catches a cycle and a depth cap of 16 catches
a pathological chain. A flag is one more call to the same function, so
`--font-size=18` and a `font-size = 18` line cannot disagree about what a
valid value is.

**Later lines win, the theme included.** A `theme` line resolves and replaces
the whole theme where it stands, and the color lines after it override it.
That is Ghostty's behavior and it makes `--theme=nord --background=#000`
predictable. The color lines are kept in a private `ThemeOverrides` so a
light/dark pair can be resolved again without re-reading the file.

**The theme keeps its source name.** `Config` carries `theme_name` (the text
after `theme =`) and `theme_pair`, so `to_text` prints the theme and only the
color lines that were written, and `parse(to_text(config)) == config`.

**System light/dark is read in `crates/app`.** `crates/core` must not import
OS APIs, so `crates/app/src/system_theme.rs` reads
`HKCU\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize\AppsUseLightTheme`
through `windows` 0.58; the app resolves the pair at startup and again when
the value changes.

**The catalog is vendored and generated, never fetched.** 75 Ghostty theme
files from iTerm2-Color-Schemes (MIT, commit `fc1d21a`) live in
`crates/core/themes/`; `build.rs` writes `builtin_themes.rs` with one
`include_str!` per file and a sorted table. A user theme is a file of theme
keys in `%APPDATA%\tking\themes`; it resolves before the catalog, its file
name is the theme name, and omitted keys come from Dracula. `THEME_NAMES`
goes away: `theme::builtin_names` and `theme::user_names` read the sources.

**Hot reload is a 1 s stat poll, not a watcher thread.** `about_to_wait`
gains `config_check_at` and every branch schedules the next check (the
unfocused branch used `ControlFlow::Wait` and would never wake). No thread,
no directory handle, and an idle window costs a handful of `stat` calls a
second. A parse error keeps the running config and prints one
`file:line: message`; a successful reload prints nothing.

**Reload applies a diff, not a restart.** `Ui` gained `set_font`, `set_padding`
and `set_colors`; `State::reload_config` compares the old and new `Config` and
calls only what changed, including `Session::apply_theme`, `set_cursor`,
`set_scrollback_lines`, `set_kitty_graphics` and `set_clipboard` on every
surface. `command`, `shell-integration` and the config path only affect new
panes. `ctrl+shift+,` (`reload_config`) forces a reload.

**CLI parsing leaves `main.rs`.** `tking_app::cli::parse` is a pure function
with unit tests: `--name=value` goes through a scratch `Config::set`, so
unknown names and values fail with the parser's own message and exit code 2;
`--config-file`, `--show-config`, `--list-themes` and the existing actions
are parsed there too. `--show-config` prints `Config::to_text`.

## Consequences

- A config can be split, a machine-specific file can be optional, and a
  one-off look does not need a file: `tking --theme=nord`.
- Theme names are data, not code: a new built-in theme is a new file, and a
  user theme needs no rebuild.
- The order of `theme` and color lines now matters, which is documented in
  the README; no shipped config sets both.
- The window keeps running with a broken config and says which file and line
  is broken, which is the difference between a reload and a crash.
- `crates/core/themes` adds ~45 KB of text to the binary; the atlas and the
  renderer are untouched.
