//! Render-state snapshots turned into drawable scenes.
//!
//! This crate is the OS-free half of drawing: it owns the font pipeline and
//! the glyph atlas, and turns a [`Session`] snapshot into a [`Scene`] of
//! pixel-space quads. The GPU backend lives in `crates/app`.

pub mod scene;

use std::fmt;

pub use scene::{GlyphQuad, Scene, SolidQuad};

use tking_core::Session;
use tking_font::{
    AtlasEntry, CellMetrics, Font, FontDatabase, FontError, GlyphAtlas, GlyphImage, Rasterizer,
    Shaper,
};
use tking_vt_sys::{
    CursorStyle, Error as VtError, GhosttySgrUnderline, Rgb, Style, StyleColor, StyledCell,
};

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
    /// Space kept free around the grid, in logical pixels.
    pub padding: u32,
    /// Preferred font family; falls back to the built-in list when missing.
    pub font_family: Option<String>,
    /// Background of selected cells; `None` swaps the cell colors instead.
    pub selection_background: Option<Rgb>,
    /// Foreground of selected default-colored cells.
    pub selection_foreground: Option<Rgb>,
    /// Side of the square glyph atlas, in pixels.
    pub atlas_size: u32,
}

impl Default for UiConfig {
    fn default() -> UiConfig {
        UiConfig {
            font_size: 14.0,
            scale: 1.0,
            padding: 0,
            font_family: None,
            selection_background: None,
            selection_foreground: None,
            atlas_size: 1024,
        }
    }
}

/// Turns session snapshots into scenes and owns the font pipeline.
pub struct Ui {
    db: FontDatabase,
    face: tking_font::FaceId,
    font: Font,
    cell: CellMetrics,
    shaper: Shaper,
    rasterizer: Rasterizer,
    atlas: GlyphAtlas,
    atlas_generation: u64,
    font_size: f32,
    scale: f32,
    padding_logical: u32,
    padding: u32,
    selection_background: Option<Rgb>,
    selection_foreground: Option<Rgb>,
    cursor_visible: bool,
}

impl Ui {
    /// Load the configured font (or the default monospaced one) at
    /// `config.font_size * config.scale`.
    pub fn new(config: UiConfig) -> Result<Ui, UiError> {
        let db = FontDatabase::new();
        let face = config
            .font_family
            .as_deref()
            .and_then(|family| db.resolve(&[family]))
            .or_else(|| db.resolve_default())
            .ok_or(UiError::NoFont)?;
        let scale = if config.scale.is_finite() && config.scale > 0.0 {
            config.scale
        } else {
            1.0
        };
        let font = Font::from_database(&db, face, config.font_size * scale)?;
        let cell = font.cell_metrics();
        Ok(Ui {
            db,
            face,
            font,
            cell,
            shaper: Shaper::new(),
            rasterizer: Rasterizer::new(),
            atlas: GlyphAtlas::new(config.atlas_size, config.atlas_size),
            atlas_generation: 0,
            font_size: config.font_size,
            scale,
            padding_logical: config.padding,
            padding: physical_padding(config.padding, scale),
            selection_background: config.selection_background,
            selection_foreground: config.selection_foreground,
            cursor_visible: true,
        })
    }

    /// Cell size in physical pixels.
    pub fn cell_metrics(&self) -> CellMetrics {
        self.cell
    }

    /// Space kept free around the grid, in physical pixels.
    pub fn padding(&self) -> u32 {
        self.padding
    }

    /// Current physical pixels per logical pixel.
    pub fn scale(&self) -> f32 {
        self.scale
    }

    /// The atlas the last scene referred to.
    pub fn atlas(&self) -> &GlyphAtlas {
        &self.atlas
    }

    /// Version of the atlas pixels; changes whenever a glyph is packed.
    pub fn atlas_generation(&self) -> u64 {
        self.atlas_generation
    }

    /// Show or hide the cursor; the app hides it while blinking.
    pub fn set_cursor_visible(&mut self, visible: bool) {
        self.cursor_visible = visible;
    }

    /// Reload the font for a new DPI scale, discarding the atlas.
    pub fn set_scale(&mut self, scale: f32) -> Result<(), UiError> {
        if !scale.is_finite() || scale <= 0.0 || (scale - self.scale).abs() < f32::EPSILON {
            return Ok(());
        }
        let font = Font::from_database(&self.db, self.face, self.font_size * scale)?;
        self.font = font;
        self.cell = self.font.cell_metrics();
        self.scale = scale;
        self.padding = physical_padding(self.padding_logical, scale);
        self.atlas.clear();
        self.atlas_generation += 1;
        Ok(())
    }

    /// Reload the font at a new logical size, discarding the atlas.
    pub fn set_font_size(&mut self, font_size: f32) -> Result<(), UiError> {
        if !font_size.is_finite() || font_size <= 0.0 {
            return Ok(());
        }
        let font = Font::from_database(&self.db, self.face, font_size * self.scale)?;
        self.font = font;
        self.cell = self.font.cell_metrics();
        self.font_size = font_size;
        self.atlas.clear();
        self.atlas_generation += 1;
        Ok(())
    }

    /// Font size in logical pixels at scale 1.0.
    pub fn font_size(&self) -> f32 {
        self.font_size
    }

    /// How many whole cells fit in a `width` x `height` physical-pixel area.
    pub fn grid_size(&self, width: u32, height: u32) -> (u16, u16) {
        let inner_w = width.saturating_sub(self.padding * 2).max(1);
        let inner_h = height.saturating_sub(self.padding * 2).max(1);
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
        let padding = self.padding as f64;
        let col = ((x - padding) / cell_w)
            .floor()
            .clamp(0.0, (cols - 1) as f64);
        let row = ((y - padding) / cell_h)
            .floor()
            .clamp(0.0, (rows - 1) as f64);
        (col as u16, row as u32)
    }

    /// Build a scene from the session's current render state.
    pub fn build(
        &mut self,
        session: &mut Session,
        width: u32,
        height: u32,
    ) -> Result<Scene, UiError> {
        for attempt in 0..2 {
            let mut scene = empty_scene(width, height, self.atlas_generation);
            let overflowed = self.fill(&mut scene, session)?;
            if !overflowed || attempt == 1 {
                return Ok(scene);
            }
            // Every atlas coordinate in the discarded scene is stale now.
            self.atlas.clear();
            self.atlas_generation += 1;
        }
        Ok(empty_scene(width, height, self.atlas_generation))
    }

    fn fill(&mut self, scene: &mut Scene, session: &mut Session) -> Result<bool, UiError> {
        let (cols, rows) = session.size()?;
        let selected = session.selection_cells(cols, rows);
        let render = session.render_mut()?;
        let default_bg = render.background()?;
        let default_fg = render.foreground()?;
        let palette = render.palette()?;
        let cursor = render.cursor()?;
        let cursor_color = render.cursor_color()?.unwrap_or(default_fg);

        scene.background = default_bg;
        let cell_w = self.cell.cell_width as f32;
        let cell_h = self.cell.cell_height as f32;
        let origin = self.padding as f32;
        let mut overflow = false;

        for y in 0..rows {
            let cells = render.row_cells(y)?;
            let row_top = origin + y as f32 * cell_h;
            let mut run: Option<Run> = None;

            for (x, cell) in cells.iter().enumerate() {
                let cell = *cell;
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
                if bg != default_bg {
                    scene.solids.push(SolidQuad {
                        x: origin + x as f32 * cell_w,
                        y: row_top,
                        width: cell_w,
                        height: cell_h,
                        color: bg,
                    });
                }

                let key = RunKey {
                    style: cell.style,
                    fg,
                    bg,
                };
                match cell.ch {
                    Some(ch) if run.as_ref().is_some_and(|run| run.key == key) => {
                        if let Some(run) = run.as_mut() {
                            run.text.push(ch);
                        }
                    }
                    Some(ch) => {
                        self.flush_run(scene, run.take(), row_top, &palette, &mut overflow);
                        run = Some(Run {
                            start: x as u16,
                            key,
                            text: String::from(ch),
                        });
                    }
                    None => {
                        self.flush_run(scene, run.take(), row_top, &palette, &mut overflow);
                    }
                }
            }
            self.flush_run(scene, run.take(), row_top, &palette, &mut overflow);
        }

        if let Some(cursor) = cursor
            && self.cursor_visible
            && cursor.visible
            && cursor.in_viewport
        {
            push_cursor(
                scene,
                &cursor,
                cursor_color,
                origin,
                cell_w,
                cell_h,
                self.scale,
            );
        }

        Ok(overflow)
    }

    fn flush_run(
        &mut self,
        scene: &mut Scene,
        run: Option<Run>,
        row_top: f32,
        palette: &[Rgb; 256],
        overflow: &mut bool,
    ) {
        let Some(run) = run else { return };
        let style = run.key.style;
        let fg = run.key.fg;
        let bg = run.key.bg;
        let cell_w = self.cell.cell_width as f32;
        let baseline = self.cell.baseline as f32;
        let start_x = self.padding as f32 + run.start as f32 * cell_w;
        let shaped = self.shaper.shape(&self.font, &run.text);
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
        let mut cells = 0usize;
        for glyph in &shaped.glyphs {
            match self.glyph(glyph.glyph_id) {
                GlyphLookup::Quad(entry) => {
                    let x = (start_x + cells as f32 * cell_w + glyph.x + entry.left as f32).round();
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
                    scene.glyphs.push(quad);
                    if style.bold() {
                        scene.glyphs.push(GlyphQuad { x: x + 1.0, ..quad });
                    }
                }
                GlyphLookup::Blank => {}
                GlyphLookup::Full => *overflow = true,
            }
            cells += (glyph.advance / cell_w).round().max(0.0) as usize;
        }
    }

    fn glyph(&mut self, glyph_id: u16) -> GlyphLookup {
        if let Some(entry) = self.atlas.lookup(glyph_id) {
            return if entry.width == 0 {
                GlyphLookup::Blank
            } else {
                GlyphLookup::Quad(entry)
            };
        }
        let Some(image) = self.rasterizer.rasterize(&self.font, glyph_id) else {
            let blank = GlyphImage {
                width: 0,
                height: 0,
                left: 0,
                top: 0,
                data: Vec::new(),
            };
            let _ = self.atlas.insert(glyph_id, &blank);
            return GlyphLookup::Blank;
        };
        let Some(entry) = self.atlas.insert(glyph_id, &image) else {
            return GlyphLookup::Full;
        };
        self.atlas_generation += 1;
        GlyphLookup::Quad(entry)
    }
}

enum GlyphLookup {
    Quad(AtlasEntry),
    Blank,
    Full,
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct RunKey {
    style: Style,
    fg: Rgb,
    bg: Rgb,
}

struct Run {
    start: u16,
    key: RunKey,
    text: String,
}

fn physical_padding(padding: u32, scale: f32) -> u32 {
    (padding as f32 * scale).round() as u32
}

/// Colors of a selected cell: the theme's selection pair replaces the default
/// background, while explicitly colored text keeps its foreground.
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
            (fg, selection_bg)
        }
        _ => (bg, fg),
    }
}

fn empty_scene(width: u32, height: u32, atlas_generation: u64) -> Scene {
    Scene {
        width,
        height,
        background: Rgb::default(),
        solids: Vec::new(),
        glyphs: Vec::new(),
        atlas_generation,
    }
}

fn resolve_pair(
    cell: StyledCell,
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
    origin: f32,
    cell_w: f32,
    cell_h: f32,
    scale: f32,
) {
    let x = origin + cursor.x as f32 * cell_w;
    let y = origin + cursor.y as f32 * cell_h;
    let stroke = (scale * 2.0).round().max(1.0);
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
