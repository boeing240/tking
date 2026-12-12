//! CPU glyph atlas with shelf packing.

use std::collections::HashMap;

use crate::Font;
use crate::raster::{GlyphImage, Rasterizer};

/// Space kept between packed glyphs so bilinear sampling cannot bleed.
const PADDING: u32 = 1;

/// Shelf heights are rounded up to this step, so glyphs of similar height
/// share a shelf instead of each new height class adding a full-width one.
const HEIGHT_STEP: u32 = 4;

/// Where one glyph sits in the atlas.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AtlasEntry {
    /// Left edge in atlas pixels.
    pub x: u32,
    /// Top edge in atlas pixels.
    pub y: u32,
    /// Mask width; zero for whitespace.
    pub width: u32,
    /// Mask height; zero for whitespace.
    pub height: u32,
    /// Horizontal offset from the pen position to the mask's left edge.
    pub left: i32,
    /// Vertical offset from the baseline to the mask's top edge, up positive.
    pub top: i32,
}

struct Shelf {
    y: u32,
    height: u32,
    next_x: u32,
}

/// An alpha atlas packed with one shelf per glyph height class.
///
/// One atlas belongs to one font at one size; create a new atlas when either
/// changes.
pub struct GlyphAtlas {
    width: u32,
    height: u32,
    pixels: Vec<u8>,
    shelves: Vec<Shelf>,
    entries: HashMap<u16, AtlasEntry>,
}

impl GlyphAtlas {
    /// Create an empty atlas of `width` x `height` pixels.
    pub fn new(width: u32, height: u32) -> GlyphAtlas {
        GlyphAtlas {
            width,
            height,
            pixels: vec![0; (width * height) as usize],
            shelves: Vec::new(),
            entries: HashMap::new(),
        }
    }

    /// Atlas width in pixels.
    pub fn width(&self) -> u32 {
        self.width
    }

    /// Atlas height in pixels.
    pub fn height(&self) -> u32 {
        self.height
    }

    /// Alpha values, row-major.
    pub fn pixels(&self) -> &[u8] {
        &self.pixels
    }

    /// Number of cached glyphs.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Drop every packed glyph, keeping the pixel allocation.
    ///
    /// Callers that cache atlas coordinates (the scene) must rebuild after a
    /// clear: every entry moves.
    pub fn clear(&mut self) {
        self.pixels.fill(0);
        self.shelves.clear();
        self.entries.clear();
    }

    /// True when no glyph is cached.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// The entry for `glyph_id`, if it is already cached.
    pub fn lookup(&self, glyph_id: u16) -> Option<AtlasEntry> {
        self.entries.get(&glyph_id).copied()
    }

    /// Rasterize `glyph_id` and pack it, or return the cached entry.
    ///
    /// Returns `None` when the glyph has no outline or the atlas is full.
    pub fn get_or_insert(
        &mut self,
        rasterizer: &mut Rasterizer,
        font: &Font,
        glyph_id: u16,
    ) -> Option<AtlasEntry> {
        if let Some(entry) = self.lookup(glyph_id) {
            return Some(entry);
        }
        let image = rasterizer.rasterize(font, glyph_id)?;
        self.insert(glyph_id, &image)
    }

    /// Pack an already rasterized glyph, or return the cached entry.
    ///
    /// Returns `None` when the atlas is full.
    pub fn insert(&mut self, glyph_id: u16, image: &GlyphImage) -> Option<AtlasEntry> {
        if let Some(entry) = self.lookup(glyph_id) {
            return Some(entry);
        }

        let (x, y) = if image.width == 0 || image.height == 0 {
            (0, 0)
        } else {
            self.allocate(image.width, image.height)?
        };

        if image.width > 0 && image.height > 0 {
            for row in 0..image.height {
                let dst = ((y + row) * self.width + x) as usize;
                let src = (row * image.width) as usize;
                let len = image.width as usize;
                self.pixels[dst..dst + len].copy_from_slice(&image.data[src..src + len]);
            }
        }

        let entry = AtlasEntry {
            x,
            y,
            width: image.width,
            height: image.height,
            left: image.left,
            top: image.top,
        };
        self.entries.insert(glyph_id, entry);
        Some(entry)
    }

    fn allocate(&mut self, width: u32, height: u32) -> Option<(u32, u32)> {
        let padded_width = width + PADDING;
        let padded_height = (height + PADDING)
            .next_multiple_of(HEIGHT_STEP)
            .max(HEIGHT_STEP);

        for shelf in &mut self.shelves {
            if shelf.height >= padded_height && shelf.next_x + padded_width <= self.width {
                let x = shelf.next_x;
                shelf.next_x += padded_width;
                return Some((x, shelf.y));
            }
        }

        let y = self
            .shelves
            .last()
            .map_or(0, |shelf| shelf.y + shelf.height);
        if y + padded_height > self.height {
            return None;
        }
        self.shelves.push(Shelf {
            y,
            height: padded_height,
            next_x: padded_width,
        });
        Some((0, y))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn image(width: u32, height: u32, value: u8) -> GlyphImage {
        GlyphImage {
            width,
            height,
            left: 1,
            top: 2,
            data: vec![value; (width * height) as usize],
        }
    }

    #[test]
    fn packed_glyphs_land_at_their_entries() {
        let mut atlas = GlyphAtlas::new(16, 16);
        let a = atlas.insert(1, &image(3, 3, 7)).expect("first glyph");
        let b = atlas.insert(2, &image(3, 3, 9)).expect("second glyph");

        assert_ne!((a.x, a.y), (b.x, b.y));
        assert_eq!(a.width, 3);
        assert_eq!(a.left, 1);
        assert_eq!(a.top, 2);
        for (entry, value) in [(a, 7), (b, 9)] {
            for row in 0..entry.height {
                for col in 0..entry.width {
                    let index = ((entry.y + row) * atlas.width() + entry.x + col) as usize;
                    assert_eq!(atlas.pixels()[index], value);
                }
            }
        }
    }

    #[test]
    fn cached_glyphs_are_returned_without_repacking() {
        let mut atlas = GlyphAtlas::new(16, 16);
        let first = atlas.insert(1, &image(4, 4, 5)).expect("glyph");
        let second = atlas.insert(1, &image(4, 4, 0)).expect("cached glyph");

        assert_eq!(first, second);
        assert_eq!(atlas.len(), 1);
        assert_eq!(atlas.pixels()[0], 5);
    }

    #[test]
    fn whitespace_takes_no_space() {
        let mut atlas = GlyphAtlas::new(4, 4);
        let entry = atlas.insert(3, &image(0, 0, 0)).expect("whitespace");
        assert_eq!((entry.x, entry.y, entry.width, entry.height), (0, 0, 0, 0));
        assert!(atlas.pixels().iter().all(|&pixel| pixel == 0));
    }

    #[test]
    fn a_full_atlas_rejects_new_glyphs() {
        let mut atlas = GlyphAtlas::new(4, 4);
        assert!(atlas.insert(1, &image(3, 3, 1)).is_some());
        assert!(atlas.insert(2, &image(3, 3, 2)).is_none());
    }

    #[test]
    fn glyphs_of_many_heights_share_shelves() {
        let mut atlas = GlyphAtlas::new(256, 256);
        for id in 0..150u16 {
            let height = 6 + u32::from(id) % 25;
            let width = 6 + u32::from(id) % 5;
            assert!(
                atlas.insert(id, &image(width, height, 1)).is_some(),
                "glyph {id} (height {height}) did not fit: {} packed",
                atlas.len()
            );
        }
        assert_eq!(atlas.len(), 150);
    }
}
