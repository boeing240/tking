# M8 — Window chrome and identity (`0.3.0`)

Status: done, 2026-12-12. Milestone M8 closed; see `docs/ROADMAP.md`.

The window works but looks like a bare frame: the title bar shows the shell's
exe path (`C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe`), there
is no icon anywhere, and the frame is only half themed (dark mode, no caption
colors, no rounded corners).

## Goal

The window reads as a product: an icon in the taskbar, the Start Menu
shortcut and Explorer; `tking` as the window title; a frame whose caption
matches the theme; rounded corners on Windows 11.

## Decisions

1. **Native frame in M8.** Drag, snap layouts, resize borders, maximize and
   the system menu come free. A custom client-side caption is only needed for
   a Ghostty-style tab strip in the title bar; that is M9's problem, and this
   milestone leaves room for it by keeping the terminal grid out of the
   caption area.
2. **Title policy is config, default `tking`.** `title = <string>` sets the
   window title; `title-from-shell = false` decides whether an OSC 0/2 title
   from the running program replaces it. The shell's exe path is what the
   user sees today; with the default it never appears.
3. **The icon has one source file.** `assets/tking.ico` (16/32/48/256) is
   generated once from a small PowerShell drawing script and committed. The
   app embeds the bytes (`include_bytes!`) and sets the window icon at
   startup, so the taskbar button and Alt-Tab entry carry it in every build.
4. **The exe icon is patched after the link.** This host has no `windres`
   (the GNU toolchain ships only `ld`, `dlltool` and `objcopy`), so the icon
   cannot be compiled from a `.rc` at build time. `xtask` gains an `icon`
   step that calls `BeginUpdateResourceW`/`UpdateResourceW` on the built
   `tking.exe` and replaces the icon group; `xtask package` and
   `xtask release` run it before zipping. Explorer, the Start Menu shortcut
   and the uninstall entry then show the icon. A plain `cargo build` keeps
   the default exe icon but still shows the window icon.
5. **AppUserModelID is explicit.** `SetCurrentProcessExplicitAppUserModelID`
   with `boeing240.tking` groups taskbar buttons under one identity and makes
   Windows use the exe icon rather than a generic one.
6. **The frame follows the theme.** `DWMWA_CAPTION_COLOR` and
   `DWMWA_TEXT_COLOR` take the theme background and foreground,
   `DWMWA_BORDER_COLOR` takes the theme selection background, and
   `DWMWA_WINDOW_CORNER_PREFERENCE` is `DWMWCP_ROUND`. Windows 10 returns an
   error for these and the existing error-ignoring wrapper covers it;
   `DWMWA_USE_IMMERSIVE_DARK_MODE` stays. The caption, border and text colors
   ship in `0.2.3`: the default Windows 11 caption is a dithered material
   that read as a different shade from the terminal, and a flat caption color
   makes the window one surface. Rounded corners are still to do.
7. **Cursor is a style, not a shape.** `cursor-style` accepts `bar`
   (default), `block`, `underline` and `block_hollow`; the bar and the
   outline stroke scale with the DPI so they stay visible at 150%. The
   reported "cursor sits a character to the right" was not the cursor: the
   cell grid is `ceil(advance)` wide while glyphs were laid out with the raw
   advance, so text drifted left of the grid by about a cell per 11
   characters. Glyphs are now placed on the cell grid and pixel-snapped.
8. **No linear-space blending yet.** An sRGB render target would blend glyph
   coverage linearly, but DXGI rejects an sRGB render target view over the
   flip-model `UNORM` buffer on WARP (the CI runner), and a cast that works on
   one driver and not another is not shippable. The soft text the user saw
   came from the old theme and from the grid drift; the default theme is now
   Dracula.

## Phases

1. **Icon asset** — draw `assets/tking.ico` (rounded Catppuccin square, `>_`
   glyph, cursor block) with a committed generator script under `assets/`.
2. **Runtime icon** — `include_bytes!`, `LoadImageW` from memory,
   `Window::set_window_icon`, `SetCurrentProcessExplicitAppUserModelID`.
3. **Exe icon** — `xtask icon` via `UpdateResourceW`; wire it into `package`
   and `release`; verify with `LoadImageW` on the built exe.
4. **Title policy** — `title` and `title-from-shell` in `tking-core::Config`
   with tests; the app applies the title and only follows OSC when enabled.
5. **Themed frame** — caption, text and border colors (shipped in `0.2.3`)
   plus `DWMWCP_ROUND` in `crates/app/src/titlebar.rs`.
6. **Cursor and crisp text** — glyphs on the cell grid and pixel-snapped, the
   DPI-scaled bar and outline stroke, `cursor-style = bar` as the default.
7. **Verification** — fmt, clippy `-D warnings`, `cargo test --workspace`;
   screenshots of the title bar in Mocha and Latte; a taskbar/Alt-Tab check;
   `xtask package` produces an exe whose icon group loads; release `0.3.0`.

## Out of scope

- Custom caption buttons and a tab strip in the title bar (M9).
- Opacity, blur and background images (M14).
- A window menu, jumplist and single-instance handling (M14).
