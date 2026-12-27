# ADR 0031 — Window without a redirection bitmap

Status: accepted, 2026-12-27.

## Context

[ADR 0022](0022-desktop-extras.md) made the window translucent with
DirectComposition (`CreateSwapChainForComposition`, premultiplied alpha)
and `DwmEnableBlurBehindWindow` with a full-window region, re-applied on
resize. That call only ever gave transparency on Windows 10/11; it never
blurred.

With the default `WS_EX_NOREDIRECTIONBITMAP` absent, the window keeps a GDI
redirection surface. Nothing paints it (winit handles neither
`WM_ERASEBKGND` nor `WM_PAINT`, the app draws through DirectComposition
only), so it stays white. When the window grows, Windows copies the old
surface content into the new surface and the old rectangle shows as a
white — grey at `background-opacity = 0.94` — block inside the enlarged
window. The blur-behind region did not hide it: re-applying the region,
an empty region or a region larger than the window changed nothing.

## Decision

The window is created with `with_no_redirection_bitmap(true)`
(`crates/app/src/app.rs`): there is no GDI surface to copy, and the swap
chain's premultiplied alpha alone makes the window translucent, including
after `ResizeBuffers`.

`DwmEnableBlurBehindWindow` is gone. With `WS_EX_NOREDIRECTIONBITMAP` it
turns the window opaque (the DWM glass paints the caption colour behind
the swap chain), so it cannot stay. `titlebar::set_blur` now sets the
Windows 11 22H2+ system backdrop
(`DWMWA_SYSTEMBACKDROP_TYPE = DWMSBT_TRANSIENTWINDOW`, `DWMSBT_NONE` when
`background-blur = false`); older Windows ignores the attribute. The
backdrop is DWM-managed, so resize needs no call. `background-blur` keeps
its config key and default.

`DwmExtendFrameIntoClientArea` (1 px frame and drop shadow) and
`DWMWA_WINDOW_CORNER_PREFERENCE` keep working with the new style.

## Consequences

- The stale white rectangle is gone for every resize path, including
  maximize and the quick terminal (same attributes).
- Translucency no longer depends on a DWM blur call; `background-opacity`
  alone controls how much of the backdrop shows through.
- `background-blur = true` adds the system acrylic backdrop behind the
  window content on Windows 11 22H2+; it is visible only where the content
  is not opaque.
