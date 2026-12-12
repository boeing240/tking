//! Safe wrappers around the libghostty-vt C ABI.
//!
//! Only what `tking` needs is wrapped. The raw ABI lives in [`ffi`].
//!
//! # Safety model
//!
//! `Terminal` and `RenderState` own their library handle and free it on drop.
//! Handles are not `Send`/`Sync` (the library is single-threaded per handle),
//! and the mutating methods take `&mut self`. Data borrowed from a handle
//! (strings, grid references) is copied out immediately.

pub mod ffi;

use std::ffi::{CStr, c_void};
use std::fmt;

use ffi::*;

/// Error raised by a libghostty-vt call.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Error {
    pub code: GhosttyResult,
    pub context: &'static str,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let name = match self.code {
            GHOSTTY_OUT_OF_MEMORY => "out of memory",
            GHOSTTY_INVALID_VALUE => "invalid value",
            GHOSTTY_OUT_OF_SPACE => "out of space",
            GHOSTTY_NO_VALUE => "no value",
            GHOSTTY_IO_ERROR => "I/O error",
            GHOSTTY_LIMIT_EXCEEDED => "limit exceeded",
            GHOSTTY_REJECTED => "rejected",
            GHOSTTY_UNSUPPORTED => "unsupported",
            _ => "unknown error",
        };
        write!(f, "libghostty-vt: {} ({})", self.context, name)
    }
}

impl std::error::Error for Error {}

pub type Result<T> = std::result::Result<T, Error>;

fn check(code: GhosttyResult, context: &'static str) -> Result<()> {
    if code == GHOSTTY_SUCCESS {
        Ok(())
    } else {
        Err(Error { code, context })
    }
}

/// Library version reported by the loaded library.
pub fn version() -> &'static str {
    // SAFETY: ghostty_version returns a static NUL-terminated string.
    unsafe { CStr::from_ptr(ghostty_version()) }
        .to_str()
        .unwrap_or("")
}

/// RGB color.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Rgb {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

impl From<GhosttyColorRgb> for Rgb {
    fn from(c: GhosttyColorRgb) -> Self {
        Rgb {
            r: c.r,
            g: c.g,
            b: c.b,
        }
    }
}

/// An owned libghostty-vt terminal.
pub struct Terminal {
    handle: GhosttyTerminal,
}

impl Terminal {
    /// Create a terminal of `cols` x `rows` cells with the default allocator.
    pub fn new(cols: u16, rows: u16) -> Result<Terminal> {
        let mut handle: GhosttyTerminal = std::ptr::null_mut();
        check(
            // SAFETY: null allocator means "use the default"; handle is a valid
            // out pointer. cols/rows are validated by the library.
            unsafe { ghostty_terminal_new(std::ptr::null(), &mut handle, cols, rows) },
            "ghostty_terminal_new",
        )?;
        if handle.is_null() {
            return Err(Error {
                code: GHOSTTY_INVALID_VALUE,
                context: "ghostty_terminal_new returned a null handle",
            });
        }
        Ok(Terminal { handle })
    }

    fn raw(&self) -> GhosttyTerminal {
        self.handle
    }

    /// Feed bytes (VT output from a pty) into the terminal.
    pub fn vt_write(&mut self, bytes: &[u8]) {
        // SAFETY: handle is valid; the slice lives for the call and the
        // library copies what it keeps.
        unsafe { ghostty_terminal_vt_write(self.handle, bytes.as_ptr(), bytes.len()) }
    }

    /// Resize the grid. Cell pixel size is used for size reports only.
    pub fn resize(
        &mut self,
        cols: u16,
        rows: u16,
        cell_width_px: u32,
        cell_height_px: u32,
    ) -> Result<()> {
        check(
            // SAFETY: valid handle, nonzero dimensions enforced by the library.
            unsafe {
                ghostty_terminal_resize(self.handle, cols, rows, cell_width_px, cell_height_px)
            },
            "ghostty_terminal_resize",
        )
    }

    /// Reset the terminal state (like `RIS`), keeping the size.
    pub fn reset(&mut self) {
        // SAFETY: valid handle; NULL does nothing.
        unsafe { ghostty_terminal_reset(self.handle) }
    }

    /// Set the maximum number of scrollback lines.
    pub fn set_scrollback_max_lines(&mut self, lines: usize) -> Result<()> {
        let value = lines;
        check(
            // SAFETY: option expects a `size_t*`; `value` outlives the call.
            unsafe {
                ghostty_terminal_set(
                    self.handle,
                    GhosttyTerminalOption::ScrollbackMaxLines,
                    (&value as *const usize).cast(),
                )
            },
            "ghostty_terminal_set(ScrollbackMaxLines)",
        )
    }

    /// Grid size in cells.
    pub fn size(&self) -> Result<(u16, u16)> {
        Ok((
            self.get(GhosttyTerminalData::Cols, 0u16)?,
            self.get(GhosttyTerminalData::Rows, 0u16)?,
        ))
    }

    /// Cursor position within the active area, 0-based.
    pub fn cursor(&self) -> Result<(u16, u16)> {
        Ok((
            self.get(GhosttyTerminalData::CursorX, 0u16)?,
            self.get(GhosttyTerminalData::CursorY, 0u16)?,
        ))
    }

    /// Whether the cursor is visible (DEC mode 25).
    pub fn cursor_visible(&self) -> Result<bool> {
        self.get(GhosttyTerminalData::CursorVisible, false)
    }

    /// Terminal title set via OSC 0/2.
    pub fn title(&self) -> Option<String> {
        self.get_string(GhosttyTerminalData::Title)
    }

    /// Generic typed getter. `init` seeds the output buffer.
    fn get<T: Copy>(&self, data: GhosttyTerminalData, init: T) -> Result<T> {
        let mut out = init;
        check(
            // SAFETY: `out` matches the output type documented for `data`.
            unsafe { ghostty_terminal_get(self.handle, data, (&mut out as *mut T).cast()) },
            "ghostty_terminal_get",
        )?;
        Ok(out)
    }

    fn get_string(&self, data: GhosttyTerminalData) -> Option<String> {
        let mut out = GhosttyString {
            ptr: std::ptr::null(),
            len: 0,
        };
        let code = unsafe {
            ghostty_terminal_get(self.handle, data, (&mut out as *mut GhosttyString).cast())
        };
        if code != GHOSTTY_SUCCESS || out.ptr.is_null() || out.len == 0 {
            return None;
        }
        // SAFETY: the library guarantees ptr/len point at valid bytes until the
        // next mutating call; we copy them now.
        let bytes = unsafe { std::slice::from_raw_parts(out.ptr, out.len) };
        Some(String::from_utf8_lossy(bytes).into_owned())
    }

    /// Read the packed cell at a viewport position (row relative to the top of
    /// the visible viewport).
    pub fn cell_at(&self, x: u16, y: u32) -> Result<Option<Cell>> {
        let mut reference = GhosttyGridRef {
            node: std::ptr::null_mut(),
            x: 0,
            y: 0,
        };
        let code = unsafe {
            ghostty_terminal_grid_ref(self.handle, GhosttyPoint::viewport(x, y), &mut reference)
        };
        if code == GHOSTTY_INVALID_VALUE {
            return Ok(None);
        }
        check(code, "ghostty_terminal_grid_ref")?;
        let mut cell: GhosttyCell = 0;
        check(
            unsafe { ghostty_grid_ref_cell(&reference, &mut cell) },
            "ghostty_grid_ref_cell",
        )?;
        Ok(Some(Cell(cell)))
    }
}

impl Drop for Terminal {
    fn drop(&mut self) {
        // SAFETY: we own the handle and free it exactly once.
        unsafe { ghostty_terminal_free(self.handle) }
    }
}

impl fmt::Debug for Terminal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Terminal")
            .field("handle", &self.handle)
            .finish()
    }
}

/// A packed cell value read from the grid.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cell(GhosttyCell);

impl Cell {
    fn get<T: Copy>(&self, data: GhosttyCellData, init: T) -> Result<T> {
        let mut out = init;
        check(
            // SAFETY: `out` matches the documented output type for `data`.
            unsafe { ghostty_cell_get(self.0, data, (&mut out as *mut T).cast()) },
            "ghostty_cell_get",
        )?;
        Ok(out)
    }

    /// The cell's base codepoint (0 for an empty cell).
    pub fn codepoint(&self) -> Result<u32> {
        self.get(GhosttyCellData::Codepoint, 0u32)
    }

    /// Whether the cell is the first half of a wide (double-width) cell.
    pub fn is_wide(&self) -> Result<bool> {
        self.get(GhosttyCellData::Wide, false)
    }

    /// Whether the cell holds any text.
    pub fn has_text(&self) -> Result<bool> {
        self.get(GhosttyCellData::HasText, false)
    }
}

/// Owned render state: a snapshot of the terminal for drawing.
pub struct RenderState {
    handle: GhosttyRenderState,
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
        Ok(RenderState { handle })
    }

    /// Refresh the snapshot from the terminal.
    pub fn update(&mut self, terminal: &Terminal) -> Result<()> {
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

    /// Default background color of the snapshot.
    pub fn background(&self) -> Result<Rgb> {
        Ok(self
            .get(
                GhosttyRenderStateData::ColorBackground,
                GhosttyColorRgb::default(),
            )?
            .into())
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

    /// Read a viewport row as UTF-8 text, trimmed of trailing blanks.
    ///
    /// Cells are read through the row iterator and row-cells cursor so the
    /// library resolves graphemes and styles; only the text is kept.
    pub fn row_text(&mut self, row: u16) -> Result<String> {
        let (cols, rows) = self.size()?;
        if row >= rows {
            return Ok(String::new());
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

        let mut text = String::new();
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
                    Ok(())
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
                    for x in 0..cols {
                        if ghostty_render_state_row_cells_select(cells, x) != GHOSTTY_SUCCESS {
                            break;
                        }
                        let mut raw: GhosttyCell = 0;
                        if ghostty_render_state_row_cells_get(
                            cells,
                            GhosttyRenderStateRowCellsData::Raw,
                            (&mut raw as *mut GhosttyCell).cast(),
                        ) != GHOSTTY_SUCCESS
                        {
                            break;
                        }
                        let mut codepoint: u32 = 0;
                        let code = ghostty_cell_get(
                            raw,
                            GhosttyCellData::Codepoint,
                            (&mut codepoint as *mut u32).cast(),
                        );
                        let mut has_text = false;
                        let text_code = ghostty_cell_get(
                            raw,
                            GhosttyCellData::HasText,
                            (&mut has_text as *mut bool).cast(),
                        );
                        if code != GHOSTTY_SUCCESS || text_code != GHOSTTY_SUCCESS || !has_text {
                            text.push(' ');
                        } else {
                            text.push(char::from_u32(codepoint).unwrap_or('\u{FFFD}'));
                        }
                    }
                    Ok(())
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

        result?;
        Ok(text.trim_end().to_owned())
    }

    /// The whole viewport as lines of text (rows without trailing blanks).
    pub fn text(&mut self) -> Result<Vec<String>> {
        let (_, rows) = self.size()?;
        (0..rows).map(|row| self.row_text(row)).collect()
    }
}

impl Drop for RenderState {
    fn drop(&mut self) {
        // SAFETY: we own the handle and free it exactly once.
        unsafe { ghostty_render_state_free(self.handle) }
    }
}

/// Silence the unused-import warning for `c_void` on some configurations.
const _: fn() = || {
    let _ = std::mem::size_of::<*mut c_void>();
};
