//! Faces for one terminal grid: styles, per-codepoint fallback and synthesis.

use std::collections::HashMap;
use std::sync::Arc;

use crate::discovery::FaceStyle;
use crate::raster::Synthesis;
use crate::{
    CellMetrics, DEFAULT_FAMILIES, FALLBACK_FAMILIES, FaceId, Font, FontDatabase, FontError,
};

/// The weight and slant a cell asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FontStyle {
    Regular,
    Bold,
    Italic,
    BoldItalic,
}

impl FontStyle {
    /// Every style, in a fixed order.
    pub const ALL: [FontStyle; 4] = [
        FontStyle::Regular,
        FontStyle::Bold,
        FontStyle::Italic,
        FontStyle::BoldItalic,
    ];

    /// Index into [`FontStyle::ALL`].
    pub fn index(self) -> usize {
        match self {
            FontStyle::Regular => 0,
            FontStyle::Bold => 1,
            FontStyle::Italic => 2,
            FontStyle::BoldItalic => 3,
        }
    }

    /// The style is at least as heavy as bold.
    pub fn bold(self) -> bool {
        matches!(self, FontStyle::Bold | FontStyle::BoldItalic)
    }

    /// The style is slanted.
    pub fn italic(self) -> bool {
        matches!(self, FontStyle::Italic | FontStyle::BoldItalic)
    }

    /// The style of a cell.
    pub fn of(bold: bool, italic: bool) -> FontStyle {
        match (bold, italic) {
            (false, false) => FontStyle::Regular,
            (true, false) => FontStyle::Bold,
            (false, true) => FontStyle::Italic,
            (true, true) => FontStyle::BoldItalic,
        }
    }
}

/// The families a config asks for, one list plus per-style overrides.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FamilySet {
    /// Families tried in order; empty means [`DEFAULT_FAMILIES`].
    pub regular: Vec<String>,
    /// Family used for bold cells; `None` keeps the regular list.
    pub bold: Option<String>,
    /// Family used for italic cells; `None` keeps the regular list.
    pub italic: Option<String>,
    /// Family used for bold-italic cells; `None` keeps the regular list.
    pub bold_italic: Option<String>,
}

impl FamilySet {
    /// A set with one family and no style overrides.
    pub fn single(family: &str) -> FamilySet {
        FamilySet {
            regular: vec![family.to_owned()],
            ..FamilySet::default()
        }
    }

    fn base(&self) -> Vec<String> {
        if self.regular.is_empty() {
            DEFAULT_FAMILIES
                .iter()
                .map(|name| name.to_string())
                .collect()
        } else {
            self.regular.clone()
        }
    }

    fn for_style(&self, style: FontStyle) -> Vec<String> {
        let override_name = match style {
            FontStyle::Regular => None,
            FontStyle::Bold => self.bold.as_ref(),
            FontStyle::Italic => self.italic.as_ref(),
            FontStyle::BoldItalic => self.bold_italic.as_ref(),
        };
        match override_name {
            Some(name) => vec![name.clone()],
            None => self.base(),
        }
    }
}

/// How many families the fallback chain keeps.
const MAX_FAMILIES: usize = 8;

struct StackFace {
    font: Font,
    synth: Synthesis,
}

/// Faces loaded for one size: one per family and style, plus fallbacks.
///
/// Every face carries its own atlas slot, so a synthesized bold face and the
/// regular face it was derived from never share cached glyphs.
pub struct FontStack {
    faces: Vec<StackFace>,
    /// Per family in chain order, the face index for each style.
    chain: Vec<[u8; 4]>,
    /// Face for each style as the config asked for it.
    style_faces: [u8; 4],
    by_char: HashMap<(char, FontStyle), u8>,
    size: f32,
    cell: CellMetrics,
}

impl FontStack {
    /// Load every face the config needs at `size` pixels.
    ///
    /// The first family that resolves defines the cell metrics; a family that
    /// has no bold or italic face gets a synthesized one.
    pub fn load(db: &FontDatabase, set: &FamilySet, size: f32) -> Result<FontStack, FontError> {
        if !size.is_finite() || size <= 0.0 {
            return Err(FontError::InvalidSize);
        }

        let mut names: Vec<String> = Vec::new();
        let push_name = |name: &str, names: &mut Vec<String>| {
            if !names.iter().any(|seen| seen.eq_ignore_ascii_case(name)) {
                names.push(name.to_owned());
            }
        };
        for name in set.base() {
            push_name(&name, &mut names);
        }
        for name in DEFAULT_FAMILIES {
            push_name(name, &mut names);
        }
        for name in FALLBACK_FAMILIES {
            push_name(name, &mut names);
        }
        names.truncate(MAX_FAMILIES);

        let mut loader = Loader {
            db,
            size,
            faces: Vec::new(),
            data: HashMap::new(),
            by_face: HashMap::new(),
        };
        let mut chain: Vec<[u8; 4]> = Vec::new();

        for name in &names {
            let Some(regular) = db.resolve_styled(&[name.as_str()], false, false) else {
                continue;
            };
            let mut slots = [0u8; 4];
            for style in FontStyle::ALL {
                let (face, synth) = resolve(db, &[name.as_str()], style, regular);
                slots[style.index()] = loader.load(face, synth)?;
            }
            chain.push(slots);
        }

        if chain.is_empty() {
            return Err(FontError::NoFace);
        }

        let mut style_faces = chain[0];
        for style in FontStyle::ALL {
            let wanted = set.for_style(style);
            let names: Vec<&str> = wanted.iter().map(String::as_str).collect();
            let Some(regular) = db.resolve_styled(&names, false, false) else {
                continue;
            };
            let (face, synth) = resolve(db, &names, style, regular);
            style_faces[style.index()] = loader.load(face, synth)?;
        }

        let cell = loader.faces[style_faces[0] as usize].font.cell_metrics();
        Ok(FontStack {
            faces: loader.faces,
            chain,
            style_faces,
            by_char: HashMap::new(),
            size,
            cell,
        })
    }

    /// Cell geometry, taken from the regular face of the first family.
    pub fn cell_metrics(&self) -> CellMetrics {
        self.cell
    }

    /// Pixel size every face was loaded at.
    pub fn size(&self) -> f32 {
        self.size
    }

    /// Number of loaded faces, including synthesized and fallback ones.
    pub fn len(&self) -> usize {
        self.faces.len()
    }

    /// True when no face was loaded; a loaded stack is never empty.
    pub fn is_empty(&self) -> bool {
        self.faces.is_empty()
    }

    /// The face the config picked for `style`.
    pub fn style_face(&self, style: FontStyle) -> u8 {
        self.style_faces[style.index()]
    }

    /// The face for one cell: `style`, or the first family that has `ch`.
    ///
    /// Prefers the configured face for the style, then the same style across
    /// the chain, then the regular face of a family that has the codepoint.
    pub fn face_for(&mut self, ch: char, style: FontStyle) -> u8 {
        if let Some(face) = self.by_char.get(&(ch, style)) {
            return *face;
        }
        let preferred = self.style_face(style);
        let mut found = preferred;
        if !self.faces[preferred as usize].font.has_glyph(ch) {
            'chain: for slots in &self.chain {
                for wanted in [style, FontStyle::Regular] {
                    let face = slots[wanted.index()];
                    if self.faces[face as usize].font.has_glyph(ch) {
                        found = face;
                        break 'chain;
                    }
                }
            }
        }
        self.by_char.insert((ch, style), found);
        found
    }

    /// The face behind an index from [`FontStack::face_for`].
    pub fn font(&self, face: u8) -> &Font {
        &self.faces[face as usize].font
    }

    /// Every loaded face, in load order.
    pub fn faces(&self) -> impl Iterator<Item = &Font> {
        self.faces.iter().map(|face| &face.font)
    }

    /// Whether the face's glyphs need emboldening or a slant at raster time.
    pub fn synthesis(&self, face: u8) -> Synthesis {
        self.faces[face as usize].synth
    }
}

/// The face a family list gives for `style`, and how far it had to be faked.
fn resolve(
    db: &FontDatabase,
    families: &[&str],
    style: FontStyle,
    regular: FaceId,
) -> (FaceId, Synthesis) {
    let face = db
        .resolve_styled(families, style.bold(), style.italic())
        .unwrap_or(regular);
    let declared = db.face_style(face).unwrap_or(FaceStyle {
        bold: false,
        italic: false,
    });
    let synth = Synthesis {
        bold: style.bold() && !declared.bold,
        italic: style.italic() && !declared.italic,
    };
    (face, synth)
}

/// Loads faces once and shares them between families and styles.
struct Loader<'a> {
    db: &'a FontDatabase,
    size: f32,
    faces: Vec<StackFace>,
    data: HashMap<FaceId, (Arc<[u8]>, u32)>,
    by_face: HashMap<(FaceId, bool, bool), u8>,
}

impl Loader<'_> {
    /// Load a face, reusing an entry already loaded with the same synthesis.
    fn load(&mut self, face: FaceId, synth: Synthesis) -> Result<u8, FontError> {
        let key = (face, synth.bold, synth.italic);
        if let Some(index) = self.by_face.get(&key) {
            return Ok(*index);
        }
        let (data, index) = match self.data.get(&face) {
            Some((data, index)) => (Arc::clone(data), *index),
            None => {
                let (data, index) = self.db.load(face).ok_or(FontError::UnreadableFace)?;
                self.data.insert(face, (Arc::clone(&data), index));
                (data, index)
            }
        };
        let font = Font::from_data(data, index, self.size)?;
        self.faces.push(StackFace { font, synth });
        let slot = (self.faces.len() - 1) as u8;
        self.by_face.insert(key, slot);
        Ok(slot)
    }
}
