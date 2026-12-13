//! Glyph rasterization through swash.

use swash::scale::{Render, ScaleContext, Source};
use swash::zeno::{Angle, Format, Transform};

use crate::Font;

/// The slant applied to an italic face the family does not ship.
const ITALIC_SKEW_DEGREES: f32 = 12.0;

/// Faux weight and slant for a family that has no such face.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Synthesis {
    /// Embolden the outline by a fraction of the pixel size.
    pub bold: bool,
    /// Skew the outline as an italic face would be.
    pub italic: bool,
}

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
    pub fn rasterize(
        &mut self,
        font: &Font,
        glyph_id: u16,
        synth: Synthesis,
    ) -> Option<GlyphImage> {
        let font_ref = font.font_ref()?;
        let mut scaler = self
            .context
            .builder(font_ref)
            .size(font.size())
            .hint(true)
            .build();
        let mut render = Render::new(&[Source::Outline]);
        render.format(Format::Alpha);
        if synth.bold {
            render.embolden(font.size() * 0.03);
        } else if synth.italic {
            // A shear spreads stem coverage, so the skewed face reads lighter
            // than the upright one; a hair of emboldening restores the weight.
            render.embolden(font.size() * 0.0125);
        }
        if synth.italic {
            render.transform(Some(Transform::skew(
                Angle::from_degrees(ITALIC_SKEW_DEGREES),
                Angle::ZERO,
            )));
        }
        let image = render.render(&mut scaler, glyph_id)?;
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
