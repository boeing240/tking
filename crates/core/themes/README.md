# Theme files

`tking-glass.conf` is tking's own default theme. The other `.conf` files are
copies of Ghostty themes from
[mbadolato/iTerm2-Color-Schemes](https://github.com/mbadolato/iTerm2-Color-Schemes)
at commit `fc1d21af4bdca222fcff1ec7f0e65c97094edd4e` (2026-12-10), directory
`ghostty/`, licensed MIT (see `LICENSE-iTerm2-Color-Schemes`). The file name is
the theme name a config writes after `theme = `; a few were renamed so the
names tking shipped before 0.9.0 (`dracula`, `nord`, `one-dark`, …) keep
working.

`crates/core/build.rs` reads this directory and writes the catalog table, so a
new file is a new theme. Keys the theme parser understands: `background`,
`foreground`, `cursor-color`, `selection-background`, `selection-foreground`
and `palette = INDEX=#RRGGBB`; `cursor-text` is accepted and ignored, and any
other key is an error.
