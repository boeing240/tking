//! The drawing primitives a GPU backend consumes.
//!
//! Everything is in physical pixels; the scene knows nothing about the
//! window, the GPU or the platform.

use tking_vt_sys::Rgb;

/// A filled rectangle.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SolidQuad {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    pub color: Rgb,
}

/// One glyph mask sampled from the atlas.
///
/// `u`/`v` are the atlas pixel coordinates of the mask's top-left corner; the
/// backend divides them by the atlas size.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GlyphQuad {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    pub u: f32,
    pub v: f32,
    pub color: Rgb,
}

/// One frame, ready for a GPU backend.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Scene {
    /// Target size in physical pixels.
    pub width: u32,
    /// Target size in physical pixels.
    pub height: u32,
    /// Color the target is cleared to.
    pub background: Rgb,
    /// Rectangles, in paint order: cell backgrounds, decorations, cursor.
    pub solids: Vec<SolidQuad>,
    /// Glyph masks, painted after every solid.
    pub glyphs: Vec<GlyphQuad>,
    /// Identifies the atlas pixels this scene refers to; upload when it
    /// differs from the backend's copy.
    pub atlas_generation: u64,
}
