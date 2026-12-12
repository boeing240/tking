//! Glyph rasterization through swash.

use swash::scale::{Render, ScaleContext, Source};
use swash::zeno::Format;

use crate::Font;

/// An 8-bit alpha mask of one glyph.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GlyphImage {
    /// Pixels per row in [`GlyphImage::data`].
    pub width: u32,
    /// Number of rows in [`GlyphImage::data`].
    pub height: u32,
    /// Horizontal offset from the pen position to the mask's left edge.
    pub left: i32,
    /// Vertical offset from the baseline to the mask's top edge, up positive.
    pub top: i32,
    /// Row-major alpha values, `width * height` bytes.
    pub data: Vec<u8>,
}

/// Reusable rasterization state; keep one per thread.
pub struct Rasterizer {
    context: ScaleContext,
}

impl Rasterizer {
    pub fn new() -> Rasterizer {
        Rasterizer {
            context: ScaleContext::new(),
        }
    }

    /// Render one glyph at the font's size with hinting.
    ///
    /// Returns `None` when the font has no outline for the glyph.
    pub fn rasterize(&mut self, font: &Font, glyph_id: u16) -> Option<GlyphImage> {
        let font_ref = font.font_ref()?;
        let mut scaler = self
            .context
            .builder(font_ref)
            .size(font.size())
            .hint(true)
            .build();
        let image = Render::new(&[Source::Outline])
            .format(Format::Alpha)
            .render(&mut scaler, glyph_id)?;
        if image.data.is_empty() {
            return None;
        }
        Some(GlyphImage {
            width: image.placement.width,
            height: image.placement.height,
            left: image.placement.left,
            top: image.placement.top,
            data: image.data,
        })
    }
}

impl Default for Rasterizer {
    fn default() -> Self {
        Rasterizer::new()
    }
}
