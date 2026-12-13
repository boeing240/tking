# 0019 — Kitty graphics, and where Windows stops them

Date: 2026-12-13
Status: accepted

## Context

M12 ends with images: a program sends pixel data over the Kitty graphics
protocol (APC `ESC _ G ... ESC \`), the terminal stores it, and the window
draws it under or over the text. libghostty-vt 1.1.0 parses the protocol,
decodes PNG and zlib payloads at transmit time, and reports placements
through the render state, so the work on our side is reading placements,
reading pixels, caching textures and drawing three layers.

The protocol travels through ConPTY, which is where Windows decides what the
window ever sees.

## Decision

**The library owns storage and geometry; we own pixels and layering.**
`crates/vt-sys` exposes `RenderState::images()` (one `ImagePlacement` per
placement: id, generation, layer, z, viewport cell, grid size, pixel size,
source rect) and `Terminal::image_pixels(id)` (always RGBA, PNG already
decoded). `Session` forwards both plus `image_generation`, which is
`IMAGE_PLACEMENTS_GENERATION` and exists because a placement can move without
any cell changing — the app redraws on it, or the first image would wait for
the next keystroke.

**Pixels are cached twice, by `(image_id, generation)`.** The `Ui` keeps the
decoded pixels for the frame it built and hands them to the backend; the
backend keeps one RGBA texture per key and drops the keys the scene no longer
mentions. Generation is part of the key because a program may replace the
pixels under the same id, and because an animated image advances it per frame.

**Layers, not push order.** The scene carries image quads with a `layer`
(below background, below text, above text) and a `z`; the backend draws
below-background images, then solids, then below-text images, then glyphs,
then above-text images. Within a layer the order is `z`, lowest first.

**The protocol is a config switch, not a compile-time feature.**
`kitty-image-protocol = detect | enabled | disabled`; `disabled` sets the
terminal's image storage limit to zero, so nothing is stored and a program
that tries gets the library's error reply.

## Consequence: ConPTY decides, and on 23H2 it says no

A child's control strings pass through conhost, which parses and re-emits
only what it implements. Measured on Windows 11 23H2 (build 22631): a child
writing `ESC _ G ...` to its standard output produces zero bytes on the pty,
while the same bytes piped to a file arrive intact, and a DCS (`ESC P`)
vanishes the same way. `PSEUDOCONSOLE_PASSTHROUGH_MODE` (0x8) is the flag that
turns re-emission into pass-through; `crates/pty` now asks for it and falls
back to flags 0 when a build rejects it, but 23H2 accepts the flag and still
drops the sequence, and a `ESC[?9001h` handshake changes nothing.

So images arrive only where the OS forwards them — Windows 11 24H2 and later
— and on older builds a program's images simply do not reach the window. The
render path itself does not depend on that: it is covered by a vt-sys test
(placement and pixels), a ui test (scene quad and pixel cache) and an
offscreen D3D11 test that reads green pixels back from the target texture at
the quad's centre. If ConPTY later gains pass-through on more builds, the
feature appears with no further work.
