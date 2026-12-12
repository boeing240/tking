//! System font discovery via `fontdb`.

use std::sync::Arc;

use fontdb::{Database, Family, Query};

/// Families tried in order when no family is configured.
///
/// All of them ship with Windows or with common developer tooling; the list
/// ends at Courier New, which is present on every Windows install.
pub const DEFAULT_FAMILIES: &[&str] = &[
    "Cascadia Mono",
    "Cascadia Code",
    "Consolas",
    "Lucida Console",
    "Courier New",
];

/// A face id owned by one [`FontDatabase`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct FaceId(fontdb::ID);

/// The set of fonts installed on this machine.
pub struct FontDatabase {
    db: Database,
}

impl FontDatabase {
    /// Scan the system font directories.
    pub fn new() -> FontDatabase {
        let mut db = Database::new();
        db.load_system_fonts();
        FontDatabase { db }
    }

    /// Build a database from an explicit set of directories, for tests.
    pub fn from_directories(dirs: &[&std::path::Path]) -> FontDatabase {
        let mut db = Database::new();
        for dir in dirs {
            db.load_fonts_dir(dir);
        }
        FontDatabase { db }
    }

    /// Number of discovered faces.
    pub fn len(&self) -> usize {
        self.db.len()
    }

    /// True when no font was found.
    pub fn is_empty(&self) -> bool {
        self.db.is_empty()
    }

    /// Resolve the first available family from `families`.
    pub fn resolve(&self, families: &[&str]) -> Option<FaceId> {
        let families: Vec<Family<'_>> = families.iter().map(|name| Family::Name(name)).collect();
        let query = Query {
            families: &families,
            ..Query::default()
        };
        self.db.query(&query).map(FaceId)
    }

    /// Resolve [`DEFAULT_FAMILIES`], then fall back to any monospaced face.
    pub fn resolve_default(&self) -> Option<FaceId> {
        self.resolve(DEFAULT_FAMILIES)
            .or_else(|| self.first_monospaced())
    }

    fn first_monospaced(&self) -> Option<FaceId> {
        let regular = self
            .db
            .faces()
            .find(|face| {
                face.monospaced
                    && face.style == fontdb::Style::Normal
                    && face.weight == fontdb::Weight::NORMAL
                    && face.stretch == fontdb::Stretch::Normal
            })
            .or_else(|| self.db.faces().find(|face| face.monospaced))?;
        Some(FaceId(regular.id))
    }

    /// Read the face's font file into memory.
    pub(crate) fn load(&self, face: FaceId) -> Option<(Arc<[u8]>, u32)> {
        self.db
            .with_face_data(face.0, |data, index| (Arc::from(data), index))
    }
}

impl Default for FontDatabase {
    fn default() -> Self {
        FontDatabase::new()
    }
}
