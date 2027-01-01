//! Render-state snapshots turned into drawable scenes.
//!
//! This crate is the OS-free half of drawing: it owns the font pipeline and
//! the glyph atlas, and turns a [`Session`] snapshot into a [`Scene`] of
//! pixel-space quads. The GPU backend lives in `crates/app`.

pub mod frame;
pub mod scene;

use std::collections::{HashMap, HashSet};
use std::fmt;
use std::sync::Arc;

pub use frame::{
    CaptionButton, FindBar, FindBarHit, FindBarLayout, Frame, Header, HeaderHit, HeaderLayout,
    HeaderMotion, PaneView, ScrollbarHit, ScrollbarLayout, SuggestionAnchor, SuggestionLayout,
    SuggestionPopup, find_bar_layout, header_layout, scrollbar_layout, scrollbar_visible,
    suggestion_layout,
};
pub use scene::{BackgroundQuad, GlyphQuad, ImageQuad, Scene, SolidQuad};

use frame::{
    CAPTION_GLYPH, GLYPH_STROKE, NEW_TAB_RADIUS, PLUS_SIZE, TAB_ACTIVE_BLEND,
    TAB_ACTIVE_HOVER_BLEND, TAB_CROSS_SIZE, TAB_HOVER_BLEND, TAB_RADIUS, TAB_TEXT_DIM,
    TAB_TEXT_HOVER, TAB_TEXT_INSET, TAB_TEXT_UNFOCUSED, UI_FAMILY, UI_FONT_SIZE, scaled,
};

use tking_core::{FontFeature, PaneId, PromptMarkKind, Rect, Session};
use tking_font::{
    AtlasEntry, CellMetrics, FamilySet, FeatureOverride, FontDatabase, FontError, FontStack,
    FontStyle, GlyphAtlas, GlyphContent, GlyphImage, GlyphKey, Rasterizer, ShapedText, Shaper,
};
use tking_vt_sys::{
    CursorStyle, Error as VtError, GhosttySgrUnderline, Image, Rgb, Scrollbar, Style, StyleColor,
    StyledCell,
};

/// Reserved texture id of the window background picture.
const BACKGROUND_IMAGE_ID: u32 = u32::MAX;

/// Stroke width of bar, underline and hollow cursors, in logical pixels.
const CURSOR_STROKE: f32 = 2.0;
/// Minimum contrast between highlighted text and its fill.
const MIN_HIGHLIGHT_CONTRAST: f32 = 4.5;
/// How far a search match moves from the background toward the cursor color.
const SEARCH_MATCH_MIX: f32 = 0.24;
/// Scrollbar thumb blend over the background: at rest, focused and hovered.
const SCROLLBAR_THUMB_BLEND: f32 = 0.24;
const SCROLLBAR_THUMB_FOCUSED_BLEND: f32 = 0.40;
const SCROLLBAR_THUMB_HOVER_BLEND: f32 = 0.68;
/// The faint track shown only while the pointer is over the scrollbar.
const SCROLLBAR_TRACK_HOVER_BLEND: f32 = 0.08;

/// Solid, theme-derived overlay surfaces keep the terminal text underneath hidden.
const OVERLAY_SURFACE_BLEND: f32 = 0.09;
const OVERLAY_CONTROL_BLEND: f32 = 0.13;
const OVERLAY_ACTIVE_BLEND: f32 = 0.21;
const OVERLAY_LABEL_BLEND: f32 = 0.75;

/// Face index offset of the interface font stack in the shared glyph atlas.
/// `FontStack` loads at most 36 faces (8 families, four styles each), well
/// below this offset.
const UI_FACE_BASE: u16 = 128;

/// Why a scene could not be built.
#[derive(Debug)]
pub enum UiError {
    /// No usable monospaced font is installed.
    NoFont,
    /// The font file or size is unusable.
    Font(FontError),
    /// The terminal rejected a snapshot query.
    Vt(VtError),
}

impl fmt::Display for UiError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            UiError::NoFont => f.write_str("no usable monospaced font found"),
            UiError::Font(err) => write!(f, "font: {err}"),
            UiError::Vt(err) => write!(f, "terminal: {err}"),
        }
    }
}

impl std::error::Error for UiError {}

impl From<FontError> for UiError {
    fn from(err: FontError) -> UiError {
        UiError::Font(err)
    }
}

impl From<VtError> for UiError {
    fn from(err: VtError) -> UiError {
        UiError::Vt(err)
    }
}

/// Tunables for [`Ui`].
#[derive(Debug, Clone, PartialEq)]
pub struct UiConfig {
    /// Font size in logical pixels at scale 1.0.
    pub font_size: f32,
    /// Physical pixels per logical pixel.
    pub scale: f32,
    /// Horizontal and vertical space around the grid, in logical pixels.
    pub padding: (u32, u32),
    /// Preferred font families in fallback order; the built-in list applies
    /// when empty.
    pub font_families: Vec<String>,
    /// Family for bold cells; `None` keeps [`UiConfig::font_families`].
    pub font_family_bold: Option<String>,
    /// Family for italic cells; `None` keeps [`UiConfig::font_families`].
    pub font_family_italic: Option<String>,
    /// Family for bold-italic cells; `None` keeps [`UiConfig::font_families`].
    pub font_family_bold_italic: Option<String>,
    /// OpenType features applied on top of the built-in defaults.
    pub font_features: Vec<FontFeature>,
    /// Background of selected cells; `None` swaps the cell colors instead.
    pub selection_background: Option<Rgb>,
    /// Foreground of selected default-colored cells.
    pub selection_foreground: Option<Rgb>,
    /// Text color drawn inside a block cursor.
    pub cursor_text: Rgb,
    /// Side of the square glyph atlas, in pixels.
    pub atlas_size: u32,
    /// Background behind the panes; the active tab is filled with it too.
    pub background: Rgb,
    /// Default text color; the header shades are blended from this and the
    /// background.
    pub foreground: Rgb,
    /// Window header (title bar) height in logical pixels.
    pub header_height: u32,
    /// Alpha of the window background, 0.0..=1.0.
    pub background_opacity: f32,
    /// Alpha of the background picture, 0.0..=1.0.
    pub background_image_opacity: f32,
}

impl Default for UiConfig {
    fn default() -> UiConfig {
        UiConfig {
            font_size: 16.0,
            scale: 1.0,
            padding: (0, 0),
            font_families: Vec::new(),
            font_family_bold: None,
            font_family_italic: None,
            font_family_bold_italic: None,
            font_features: Vec::new(),
            selection_background: None,
            selection_foreground: None,
            cursor_text: Rgb::default(),
            atlas_size: 1024,
            background: Rgb::default(),
            foreground: Rgb {
                r: 255,
                g: 255,
                b: 255,
            },
            header_height: frame::HEADER_HEIGHT,
            background_opacity: 1.0,
            background_image_opacity: 1.0,
        }
    }
}

/// The font fields of [`UiConfig`], reused for a live reload.
#[derive(Debug, Clone, PartialEq)]
pub struct UiFont {
    pub font_size: f32,
    pub font_families: Vec<String>,
    pub font_family_bold: Option<String>,
    pub font_family_italic: Option<String>,
    pub font_family_bold_italic: Option<String>,
    pub font_features: Vec<FontFeature>,
}

/// Turns session snapshots into scenes and owns the font pipeline.
pub struct Ui {
    db: FontDatabase,
    families: FamilySet,
    features: Vec<FontFeature>,
    fonts: FontStack,
    ui_fonts: FontStack,
    cell: CellMetrics,
    shaper: Shaper,
    rasterizer: Rasterizer,
    atlas: GlyphAtlas,
    color_atlas: GlyphAtlas,
    atlas_generation: u64,
    font_size: f32,
    scale: f32,
    padding_logical: (u32, u32),
    padding: (u32, u32),
    selection_background: Option<Rgb>,
    selection_foreground: Option<Rgb>,
    cursor_text: Rgb,
    background: Rgb,
    foreground: Rgb,
    header_height_logical: u32,
    header_height: u32,
    background_opacity: f32,
    background_image_opacity: f32,
    /// Texture key of the background picture, when one is set.
    background_image: Option<(u32, u64)>,
    background_generation: u64,
    cursor_visible: bool,
    /// Pixels of every image the last frame referenced, keyed by
    /// `(image_id, generation)`.
    images: HashMap<(u32, u64), Arc<Image>>,
}

impl Ui {
    /// Load the configured font (or the default monospaced one) at
    /// `config.font_size * config.scale`.
    pub fn new(config: UiConfig) -> Result<Ui, UiError> {
        let db = FontDatabase::new();
        let families = FamilySet {
            regular: config.font_families.clone(),
            bold: config.font_family_bold.clone(),
            italic: config.font_family_italic.clone(),
            bold_italic: config.font_family_bold_italic.clone(),
        };
        let scale = if config.scale.is_finite() && config.scale > 0.0 {
            config.scale
        } else {
            1.0
        };
        let fonts = FontStack::load(&db, &families, config.font_size * scale).map_err(|err| {
            if err == FontError::NoFace {
                UiError::NoFont
            } else {
                UiError::Font(err)
            }
        })?;
        let cell = terminal_cell_metrics(&fonts, scale);
        let ui_fonts = load_ui_fonts(&db, scale)?;
        let features: Vec<FeatureOverride> = config
            .font_features
            .iter()
            .map(|feature| (feature.tag, feature.value))
            .collect();
        Ok(Ui {
            db,
            families,
            fonts,
            ui_fonts,
            cell,
            shaper: Shaper::with_overrides(&features),
            rasterizer: Rasterizer::new(),
            atlas: GlyphAtlas::new(config.atlas_size, config.atlas_size),
            color_atlas: GlyphAtlas::new_rgba(config.atlas_size, config.atlas_size),
            atlas_generation: 0,
            features: config.font_features.clone(),
            font_size: config.font_size,
            scale,
            padding_logical: config.padding,
            padding: scale_grid_padding(config.padding, scale),
            selection_background: config.selection_background,
            selection_foreground: config.selection_foreground,
            cursor_text: config.cursor_text,
            background: config.background,
            foreground: config.foreground,
            header_height_logical: config.header_height,
            header_height: physical_padding(config.header_height, scale),
            background_opacity: config.background_opacity.clamp(0.0, 1.0),
            background_image_opacity: config.background_image_opacity.clamp(0.0, 1.0),
            background_image: None,
            background_generation: 0,
            cursor_visible: true,
            images: HashMap::new(),
        })
    }

    /// Cell size in physical pixels.
    pub fn cell_metrics(&self) -> CellMetrics {
        self.cell
    }

    /// Horizontal and vertical space around the grid, in physical pixels.
    pub fn padding(&self) -> (u32, u32) {
        self.padding
    }

    /// Physical padding for a pane, reduced if necessary to fit its first cell.
    pub fn pane_padding(&self, width: u32, height: u32) -> (u32, u32) {
        let (x, y) = self.padding;
        (
            x.min(width.saturating_sub(self.cell.cell_width) / 2),
            y.min(height.saturating_sub(self.cell.cell_height) / 2),
        )
    }

    /// Header height in physical pixels.
    pub fn header_height(&self) -> u32 {
        self.header_height
    }

    /// Change the header height in logical pixels; 0 removes the header band.
    pub fn set_header_height(&mut self, logical: u32) {
        self.header_height_logical = logical;
        self.header_height = physical_padding(logical, self.scale);
    }

    /// Where the header draws its parts for `count` tabs.
    pub fn header_layout(&self, width: u32, count: usize) -> HeaderLayout {
        frame::header_layout(width, self.header_height, count, self.scale)
    }

    /// Where the find bar draws its parts inside `pane`.
    pub fn find_bar_layout(&self, pane: Rect) -> FindBarLayout {
        frame::find_bar_layout(pane, self.scale)
    }

    /// Where suggestions can display at least one full row, clear of search
    /// and the input row. An invisible popup must not consume shell keys.
    pub fn suggestion_popup_layout(
        &self,
        pane: Rect,
        col: u16,
        row: u32,
        count: usize,
        find_pane: Option<Rect>,
    ) -> Option<SuggestionLayout> {
        let layout = frame::suggestion_layout_avoiding(
            pane,
            SuggestionAnchor {
                col,
                row,
                cell_width: self.cell.cell_width,
                cell_height: self.cell.cell_height,
                padding: self.pane_padding(pane.width, pane.height),
            },
            count,
            self.scale,
            find_pane.map(|rect| self.find_bar_layout(rect).rect),
        );
        let min_width = 2 * (layout.pad + scaled(8.0, self.scale));
        (layout.rect.height > 0
            && layout.rect.width > min_width
            && layout.row_height >= self.ui_fonts.cell_metrics().cell_height)
            .then_some(layout)
    }

    /// Current physical pixels per logical pixel.
    pub fn scale(&self) -> f32 {
        self.scale
    }

    /// The atlas the last scene referred to.
    pub fn atlas(&self) -> &GlyphAtlas {
        &self.atlas
    }

    /// The RGBA atlas colour glyphs come from.
    pub fn color_atlas(&self) -> &GlyphAtlas {
        &self.color_atlas
    }

    /// Version of the atlas pixels; changes whenever a glyph is packed.
    pub fn atlas_generation(&self) -> u64 {
        self.atlas_generation
    }

    /// Show or hide the cursor; the app hides it while blinking.
    pub fn set_cursor_visible(&mut self, visible: bool) {
        self.cursor_visible = visible;
    }

    /// Change the window background opacity, 0.0..=1.0.
    pub fn set_background_opacity(&mut self, opacity: f32) {
        self.background_opacity = opacity.clamp(0.0, 1.0);
    }

    /// Change the background picture opacity, 0.0..=1.0.
    pub fn set_background_image_opacity(&mut self, opacity: f32) {
        self.background_image_opacity = opacity.clamp(0.0, 1.0);
    }

    /// Set or clear the window background picture.
    pub fn set_background_image(&mut self, image: Option<Image>) {
        match image {
            Some(image) => {
                self.background_generation += 1;
                let key = (BACKGROUND_IMAGE_ID, self.background_generation);
                self.images.insert(key, Arc::new(image));
                self.background_image = Some(key);
            }
            None => self.background_image = None,
        }
    }

    /// Pixels of an image the last scene referenced.
    pub fn image_pixels(&self, image_id: u32, generation: u64) -> Option<&Image> {
        self.images
            .get(&(image_id, generation))
            .map(|image| image.as_ref())
    }

    /// Reload the font for a new DPI scale, discarding the atlas.
    pub fn set_scale(&mut self, scale: f32) -> Result<(), UiError> {
        if !scale.is_finite() || scale <= 0.0 || (scale - self.scale).abs() < f32::EPSILON {
            return Ok(());
        }
        let fonts = FontStack::load(&self.db, &self.families, self.font_size * scale)?;
        let ui_fonts = load_ui_fonts(&self.db, scale)?;
        self.cell = terminal_cell_metrics(&fonts, scale);
        self.fonts = fonts;
        self.ui_fonts = ui_fonts;
        self.scale = scale;
        self.padding = scale_grid_padding(self.padding_logical, scale);
        self.header_height = physical_padding(self.header_height_logical, scale);
        self.atlas.clear();
        self.color_atlas.clear();
        self.atlas_generation += 1;
        Ok(())
    }

    /// Reload the font at a new logical size, discarding the atlas.
    pub fn set_font_size(&mut self, font_size: f32) -> Result<(), UiError> {
        let font = UiFont {
            font_size,
            ..self.font_config()
        };
        self.set_font(font)
    }

    /// The font settings the current faces were loaded with.
    pub fn font_config(&self) -> UiFont {
        UiFont {
            font_size: self.font_size,
            font_families: self.families.regular.clone(),
            font_family_bold: self.families.bold.clone(),
            font_family_italic: self.families.italic.clone(),
            font_family_bold_italic: self.families.bold_italic.clone(),
            font_features: self.features.clone(),
        }
    }

    /// Reload families, features and size, discarding the atlas.
    pub fn set_font(&mut self, font: UiFont) -> Result<(), UiError> {
        if !font.font_size.is_finite() || font.font_size <= 0.0 {
            return Ok(());
        }
        let families = FamilySet {
            regular: font.font_families,
            bold: font.font_family_bold,
            italic: font.font_family_italic,
            bold_italic: font.font_family_bold_italic,
        };
        let fonts = FontStack::load(&self.db, &families, font.font_size * self.scale)?;
        let ui_fonts = load_ui_fonts(&self.db, self.scale)?;
        let features: Vec<FeatureOverride> = font
            .font_features
            .iter()
            .map(|feature| (feature.tag, feature.value))
            .collect();
        self.cell = terminal_cell_metrics(&fonts, self.scale);
        self.fonts = fonts;
        self.ui_fonts = ui_fonts;
        self.families = families;
        self.shaper = Shaper::with_overrides(&features);
        self.features = font.font_features;
        self.font_size = font.font_size;
        self.atlas.clear();
        self.color_atlas.clear();
        self.atlas_generation += 1;
        Ok(())
    }

    /// Reload the grid padding for the current scale.
    pub fn set_padding(&mut self, padding: (u32, u32)) {
        self.padding_logical = padding;
        self.padding = scale_grid_padding(padding, self.scale);
    }

    /// Repaint with new theme colors; the atlas is unaffected.
    pub fn set_colors(
        &mut self,
        background: Rgb,
        foreground: Rgb,
        selection_background: Option<Rgb>,
        selection_foreground: Option<Rgb>,
        cursor_text: Rgb,
    ) {
        self.background = background;
        self.foreground = foreground;
        self.selection_background = selection_background;
        self.selection_foreground = selection_foreground;
        self.cursor_text = cursor_text;
    }

    /// Font size in logical pixels at scale 1.0.
    pub fn font_size(&self) -> f32 {
        self.font_size
    }

    /// Physical space needed for a grid, including padding but not the header.
    pub fn grid_area_size(&self, cols: u16, rows: u16) -> (u32, u32) {
        let (x, y) = self.padding;
        (
            self.cell
                .cell_width
                .saturating_mul(cols.into())
                .saturating_add(x.saturating_mul(2)),
            self.cell
                .cell_height
                .saturating_mul(rows.into())
                .saturating_add(y.saturating_mul(2)),
        )
    }

    /// How many whole cells fit in a `width` x `height` physical-pixel area.
    pub fn grid_size(&self, width: u32, height: u32) -> (u16, u16) {
        let (padding_x, padding_y) = self.pane_padding(width, height);
        let inner_w = width - padding_x * 2;
        let inner_h = height - padding_y * 2;
        (
            (inner_w / self.cell.cell_width).max(1) as u16,
            (inner_h / self.cell.cell_height).max(1) as u16,
        )
    }

    /// Grid cell under a physical-pixel position, clamped to the grid.
    pub fn cell_at(&self, x: f64, y: f64, width: u32, height: u32) -> (u16, u32) {
        let (cols, rows) = self.grid_size(width, height);
        let cell_w = self.cell.cell_width as f64;
        let cell_h = self.cell.cell_height as f64;
        let (padding_x, padding_y) = self.pane_padding(width, height);
        let col = ((x - padding_x as f64) / cell_w)
            .floor()
            .clamp(0.0, (cols - 1) as f64);
        let row = ((y - padding_y as f64) / cell_h)
            .floor()
            .clamp(0.0, (rows - 1) as f64);
        (col as u16, row as u32)
    }

    /// Build a scene from one session's render state over the whole window.
    pub fn build(
        &mut self,
        session: &mut Session,
        width: u32,
        height: u32,
    ) -> Result<Scene, UiError> {
        let mut frame = Frame {
            width,
            height,
            panes: vec![PaneView {
                id: PaneId(0),
                rect: Rect {
                    x: 0,
                    y: 0,
                    width,
                    height,
                },
                session,
                focused: true,
                scrollbar: 0.0,
                scrollbar_hover: 0.0,
                overlay: false,
            }],
            header: None,
            find: None,
            suggestions: None,
        };
        self.build_frame(&mut frame)
    }

    /// Build one scene for the window: the tab strip, then every pane
    /// translated into its rectangle.
    ///
    /// The atlas is shared by the panes and the strip, so an atlas overflow
    /// rebuilds the whole frame instead of a single pane.
    pub fn build_frame(&mut self, frame: &mut Frame<'_>) -> Result<Scene, UiError> {
        for attempt in 0..2 {
            let mut scene = Scene {
                width: frame.width,
                height: frame.height,
                background: self.background,
                opacity: self.background_opacity,
                solids: Vec::new(),
                glyphs: Vec::new(),
                color_glyphs: Vec::new(),
                images: Vec::new(),
                background_image: self.background_quad(frame.width, frame.height),
                overlay: None,
                atlas_generation: self.atlas_generation,
            };
            let mut overflow = false;
            let mut scrollbars = Vec::new();
            if let Some(header) = &frame.header {
                self.fill_header(&mut scene, header, &mut overflow);
            }
            let has_overlay = frame.panes.iter().any(|pane| pane.overlay);
            for pane in &mut frame.panes {
                // An overlay pane covers the scrollbar of the panes under it
                // and its own text paints in the overlay layer, above any
                // scrollbar solid, so no scrollbar is drawn while one is up.
                if !has_overlay
                    && pane.scrollbar > 0.001
                    && let Ok(bar) = pane.session.scrollbar()
                {
                    scrollbars.push((
                        pane.rect,
                        bar,
                        pane.focused,
                        pane.scrollbar,
                        pane.scrollbar_hover,
                    ));
                }
                self.fill_pane(&mut scene, pane, &mut overflow)?;
            }
            if !scrollbars.is_empty() {
                scene.begin_overlay();
                for (rect, bar, focused, opacity, hover) in scrollbars {
                    self.fill_scrollbar(&mut scene, rect, bar, focused, opacity, hover);
                }
            }
            if let Some(find) = &frame.find {
                // The bar covers grid text, so it needs its own layer: glyphs
                // otherwise paint after every solid and bleed through it.
                scene.begin_overlay();
                self.fill_find(&mut scene, find, &mut overflow);
            }
            if let Some(suggestions) = &frame.suggestions {
                scene.begin_overlay();
                self.fill_suggestions(
                    &mut scene,
                    suggestions,
                    frame.find.as_ref().map(|find| find.pane),
                    &mut overflow,
                );
            }
            scene.images.sort_by_key(|quad| (quad.layer as i32, quad.z));
            let shown: HashSet<(u32, u64)> = scene
                .images
                .iter()
                .map(|quad| (quad.image_id, quad.generation))
                .collect();
            self.images
                .retain(|key, _| shown.contains(key) || self.background_image == Some(*key));
            if !overflow || attempt == 1 {
                return Ok(scene);
            }
            // Every atlas coordinate in the discarded scene is stale now.
            self.atlas.clear();
            self.atlas_generation += 1;
        }
        unreachable!("the second attempt returns the scene")
    }

    fn background_quad(&self, width: u32, height: u32) -> Option<BackgroundQuad> {
        let key = self.background_image?;
        let image = self.images.get(&key)?;
        if image.width == 0 || image.height == 0 || width == 0 || height == 0 {
            return None;
        }
        let scale = (width as f32 / image.width as f32).max(height as f32 / image.height as f32);
        let draw_width = image.width as f32 * scale;
        let draw_height = image.height as f32 * scale;
        Some(BackgroundQuad {
            x: (width as f32 - draw_width) / 2.0,
            y: (height as f32 - draw_height) / 2.0,
            width: draw_width,
            height: draw_height,
            source: [0, 0, image.width, image.height],
            image_id: key.0,
            generation: key.1,
            opacity: self.background_image_opacity,
        })
    }

    fn fill_pane(
        &mut self,
        scene: &mut Scene,
        pane: &mut PaneView<'_>,
        overflow: &mut bool,
    ) -> Result<(), UiError> {
        if pane.overlay {
            scene.begin_overlay();
        }
        let (cols, rows) = pane.session.size()?;
        let selected = pane.session.selection_cells(cols, rows);
        let search = pane.session.search_cells(cols, rows);
        let mut prompt_rows = vec![None; rows as usize];
        for mark in pane.session.prompt_marks() {
            if let Some(slot) = prompt_rows.get_mut(mark.row as usize) {
                *slot = Some(mark.kind);
            }
        }
        let placements = pane.session.images()?;
        let cell_w = self.cell.cell_width as f32;
        let cell_h = self.cell.cell_height as f32;
        let (padding_x, padding_y) = self.pane_padding(pane.rect.width, pane.rect.height);
        let origin_x = pane.rect.x as f32 + padding_x as f32;
        let origin_y = pane.rect.y as f32 + padding_y as f32;

        for placement in placements {
            let key = (placement.image_id, placement.generation);
            if let std::collections::hash_map::Entry::Vacant(slot) = self.images.entry(key) {
                if let Some(image) = pane.session.image_pixels(placement.image_id) {
                    slot.insert(Arc::new(image));
                }
            }
            if !self.images.contains_key(&key) {
                continue;
            }
            scene.images.push(ImageQuad {
                x: origin_x
                    + placement.viewport_col as f32 * cell_w
                    + placement.cell_offset_x as f32,
                y: origin_y
                    + placement.viewport_row as f32 * cell_h
                    + placement.cell_offset_y as f32,
                width: placement.pixel_width as f32,
                height: placement.pixel_height as f32,
                source: [
                    placement.source_x,
                    placement.source_y,
                    placement.source_width,
                    placement.source_height,
                ],
                image_id: placement.image_id,
                generation: placement.generation,
                layer: placement.layer,
                z: placement.z,
            });
        }

        let render = pane.session.render_mut()?;
        let default_bg = render.background()?;
        let default_fg = render.foreground()?;
        if pane.overlay {
            // The pane sits over its sibling, so it needs its own backdrop:
            // the sibling's background and glyphs are in the base layer and
            // would otherwise show through every empty cell.
            scene.solids.push(SolidQuad {
                x: pane.rect.x as f32,
                y: pane.rect.y as f32,
                width: pane.rect.width as f32,
                height: pane.rect.height as f32,
                color: default_bg,
            });
            let edge = self.scale.round().max(1.0);
            scene.solids.push(SolidQuad {
                x: pane.rect.x as f32,
                y: pane.rect.y as f32,
                width: edge,
                height: pane.rect.height as f32,
                color: blend(default_bg, default_fg, 0.18),
            });
        }
        let palette = render.palette()?;
        let cursor = render.cursor()?;
        let cursor_color = render.cursor_color()?.unwrap_or(default_fg);
        let cursor_drawn = pane.focused && self.cursor_visible;
        let cursor_block = cursor
            .filter(|cursor| cursor_drawn && cursor.visible && cursor.in_viewport)
            .filter(|cursor| cursor.style == CursorStyle::Block)
            .map(|cursor| (cursor.x, cursor.y));
        let cursor_text = ensure_contrast(self.cursor_text, cursor_color, default_bg);
        let search_match_bg = blend(default_bg, cursor_color, SEARCH_MATCH_MIX);

        for y in 0..rows {
            let cells = render.row_cells(y)?;
            let row_top = origin_y + y as f32 * cell_h;
            if let Some(kind) = prompt_rows.get(y as usize).copied().flatten() {
                self.push_prompt_mark(
                    scene,
                    kind,
                    origin_x,
                    pane.rect.x as f32,
                    row_top,
                    cell_h,
                    &palette,
                    default_bg,
                    default_fg,
                );
            }
            let mut run: Option<Run> = None;

            for (x, cell) in cells.iter().enumerate() {
                let (mut fg, mut bg) = resolve_pair(cell, &palette, default_fg, default_bg);
                if selected
                    .get(y as usize * cols as usize + x)
                    .copied()
                    .unwrap_or(false)
                {
                    (fg, bg) = selected_colors(
                        fg,
                        bg,
                        default_fg,
                        self.selection_background,
                        self.selection_foreground,
                    );
                }
                let mark = search
                    .get(y as usize * cols as usize + x)
                    .copied()
                    .unwrap_or(0);
                if mark == 2 {
                    (fg, bg) = selected_colors(
                        fg,
                        bg,
                        default_fg,
                        self.selection_background,
                        self.selection_foreground,
                    );
                } else if mark != 0 {
                    let preferred = self.selection_foreground.unwrap_or(default_fg);
                    fg = ensure_contrast(fg, search_match_bg, preferred);
                    bg = search_match_bg;
                }
                if cursor_block == Some((x as u16, y)) {
                    fg = cursor_text;
                }
                if bg != default_bg {
                    scene.solids.push(SolidQuad {
                        x: origin_x + x as f32 * cell_w,
                        y: row_top,
                        width: cell_w,
                        height: cell_h,
                        color: bg,
                    });
                }

                match cell.ch {
                    Some(ch) => {
                        if let Some(current) = run.as_mut() {
                            if continues_cluster(&current.text, ch) {
                                match &cell.cluster {
                                    Some(cluster) => current.text.push_str(cluster),
                                    None => current.text.push(ch),
                                }
                                continue;
                            }
                        }
                        let key = RunKey {
                            face: self.fonts.face_for(
                                ch,
                                FontStyle::of(cell.style.bold(), cell.style.italic()),
                            ),
                            style: cell.style,
                            fg,
                            bg,
                        };
                        let text = cell.cluster.as_deref().unwrap_or("");
                        match run.as_mut() {
                            Some(current) if current.key == key => {
                                current.cells.push((current.text.len() as u32, x as u16));
                                match text {
                                    "" => current.text.push(ch),
                                    text => current.text.push_str(text),
                                }
                            }
                            _ => {
                                self.flush_run(
                                    scene,
                                    run.take(),
                                    row_top,
                                    origin_x,
                                    &palette,
                                    overflow,
                                );
                                run = Some(Run {
                                    start: x as u16,
                                    key,
                                    cells: vec![(0, x as u16)],
                                    text: match text {
                                        "" => String::from(ch),
                                        text => text.to_owned(),
                                    },
                                });
                            }
                        }
                    }
                    None => {
                        // A wide cluster leaves its trailing half empty. Keep
                        // the run open so a continuation cell after the gap
                        // (an emoji modifier, the emoji after a ZWJ) can
                        // still join it.
                    }
                }
            }
            self.flush_run(scene, run.take(), row_top, origin_x, &palette, overflow);
            self.outline_selected_match(
                scene,
                &search,
                y,
                cols,
                origin_x,
                row_top,
                cell_w,
                cell_h,
                cursor_color,
            );
        }

        if let Some(cursor) = cursor
            && pane.focused
            && self.cursor_visible
            && cursor.visible
            && cursor.in_viewport
        {
            push_cursor(
                scene,
                &cursor,
                cursor_color,
                (origin_x, origin_y),
                cell_w,
                cell_h,
                self.scale,
            );
        }

        Ok(())
    }

    /// Draw the prompt gutter bar for one row, in the left padding.
    ///
    /// The bar sits outside the grid so it never covers text: neutral for a
    /// prompt or a successful command, palette red for a failure. With no
    /// padding to hold it (padding 0) it is skipped rather than drawn over
    /// the first column.
    #[allow(clippy::too_many_arguments)]
    fn push_prompt_mark(
        &self,
        scene: &mut Scene,
        kind: PromptMarkKind,
        origin_x: f32,
        pane_x: f32,
        row_top: f32,
        cell_h: f32,
        palette: &[Rgb; 256],
        background: Rgb,
        foreground: Rgb,
    ) {
        let width = (self.scale * 3.0).round().max(2.0);
        let gap = (self.scale * 2.0).round().max(1.0);
        let x = origin_x - width - gap;
        if x < pane_x {
            return;
        }
        let color = match kind {
            PromptMarkKind::Failed => palette[1],
            PromptMarkKind::Ok => blend(background, foreground, 0.35),
            PromptMarkKind::Prompt => blend(background, foreground, 0.22),
        };
        scene.solids.push(SolidQuad {
            x,
            y: row_top,
            width,
            height: cell_h,
            color,
        });
    }

    /// Draw the scrollbar overlay: a rounded thumb without a track at rest,
    /// with a faint track and a brighter thumb while hovered.
    fn fill_scrollbar(
        &self,
        scene: &mut Scene,
        pane: Rect,
        bar: Scrollbar,
        focused: bool,
        opacity: f32,
        hover: f32,
    ) {
        let opacity = opacity.clamp(0.0, 1.0);
        let hover = hover.clamp(0.0, 1.0);
        if opacity <= 0.001 {
            return;
        }
        let Some(layout) =
            frame::scrollbar_layout(pane, bar.total, bar.offset, bar.len, self.scale)
        else {
            return;
        };
        let radius = layout.thumb.width / 2;
        let track_amount = SCROLLBAR_TRACK_HOVER_BLEND * hover * opacity;
        if track_amount > 0.0005 {
            let track = blend(self.background, self.foreground, track_amount);
            push_rounded(scene, layout.track, radius, track);
        }
        let base = if focused {
            SCROLLBAR_THUMB_FOCUSED_BLEND
        } else {
            SCROLLBAR_THUMB_BLEND
        };
        let amount = lerp(base, SCROLLBAR_THUMB_HOVER_BLEND, hover) * opacity;
        let thumb = blend(self.background, self.foreground, amount);
        push_rounded(scene, layout.thumb, radius, thumb);
    }

    fn fill_find(&mut self, scene: &mut Scene, find: &FindBar<'_>, overflow: &mut bool) {
        let layout = frame::find_bar_layout(find.pane, self.scale);
        let background = self.background;
        let foreground = self.foreground;
        let surface = blend(background, foreground, OVERLAY_SURFACE_BLEND);
        let control = blend(background, foreground, OVERLAY_CONTROL_BLEND);
        let field = if find.focused {
            blend(background, foreground, OVERLAY_ACTIVE_BLEND)
        } else {
            control
        };
        let label = blend(background, foreground, OVERLAY_LABEL_BLEND);
        let radius = scaled(frame::OVERLAY_ITEM_RADIUS, self.scale);
        push_rounded(
            scene,
            layout.rect,
            scaled(frame::OVERLAY_RADIUS, self.scale),
            surface,
        );
        push_rounded(scene, layout.text, radius, field);
        let metrics = self.ui_fonts.cell_metrics();
        if layout.text.height >= metrics.cell_height {
            let pad = scaled(8.0, self.scale);
            let caret = if find.focused {
                scaled(1.0, self.scale).max(1)
            } else {
                0
            };
            let width = layout.text.width.saturating_sub(2 * pad + caret) as f32;
            if width > 0.0 {
                let face = self.ui_fonts.style_face(FontStyle::Regular);
                let font = self.ui_fonts.font(face);
                let placeholder = find.needle.is_empty();
                let shaped = if placeholder {
                    self.shaper.shape(font, "Find")
                } else {
                    let mut chars = (width / metrics.cell_width.max(1) as f32) as usize + 1;
                    loop {
                        let text = truncate_head(find.needle, chars);
                        let shaped = self.shaper.shape(font, &text);
                        if shaped.advance <= width || chars == 0 {
                            break shaped;
                        }
                        chars -= 1;
                    }
                };
                let x = (layout.text.x + pad) as f32;
                let y = layout.text.y + (layout.text.height - metrics.cell_height) / 2;
                let ink = ensure_contrast(foreground, field, foreground);
                let gap = if placeholder { (2 * caret) as f32 } else { 0.0 };
                self.push_shaped(
                    scene,
                    &shaped,
                    UI_FACE_BASE + face as u16,
                    &TextRun {
                        text: "",
                        x: x + gap,
                        baseline: (y + metrics.baseline) as f32,
                        color: if placeholder {
                            ensure_contrast(label, field, foreground)
                        } else {
                            ink
                        },
                        max_width: width - gap,
                    },
                    overflow,
                );
                if find.focused {
                    scene.solids.push(SolidQuad {
                        x: x + if placeholder {
                            0.0
                        } else {
                            shaped.advance.round()
                        },
                        y: y as f32,
                        width: caret as f32,
                        height: metrics.cell_height as f32,
                        color: ink,
                    });
                }
            }
        }

        let counter = if find.running {
            "…".to_owned()
        } else {
            format!(
                "{}/{}",
                find.selected.map_or(0, |index| index + 1),
                find.total
            )
        };
        if layout.counter.height >= metrics.cell_height && layout.counter.width > 0 {
            let face = self.ui_fonts.style_face(FontStyle::Regular);
            let width = layout.counter.width.saturating_sub(scaled(6.0, self.scale)) as f32;
            let text = self.fit_ui_text(&counter, FontStyle::Regular, width);
            let shaped = self.shaper.shape(self.ui_fonts.font(face), &text);
            let y = layout.counter.y + (layout.counter.height - metrics.cell_height) / 2;
            self.push_shaped(
                scene,
                &shaped,
                UI_FACE_BASE + face as u16,
                &TextRun {
                    text: &text,
                    x: layout.counter.x as f32
                        + (layout.counter.width as f32 - shaped.advance).max(0.0) / 2.0,
                    baseline: (y + metrics.baseline) as f32,
                    color: ensure_contrast(label, surface, foreground),
                    max_width: width,
                },
                overflow,
            );
        }

        let stroke = (GLYPH_STROKE * self.scale).round().max(1.0);
        let size = (TAB_CROSS_SIZE * self.scale).round().max(4.0);
        let ink = ensure_contrast(label, control, foreground);
        for rect in [layout.next, layout.prev, layout.close] {
            push_rounded(scene, rect, radius, control);
        }
        if layout.close.width.min(layout.close.height) as f32 >= size + 2.0 * stroke {
            push_chevron(scene, layout.next, true, stroke, ink);
            push_chevron(scene, layout.prev, false, stroke, ink);
            push_cross_of(scene, layout.close, size, stroke, ink);
        }
    }

    fn fill_suggestions(
        &mut self,
        scene: &mut Scene,
        popup: &SuggestionPopup<'_>,
        find_pane: Option<Rect>,
        overflow: &mut bool,
    ) {
        let Some(layout) = self.suggestion_popup_layout(
            popup.pane,
            popup.col,
            popup.row,
            popup.items.len(),
            find_pane,
        ) else {
            return;
        };
        let background = self.background;
        let foreground = self.foreground;
        let fill = blend(background, foreground, OVERLAY_SURFACE_BLEND);
        let selected_fill = blend(background, foreground, OVERLAY_ACTIVE_BLEND);
        let label = blend(background, foreground, OVERLAY_LABEL_BLEND);
        let row_h = layout.row_height;
        let pad = layout.pad;
        let rows = (layout.rect.height.saturating_sub(2 * pad) / row_h) as usize;
        let metrics = self.ui_fonts.cell_metrics();
        push_rounded(
            scene,
            layout.rect,
            scaled(frame::OVERLAY_RADIUS, self.scale),
            fill,
        );
        let first = (popup.selected + 1).saturating_sub(rows);
        let face = self.ui_fonts.style_face(FontStyle::Regular);
        for (index, item) in popup.items.iter().skip(first).take(rows).enumerate() {
            let top = layout.rect.y + pad + index as u32 * row_h;
            let row_rect = Rect {
                x: layout.rect.x + pad,
                y: top,
                width: layout.rect.width.saturating_sub(2 * pad),
                height: row_h,
            };
            let selected = first + index == popup.selected;
            if selected {
                push_rounded(
                    scene,
                    row_rect,
                    scaled(frame::OVERLAY_ITEM_RADIUS, self.scale),
                    selected_fill,
                );
            }
            let row_fill = if selected { selected_fill } else { fill };
            let baseline =
                top as f32 + (row_h - metrics.cell_height) as f32 / 2.0 + metrics.baseline as f32;
            let inner = scaled(8.0, self.scale) as f32;
            let content = (row_rect.width as f32 - inner * 2.0).max(0.0);
            let detail = self.fit_ui_text(&item.detail, FontStyle::Regular, content / 3.0);
            let detail = self.shaper.shape(self.ui_fonts.font(face), &detail);
            let show_detail = detail.advance > 0.0 && detail.advance <= content / 3.0;
            let text_width = if show_detail {
                (content - detail.advance - inner).max(0.0)
            } else {
                content
            };
            let style = if selected {
                FontStyle::Bold
            } else {
                FontStyle::Regular
            };
            let shown = self.fit_ui_text(&item.text, style, text_width);
            self.push_ui_text(
                scene,
                TextRun {
                    text: &shown,
                    x: row_rect.x as f32 + inner,
                    baseline,
                    color: ensure_contrast(foreground, row_fill, foreground),
                    max_width: text_width,
                },
                style,
                overflow,
            );
            if show_detail {
                self.push_shaped(
                    scene,
                    &detail,
                    UI_FACE_BASE + face as u16,
                    &TextRun {
                        text: "",
                        x: row_rect.x as f32 + row_rect.width as f32 - inner - detail.advance,
                        baseline,
                        color: ensure_contrast(label, row_fill, foreground),
                        max_width: detail.advance,
                    },
                    overflow,
                );
            }
        }
    }

    /// Box the selected match on one row; a match that wraps gets one box per
    /// row.
    #[allow(clippy::too_many_arguments)]
    fn outline_selected_match(
        &self,
        scene: &mut Scene,
        search: &[u8],
        row: u16,
        cols: u16,
        origin_x: f32,
        row_top: f32,
        cell_w: f32,
        cell_h: f32,
        color: Rgb,
    ) {
        let stroke = (self.scale * CURSOR_STROKE).round().max(1.0);
        let base = row as usize * cols as usize;
        let mut x = 0usize;
        while x < cols as usize {
            if search.get(base + x) != Some(&2) {
                x += 1;
                continue;
            }
            let start = x;
            while x < cols as usize && search.get(base + x) == Some(&2) {
                x += 1;
            }
            push_outline(
                scene,
                origin_x + start as f32 * cell_w,
                row_top,
                (x - start) as f32 * cell_w,
                cell_h,
                stroke,
                color,
            );
        }
    }

    fn fill_header(&mut self, scene: &mut Scene, header: &Header<'_>, overflow: &mut bool) {
        let height = self.header_height;
        if height == 0 {
            return;
        }
        let layout = self.header_layout(scene.width, header.titles.len());
        let background = self.background;
        let foreground = self.foreground;
        let dim = blend(
            background,
            foreground,
            if header.focused {
                TAB_TEXT_DIM
            } else {
                TAB_TEXT_UNFOCUSED
            },
        );
        let bright = blend(background, foreground, TAB_TEXT_HOVER);
        let stroke = (GLYPH_STROKE * self.scale).round().max(1.0);
        let radius = scaled(TAB_RADIUS, self.scale);
        let preferred_inset = scaled(TAB_TEXT_INSET, self.scale);
        let ui_metrics = self.ui_fonts.cell_metrics();
        let cross_size = (TAB_CROSS_SIZE * self.scale).round().max(4.0);
        let motion = header.motion;
        let weight = |on: bool, animated: Option<f32>| {
            animated
                .unwrap_or(if on { 1.0 } else { 0.0 })
                .clamp(0.0, 1.0)
        };

        for (index, (title, rect)) in header.titles.iter().zip(&layout.tabs).enumerate() {
            let active = index == header.active;
            let hovered = matches!(
                header.hover,
                Some(HeaderHit::Tab(hover) | HeaderHit::CloseTab(hover)) if hover == index
            );
            let close_hovered = header.hover == Some(HeaderHit::CloseTab(index));
            let tab_hover = weight(hovered, motion.and_then(|m| m.tabs.get(index).copied()));
            let close_hover = weight(
                close_hovered,
                motion.and_then(|m| m.closes.get(index).copied()),
            );
            let active_w = weight(active, motion.and_then(|m| m.active.get(index).copied()));

            let active_amount = lerp(TAB_ACTIVE_BLEND, TAB_ACTIVE_HOVER_BLEND, tab_hover);
            let hover_amount = TAB_HOVER_BLEND * tab_hover;
            let fill = active_w * active_amount + (1.0 - active_w) * hover_amount;
            if fill > 0.0005 {
                push_rounded(scene, *rect, radius, blend(background, foreground, fill));
            }

            let close = layout.closes[index];
            let visible = active_w.max(tab_hover);
            let show_close = close.width > 0 && visible > 0.01;
            // A proportional inset leaves room for the ellipsis even when it
            // is wider than the UI font's nominal cell.
            let text_inset = preferred_inset.min(rect.width / 8);
            // Keep wide titles stable on hover. Crowded inactive tabs can use
            // the button's space until the cross actually appears.
            let right = if close.width > 0 && (show_close || rect.width >= close.width * 3) {
                rect.x + rect.width - close.x
            } else {
                text_inset
            };
            let max_width = rect.width.saturating_sub(text_inset + right) as f32;
            let active_color = if header.focused { foreground } else { bright };
            let target = if active_w >= tab_hover {
                active_color
            } else {
                bright
            };
            let color = blend(dim, target, active_w.max(tab_hover));
            let style = if active {
                FontStyle::Bold
            } else {
                FontStyle::Regular
            };
            let text = self.fit_ui_text(title, style, max_width);
            let baseline = rect.y as f32
                + rect.height.saturating_sub(ui_metrics.cell_height) as f32 / 2.0
                + ui_metrics.baseline as f32;
            self.push_ui_text(
                scene,
                TextRun {
                    text: &text,
                    x: rect.x as f32 + text_inset as f32,
                    baseline,
                    color,
                    max_width,
                },
                style,
                overflow,
            );

            if show_close {
                let base = blend(dim, bright, active_w);
                let color = blend(base, foreground, close_hover);
                let color = blend(background, color, visible);
                push_cross_of(scene, close, cross_size, stroke, color);
            }
        }

        let new_hover = weight(
            header.hover == Some(HeaderHit::NewTab),
            motion.map(|m| m.new_tab),
        );
        if new_hover > 0.01 {
            push_rounded(
                scene,
                layout.new_tab,
                scaled(NEW_TAB_RADIUS, self.scale),
                blend(background, foreground, TAB_HOVER_BLEND * new_hover),
            );
        }
        push_plus(
            scene,
            layout.new_tab,
            (PLUS_SIZE * self.scale).round().max(4.0),
            stroke,
            blend(dim, foreground, new_hover),
        );

        let caption_size = (CAPTION_GLYPH * self.scale).round().max(6.0);
        for (rect, button, animated) in [
            (
                layout.minimize,
                CaptionButton::Minimize,
                motion.map(|m| m.minimize),
            ),
            (
                layout.maximize,
                CaptionButton::Maximize,
                motion.map(|m| m.maximize),
            ),
            (layout.close, CaptionButton::Close, motion.map(|m| m.close)),
        ] {
            let hovered = header.hover == Some(HeaderHit::Caption(button));
            let w = weight(hovered, animated);
            if w > 0.01 {
                let fill = if button == CaptionButton::Close {
                    blend(background, CLOSE_HOVER, w)
                } else {
                    blend(background, foreground, TAB_HOVER_BLEND * w)
                };
                scene.solids.push(SolidQuad {
                    x: rect.x as f32,
                    y: 0.0,
                    width: rect.width as f32,
                    height: rect.height as f32,
                    color: fill,
                });
            }
            let target = if button == CaptionButton::Close {
                Rgb {
                    r: 255,
                    g: 255,
                    b: 255,
                }
            } else {
                foreground
            };
            let color = blend(dim, target, w);
            push_caption(
                scene,
                rect,
                button,
                header.maximized,
                caption_size,
                stroke,
                color,
            );
        }
    }

    fn fit_ui_text(&mut self, text: &str, style: FontStyle, max_width: f32) -> String {
        if max_width <= 0.0 {
            return String::new();
        }
        let face = self.ui_fonts.style_face(style);
        let shaped = self.shaper.shape(self.ui_fonts.font(face), text);
        if shaped.advance <= max_width + 0.5 {
            return text.to_owned();
        }
        let ellipsis = self.shaper.shape(self.ui_fonts.font(face), "…");
        let budget = (max_width - ellipsis.advance).max(0.0);
        let mut advance = 0.0f32;
        let mut cut = 0usize;
        for glyph in &shaped.glyphs {
            if advance + glyph.advance > budget + 0.5 {
                cut = glyph.cluster as usize;
                break;
            }
            advance += glyph.advance;
        }
        let mut out: String = text[..cut].to_owned();
        out.push('…');
        out
    }

    fn push_ui_text(
        &mut self,
        scene: &mut Scene,
        run: TextRun<'_>,
        style: FontStyle,
        overflow: &mut bool,
    ) {
        let face = self.ui_fonts.style_face(style);
        let shaped = self.shaper.shape(self.ui_fonts.font(face), run.text);
        self.push_shaped(scene, &shaped, UI_FACE_BASE + face as u16, &run, overflow);
    }

    fn push_shaped(
        &mut self,
        scene: &mut Scene,
        shaped: &ShapedText,
        face: u16,
        run: &TextRun<'_>,
        overflow: &mut bool,
    ) {
        let mut advance = 0.0f32;
        for glyph in &shaped.glyphs {
            if advance + glyph.advance.max(0.0) > run.max_width + 0.5 {
                break;
            }
            match self.glyph(face, glyph.glyph_id) {
                GlyphLookup::Quad { entry, color } => {
                    let quad = GlyphQuad {
                        x: (run.x + advance + glyph.x + entry.left as f32).round(),
                        y: (run.baseline - glyph.y - entry.top as f32).round(),
                        width: entry.width as f32,
                        height: entry.height as f32,
                        u: entry.x as f32,
                        v: entry.y as f32,
                        color: run.color,
                    };
                    if color {
                        scene.color_glyphs.push(quad);
                    } else {
                        scene.glyphs.push(quad);
                    }
                }
                GlyphLookup::Blank => {}
                GlyphLookup::Full => *overflow = true,
            }
            advance += glyph.advance.max(0.0);
        }
    }

    fn flush_run(
        &mut self,
        scene: &mut Scene,
        run: Option<Run>,
        row_top: f32,
        origin_x: f32,
        palette: &[Rgb; 256],
        overflow: &mut bool,
    ) {
        let Some(run) = run else { return };
        let style = run.key.style;
        let fg = run.key.fg;
        let bg = run.key.bg;
        let cell_w = self.cell.cell_width as f32;
        let baseline = self.cell.baseline as f32;
        let start_x = origin_x + run.start as f32 * cell_w;
        let shaped = self.shaper.shape(self.fonts.font(run.key.face), &run.text);
        let span_cells: usize = shaped
            .glyphs
            .iter()
            .map(|glyph| (glyph.advance / cell_w).round().max(0.0) as usize)
            .sum();
        let width = span_cells.max(1) as f32 * cell_w;

        if style.underline_style() != GhosttySgrUnderline::None {
            let color = match style.underline() {
                StyleColor::None => fg,
                other => resolve_color(None, other, palette, fg),
            };
            push_decoration(
                scene,
                start_x,
                row_top + baseline + 1.0,
                width,
                style.underline_style(),
                color,
            );
        }
        if style.strikethrough() {
            scene.solids.push(SolidQuad {
                x: start_x,
                y: row_top + baseline - baseline * 0.3,
                width,
                height: 1.0,
                color: fg,
            });
        }
        if style.overline() {
            scene.solids.push(SolidQuad {
                x: start_x,
                y: row_top,
                width,
                height: 1.0,
                color: fg,
            });
        }

        if style.invisible() {
            return;
        }

        let color = if style.inverse() { bg } else { fg };
        for glyph in &shaped.glyphs {
            let column = run
                .cells
                .iter()
                .rev()
                .find(|(offset, _)| *offset <= glyph.cluster)
                .map(|(_, column)| *column as f32)
                .unwrap_or(run.start as f32);
            match self.glyph(run.key.face.into(), glyph.glyph_id) {
                GlyphLookup::Quad {
                    entry,
                    color: is_color,
                } => {
                    let x = (origin_x + column * cell_w + glyph.x + entry.left as f32).round();
                    let y = (row_top + baseline - glyph.y - entry.top as f32).round();
                    let quad = GlyphQuad {
                        x,
                        y,
                        width: entry.width as f32,
                        height: entry.height as f32,
                        u: entry.x as f32,
                        v: entry.y as f32,
                        color,
                    };
                    if is_color {
                        scene.color_glyphs.push(quad);
                    } else {
                        scene.glyphs.push(quad);
                    }
                }
                GlyphLookup::Blank => {}
                GlyphLookup::Full => *overflow = true,
            }
        }
    }

    fn glyph(&mut self, face: u16, glyph_id: u16) -> GlyphLookup {
        let key = GlyphKey {
            face,
            glyph: glyph_id,
        };
        if let Some(entry) = self.atlas.lookup(key) {
            return quad(entry, false);
        }
        if let Some(entry) = self.color_atlas.lookup(key) {
            return quad(entry, true);
        }
        let (stack, local) = if face >= UI_FACE_BASE {
            (&self.ui_fonts, (face - UI_FACE_BASE) as u8)
        } else {
            (&self.fonts, face as u8)
        };
        let synth = stack.synthesis(local);
        let Some(image) = self
            .rasterizer
            .rasterize(stack.font(local), glyph_id, synth)
        else {
            let blank = GlyphImage {
                width: 0,
                height: 0,
                left: 0,
                top: 0,
                content: GlyphContent::Mask,
                data: Vec::new(),
            };
            let _ = self.atlas.insert(key, &blank);
            return GlyphLookup::Blank;
        };
        let color = image.content == GlyphContent::Color;
        let atlas = if color {
            &mut self.color_atlas
        } else {
            &mut self.atlas
        };
        let Some(entry) = atlas.insert(key, &image) else {
            return GlyphLookup::Full;
        };
        self.atlas_generation += 1;
        quad(entry, color)
    }
}

fn load_ui_fonts(db: &FontDatabase, scale: f32) -> Result<FontStack, UiError> {
    FontStack::load(db, &FamilySet::single(UI_FAMILY), UI_FONT_SIZE * scale).map_err(|err| {
        if err == FontError::NoFace {
            UiError::NoFont
        } else {
            UiError::Font(err)
        }
    })
}

fn quad(entry: AtlasEntry, color: bool) -> GlyphLookup {
    if entry.width == 0 {
        GlyphLookup::Blank
    } else {
        GlyphLookup::Quad { entry, color }
    }
}

enum GlyphLookup {
    Quad { entry: AtlasEntry, color: bool },
    Blank,
    Full,
}

struct TextRun<'a> {
    text: &'a str,
    x: f32,
    baseline: f32,
    color: Rgb,
    max_width: f32,
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct RunKey {
    face: u8,
    style: Style,
    fg: Rgb,
    bg: Rgb,
}

struct Run {
    start: u16,
    key: RunKey,
    text: String,
    /// Byte offset in `text` -> grid column, one entry per cluster start.
    /// Glyphs are placed by their source column, so a cluster the shaper
    /// composes (a flag, a skin tone) cannot shift the rest of the row.
    cells: Vec<(u32, u16)>,
}

fn is_emoji_modifier(ch: char) -> bool {
    matches!(ch, '\u{1F3FB}'..='\u{1F3FF}')
}

/// Whether `ch` continues the grapheme cluster that ends `text`.
///
/// libghostty-vt attaches only extend characters and ZWJ to the previous cell,
/// so an emoji modifier and the emoji after a ZWJ arrive as separate cells.
/// The run keeps them together so the shaper can compose the cluster; glyph
/// placement stays per cell, so a composed cluster never shifts the row.
/// Regional indicators are left alone: a font with no flag glyph (Segoe UI
/// Emoji) returns two letters that would draw on top of each other.
fn continues_cluster(text: &str, ch: char) -> bool {
    let Some(last) = text.chars().next_back() else {
        return false;
    };
    is_emoji_modifier(ch) || last == '\u{200d}'
}

fn terminal_cell_metrics(fonts: &FontStack, scale: f32) -> CellMetrics {
    let mut cell = fonts.cell_metrics();
    // Keep glyphs on whole pixels and add leading around the natural font box.
    let leading = physical_padding(1, scale);
    cell.cell_height = cell.cell_height.saturating_add(leading);
    cell.baseline = cell.baseline.saturating_add(leading / 2);
    cell
}

fn scale_grid_padding((x, y): (u32, u32), scale: f32) -> (u32, u32) {
    (physical_padding(x, scale), physical_padding(y, scale))
}

fn physical_padding(padding: u32, scale: f32) -> u32 {
    (padding as f32 * scale).round() as u32
}

/// Linear interpolation; the endpoints stay exact.
fn lerp(from: f32, to: f32, amount: f32) -> f32 {
    if amount <= 0.0 {
        from
    } else if amount >= 1.0 {
        to
    } else {
        from + (to - from) * amount
    }
}

/// Mix two colors; `amount` 0 keeps `from`, 1 gives `to`.
fn blend(from: Rgb, to: Rgb, amount: f32) -> Rgb {
    let mix = |a: u8, b: u8| {
        (a as f32 + (b as f32 - a as f32) * amount)
            .round()
            .clamp(0.0, 255.0) as u8
    };
    Rgb {
        r: mix(from.r, to.r),
        g: mix(from.g, to.g),
        b: mix(from.b, to.b),
    }
}

/// Keep the end of `text`, with a leading ellipsis when it does not fit.
fn truncate_head(text: &str, max_chars: usize) -> String {
    if max_chars == 0 {
        return String::new();
    }
    let count = text.chars().count();
    if count <= max_chars {
        return text.to_owned();
    }
    let mut out = String::from("…");
    out.extend(text.chars().skip(count - (max_chars - 1)));
    out
}

fn push_chevron(scene: &mut Scene, rect: Rect, up: bool, stroke: f32, color: Rgb) {
    let size = (rect.width as f32 * 0.34).round().max(5.0);
    let cx = (rect.x as f32 + rect.width as f32 / 2.0).round();
    let cy = (rect.y as f32 + rect.height as f32 / 2.0).round();
    let half = (size / 2.0).round();
    let tip = if up { cy - half / 2.0 } else { cy + half / 2.0 };
    let base = if up { cy + half / 2.0 } else { cy - half / 2.0 };
    push_line(scene, cx - half, base, cx, tip, stroke, color);
    push_line(scene, cx, tip, cx + half, base, stroke, color);
}

/// Colors of a selected cell: the theme's selection pair replaces the default
/// background, while explicitly colored text keeps its foreground when it
/// stays readable on the selection fill.
fn selected_colors(
    fg: Rgb,
    bg: Rgb,
    default_fg: Rgb,
    selection_background: Option<Rgb>,
    selection_foreground: Option<Rgb>,
) -> (Rgb, Rgb) {
    match (selection_background, selection_foreground) {
        (Some(selection_bg), Some(selection_fg)) => {
            let fg = if fg == default_fg { selection_fg } else { fg };
            (
                ensure_contrast(fg, selection_bg, selection_fg),
                selection_bg,
            )
        }
        _ => (bg, fg),
    }
}

/// Keep `fg` on `bg` when it is readable; otherwise take the most readable
/// of `preferred`, white and black.
fn ensure_contrast(fg: Rgb, bg: Rgb, preferred: Rgb) -> Rgb {
    if contrast_ratio(fg, bg) >= MIN_HIGHLIGHT_CONTRAST {
        return fg;
    }
    let white = Rgb {
        r: 255,
        g: 255,
        b: 255,
    };
    let black = Rgb { r: 0, g: 0, b: 0 };
    [preferred, white, black]
        .into_iter()
        .max_by(|a, b| contrast_ratio(*a, bg).total_cmp(&contrast_ratio(*b, bg)))
        .unwrap_or(fg)
}

fn contrast_ratio(a: Rgb, b: Rgb) -> f32 {
    let (hi, lo) = {
        let (la, lb) = (luminance(a), luminance(b));
        if la >= lb { (la, lb) } else { (lb, la) }
    };
    (hi + 0.05) / (lo + 0.05)
}

fn luminance(color: Rgb) -> f32 {
    let linear = |value: u8| {
        let value = f32::from(value) / 255.0;
        if value <= 0.03928 {
            value / 12.92
        } else {
            ((value + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * linear(color.r) + 0.7152 * linear(color.g) + 0.0722 * linear(color.b)
}

fn resolve_pair(
    cell: &StyledCell,
    palette: &[Rgb; 256],
    default_fg: Rgb,
    default_bg: Rgb,
) -> (Rgb, Rgb) {
    let mut fg = resolve_color(cell.fg, cell.style.fg(), palette, default_fg);
    let mut bg = resolve_color(cell.bg, cell.style.bg(), palette, default_bg);
    if cell.style.inverse() {
        std::mem::swap(&mut fg, &mut bg);
    }
    (fg, bg)
}

fn resolve_color(
    resolved: Option<Rgb>,
    style: StyleColor,
    palette: &[Rgb; 256],
    default: Rgb,
) -> Rgb {
    resolved.unwrap_or(match style {
        StyleColor::Palette(index) => palette[index as usize],
        StyleColor::Rgb(rgb) => rgb,
        StyleColor::None => default,
    })
}

fn push_decoration(
    scene: &mut Scene,
    x: f32,
    y: f32,
    width: f32,
    style: GhosttySgrUnderline,
    color: Rgb,
) {
    let mut push = |y: f32| {
        scene.solids.push(SolidQuad {
            x,
            y,
            width,
            height: 1.0,
            color,
        });
    };
    match style {
        GhosttySgrUnderline::None => {}
        GhosttySgrUnderline::Double => {
            push(y);
            push(y + 2.0);
        }
        _ => push(y),
    }
}

fn push_cursor(
    scene: &mut Scene,
    cursor: &tking_vt_sys::Cursor,
    color: Rgb,
    origin: (f32, f32),
    cell_w: f32,
    cell_h: f32,
    scale: f32,
) {
    let x = origin.0 + cursor.x as f32 * cell_w;
    let y = origin.1 + cursor.y as f32 * cell_h;
    let stroke = (scale * CURSOR_STROKE).round().max(1.0);
    let mut push = |x: f32, y: f32, width: f32, height: f32| {
        scene.solids.push(SolidQuad {
            x,
            y,
            width,
            height,
            color,
        });
    };
    match cursor.style {
        CursorStyle::Block => push(x, y, cell_w, cell_h),
        CursorStyle::Bar => push(x, y, stroke, cell_h),
        CursorStyle::Underline => push(x, y + cell_h - stroke, cell_w, stroke),
        CursorStyle::BlockHollow => {
            push(x, y, cell_w, stroke);
            push(x, y + cell_h - stroke, cell_w, stroke);
            push(x, y, stroke, cell_h);
            push(x + cell_w - stroke, y, stroke, cell_h);
        }
    }
}

/// The Windows close-button red; independent of the theme on purpose.
const CLOSE_HOVER: Rgb = Rgb {
    r: 232,
    g: 17,
    b: 35,
};

fn push_rounded(scene: &mut Scene, rect: Rect, radius: u32, color: Rgb) {
    let width = rect.width as f32;
    let height = rect.height as f32;
    if width <= 0.0 || height <= 0.0 {
        return;
    }
    let radius = radius.min(rect.width / 2).min(rect.height / 2) as f32;
    if radius < 1.0 {
        scene.solids.push(SolidQuad {
            x: rect.x as f32,
            y: rect.y as f32,
            width,
            height,
            color,
        });
        return;
    }
    let x = rect.x as f32;
    let y = rect.y as f32;
    scene.solids.push(SolidQuad {
        x: x + radius,
        y,
        width: width - 2.0 * radius,
        height,
        color,
    });
    scene.solids.push(SolidQuad {
        x,
        y: y + radius,
        width: radius,
        height: height - 2.0 * radius,
        color,
    });
    scene.solids.push(SolidQuad {
        x: x + width - radius,
        y: y + radius,
        width: radius,
        height: height - 2.0 * radius,
        color,
    });
    for row in 0..radius as u32 {
        let fill = radius - corner_inset(radius, row);
        if fill <= 0.0 {
            continue;
        }
        let top = y + row as f32;
        let bottom = y + height - 1.0 - row as f32;
        for (corner_x, corner_y) in [
            (x + radius - fill, top),
            (x + width - radius, top),
            (x + radius - fill, bottom),
            (x + width - radius, bottom),
        ] {
            scene.solids.push(SolidQuad {
                x: corner_x,
                y: corner_y,
                width: fill,
                height: 1.0,
                color,
            });
        }
    }
}

/// How far a rounded corner is pulled in on `row`, in whole pixels.
fn corner_inset(radius: f32, row: u32) -> f32 {
    let dy = radius - (row as f32 + 0.5);
    (radius - (radius * radius - dy * dy).max(0.0).sqrt()).round()
}

fn push_outline(
    scene: &mut Scene,
    x: f32,
    y: f32,
    width: f32,
    height: f32,
    stroke: f32,
    color: Rgb,
) {
    scene.solids.push(SolidQuad {
        x,
        y,
        width,
        height: stroke,
        color,
    });
    scene.solids.push(SolidQuad {
        x,
        y: y + height - stroke,
        width,
        height: stroke,
        color,
    });
    scene.solids.push(SolidQuad {
        x,
        y,
        width: stroke,
        height,
        color,
    });
    scene.solids.push(SolidQuad {
        x: x + width - stroke,
        y,
        width: stroke,
        height,
        color,
    });
}

fn push_line(scene: &mut Scene, x0: f32, y0: f32, x1: f32, y1: f32, stroke: f32, color: Rgb) {
    if (y1 - y0).abs() < 0.5 {
        scene.solids.push(SolidQuad {
            x: x0.min(x1),
            y: y0.round() - stroke / 2.0,
            width: (x1 - x0).abs().max(stroke),
            height: stroke,
            color,
        });
        return;
    }
    if (x1 - x0).abs() < 0.5 {
        scene.solids.push(SolidQuad {
            x: x0.round() - stroke / 2.0,
            y: y0.min(y1),
            width: stroke,
            height: (y1 - y0).abs().max(stroke),
            color,
        });
        return;
    }
    let steps = (x1 - x0).abs().max((y1 - y0).abs()).max(1.0).round() as i32;
    let dx = (x1 - x0) / steps as f32;
    let dy = (y1 - y0) / steps as f32;
    for step in 0..=steps {
        scene.solids.push(SolidQuad {
            x: (x0 + dx * step as f32).round(),
            y: (y0 + dy * step as f32).round(),
            width: stroke,
            height: stroke,
            color,
        });
    }
}

/// A `×` with a `size` px diagonal, `stroke` px thick, centred on `rect`.
fn push_cross_of(scene: &mut Scene, rect: Rect, size: f32, stroke: f32, color: Rgb) {
    let cx = rect.x as f32 + rect.width as f32 / 2.0;
    let cy = rect.y as f32 + rect.height as f32 / 2.0;
    let half = (size / 2.0).round();
    // A quad grows from its top-left corner, so pull the diagonal back by
    // half a stroke to keep the ink centred on the button.
    let shift = stroke / 2.0;
    let left = cx - half - shift;
    let top = cy - half - shift;
    let right = cx + half - shift;
    let bottom = cy + half - shift;
    push_line(scene, left, top, right, bottom, stroke, color);
    push_line(scene, left, bottom, right, top, stroke, color);
}

fn push_plus(scene: &mut Scene, rect: Rect, size: f32, stroke: f32, color: Rgb) {
    if rect.width == 0 {
        return;
    }
    let cx = (rect.x as f32 + rect.width as f32 / 2.0).round();
    let cy = (rect.y as f32 + rect.height as f32 / 2.0).round();
    let half = (size / 2.0).round();
    push_line(scene, cx - half, cy, cx + half, cy, stroke, color);
    push_line(scene, cx, cy - half, cx, cy + half, stroke, color);
}

fn push_caption(
    scene: &mut Scene,
    rect: Rect,
    button: CaptionButton,
    maximized: bool,
    size: f32,
    stroke: f32,
    color: Rgb,
) {
    let left = (rect.x as f32 + rect.width as f32 / 2.0 - size / 2.0).round();
    let top = (rect.y as f32 + rect.height as f32 / 2.0 - size / 2.0).round();
    let right = left + size;
    let bottom = top + size;
    match button {
        CaptionButton::Minimize => {
            let middle = (top + bottom) / 2.0;
            push_line(
                scene,
                left - stroke / 2.0,
                middle,
                right + stroke / 2.0,
                middle,
                stroke,
                color,
            );
        }
        CaptionButton::Maximize if maximized => {
            let offset = (size * 0.2).round().max(1.0);
            let inner = size - offset;
            push_outline(scene, left + offset, top, inner, inner, stroke, color);
            push_outline(scene, left, top + offset, inner, inner, stroke, color);
        }
        CaptionButton::Maximize => push_outline(scene, left, top, size, size, stroke, color),
        CaptionButton::Close => push_cross_of(scene, rect, size, stroke, color),
    }
}
