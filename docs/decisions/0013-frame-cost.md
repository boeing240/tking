# ADR 0013 — Frame cost: atlas packing, blank glyphs and no vsync

Status: accepted, 2026-12-12.

## Context

Typing and running a full-screen program (`opencode`) in tking felt laggy,
especially in the Remote Desktop session this machine uses. `TKING_TRACE=1`
now prints per-frame timings; on a `dir /s C:\Windows\System32` stream the
frames measured **33 ms in scene building and 20 ms in `Present`** (~19 fps).

The build time came from glyph rasterization, not shaping (0.4 ms) or row
fetching (0.1 ms): every frame missed ~315 glyphs and re-rendered them.

## Decisions

1. **Shelf heights are bucketed.** `GlyphAtlas::allocate` rounds a glyph's
   height up to a 4 px step. Before, the first glyph of a new height created a
   full-width shelf, so a 1024² atlas filled after ~92 glyphs (one shelf per
   distinct height); `insert` then returned `None` and the scene rebuilt the
   atlas twice per frame. With buckets, glyphs of similar height share a shelf
   and a 1024² atlas holds thousands. A regression test packs 150 glyphs with
   heights 6-30 into a 256² atlas.

2. **Blank glyphs are cached.** Spaces and other glyphs without an outline
   (`Rasterizer` returns `None`) are stored as zero-size atlas entries and
   treated as blank. Before, every space was re-rasterized on every frame
   (~315 misses, 33 ms); now a warmed atlas reports zero misses and the build
   takes ~1.8 ms for a full screen.

3. **Present without a sync interval.** `IDXGISwapChain::Present(0, …)` does
   not block the UI thread on the compositor. With `Present(1)` the single
   UI thread waited ~20 ms per frame under RDP, so keys and PTY output queued
   behind the compositor. DWM still paces the window; a full-screen stream now
   renders at ~160 fps with a ~0.3 ms present. Idle behaviour is unchanged
   (`ControlFlow::Wait` renders nothing).

4. **Timings stay behind `TKING_TRACE`.** The app prints
   `frame: build … draw … present … (solids, glyphs)` to stderr when the
   variable is set; it costs one environment lookup at startup and nothing per
   frame otherwise.

## Consequences

- A stream of output can redraw faster than the display; each frame is cheap
  (~2.3 ms of CPU) and DXGI drops what the compositor cannot take. Idle CPU is
  still zero.
- The atlas is no longer cleared by overflow during normal use; a font or DPI
  change still clears it (`set_font_size`, `set_scale`).
- The UI crate stays OS-free: the frame trace lives in `crates/app`, and the
  atlas fixes are in `crates/font`/`crates/ui`.
