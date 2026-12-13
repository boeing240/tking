//! Text shaping through swash.

use swash::Setting;
use swash::shape::ShapeContext;

use crate::Font;

/// Features a shaper turns on unless the config says otherwise.
///
/// `calt` is what most programming fonts use for their arrow and operator
/// ligatures; `liga` and `clig` cover the rest.
pub fn default_features() -> Vec<Setting<u16>> {
    [*b"liga", *b"calt", *b"clig"]
        .iter()
        .map(|tag| Setting {
            tag: u32::from_be_bytes(*tag),
            value: 1,
        })
        .collect()
}

/// A feature the config sets: tag and value.
pub type FeatureOverride = ([u8; 4], u16);

/// One positioned glyph produced by shaping.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ShapedGlyph {
    /// Glyph id inside the font.
    pub glyph_id: u16,
    /// Byte offset of the cluster that produced this glyph.
    pub cluster: u32,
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
    features: Vec<Setting<u16>>,
}

impl Shaper {
    pub fn new() -> Shaper {
        Shaper::with_features(default_features())
    }

    /// A shaper that applies `features` on top of the font's own tables.
    pub fn with_features(features: Vec<Setting<u16>>) -> Shaper {
        Shaper {
            context: ShapeContext::new(),
            features,
        }
    }

    /// The default features with each override applied by tag.
    pub fn with_overrides(overrides: &[FeatureOverride]) -> Shaper {
        let mut features = default_features();
        for (tag, value) in overrides {
            let tag = u32::from_be_bytes(*tag);
            match features.iter_mut().find(|feature| feature.tag == tag) {
                Some(feature) => feature.value = *value,
                None => features.push(Setting { tag, value: *value }),
            }
        }
        Shaper::with_features(features)
    }

    /// Shape `text` with `font`.
    ///
    /// The caller is responsible for itemizing runs by script and direction;
    /// this is a single run at the font's size.
    pub fn shape(&mut self, font: &Font, text: &str) -> ShapedText {
        let Some(font_ref) = font.font_ref() else {
            return ShapedText::default();
        };

        let mut shaper = self
            .context
            .builder(font_ref)
            .size(font.size())
            .features(self.features.iter().copied())
            .build();
        shaper.add_str(text);

        let mut shaped = ShapedText::default();
        shaper.shape_with(|cluster| {
            for glyph in cluster.glyphs {
                shaped.glyphs.push(ShapedGlyph {
                    glyph_id: glyph.id,
                    cluster: cluster.source.start,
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
