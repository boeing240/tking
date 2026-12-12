//! The terminal handle, its callbacks and paste.

use std::ffi::c_void;
use std::fmt;

use crate::ffi::*;
use crate::render::Style;
use crate::{Error, GHOSTTY_SUCCESS, Result, check, copy_string};

/// A callback receiving the bytes the terminal wants written to the pty.
pub type WritePtyFn = Box<dyn FnMut(&[u8])>;

/// A callback with no payload (bell, title change).
pub type NotifyFn = Box<dyn FnMut()>;

/// The callbacks a terminal invokes while it processes VT output.
///
/// Closures may capture state (a pty writer, counters). They run
/// synchronously inside [`Terminal::vt_write`] (or [`Terminal::paste`]) on
/// the calling thread and must not touch the terminal itself: no other method
/// of this crate may be called from them.
#[derive(Default)]
pub struct TerminalCallbacks {
    /// Bytes the terminal wants to send back to the program (query replies,
    /// device status reports). This is what goes to the pty's input side.
    pub write_pty: Option<WritePtyFn>,
    /// BEL (0x07) was received.
    pub bell: Option<NotifyFn>,
    /// The title (OSC 0/2) or working directory (OSC 7) changed.
    pub title_changed: Option<NotifyFn>,
}

/// Why a paste happened.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PasteSource {
    /// The user pasted from the clipboard (keybind, menu, middle click).
    Clipboard,
    /// Text inserted another way (IME commit, drag and drop).
    Text,
}

/// Result of [`Terminal::paste`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PasteOutcome {
    /// Something was written to the pty.
    Written,
    /// There was no text to paste; nothing was written.
    Nothing,
    /// The text could inject commands and was refused; call again with
    /// `allow_unsafe = true` after confirming with the user.
    Unsafe,
}

unsafe extern "C" fn on_write_pty(
    _terminal: GhosttyTerminal,
    userdata: *mut c_void,
    data: *const u8,
    len: usize,
) {
    if len == 0 {
        return;
    }
    // SAFETY: `userdata` is the `TerminalCallbacks` owned by `Terminal`, which
    // outlives every callback; the library runs one callback at a time.
    let callbacks = unsafe { &mut *(userdata as *mut TerminalCallbacks) };
    if let Some(f) = callbacks.write_pty.as_mut() {
        // SAFETY: the library guarantees `data` is valid for `len` bytes
        // during the call.
        let bytes = unsafe { std::slice::from_raw_parts(data, len) };
        f(bytes);
    }
}

unsafe extern "C" fn on_bell(_terminal: GhosttyTerminal, userdata: *mut c_void) {
    // SAFETY: see `on_write_pty`.
    let callbacks = unsafe { &mut *(userdata as *mut TerminalCallbacks) };
    if let Some(f) = callbacks.bell.as_mut() {
        f();
    }
}

unsafe extern "C" fn on_title_changed(_terminal: GhosttyTerminal, userdata: *mut c_void) {
    // SAFETY: see `on_write_pty`.
    let callbacks = unsafe { &mut *(userdata as *mut TerminalCallbacks) };
    if let Some(f) = callbacks.title_changed.as_mut() {
        f();
    }
}

/// An owned libghostty-vt terminal.
pub struct Terminal {
    handle: GhosttyTerminal,
    /// Leaked `Box<TerminalCallbacks>`: its address is the library's
    /// `userdata`, so it must stay stable and must not be aliased by
    /// `&mut Terminal` while a callback runs. Freed in `Drop`.
    callbacks: *mut TerminalCallbacks,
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
        let mut terminal = Terminal {
            handle,
            callbacks: Box::into_raw(Box::new(TerminalCallbacks::default())),
        };
        terminal.set_userdata()?;
        Ok(terminal)
    }

    /// Point the terminal's `userdata` at this terminal's callbacks.
    ///
    /// The option value is the pointer itself, not a pointer to it: the
    /// library stores the `void*` and hands it back to every callback.
    fn set_userdata(&mut self) -> Result<()> {
        let context = self.callbacks.cast::<c_void>();
        check(
            // SAFETY: the library copies the pointer value.
            unsafe { ghostty_terminal_set(self.handle, GhosttyTerminalOption::Userdata, context) },
            "ghostty_terminal_set(Userdata)",
        )
    }

    /// Install (or clear, with null) one callback.
    ///
    /// The library reads the pointer passed to `ghostty_terminal_set` as the
    /// callback itself, so this passes the function address directly.
    fn install_callback(
        &mut self,
        option: GhosttyTerminalOption,
        function: *const c_void,
    ) -> Result<()> {
        check(
            // SAFETY: `function` is a `GhosttyTerminal*Fn`-shaped trampoline
            // or null; the library stores it without dereferencing.
            unsafe { ghostty_terminal_set(self.handle, option, function) },
            "ghostty_terminal_set(callback)",
        )
    }

    /// Replace the callbacks.
    ///
    /// The pointers are stored on this terminal, and every callback receives
    /// the `userdata` installed here.
    pub fn set_callbacks(&mut self, callbacks: TerminalCallbacks) -> Result<()> {
        // SAFETY: we own the allocation and no callback is running.
        unsafe { *self.callbacks = callbacks };
        // The context must be where the library looks before any callback
        // can run: install it first.
        self.set_userdata()?;
        // The option value for a callback is the function pointer itself.
        self.install_callback(
            GhosttyTerminalOption::WritePty,
            on_write_pty as *const () as *const c_void,
        )?;
        self.install_callback(
            GhosttyTerminalOption::Bell,
            on_bell as *const () as *const c_void,
        )?;
        self.install_callback(
            GhosttyTerminalOption::TitleChanged,
            on_title_changed as *const () as *const c_void,
        )?;
        Ok(())
    }

    pub(crate) fn raw(&self) -> GhosttyTerminal {
        self.handle
    }

    /// Feed bytes (VT output from a pty) into the terminal.
    pub fn vt_write(&mut self, bytes: &[u8]) {
        // SAFETY: handle is valid; the slice lives for the call and the
        // library copies what it keeps.
        unsafe { ghostty_terminal_vt_write(self.handle, bytes.as_ptr(), bytes.len()) }
    }

    /// Paste `text` into the terminal, writing the result through the
    /// `write_pty` callback.
    ///
    /// Text containing line terminators or a bracketed-paste end sequence is
    /// refused with [`PasteOutcome::Unsafe`] unless `allow_unsafe` is set.
    pub fn paste(&mut self, text: &str, allow_unsafe: bool) -> Result<PasteOutcome> {
        self.paste_as(text, PasteSource::Clipboard, allow_unsafe)
    }

    /// Paste with an explicit [`PasteSource`].
    pub fn paste_as(
        &mut self,
        text: &str,
        source: PasteSource,
        allow_unsafe: bool,
    ) -> Result<PasteOutcome> {
        if unsafe { (*self.callbacks).write_pty.is_none() } {
            return Err(Error {
                code: GHOSTTY_INVALID_VALUE,
                context: "paste without a write_pty callback",
            });
        }
        let mime = GhosttyString {
            ptr: c"text/plain".as_ptr().cast::<u8>(),
            len: "text/plain".len(),
        };
        let mimes = [mime];
        let mut paste = GhosttyPaste::new();
        paste.location = GhosttyClipboardLocation::Standard;
        paste.source = match source {
            PasteSource::Clipboard => GhosttyPasteSource::Clipboard,
            PasteSource::Text => GhosttyPasteSource::Text,
        };
        paste.mimes = mimes.as_ptr();
        paste.mimes_len = mimes.len();
        paste.reader = GhosttyMimeReader {
            read: Some(read_paste_text),
            userdata: (&text as *const &str).cast_mut().cast::<c_void>(),
        };
        paste.allow_unsafe = allow_unsafe;

        let mut pasted = false;
        let code = unsafe {
            // SAFETY: the terminal is valid; `paste` and everything it points
            // at (including `text`) outlive the call.
            ghostty_terminal_paste(self.handle, &paste, &mut pasted)
        };
        match code {
            GHOSTTY_SUCCESS if pasted => Ok(PasteOutcome::Written),
            GHOSTTY_SUCCESS => Ok(PasteOutcome::Nothing),
            GHOSTTY_REJECTED => Ok(PasteOutcome::Unsafe),
            other => Err(Error {
                code: other,
                context: "ghostty_terminal_paste",
            }),
        }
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

    /// Working directory set via OSC 7, if any.
    pub fn pwd(&self) -> Option<String> {
        self.get_string(GhosttyTerminalData::Pwd)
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
        if code != GHOSTTY_SUCCESS {
            return None;
        }
        // SAFETY: the library guarantees ptr/len point at valid bytes until the
        // next mutating call; we copy them now.
        unsafe { copy_string(out) }
    }

    /// Read the packed cell at a viewport position (row relative to the top of
    /// the visible viewport).
    pub fn cell_at(&self, x: u16, y: u32) -> Result<Option<Cell>> {
        let Some(reference) = self.grid_ref(x, y)? else {
            return Ok(None);
        };
        let mut cell: GhosttyCell = 0;
        check(
            // SAFETY: valid reference, valid out pointer.
            unsafe { ghostty_grid_ref_cell(&reference, &mut cell) },
            "ghostty_grid_ref_cell",
        )?;
        Ok(Some(Cell(cell)))
    }

    /// Read the style of the cell at a viewport position.
    pub fn style_at(&self, x: u16, y: u32) -> Result<Option<Style>> {
        let Some(reference) = self.grid_ref(x, y)? else {
            return Ok(None);
        };
        let mut raw = Style::default_raw();
        check(
            // SAFETY: valid reference, valid out pointer.
            unsafe { ghostty_grid_ref_style(&reference, &mut raw) },
            "ghostty_grid_ref_style",
        )?;
        Ok(Some(Style::from_raw(raw)))
    }

    /// Resolve a viewport position to a grid reference.
    fn grid_ref(&self, x: u16, y: u32) -> Result<Option<GhosttyGridRef>> {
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
        Ok(Some(reference))
    }
}

/// The `GhosttyMimeReader` callback used by [`Terminal::paste`]: hands the
/// borrowed `&str` back to the library through the `GhosttyWriter`.
unsafe extern "C" fn read_paste_text(
    userdata: *mut c_void,
    _mime: GhosttyString,
    writer: GhosttyWriter,
) -> bool {
    // SAFETY: `userdata` is the `&str` passed to `paste`, which outlives the
    // call.
    let text = unsafe { &*(userdata as *const &str) };
    match writer.write {
        // SAFETY: `text` bytes are valid for the duration of the call.
        Some(write) => unsafe { write(writer.userdata, text.as_ptr(), text.len()) },
        None => false,
    }
}

impl Drop for Terminal {
    fn drop(&mut self) {
        // SAFETY: we own the handle and the callbacks allocation; free each
        // exactly once, after the library can no longer call them.
        unsafe {
            ghostty_terminal_free(self.handle);
            drop(Box::from_raw(self.callbacks));
        }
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
pub struct Cell(pub(crate) GhosttyCell);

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

    /// Whether the cell carries any explicit styling.
    pub fn has_styling(&self) -> Result<bool> {
        self.get(GhosttyCellData::HasStyling, false)
    }

    /// The cell's packed background (palette index or RGB), if it has one.
    ///
    /// This is the per-cell color override used by things like `\x1b[41m`
    /// when the cell does not go through a style id.
    pub fn content_tag(&self) -> Result<GhosttyCellContentTag> {
        let tag = self.get(GhosttyCellData::ContentTag, 0i32)?;
        Ok(match tag {
            0 => GhosttyCellContentTag::Codepoint,
            1 => GhosttyCellContentTag::CodepointGrapheme,
            2 => GhosttyCellContentTag::BgColorPalette,
            _ => GhosttyCellContentTag::BgColorRgb,
        })
    }
}
