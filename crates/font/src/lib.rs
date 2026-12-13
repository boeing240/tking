//! Font discovery, shaping and glyph atlas.
//!
//! Discovery is delegated to `fontdb`; shaping and rasterization use `swash`
//! with one parser for both. The crate is platform-independent: it only reads
//! font files that `fontdb` reports for the current OS.

pub mod atlas;
pub mod discovery;
pub mod metrics;
pub mod raster;
pub mod shape;
pub mod stack;

use std::fmt;
use std::sync::Arc;

use swash::FontRef;

pub use atlas::{AtlasEntry, GlyphAtlas, GlyphKey};
pub use discovery::{DEFAULT_FAMILIES, FALLBACK_FAMILIES, FaceId, FaceStyle, FontDatabase};
pub use metrics::CellMetrics;
pub use raster::{GlyphContent, GlyphImage, Rasterizer, Synthesis};
pub use shape::{FeatureOverride, ShapedGlyph, ShapedText, Shaper, default_features};
pub use stack::{FamilySet, FontStack, FontStyle};

/// Why a font could not be loaded or measured.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FontError {
    /// The face id does not belong to this database or its file is unreadable.
    UnreadableFace,
    /// The file is not a font, the face index is out of range, or it has no
    /// digit-zero glyph to measure the cell width from.
    InvalidFont,
    /// The requested pixel size is not a positive finite number.
    InvalidSize,
    /// No configured or built-in family is installed.
    NoFace,
}

impl fmt::Display for FontError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            FontError::UnreadableFace => f.write_str("font face is unreadable"),
            FontError::InvalidFont => f.write_str("file is not a usable font"),
            FontError::InvalidSize => f.write_str("font size must be positive and finite"),
            FontError::NoFace => f.write_str("no usable font is installed"),
        }
    }
}

impl std::error::Error for FontError {}

/// One loaded font face at a fixed pixel size.
///
/// The font data is owned, so the `fontdb` database may be dropped after
/// loading. Shaping and rasterization borrow the font through [`Shaper`] and
/// [`Rasterizer`], which keep the reusable swash contexts.
pub struct Font {
    data: Arc<[u8]>,
    index: u32,
    size: f32,
    cell_metrics: CellMetrics,
}

impl Font {
    /// Load a face from `data` at `size` pixels.
    ///
    /// `index` selects a face inside a font collection.
    pub fn from_data(data: Arc<[u8]>, index: u32, size: f32) -> Result<Font, FontError> {
        if !size.is_finite() || size <= 0.0 {
            return Err(FontError::InvalidSize);
        }
        let font_ref = FontRef::from_index(&data, index as usize).ok_or(FontError::InvalidFont)?;
        let cell_metrics = CellMetrics::measure(&font_ref, size)?;
        Ok(Font {
            data,
            index,
            size,
            cell_metrics,
        })
    }

    /// Load a face discovered by [`FontDatabase`] at `size` pixels.
    pub fn from_database(db: &FontDatabase, face: FaceId, size: f32) -> Result<Font, FontError> {
        let (data, index) = db.load(face).ok_or(FontError::UnreadableFace)?;
        Font::from_data(data, index, size)
    }

    /// Pixel size this font was loaded at.
    pub fn size(&self) -> f32 {
        self.size
    }

    /// Cell geometry derived from this font and size.
    pub fn cell_metrics(&self) -> CellMetrics {
        self.cell_metrics
    }

    pub(crate) fn font_ref(&self) -> Option<FontRef<'_>> {
        FontRef::from_index(&self.data, self.index as usize)
    }

    /// Whether the face has a glyph for `ch`.
    pub fn has_glyph(&self, ch: char) -> bool {
        self.font_ref()
            .is_some_and(|font| font.charmap().map(ch) != 0)
    }
}

impl fmt::Debug for Font {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Font")
            .field("index", &self.index)
            .field("size", &self.size)
            .field("cell_metrics", &self.cell_metrics)
            .finish_non_exhaustive()
    }
}
