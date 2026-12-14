//! The drawing primitives a GPU backend consumes.
//!
//! Everything is in physical pixels; the scene knows nothing about the
//! window, the GPU or the platform.

use tking_vt_sys::{GhosttyImageLayer, Rgb};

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

/// One image quad: a rectangle of a Kitty graphics image.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ImageQuad {
    /// Position and size in physical pixels.
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    /// Part of the image to draw, in image pixels, as `(x, y, width,
    /// height)`.
    pub source: [u32; 4],
    /// The stored image this quad samples.
    pub image_id: u32,
    /// Changes whenever the pixels change; part of the texture key.
    pub generation: u64,
    /// Where it draws relative to the text.
    pub layer: GhosttyImageLayer,
    /// Order inside the layer, lowest first.
    pub z: i32,
}

/// The window background picture: one image stretched over the window.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BackgroundQuad {
    /// Position and size in physical pixels.
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    /// Part of the image to draw, in image pixels, as `(x, y, width, height)`.
    pub source: [u32; 4],
    /// The stored image this quad samples.
    pub image_id: u32,
    /// Changes whenever the pixels change; part of the texture key.
    pub generation: u64,
    /// Alpha of the picture, 0.0..=1.0.
    pub opacity: f32,
}

/// One frame, ready for a GPU backend.
#[derive(Debug, Clone, PartialEq)]
pub struct Scene {
    /// Target size in physical pixels.
    pub width: u32,
    /// Target size in physical pixels.
    pub height: u32,
    /// Color the target is cleared to.
    pub background: Rgb,
    /// Alpha of the window background (the clear color and base solids).
    pub opacity: f32,
    /// Rectangles, in paint order: cell backgrounds, decorations, cursor.
    pub solids: Vec<SolidQuad>,
    /// Glyph masks, painted after every solid.
    pub glyphs: Vec<GlyphQuad>,
    /// Colour glyphs, painted after the masks.
    ///
    /// They sample the RGBA atlas instead of the coverage one. Terminal
    /// content is the only source, so they always paint in the base layer,
    /// under an overlay panel.
    pub color_glyphs: Vec<GlyphQuad>,
    /// Images to draw, sorted by `layer` and then `z`.
    ///
    /// The pixels live in the `Ui` that built the scene; a backend uploads
    /// them keyed by `(image_id, generation)`.
    pub images: Vec<ImageQuad>,
    /// The background picture, drawn right after the clear.
    pub background_image: Option<BackgroundQuad>,
    /// Where the overlay layer starts, as `(solid, glyph)` counts.
    ///
    /// Glyphs paint after every solid, so a panel that must cover text needs
    /// its own layer: everything pushed after [`Scene::begin_overlay`] paints
    /// above every solid and glyph recorded before it.
    pub overlay: Option<(usize, usize)>,
    /// Identifies the atlas pixels this scene refers to; upload when it
    /// differs from the backend's copy.
    pub atlas_generation: u64,
}

impl Default for Scene {
    fn default() -> Scene {
        Scene {
            width: 0,
            height: 0,
            background: Rgb::default(),
            opacity: 1.0,
            solids: Vec::new(),
            glyphs: Vec::new(),
            color_glyphs: Vec::new(),
            images: Vec::new(),
            background_image: None,
            overlay: None,
            atlas_generation: 0,
        }
    }
}

impl Scene {
    /// Start the overlay layer: quads pushed from now on paint above
    /// everything already in the scene. A second call keeps the first
    /// boundary.
    pub fn begin_overlay(&mut self) {
        self.overlay
            .get_or_insert((self.solids.len(), self.glyphs.len()));
    }
}
