//! Glyph rasterization through swash.

use swash::scale::image::Content;
use swash::scale::{Render, ScaleContext, Source, StrikeWith};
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

/// Whether a glyph image is coverage or straight RGBA pixels.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum GlyphContent {
    /// One byte of coverage per pixel.
    #[default]
    Mask,
    /// Four bytes of straight RGBA per pixel, as colour glyphs come out.
    Color,
}

impl GlyphContent {
    /// Bytes per pixel this content uses.
    pub fn channels(self) -> usize {
        match self {
            GlyphContent::Mask => 1,
            GlyphContent::Color => 4,
        }
    }
}

/// One rasterized glyph.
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
    /// What the bytes in [`GlyphImage::data`] mean.
    pub content: GlyphContent,
    /// Row-major pixels, `width * height * content.channels()` bytes.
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
    /// Colour outlines and colour bitmaps win over the monochrome outline, so
    /// an emoji comes back as RGBA. Returns `None` when the font has no
    /// outline for the glyph.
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
        let sources = [
            Source::ColorOutline(0),
            Source::ColorBitmap(StrikeWith::BestFit),
            Source::Outline,
        ];
        let mut render = Render::new(&sources);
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
        let content = match image.content {
            Content::Color => GlyphContent::Color,
            _ => GlyphContent::Mask,
        };
        Some(GlyphImage {
            width: image.placement.width,
            height: image.placement.height,
            left: image.placement.left,
            top: image.placement.top,
            content,
            data: image.data,
        })
    }
}

impl Default for Rasterizer {
    fn default() -> Self {
        Rasterizer::new()
    }
}
