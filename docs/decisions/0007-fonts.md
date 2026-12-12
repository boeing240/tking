# ADR 0007: Fonts — fontdb discovery, swash shaping and rasterization

- Status: accepted
- Date: 2026-12-12

## Context

M3 needs four things from `crates/font`: enumerate installed fonts on
Windows, shape a run of text into positioned glyphs, rasterize glyphs into
alpha masks, and expose cell metrics the renderer can turn into a grid.
The architecture already reserves `crates/font` below `crates/core`; it must
not depend on windowing or GPU code.

Options researched on 2026-12-12:

- **DirectWrite** (system API). Native discovery and metrics, but COM,
  Windows-only, and shaping behaviour would diverge from the macOS/Linux
  backends later. It also does not give us a cross-platform glyph cache.
- **`font-kit` 0.14**. Wraps DirectWrite/CoreText/fontconfig, so discovery
  is native; heavy dependency tree and no shaping/rasterization.
- **`cosmic-text`**. Higher-level layout on top of fontdb + swash; pulls in
  its own versions of both and owns line breaking/itemization, which this
  project wants to control per terminal row.
- **`rustybuzz` + `ttf-parser` + `fontdue`**. Shaping and rasterization from
  separate crates; two parsers, two metric models, more glue.
- **`swash` 0.2.10**. One parser for GSUB/GPOS (including USE and Arabic),
  metrics, and outline rasterization with hinting; pure Rust, no OS calls.

## Decision

- Discovery uses **`fontdb` 0.24**. On Windows it scans
  `%SYSTEMROOT%\Fonts` and the per-user font directories; no registry and no
  DirectWrite. Faces are queried by family name with normal weight/style.
- Default family order: Cascadia Mono, Cascadia Code, Consolas,
  Lucida Console, Courier New; if none is installed, the first regular
  monospaced face in the database.
- Shaping and rasterization use **`swash` 0.2.10**. `Font` owns the font file
  (`Arc<[u8]>` plus face index), so the `fontdb` database can be dropped after
  loading. `Shaper` and `Rasterizer` hold the reusable swash contexts and are
  meant to live one per thread.
- Cell metrics: `cell_width = ceil(advance('0'))`,
  `cell_height = ceil(ascent + descent + leading)`, `baseline = ceil(ascent)`
  clamped to the cell. Width is rounded up as well, not just height, so the
  grid stays pixel-aligned and no glyph overlaps its neighbour; this matches
  what Windows Terminal does with fractional advances.
- The atlas is CPU-side: 8-bit alpha, one atlas per font and size, shelf
  packing with first fit and 1 px padding against bilinear bleed. A full atlas
  returns `None`; growth and GPU upload are M4 concerns.
- Shaping is a single run at the font's size. Itemization by script,
  direction and font fallback belongs to the row renderer, which knows the
  cell contents.

## Alternatives considered

- DirectWrite discovery would save the `fontdb` dependency but lock the
  font layer to Windows and require COM wrappers for a feature we need on
  three platforms.
- `cosmic-text` would remove some glue but hide shaping configuration and
  duplicate the atlas work; the terminal needs per-glyph control.
- `fontdue` rasterizes faster on some workloads but has no complex shaping,
  so it would not replace `swash` anyway.

## Consequences

- Two new dependencies (`fontdb`, `swash` with `zeno`/`skrifa`/`yazi`) and no
  unsafe code.
- Font files are read into memory once per loaded face; a system scan itself
  only reads font metadata.
- The CPU atlas is deliberately simple. If profiling in M4 shows packing or
  upload cost, the entry format already carries `(x, y, width, height, left,
  top)`, so a GPU texture can be filled from the same data.
