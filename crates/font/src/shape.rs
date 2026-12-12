//! Text shaping through swash.

use swash::shape::ShapeContext;

use crate::Font;

/// One positioned glyph produced by shaping.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ShapedGlyph {
    /// Glyph id inside the font.
    pub glyph_id: u16,
    /// Horizontal offset from the pen position.
    pub x: f32,
    /// Vertical offset from the baseline, positive upwards.
    pub y: f32,
    /// How far the pen moves after this glyph.
    pub advance: f32,
}

/// Result of shaping one run of text.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ShapedText {
    /// Glyphs in visual order.
    pub glyphs: Vec<ShapedGlyph>,
    /// Total advance of the run in pixels.
    pub advance: f32,
}

/// Reusable shaping state; keep one per thread.
pub struct Shaper {
    context: ShapeContext,
}

impl Shaper {
    pub fn new() -> Shaper {
        Shaper {
            context: ShapeContext::new(),
        }
    }

    /// Shape `text` with `font`.
    ///
    /// The caller is responsible for itemizing runs by script and direction;
    /// this is a single run at the font's size.
    pub fn shape(&mut self, font: &Font, text: &str) -> ShapedText {
        let Some(font_ref) = font.font_ref() else {
            return ShapedText::default();
        };

        let mut shaper = self.context.builder(font_ref).size(font.size()).build();
        shaper.add_str(text);

        let mut shaped = ShapedText::default();
        shaper.shape_with(|cluster| {
            for glyph in cluster.glyphs {
                shaped.glyphs.push(ShapedGlyph {
                    glyph_id: glyph.id,
                    x: glyph.x,
                    y: glyph.y,
                    advance: glyph.advance,
                });
                shaped.advance += glyph.advance;
            }
        });
        shaped
    }
}

impl Default for Shaper {
    fn default() -> Self {
        Shaper::new()
    }
}
