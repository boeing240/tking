//! CPU glyph atlas with shelf packing.

use std::collections::HashMap;

use crate::Font;
use crate::raster::{GlyphImage, Rasterizer, Synthesis};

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

/// Identifies one cached glyph: which face drew it and its glyph id.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct GlyphKey {
    /// Index of the face in the [`FontStack`](crate::FontStack).
    pub face: u16,
    /// Glyph id inside that face.
    pub glyph: u16,
}

/// An atlas packed with one shelf per glyph height class.
///
/// One atlas belongs to one stack at one size and one pixel format: coverage
/// masks ([`GlyphAtlas::new`]) or straight RGBA ([`GlyphAtlas::new_rgba`]).
/// Create a new atlas when any of those changes.
pub struct GlyphAtlas {
    width: u32,
    height: u32,
    channels: usize,
    pixels: Vec<u8>,
    shelves: Vec<Shelf>,
    entries: HashMap<GlyphKey, AtlasEntry>,
}

impl GlyphAtlas {
    /// Create an empty coverage atlas of `width` x `height` pixels.
    pub fn new(width: u32, height: u32) -> GlyphAtlas {
        GlyphAtlas::with_channels(width, height, 1)
    }

    /// Create an empty RGBA atlas of `width` x `height` pixels.
    pub fn new_rgba(width: u32, height: u32) -> GlyphAtlas {
        GlyphAtlas::with_channels(width, height, 4)
    }

    fn with_channels(width: u32, height: u32, channels: usize) -> GlyphAtlas {
        GlyphAtlas {
            width,
            height,
            channels,
            pixels: vec![0; (width * height) as usize * channels],
            shelves: Vec::new(),
            entries: HashMap::new(),
        }
    }

    /// Bytes per pixel this atlas stores.
    pub fn channels(&self) -> usize {
        self.channels
    }

    /// Atlas width in pixels.
    pub fn width(&self) -> u32 {
        self.width
    }

    /// Atlas height in pixels.
    pub fn height(&self) -> u32 {
        self.height
    }

    /// Alpha values or RGBA pixels, row-major.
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

    /// The entry for `key`, if it is already cached.
    pub fn lookup(&self, key: GlyphKey) -> Option<AtlasEntry> {
        self.entries.get(&key).copied()
    }

    /// Rasterize `glyph_id` of `face` and pack it, or return the cached entry.
    ///
    /// Returns `None` when the glyph has no outline or the atlas is full.
    pub fn get_or_insert(
        &mut self,
        rasterizer: &mut Rasterizer,
        face: u16,
        font: &Font,
        glyph_id: u16,
        synth: Synthesis,
    ) -> Option<AtlasEntry> {
        let key = GlyphKey {
            face,
            glyph: glyph_id,
        };
        if let Some(entry) = self.lookup(key) {
            return Some(entry);
        }
        let image = rasterizer.rasterize(font, glyph_id, synth)?;
        self.insert(key, &image)
    }

    /// Pack an already rasterized glyph, or return the cached entry.
    ///
    /// Returns `None` when the atlas is full.
    pub fn insert(&mut self, key: GlyphKey, image: &GlyphImage) -> Option<AtlasEntry> {
        if let Some(entry) = self.lookup(key) {
            return Some(entry);
        }

        let (x, y) = if image.width == 0 || image.height == 0 {
            (0, 0)
        } else {
            self.allocate(image.width, image.height)?
        };

        if image.width > 0 && image.height > 0 {
            let channels = self.channels;
            debug_assert_eq!(
                image.content.channels(),
                channels,
                "glyph content does not fit this atlas"
            );
            for row in 0..image.height {
                let dst = ((y + row) * self.width + x) as usize * channels;
                let src = (row * image.width) as usize * channels;
                let len = image.width as usize * channels;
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
        self.entries.insert(key, entry);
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
    use crate::raster::GlyphContent;

    fn image(width: u32, height: u32, value: u8) -> GlyphImage {
        GlyphImage {
            width,
            height,
            left: 1,
            top: 2,
            content: GlyphContent::Mask,
            data: vec![value; (width * height) as usize],
        }
    }

    fn color_image(width: u32, height: u32, value: [u8; 4]) -> GlyphImage {
        GlyphImage {
            width,
            height,
            left: 0,
            top: 0,
            content: GlyphContent::Color,
            data: value.repeat((width * height) as usize),
        }
    }

    #[test]
    fn rgba_atlas_keeps_four_bytes_per_pixel() {
        let mut atlas = GlyphAtlas::new_rgba(16, 16);
        let entry = atlas
            .insert(key(0, 1), &color_image(2, 2, [10, 20, 30, 255]))
            .expect("colour glyph");
        assert_eq!(atlas.channels(), 4);
        let base = (entry.y * atlas.width() + entry.x) as usize * 4;
        assert_eq!(
            &atlas.pixels()[base..base + 4],
            &[10, 20, 30, 255],
            "the RGBA pixel lands at the entry"
        );
    }

    fn key(face: u16, glyph: u16) -> GlyphKey {
        GlyphKey { face, glyph }
    }

    #[test]
    fn packed_glyphs_land_at_their_entries() {
        let mut atlas = GlyphAtlas::new(16, 16);
        let a = atlas
            .insert(key(0, 1), &image(3, 3, 7))
            .expect("first glyph");
        let b = atlas
            .insert(key(0, 2), &image(3, 3, 9))
            .expect("second glyph");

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
        let first = atlas.insert(key(0, 1), &image(4, 4, 5)).expect("glyph");
        let second = atlas
            .insert(key(0, 1), &image(4, 4, 0))
            .expect("cached glyph");

        assert_eq!(first, second);
        assert_eq!(atlas.len(), 1);
        assert_eq!(atlas.pixels()[0], 5);
    }

    #[test]
    fn the_same_glyph_id_of_two_faces_gets_two_entries() {
        let mut atlas = GlyphAtlas::new(16, 16);
        let regular = atlas
            .insert(key(0, 7), &image(4, 4, 3))
            .expect("regular glyph");
        let bold = atlas
            .insert(key(1, 7), &image(4, 4, 6))
            .expect("bold glyph");

        assert_ne!((regular.x, regular.y), (bold.x, bold.y));
        assert_eq!(atlas.len(), 2);
        assert_eq!(atlas.pixels()[0], 3);
    }

    #[test]
    fn whitespace_takes_no_space() {
        let mut atlas = GlyphAtlas::new(4, 4);
        let entry = atlas
            .insert(key(0, 3), &image(0, 0, 0))
            .expect("whitespace");
        assert_eq!((entry.x, entry.y, entry.width, entry.height), (0, 0, 0, 0));
        assert!(atlas.pixels().iter().all(|&pixel| pixel == 0));
    }

    #[test]
    fn a_full_atlas_rejects_new_glyphs() {
        let mut atlas = GlyphAtlas::new(4, 4);
        assert!(atlas.insert(key(0, 1), &image(3, 3, 1)).is_some());
        assert!(atlas.insert(key(0, 2), &image(3, 3, 2)).is_none());
    }

    #[test]
    fn glyphs_of_many_heights_share_shelves() {
        let mut atlas = GlyphAtlas::new(256, 256);
        for id in 0..150u16 {
            let height = 6 + u32::from(id) % 25;
            let width = 6 + u32::from(id) % 5;
            assert!(
                atlas.insert(key(0, id), &image(width, height, 1)).is_some(),
                "glyph {id} (height {height}) did not fit: {} packed",
                atlas.len()
            );
        }
        assert_eq!(atlas.len(), 150);
    }
}
