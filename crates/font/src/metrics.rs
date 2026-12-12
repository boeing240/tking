//! Cell geometry derived from font metrics.

use swash::FontRef;

use crate::FontError;

/// Size of one terminal cell in physical pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CellMetrics {
    /// Advance width of the digit zero, rounded up to whole pixels.
    pub cell_width: u32,
    /// Ascent plus descent plus line gap, rounded up to whole pixels.
    pub cell_height: u32,
    /// Distance from the top of the cell to the baseline.
    pub baseline: u32,
}

impl CellMetrics {
    pub(crate) fn measure(font: &FontRef<'_>, size: f32) -> Result<CellMetrics, FontError> {
        let metrics = font.metrics(&[]).scale(size);
        let charmap = font.charmap();
        let zero = charmap.map('0');
        if zero == 0 {
            return Err(FontError::InvalidFont);
        }

        let glyphs = font.glyph_metrics(&[]).scale(size);
        let advance = glyphs.advance_width(zero);
        let cell_width = advance.ceil().max(1.0) as u32;
        let cell_height = (metrics.ascent + metrics.descent + metrics.leading)
            .ceil()
            .max(1.0) as u32;
        let baseline = metrics.ascent.ceil().clamp(0.0, cell_height as f32) as u32;

        Ok(CellMetrics {
            cell_width,
            cell_height,
            baseline,
        })
    }
}
