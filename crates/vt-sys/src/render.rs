//! Render-state snapshots: rows, styled cells and cursor.

use std::fmt;

use crate::ffi::*;
use crate::{Error, GHOSTTY_SUCCESS, Result, Rgb, check};

/// The cursor as the renderer should draw it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cursor {
    /// Column within the viewport, 0-based.
    pub x: u16,
    /// Row within the viewport, 0-based.
    pub y: u16,
    /// Visual shape (bar, block, underline, hollow block).
    pub style: CursorStyle,
    /// Whether the terminal wants the cursor drawn (DEC mode 25).
    pub visible: bool,
    /// Whether the cursor should blink.
    pub blinking: bool,
    /// Whether the cursor is over a password field (text must stay hidden).
    pub password: bool,
    /// Whether the cursor sits within the viewport (false when scrolled).
    pub in_viewport: bool,
}

/// Cursor shape.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CursorStyle {
    Bar,
    #[default]
    Block,
    Underline,
    BlockHollow,
}

/// One cell of a rendered row, with its resolved colors.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StyledCell {
    /// The cell's base character, or `None` for an empty cell (including the
    /// trailing half of a wide character).
    pub ch: Option<char>,
    /// The whole grapheme cluster when the cell holds more than one codepoint
    /// (a combining mark, a ZWJ sequence, a flag); the base comes first.
    pub cluster: Option<std::sync::Arc<str>>,
    /// The cell's style: bold, italic, colors and decorations.
    pub style: Style,
    /// Resolved foreground: `None` means "use the terminal default".
    pub fg: Option<Rgb>,
    /// Resolved background: `None` means "use the terminal default".
    pub bg: Option<Rgb>,
}

/// One Kitty graphics placement from the last update.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ImagePlacement {
    /// Image id inside the Kitty graphics storage.
    pub image_id: u32,
    /// Changes whenever the image's pixels change; the texture cache key.
    pub generation: u64,
    /// Where the image draws relative to the text.
    pub layer: GhosttyImageLayer,
    /// Order inside the layer, lowest first.
    pub z: i32,
    /// Column of the top-left cell; negative when the image starts to the
    /// left of the viewport.
    pub viewport_col: i32,
    /// Row of the top-left cell; negative when it starts above the viewport.
    pub viewport_row: i32,
    /// Cells the placement covers.
    pub grid_cols: u32,
    pub grid_rows: u32,
    /// Offset from the top-left cell's corner, in pixels.
    pub cell_offset_x: u32,
    pub cell_offset_y: u32,
    /// Size to draw at, in pixels.
    pub pixel_width: u32,
    pub pixel_height: u32,
    /// The part of the image to draw, in image pixels.
    pub source_x: u32,
    pub source_y: u32,
    pub source_width: u32,
    pub source_height: u32,
}

/// Owned render state: a snapshot of the terminal for drawing.
pub struct RenderState {
    handle: GhosttyRenderState,
    images: GhosttyRenderStateImageIterator,
}

impl RenderState {
    pub fn new() -> Result<RenderState> {
        let mut handle: GhosttyRenderState = std::ptr::null_mut();
        check(
            // SAFETY: null allocator, valid out pointer.
            unsafe { ghostty_render_state_new(std::ptr::null(), &mut handle) },
            "ghostty_render_state_new",
        )?;
        if handle.is_null() {
            return Err(Error {
                code: GHOSTTY_INVALID_VALUE,
                context: "ghostty_render_state_new returned a null handle",
            });
        }
        let mut images: GhosttyRenderStateImageIterator = std::ptr::null_mut();
        check(
            // SAFETY: null allocator, valid out pointer.
            unsafe { ghostty_render_state_image_iterator_new(std::ptr::null(), &mut images) },
            "ghostty_render_state_image_iterator_new",
        )?;
        Ok(RenderState { handle, images })
    }

    /// Refresh the snapshot from the terminal.
    pub fn update(&mut self, terminal: &crate::Terminal) -> Result<()> {
        check(
            // SAFETY: both handles are valid and distinct.
            unsafe { ghostty_render_state_update(self.handle, terminal.raw()) },
            "ghostty_render_state_update",
        )
    }

    /// Mark the snapshot clean after a full redraw.
    pub fn clean(&mut self) -> Result<()> {
        check(
            // SAFETY: valid handle.
            unsafe { ghostty_render_state_clean(self.handle) },
            "ghostty_render_state_clean",
        )
    }

    /// Grid size of the snapshot.
    pub fn size(&self) -> Result<(u16, u16)> {
        Ok((
            self.get(GhosttyRenderStateData::Cols, 0u16)?,
            self.get(GhosttyRenderStateData::Rows, 0u16)?,
        ))
    }

    /// Whether anything changed since the last [`RenderState::clean`].
    pub fn dirty(&self) -> Result<bool> {
        self.get(GhosttyRenderStateData::Dirty, false)
    }

    /// Every image placement the last update reported, unsorted.
    ///
    /// Draw them by `layer`, then by `z`, lowest first.
    pub fn images(&mut self) -> Result<Vec<ImagePlacement>> {
        check(
            // SAFETY: the iterator is ours and the state is valid.
            unsafe {
                ghostty_render_state_get(
                    self.handle,
                    GhosttyRenderStateData::ImageIterator,
                    (&mut self.images as *mut GhosttyRenderStateImageIterator).cast(),
                )
            },
            "ghostty_render_state_get(ImageIterator)",
        )?;
        let mut placements = Vec::new();
        // SAFETY: filled above from a valid render state.
        while unsafe { ghostty_render_state_image_iterator_next(self.images) } {
            placements.push(self.read_placement()?);
        }
        Ok(placements)
    }

    /// Changes whenever the last update moved, added or dropped a
    /// placement; compare it to know a frame with images must be redrawn.
    pub fn placements_generation(&self) -> Result<u64> {
        self.get(GhosttyRenderStateData::ImagePlacementsGeneration, 0u64)
    }

    fn read_placement(&self) -> Result<ImagePlacement> {
        let read = |data: GhosttyRenderStateImageData, init: u32| -> Result<u32> {
            let mut out = init;
            check(
                // SAFETY: `u32` matches every integer field we read here.
                unsafe {
                    ghostty_render_state_image_get(self.images, data, (&mut out as *mut u32).cast())
                },
                "ghostty_render_state_image_get",
            )?;
            Ok(out)
        };
        let mut generation: u64 = 0;
        check(
            // SAFETY: generation is a uint64_t.
            unsafe {
                ghostty_render_state_image_get(
                    self.images,
                    GhosttyRenderStateImageData::ImageGeneration,
                    (&mut generation as *mut u64).cast(),
                )
            },
            "ghostty_render_state_image_get(ImageGeneration)",
        )?;
        let mut layer: GhosttyImageLayer = GhosttyImageLayer::BelowText;
        check(
            // SAFETY: layer is a GhosttyImageLayer.
            unsafe {
                ghostty_render_state_image_get(
                    self.images,
                    GhosttyRenderStateImageData::Layer,
                    (&mut layer as *mut GhosttyImageLayer).cast(),
                )
            },
            "ghostty_render_state_image_get(Layer)",
        )?;
        let mut z: i32 = 0;
        check(
            // SAFETY: z is an int32_t.
            unsafe {
                ghostty_render_state_image_get(
                    self.images,
                    GhosttyRenderStateImageData::Z,
                    (&mut z as *mut i32).cast(),
                )
            },
            "ghostty_render_state_image_get(Z)",
        )?;
        let viewport_col = read(GhosttyRenderStateImageData::ViewportCol, 0)? as i32;
        let viewport_row = read(GhosttyRenderStateImageData::ViewportRow, 0)? as i32;
        Ok(ImagePlacement {
            image_id: read(GhosttyRenderStateImageData::ImageId, 0)?,
            generation,
            layer,
            z,
            viewport_col,
            viewport_row,
            grid_cols: read(GhosttyRenderStateImageData::GridCols, 0)?,
            grid_rows: read(GhosttyRenderStateImageData::GridRows, 0)?,
            cell_offset_x: read(GhosttyRenderStateImageData::CellOffsetX, 0)?,
            cell_offset_y: read(GhosttyRenderStateImageData::CellOffsetY, 0)?,
            pixel_width: read(GhosttyRenderStateImageData::PixelWidth, 0)?,
            pixel_height: read(GhosttyRenderStateImageData::PixelHeight, 0)?,
            source_x: read(GhosttyRenderStateImageData::SourceX, 0)?,
            source_y: read(GhosttyRenderStateImageData::SourceY, 0)?,
            source_width: read(GhosttyRenderStateImageData::SourceWidth, 0)?,
            source_height: read(GhosttyRenderStateImageData::SourceHeight, 0)?,
        })
    }

    /// Cursor color set by the terminal, or `None` for the default.
    pub fn cursor_color(&self) -> Result<Option<Rgb>> {
        let has_value: bool = self.get(GhosttyRenderStateData::ColorCursorHasValue, false)?;
        if !has_value {
            return Ok(None);
        }
        Ok(Some(
            self.get(
                GhosttyRenderStateData::ColorCursor,
                GhosttyColorRgb::default(),
            )?
            .into(),
        ))
    }

    /// Default background color of the snapshot.
    pub fn background(&self) -> Result<Rgb> {
        Ok(self
            .get(
                GhosttyRenderStateData::ColorBackground,
                GhosttyColorRgb::default(),
            )?
            .into())
    }

    /// Default foreground color of the snapshot.
    pub fn foreground(&self) -> Result<Rgb> {
        Ok(self
            .get(
                GhosttyRenderStateData::ColorForeground,
                GhosttyColorRgb::default(),
            )?
            .into())
    }

    /// The active 256-color palette.
    pub fn palette(&self) -> Result<[Rgb; GHOSTTY_PALETTE_LEN]> {
        let mut raw = [GhosttyColorRgb::default(); GHOSTTY_PALETTE_LEN];
        check(
            // SAFETY: the library writes exactly `GhosttyColorRgb[256]` here.
            unsafe {
                ghostty_render_state_get(
                    self.handle,
                    GhosttyRenderStateData::ColorPalette,
                    raw.as_mut_ptr().cast(),
                )
            },
            "ghostty_render_state_get(ColorPalette)",
        )?;
        Ok(raw.map(Rgb::from))
    }

    /// The cursor position and shape. `None` when it has no viewport position.
    pub fn cursor(&self) -> Result<Option<Cursor>> {
        let in_viewport: bool = self.get(GhosttyRenderStateData::CursorViewportHasValue, false)?;
        let visible: bool = self.get(GhosttyRenderStateData::CursorVisible, false)?;
        let blinking: bool = self.get(GhosttyRenderStateData::CursorBlinking, false)?;
        let password: bool = self.get(GhosttyRenderStateData::CursorPasswordInput, false)?;
        let style = match self.get(GhosttyRenderStateData::CursorVisualStyle, 1i32)? {
            x if x == GhosttyCursorStyle::Bar as i32 => CursorStyle::Bar,
            x if x == GhosttyCursorStyle::Underline as i32 => CursorStyle::Underline,
            x if x == GhosttyCursorStyle::BlockHollow as i32 => CursorStyle::BlockHollow,
            _ => CursorStyle::Block,
        };
        let (x, y) = if in_viewport {
            let x: u16 = self.get(GhosttyRenderStateData::CursorViewportX, 0u16)?;
            let y: u16 = self.get(GhosttyRenderStateData::CursorViewportY, 0u16)?;
            (Some(x), Some(y))
        } else {
            (None, None)
        };
        Ok(match (x, y) {
            (Some(x), Some(y)) => Some(Cursor {
                x,
                y,
                style,
                visible,
                blinking,
                password,
                in_viewport,
            }),
            _ => None,
        })
    }

    fn get<T: Copy>(&self, data: GhosttyRenderStateData, init: T) -> Result<T> {
        let mut out = init;
        check(
            // SAFETY: `out` matches the documented output type.
            unsafe { ghostty_render_state_get(self.handle, data, (&mut out as *mut T).cast()) },
            "ghostty_render_state_get",
        )?;
        Ok(out)
    }

    /// Run `f` on the positioned row `row` of the snapshot.
    ///
    /// Creates the row iterator and the row-cells cursor, walks to `row` and
    /// hands the positioned cells handle to `f`. Both handles are freed
    /// afterwards.
    fn with_row_cells<T>(
        &self,
        row: u16,
        f: impl FnOnce(GhosttyRenderStateRowCells) -> Result<T>,
    ) -> Result<Option<T>> {
        let (_, rows) = self.size()?;
        if row >= rows {
            return Ok(None);
        }

        let mut iterator: GhosttyRenderStateRowIterator = std::ptr::null_mut();
        check(
            // SAFETY: valid out pointer.
            unsafe { ghostty_render_state_row_iterator_new(std::ptr::null(), &mut iterator) },
            "ghostty_render_state_row_iterator_new",
        )?;
        // SAFETY: `iterator` is a fresh iterator; the library fills it in.
        check(
            unsafe {
                ghostty_render_state_get(
                    self.handle,
                    GhosttyRenderStateData::RowIterator,
                    (&mut iterator as *mut GhosttyRenderStateRowIterator).cast(),
                )
            },
            "ghostty_render_state_get(RowIterator)",
        )?;
        let mut cells: GhosttyRenderStateRowCells = std::ptr::null_mut();
        let cells_code =
            unsafe { ghostty_render_state_row_cells_new(std::ptr::null(), &mut cells) };

        // SAFETY: iterator and cells handles are valid for the block; both are
        // freed below whatever happens.
        let result = unsafe {
            if cells_code != GHOSTTY_SUCCESS {
                Err(Error {
                    code: cells_code,
                    context: "ghostty_render_state_row_cells_new",
                })
            } else {
                let mut reached = false;
                for _ in 0..=row {
                    if !ghostty_render_state_row_iterator_next(iterator) {
                        break;
                    }
                    reached = true;
                }
                if !reached {
                    Ok(None)
                } else if ghostty_render_state_row_get(
                    iterator,
                    GhosttyRenderStateRowData::Cells,
                    (&mut cells as *mut GhosttyRenderStateRowCells).cast(),
                ) != GHOSTTY_SUCCESS
                {
                    Err(Error {
                        code: GHOSTTY_INVALID_VALUE,
                        context: "ghostty_render_state_row_get(Cells)",
                    })
                } else {
                    f(cells).map(Some)
                }
            }
        };

        // SAFETY: we created both handles and free each once.
        unsafe {
            if !cells.is_null() {
                ghostty_render_state_row_cells_free(cells);
            }
            if !iterator.is_null() {
                ghostty_render_state_row_iterator_free(iterator);
            }
        }

        result
    }

    /// Read a viewport row as UTF-8 text, trimmed of trailing blanks.
    pub fn row_text(&mut self, row: u16) -> Result<String> {
        let text = self.with_row_cells(row, |cells| {
            let (cols, _) = self.size()?;
            let mut text = String::new();
            for x in 0..cols {
                let cell = read_cell(cells, x)?;
                match &cell.cluster {
                    Some(cluster) => text.push_str(cluster),
                    None => text.push(cell.ch.unwrap_or(' ')),
                }
            }
            Ok(text)
        })?;
        Ok(text.unwrap_or_default().trim_end().to_owned())
    }

    /// Read a viewport row as styled cells (one entry per column).
    pub fn row_cells(&mut self, row: u16) -> Result<Vec<StyledCell>> {
        let cells = self.with_row_cells(row, |cells| {
            let (cols, _) = self.size()?;
            (0..cols).map(|x| read_cell(cells, x)).collect()
        })?;
        Ok(cells.unwrap_or_default())
    }

    /// The whole viewport as lines of text (rows without trailing blanks).
    pub fn text(&mut self) -> Result<Vec<String>> {
        let (_, rows) = self.size()?;
        (0..rows).map(|row| self.row_text(row)).collect()
    }
}

/// Most a cell can hold before the library truncates the cluster.
const MAX_CLUSTER: usize = 16;

/// Read column `x` of the positioned row-cells cursor.
fn read_cell(cells: GhosttyRenderStateRowCells, x: u16) -> Result<StyledCell> {
    // SAFETY: `cells` is positioned on the current row and valid for the call.
    unsafe {
        if ghostty_render_state_row_cells_select(cells, x) != GHOSTTY_SUCCESS {
            return Err(Error {
                code: GHOSTTY_INVALID_VALUE,
                context: "ghostty_render_state_row_cells_select",
            });
        }

        let mut raw: GhosttyCell = 0;
        check(
            ghostty_render_state_row_cells_get(
                cells,
                GhosttyRenderStateRowCellsData::Raw,
                (&mut raw as *mut GhosttyCell).cast(),
            ),
            "row_cells_get(Raw)",
        )?;

        let mut codepoints = [0u32; MAX_CLUSTER];
        let mut graphemes = GhosttyCodepointBuffer {
            ptr: codepoints.as_mut_ptr(),
            cap: codepoints.len(),
            len: 0,
        };
        let code = ghostty_render_state_row_cells_get(
            cells,
            GhosttyRenderStateRowCellsData::GraphemesBuf,
            (&mut graphemes as *mut GhosttyCodepointBuffer).cast(),
        );
        let count = if code == GHOSTTY_SUCCESS || code == GHOSTTY_OUT_OF_SPACE {
            graphemes.len.min(codepoints.len())
        } else {
            0
        };
        let scalars: Vec<char> = codepoints[..count]
            .iter()
            .filter_map(|codepoint| char::from_u32(*codepoint))
            .collect();
        let ch = scalars.first().copied();
        let cluster = if scalars.len() > 1 {
            Some(std::sync::Arc::from(
                scalars.into_iter().collect::<String>(),
            ))
        } else {
            None
        };

        let mut style_raw: GhosttyStyle = std::mem::zeroed();
        check(
            ghostty_render_state_row_cells_get(
                cells,
                GhosttyRenderStateRowCellsData::Style,
                (&mut style_raw as *mut GhosttyStyle).cast(),
            ),
            "row_cells_get(Style)",
        )?;

        Ok(StyledCell {
            ch,
            cluster,
            style: Style::from_raw(style_raw),
            fg: read_optional_rgb(cells, GhosttyRenderStateRowCellsData::FgColor),
            bg: read_optional_rgb(cells, GhosttyRenderStateRowCellsData::BgColor),
        })
    }
}

/// Read a resolved color, treating `GHOSTTY_NO_VALUE` as "not set".
///
/// # Safety
///
/// `cells` must be a positioned row-cells cursor.
unsafe fn read_optional_rgb(
    cells: GhosttyRenderStateRowCells,
    data: GhosttyRenderStateRowCellsData,
) -> Option<Rgb> {
    let mut color = GhosttyColorRgb::default();
    // SAFETY: guaranteed by the caller; the output type is `GhosttyColorRgb`.
    let code = unsafe {
        ghostty_render_state_row_cells_get(cells, data, (&mut color as *mut GhosttyColorRgb).cast())
    };
    if code == GHOSTTY_SUCCESS {
        Some(color.into())
    } else {
        None
    }
}

/// A fully resolved cell style (the `GhosttyStyle` value).
#[derive(Clone, Copy)]
pub struct Style(GhosttyStyle);

impl PartialEq for Style {
    fn eq(&self, other: &Self) -> bool {
        // Reserved bits are always zero in a style written by the library, so
        // the raw bytes compare cleanly.
        // SAFETY: both values are plain-old-data `GhosttyStyle` structs.
        unsafe {
            std::slice::from_raw_parts(
                (&self.0 as *const GhosttyStyle).cast::<u8>(),
                std::mem::size_of::<GhosttyStyle>(),
            ) == std::slice::from_raw_parts(
                (&other.0 as *const GhosttyStyle).cast::<u8>(),
                std::mem::size_of::<GhosttyStyle>(),
            )
        }
    }
}

impl Eq for Style {}

impl fmt::Debug for Style {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Style")
            .field("fg", &self.fg())
            .field("bg", &self.bg())
            .field("underline", &self.underline())
            .field("flags", &self.0.flags)
            .finish()
    }
}

impl Style {
    pub(crate) fn default_raw() -> GhosttyStyle {
        // SAFETY: all-zero is a valid `GhosttyStyle` (default colors, no flags).
        unsafe { std::mem::zeroed() }
    }

    pub(crate) fn from_raw(raw: GhosttyStyle) -> Style {
        Style(raw)
    }

    /// Foreground color: `StyleColor::None` means "use the terminal default".
    pub fn fg(&self) -> StyleColor {
        StyleColor::from_raw(self.0.fg_color)
    }

    /// Background color: `StyleColor::None` means "use the terminal default".
    pub fn bg(&self) -> StyleColor {
        StyleColor::from_raw(self.0.bg_color)
    }

    /// Underline color: `StyleColor::None` means "use the foreground".
    pub fn underline(&self) -> StyleColor {
        StyleColor::from_raw(self.0.underline_color)
    }

    fn flag(&self, flag: GhosttyStyleFlags) -> bool {
        self.0.flags & flag != 0
    }

    pub fn bold(&self) -> bool {
        self.flag(GHOSTTY_STYLE_FLAG_BOLD)
    }

    pub fn italic(&self) -> bool {
        self.flag(GHOSTTY_STYLE_FLAG_ITALIC)
    }

    pub fn faint(&self) -> bool {
        self.flag(GHOSTTY_STYLE_FLAG_FAINT)
    }

    pub fn blink(&self) -> bool {
        self.flag(GHOSTTY_STYLE_FLAG_BLINK)
    }

    pub fn inverse(&self) -> bool {
        self.flag(GHOSTTY_STYLE_FLAG_INVERSE)
    }

    pub fn invisible(&self) -> bool {
        self.flag(GHOSTTY_STYLE_FLAG_INVISIBLE)
    }

    pub fn strikethrough(&self) -> bool {
        self.flag(GHOSTTY_STYLE_FLAG_STRIKETHROUGH)
    }

    pub fn overline(&self) -> bool {
        self.flag(GHOSTTY_STYLE_FLAG_OVERLINE)
    }

    /// Underline style; [`GhosttySgrUnderline::None`] means no underline.
    pub fn underline_style(&self) -> GhosttySgrUnderline {
        match (self.0.flags & GHOSTTY_STYLE_UNDERLINE_MASK) >> GHOSTTY_STYLE_UNDERLINE_SHIFT {
            1 => GhosttySgrUnderline::Single,
            2 => GhosttySgrUnderline::Double,
            3 => GhosttySgrUnderline::Curly,
            4 => GhosttySgrUnderline::Dotted,
            5 => GhosttySgrUnderline::Dashed,
            _ => GhosttySgrUnderline::None,
        }
    }

    /// Whether the style is the default one (no colors, no flags).
    pub fn is_default(&self) -> bool {
        self.0.fg_color.tag == GHOSTTY_STYLE_COLOR_NONE
            && self.0.bg_color.tag == GHOSTTY_STYLE_COLOR_NONE
            && self.0.underline_color.tag == GHOSTTY_STYLE_COLOR_NONE
            && self.0.flags == 0
    }
}

/// A style color: unset, a palette index, or a direct RGB value.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum StyleColor {
    /// The style does not choose a color; use the terminal default.
    #[default]
    None,
    /// Index into the terminal's 256-color palette.
    Palette(u8),
    /// Direct RGB value.
    Rgb(Rgb),
}

impl StyleColor {
    fn from_raw(color: GhosttyStyleColor) -> StyleColor {
        // SAFETY: the tag says which union field is valid.
        unsafe {
            match color.tag {
                GHOSTTY_STYLE_COLOR_PALETTE => StyleColor::Palette(color.value.palette),
                GHOSTTY_STYLE_COLOR_RGB => StyleColor::Rgb(color.value.rgb.into()),
                _ => StyleColor::None,
            }
        }
    }
}

impl Drop for RenderState {
    fn drop(&mut self) {
        // SAFETY: we own both handles and free each exactly once.
        unsafe {
            ghostty_render_state_image_iterator_free(self.images);
            ghostty_render_state_free(self.handle);
        }
    }
}

impl fmt::Debug for RenderState {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RenderState")
            .field("handle", &self.handle)
            .finish()
    }
}
