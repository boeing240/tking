# ADR 0012 — Window identity: icon, title and frame (M8)

Status: accepted, 2026-12-12.

## Context

The window worked but looked like a bare frame: the title bar showed the
shell's exe path, there was no icon in the window, the taskbar, the shortcut
or Explorer, and the frame was only half themed (dark mode and flat caption
colors from 0.2.3, no rounded corners). M8 makes the window read as a product
without taking over the native frame, which M9 needs for a tab strip.

## Decisions

1. **One icon source, generated once.** `assets/make-icon.ps1` draws a rounded
   Dracula square with a `>_` prompt into `assets/tking.ico` at 16, 24, 32, 48,
   64 and 256 px. The small frames are 32-bit DIBs with an empty AND mask (the
   alpha channel carries the shape), the 256 px frame is PNG. The `.ico` is
   committed, so builds need neither PowerShell nor System.Drawing; the script
   is there to redraw it. The colors follow the default theme (Dracula), not
   the old Catppuccin plan.

2. **The runtime icon is embedded, not decoded.** `crates/app/src/icon.rs`
   holds the ICO with `include_bytes!`, picks the frame for a requested size
   from the directory and calls `CreateIconFromResourceEx`. The handles go to
   the window with `WM_SETICON` (`ICON_BIG` 48 px, `ICON_SMALL` 16 px) and
   stay alive in `State`. This avoids an image-decoding dependency and
   winit's RGBA `Icon`, and works in every build, including `cargo run`.

3. **The exe icon is patched after the link.** This GNU host has no `windres`,
   so the icon cannot be compiled from a `.rc` at build time. `cargo xtask
   icon [--exe PATH]` opens the exe with `BeginUpdateResourceW`, writes each
   frame as `RT_ICON` with ids 1..N and one `RT_GROUP_ICON` with id 1 in the
   neutral language, and closes with `EndUpdateResourceW` (discarding on a
   failure). `cargo xtask package` runs it on the staged `tking.exe` and
   `cargo xtask setup` on the built `tking-setup.exe`, so the zip, the
   installer, the Start Menu shortcut and Explorer all carry the icon; a
   plain `cargo build` keeps the default exe icon but still shows the window
   icon.

4. **Verification uses `ExtractIconExW`.** `LoadImageW` with
   `LR_LOADFROMFILE` treats the file as a stand-alone icon and returns nothing
   for an exe even when the icon group is valid; `ExtractIconExW(exe, -1, …)`
   counts the icons the shell can load, which is the property that matters.
   The `icon` task fails when the count is zero.

5. **The title is config, the shell is opt-in.** `title` (default `tking`)
   names the window; `title-from-shell` (default `false`) lets OSC 0/2 from
   the running program replace it, with `title` as the fallback. The update
   suffix (`— update X available`) is appended after either. The shell's exe
   path therefore never appears by default.

6. **The process has one taskbar identity.**
   `SetCurrentProcessExplicitAppUserModelID("boeing240.tking")` groups the
   window and makes Windows use the exe icon instead of a generic one.

7. **Rounded corners are a DWM attribute.**
   `DWMWA_WINDOW_CORNER_PREFERENCE = DWMWCP_ROUND` joins the caption, text,
   border and dark-mode attributes in `titlebar.rs`; Windows 10 and older
   ignore it and the failure is not fatal.

## Consequences

- The release must be packaged (not merely built) to get the exe icon; the
  release workflow calls `cargo xtask package`, so published artifacts do.
  The installer is patched by `cargo xtask setup`; 0.3.0 shipped without that
  patch, which is why the installer icon arrived in 0.3.1.
- The icon patch rewrites the PE resources after signing would be invalid,
  so signing stays after `package` (the existing `release` → `sign` order).
- `title-from-shell = false` means a program that sets an OSC title does not
  rename the window unless the user opts in; that is the intended default.
- The icon is Dracula-colored like the default theme; a user theme does not
  recolor it, because the icon lives in the binary.
