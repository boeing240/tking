//! The terminal handle, its callbacks and paste.

use std::ffi::c_void;
use std::fmt;

use crate::ffi::*;
use crate::render::{CursorStyle, Style};
use crate::selection::TrackedRef;
use crate::{
    Error, GHOSTTY_NO_VALUE, GHOSTTY_OUT_OF_SPACE, GHOSTTY_SUCCESS, Result, Rgb, check, copy_string,
};

/// A callback receiving the bytes the terminal wants written to the pty.
pub type WritePtyFn = Box<dyn FnMut(&[u8])>;

/// A callback with no payload (bell, title change, full reset).
pub type NotifyFn = Box<dyn FnMut()>;

/// One step of a command reported by the shell (OSC 133).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PromptStep {
    /// The shell starts drawing a prompt.
    PromptStart,
    /// The prompt ended; the user is typing a command.
    InputStart,
    /// The command is about to run; output follows.
    OutputStart,
    /// The command ended.
    CommandEnd,
}

/// Which prompt a [`PromptStep::PromptStart`] starts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PromptKind {
    Primary,
    Right,
    Continuation,
    Secondary,
}

/// One semantic prompt event (OSC 133).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SemanticPromptEvent {
    pub step: Option<PromptStep>,
    pub prompt: Option<PromptKind>,
    /// Set for [`PromptStep::CommandEnd`] when the shell reported it.
    pub exit_code: Option<i32>,
    /// The command line, when the shell sent it with [`PromptStep::OutputStart`].
    pub command: String,
    /// The shell's error text, when it sent one.
    pub error: String,
    /// Cursor position in the viewport at the moment of the event.
    pub cursor: Option<(u16, u16)>,
    /// Rows of scrollback above the viewport at the moment of the event.
    pub scroll_offset: usize,
}

/// A desktop notification request (OSC 9 or OSC 777).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DesktopNotification {
    pub title: String,
    pub body: String,
}

/// State of a progress report (OSC 9;4).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProgressState {
    Remove,
    Set,
    Error,
    Indeterminate,
    Pause,
}

/// A progress report from the running program.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProgressReport {
    pub state: ProgressState,
    /// 0 through 100, or `None` when the program omitted it.
    pub percent: Option<u8>,
}

/// A semantic prompt handler.
pub type SemanticPromptFn = Box<dyn FnMut(&SemanticPromptEvent)>;

/// A desktop notification handler.
pub type NotificationFn = Box<dyn FnMut(&DesktopNotification)>;

/// A progress report handler.
pub type ProgressFn = Box<dyn FnMut(ProgressReport)>;

/// One MIME representation of clipboard data.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClipboardContent {
    pub mime: String,
    pub data: Vec<u8>,
}

/// Outcome of a clipboard write request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClipboardWriteOutcome {
    Success,
    Denied,
    Unsupported,
    Busy,
    InvalidData,
    IoError,
}

impl From<ClipboardWriteOutcome> for GhosttyClipboardWriteResult {
    fn from(outcome: ClipboardWriteOutcome) -> GhosttyClipboardWriteResult {
        match outcome {
            ClipboardWriteOutcome::Success => GhosttyClipboardWriteResult::Success,
            ClipboardWriteOutcome::Denied => GhosttyClipboardWriteResult::Denied,
            ClipboardWriteOutcome::Unsupported => GhosttyClipboardWriteResult::Unsupported,
            ClipboardWriteOutcome::Busy => GhosttyClipboardWriteResult::Busy,
            ClipboardWriteOutcome::InvalidData => GhosttyClipboardWriteResult::InvalidData,
            ClipboardWriteOutcome::IoError => GhosttyClipboardWriteResult::IoError,
        }
    }
}

/// Outcome of a clipboard read request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClipboardReadOutcome {
    Success,
    Denied,
    Unsupported,
    Busy,
    IoError,
}

impl From<ClipboardReadOutcome> for GhosttyClipboardReadResult {
    fn from(outcome: ClipboardReadOutcome) -> GhosttyClipboardReadResult {
        match outcome {
            ClipboardReadOutcome::Success => GhosttyClipboardReadResult::Success,
            ClipboardReadOutcome::Denied => GhosttyClipboardReadResult::Denied,
            ClipboardReadOutcome::Unsupported => GhosttyClipboardReadResult::Unsupported,
            ClipboardReadOutcome::Busy => GhosttyClipboardReadResult::Busy,
            ClipboardReadOutcome::IoError => GhosttyClipboardReadResult::IoError,
        }
    }
}

/// A clipboard write request (OSC 52 or OSC 1337 `Copy`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClipboardWrite {
    pub location: GhosttyClipboardLocation,
    /// Empty when the program asked to clear the clipboard.
    pub contents: Vec<ClipboardContent>,
}

/// A clipboard read request (OSC 52 with `?`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClipboardReadRequest {
    pub location: GhosttyClipboardLocation,
    /// MIME types the program prefers, in order.
    pub mimes: Vec<String>,
    pub list: bool,
}

/// What a read callback answers with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClipboardReadReply {
    pub outcome: ClipboardReadOutcome,
    pub contents: Vec<ClipboardContent>,
}

/// A handler for a clipboard write request.
pub type ClipboardWriteFn = Box<dyn FnMut(&ClipboardWrite) -> ClipboardWriteOutcome>;

/// A handler for a clipboard read request.
pub type ClipboardReadFn = Box<dyn FnMut(&ClipboardReadRequest) -> ClipboardReadReply>;

impl ClipboardReadReply {
    pub fn new(outcome: ClipboardReadOutcome) -> ClipboardReadReply {
        ClipboardReadReply {
            outcome,
            contents: Vec::new(),
        }
    }
}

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
    /// The shell reported a step of a command (OSC 133).
    pub semantic_prompt: Option<SemanticPromptFn>,
    /// The program asked for a desktop notification (OSC 9 or OSC 777).
    pub desktop_notification: Option<NotificationFn>,
    /// The program reported progress (OSC 9;4).
    pub progress: Option<ProgressFn>,
    /// The program performed a full reset (RIS).
    pub reset: Option<NotifyFn>,
    /// The program wants to write the clipboard; the answer is sent back
    /// before this closure returns.
    pub clipboard_write: Option<ClipboardWriteFn>,
    /// The program wants to read the clipboard; the answer is sent back
    /// before this closure returns.
    pub clipboard_read: Option<ClipboardReadFn>,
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

unsafe extern "C" fn on_reset(_terminal: GhosttyTerminal, userdata: *mut c_void) {
    // SAFETY: see `on_write_pty`.
    let callbacks = unsafe { &mut *(userdata as *mut TerminalCallbacks) };
    if let Some(f) = callbacks.reset.as_mut() {
        f();
    }
}

unsafe extern "C" fn on_semantic_prompt(
    terminal: GhosttyTerminal,
    userdata: *mut c_void,
    event: *const GhosttyTerminalSemanticPrompt,
) {
    if event.is_null() {
        return;
    }
    // SAFETY: `userdata` is the `TerminalCallbacks` owned by `Terminal`; the
    // event and its strings are valid for this callback only.
    let callbacks = unsafe { &mut *(userdata as *mut TerminalCallbacks) };
    let raw = unsafe { &*event };
    let step = match raw.kind {
        GhosttySemanticPromptKind::PromptStart => Some(PromptStep::PromptStart),
        GhosttySemanticPromptKind::InputStart => Some(PromptStep::InputStart),
        GhosttySemanticPromptKind::OutputStart => Some(PromptStep::OutputStart),
        GhosttySemanticPromptKind::CommandEnd => Some(PromptStep::CommandEnd),
        GhosttySemanticPromptKind::Invalid => None,
    };
    let prompt = match raw.prompt_kind {
        GhosttySemanticPromptPromptKind::Primary => Some(PromptKind::Primary),
        GhosttySemanticPromptPromptKind::Right => Some(PromptKind::Right),
        GhosttySemanticPromptPromptKind::Continuation => Some(PromptKind::Continuation),
        GhosttySemanticPromptPromptKind::Secondary => Some(PromptKind::Secondary),
    };
    // The terminal has already applied the sequence, and the C API documents
    // reading terminal state inside a callback; this is a plain getter on the
    // handle the library just passed us.
    let mut cursor_x: u16 = 0;
    let mut cursor_y: u16 = 0;
    let cursor = if unsafe {
        ghostty_terminal_get(
            terminal,
            GhosttyTerminalData::CursorX,
            (&mut cursor_x as *mut u16).cast(),
        )
    } == GHOSTTY_SUCCESS
        && unsafe {
            ghostty_terminal_get(
                terminal,
                GhosttyTerminalData::CursorY,
                (&mut cursor_y as *mut u16).cast(),
            )
        } == GHOSTTY_SUCCESS
    {
        Some((cursor_x, cursor_y))
    } else {
        None
    };
    let mut scrollbar = GhosttyTerminalScrollbar::default();
    let scroll_offset = if unsafe {
        ghostty_terminal_get(
            terminal,
            GhosttyTerminalData::Scrollbar,
            (&mut scrollbar as *mut GhosttyTerminalScrollbar).cast(),
        )
    } == GHOSTTY_SUCCESS
    {
        scrollbar.offset as usize
    } else {
        0
    };
    let event = SemanticPromptEvent {
        step,
        prompt,
        exit_code: raw.has_exit_code.then_some(raw.exit_code),
        // SAFETY: the strings are valid for the callback.
        command: unsafe { copy_string(raw.command) }.unwrap_or_default(),
        // SAFETY: the strings are valid for the callback.
        error: unsafe { copy_string(raw.error) }.unwrap_or_default(),
        cursor,
        scroll_offset,
    };
    if let Some(f) = callbacks.semantic_prompt.as_mut() {
        f(&event);
    }
}

unsafe extern "C" fn on_desktop_notification(
    _terminal: GhosttyTerminal,
    userdata: *mut c_void,
    notification: *const GhosttyTerminalDesktopNotification,
) {
    if notification.is_null() {
        return;
    }
    // SAFETY: see `on_semantic_prompt`.
    let callbacks = unsafe { &mut *(userdata as *mut TerminalCallbacks) };
    let raw = unsafe { &*notification };
    let notification = DesktopNotification {
        // SAFETY: the strings are valid for the callback.
        title: unsafe { copy_string(raw.title) }.unwrap_or_default(),
        // SAFETY: the strings are valid for the callback.
        body: unsafe { copy_string(raw.body) }.unwrap_or_default(),
    };
    if let Some(f) = callbacks.desktop_notification.as_mut() {
        f(&notification);
    }
}

unsafe extern "C" fn on_progress(
    _terminal: GhosttyTerminal,
    userdata: *mut c_void,
    report: *const GhosttyTerminalProgressReport,
) {
    if report.is_null() {
        return;
    }
    // SAFETY: see `on_semantic_prompt`.
    let callbacks = unsafe { &mut *(userdata as *mut TerminalCallbacks) };
    let raw = unsafe { &*report };
    let state = match raw.state {
        GhosttyTerminalProgressState::Remove => ProgressState::Remove,
        GhosttyTerminalProgressState::Set => ProgressState::Set,
        GhosttyTerminalProgressState::Error => ProgressState::Error,
        GhosttyTerminalProgressState::Indeterminate => ProgressState::Indeterminate,
        GhosttyTerminalProgressState::Pause => ProgressState::Pause,
    };
    let percent = (raw.progress >= 0).then_some(raw.progress.min(100) as u8);
    if let Some(f) = callbacks.progress.as_mut() {
        f(ProgressReport { state, percent });
    }
}

unsafe fn clipboard_contents(
    contents: *const GhosttyClipboardContent,
    len: usize,
) -> Vec<ClipboardContent> {
    if contents.is_null() || len == 0 {
        return Vec::new();
    }
    // SAFETY: the library guarantees `contents` is an array of `len` entries
    // valid for the duration of the callback.
    let raw = unsafe { std::slice::from_raw_parts(contents, len) };
    raw.iter()
        .map(|entry| ClipboardContent {
            // SAFETY: the strings are valid for the callback.
            mime: unsafe { copy_string(entry.mime) }.unwrap_or_default(),
            // SAFETY: the strings are valid for the callback.
            data: unsafe { copy_bytes(entry.data) },
        })
        .collect()
}

unsafe fn clipboard_write_request(write: &GhosttyClipboardWriteImpl) -> ClipboardWrite {
    ClipboardWrite {
        location: write.location,
        contents: unsafe { clipboard_contents(write.contents, write.contents_len) },
    }
}

unsafe fn clipboard_read_request(read: &GhosttyClipboardReadImpl) -> ClipboardReadRequest {
    let mimes = if read.mimes.is_null() || read.mimes_len == 0 {
        Vec::new()
    } else {
        // SAFETY: the library guarantees `mimes` is an array of `len` strings
        // valid for the callback.
        unsafe { std::slice::from_raw_parts(read.mimes, read.mimes_len) }
            .iter()
            // SAFETY: the strings are valid for the callback.
            .map(|mime| unsafe { copy_string(*mime) }.unwrap_or_default())
            .collect()
    };
    ClipboardReadRequest {
        location: read.location,
        mimes,
        list: read.list,
    }
}

unsafe extern "C" fn on_clipboard_write(
    _terminal: GhosttyTerminal,
    userdata: *mut c_void,
    write: *const GhosttyClipboardWriteImpl,
) {
    if write.is_null() {
        return;
    }
    // SAFETY: `userdata` is the `TerminalCallbacks` owned by `Terminal`.
    let callbacks = unsafe { &mut *(userdata as *mut TerminalCallbacks) };
    // SAFETY: the library passes a request valid for this callback.
    let request = unsafe { clipboard_write_request(&*write) };
    let outcome = match callbacks.clipboard_write.as_mut() {
        Some(f) => f(&request),
        None => ClipboardWriteOutcome::Denied,
    };
    let reply = GhosttyClipboardWriteReply::new(outcome.into());
    // SAFETY: the reply function belongs to the request and is valid until
    // this callback returns; replying exactly once is required.
    if let Some(reply_fn) = unsafe { (*write).reply } {
        unsafe { reply_fn(write, &reply) };
    }
}

unsafe extern "C" fn on_clipboard_read(
    _terminal: GhosttyTerminal,
    userdata: *mut c_void,
    read: *const GhosttyClipboardReadImpl,
) {
    if read.is_null() {
        return;
    }
    // SAFETY: `userdata` is the `TerminalCallbacks` owned by `Terminal`.
    let callbacks = unsafe { &mut *(userdata as *mut TerminalCallbacks) };
    // SAFETY: the library passes a request valid for this callback.
    let request = unsafe { clipboard_read_request(&*read) };
    let answer = match callbacks.clipboard_read.as_mut() {
        Some(f) => f(&request),
        None => ClipboardReadReply::new(ClipboardReadOutcome::Denied),
    };
    // The reply borrows the contents, so they must outlive the call.
    let contents: Vec<GhosttyClipboardContent> = answer
        .contents
        .iter()
        .map(|content| GhosttyClipboardContent {
            mime: GhosttyString {
                ptr: content.mime.as_ptr(),
                len: content.mime.len(),
            },
            data: GhosttyString {
                ptr: content.data.as_ptr(),
                len: content.data.len(),
            },
        })
        .collect();
    let mut reply = GhosttyClipboardReadReply::new(answer.outcome.into());
    reply.contents = contents.as_ptr();
    reply.contents_len = contents.len();
    // SAFETY: the reply function belongs to the request and is valid until
    // this callback returns; `contents` outlives the call.
    if let Some(reply_fn) = unsafe { (*read).reply } {
        unsafe { reply_fn(read, &reply) };
    }
}

/// Scrollbar geometry for the terminal viewport.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Scrollbar {
    /// Total rows in the scrollable area.
    pub total: usize,
    /// Row offset of the viewport within the total area.
    pub offset: usize,
    /// Visible rows.
    pub len: usize,
}

fn empty_grid_ref() -> GhosttyGridRef {
    GhosttyGridRef {
        node: std::ptr::null_mut(),
        x: 0,
        y: 0,
    }
}

/// Longest OSC 8 URI `tking` will read; longer ones are ignored.
pub const HYPERLINK_MAX_BYTES: usize = 2048;

unsafe fn copy_bytes(string: GhosttyString) -> Vec<u8> {
    if string.ptr.is_null() || string.len == 0 {
        return Vec::new();
    }
    // SAFETY: guaranteed by the caller.
    unsafe { std::slice::from_raw_parts(string.ptr, string.len) }.to_vec()
}

fn empty_selection() -> GhosttySelection {
    GhosttySelection {
        start: empty_grid_ref(),
        end: empty_grid_ref(),
        rectangle: false,
    }
}

struct Formatter(GhosttyFormatter);

impl Drop for Formatter {
    fn drop(&mut self) {
        // SAFETY: we own the handle and free it exactly once.
        unsafe { ghostty_formatter_free(self.0) }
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
        self.install_callback(
            GhosttyTerminalOption::SemanticPrompt,
            on_semantic_prompt as *const () as *const c_void,
        )?;
        self.install_callback(
            GhosttyTerminalOption::DesktopNotification,
            on_desktop_notification as *const () as *const c_void,
        )?;
        self.install_callback(
            GhosttyTerminalOption::ProgressReport,
            on_progress as *const () as *const c_void,
        )?;
        self.install_callback(
            GhosttyTerminalOption::Reset,
            on_reset as *const () as *const c_void,
        )?;
        self.install_callback(
            GhosttyTerminalOption::ClipboardWrite,
            on_clipboard_write as *const () as *const c_void,
        )?;
        self.install_callback(
            GhosttyTerminalOption::ClipboardRead,
            on_clipboard_read as *const () as *const c_void,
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

    /// Whether a resize may pull rows out of scrollback into the active area.
    ///
    /// ConPTY keeps its own screen buffer, so a pty-backed surface turns this
    /// off: the rows it would pull back are not the ones the pty repaints.
    pub fn set_resize_pull_scrollback(&mut self, enabled: bool) -> Result<()> {
        let value = enabled;
        check(
            // SAFETY: option expects a `bool*`; `value` outlives the call.
            unsafe {
                ghostty_terminal_set(
                    self.handle,
                    GhosttyTerminalOption::ResizePullScrollback,
                    (&value as *const bool).cast(),
                )
            },
            "ghostty_terminal_set(ResizePullScrollback)",
        )
    }

    /// Cap the bytes stored for Kitty images; `None` restores the default.
    ///
    /// A zero limit is how Kitty graphics are turned off: the terminal
    /// stores nothing and answers programs that try.
    pub fn set_kitty_storage_limit(&mut self, bytes: Option<u64>) -> Result<()> {
        let pointer = bytes
            .as_ref()
            .map_or(std::ptr::null(), |value| (value as *const u64).cast());
        check(
            // SAFETY: the option expects a `uint64_t*` or NULL; `bytes`
            // outlives the call.
            unsafe {
                ghostty_terminal_set(
                    self.handle,
                    GhosttyTerminalOption::KittyImageStorageLimit,
                    pointer,
                )
            },
            "ghostty_terminal_set(KittyImageStorageLimit)",
        )
    }

    /// Set the default foreground color.
    pub fn set_color_foreground(&mut self, color: Rgb) -> Result<()> {
        let value: GhosttyColorRgb = color.into();
        check(
            // SAFETY: option expects a `GhosttyColorRgb*`; `value` outlives the call.
            unsafe {
                ghostty_terminal_set(
                    self.handle,
                    GhosttyTerminalOption::ColorForeground,
                    (&value as *const GhosttyColorRgb).cast(),
                )
            },
            "ghostty_terminal_set(ColorForeground)",
        )
    }

    /// Set the default background color.
    pub fn set_color_background(&mut self, color: Rgb) -> Result<()> {
        let value: GhosttyColorRgb = color.into();
        check(
            // SAFETY: option expects a `GhosttyColorRgb*`; `value` outlives the call.
            unsafe {
                ghostty_terminal_set(
                    self.handle,
                    GhosttyTerminalOption::ColorBackground,
                    (&value as *const GhosttyColorRgb).cast(),
                )
            },
            "ghostty_terminal_set(ColorBackground)",
        )
    }

    /// Set the default cursor color.
    pub fn set_color_cursor(&mut self, color: Rgb) -> Result<()> {
        let value: GhosttyColorRgb = color.into();
        check(
            // SAFETY: option expects a `GhosttyColorRgb*`; `value` outlives the call.
            unsafe {
                ghostty_terminal_set(
                    self.handle,
                    GhosttyTerminalOption::ColorCursor,
                    (&value as *const GhosttyColorRgb).cast(),
                )
            },
            "ghostty_terminal_set(ColorCursor)",
        )
    }

    /// Replace the whole 256-color palette.
    pub fn set_palette(&mut self, palette: &[Rgb; GHOSTTY_PALETTE_LEN]) -> Result<()> {
        let value: [GhosttyColorRgb; GHOSTTY_PALETTE_LEN] = palette.map(Rgb::into);
        check(
            // SAFETY: option expects a `GhosttyColorRgb[256]*`; `value` outlives the call.
            unsafe {
                ghostty_terminal_set(
                    self.handle,
                    GhosttyTerminalOption::ColorPalette,
                    value.as_ptr().cast(),
                )
            },
            "ghostty_terminal_set(ColorPalette)",
        )
    }

    /// The built-in 256-color palette, before any theme or OSC override.
    pub fn palette_default(&self) -> Result<[Rgb; GHOSTTY_PALETTE_LEN]> {
        let raw: [GhosttyColorRgb; GHOSTTY_PALETTE_LEN] = self.get(
            GhosttyTerminalData::ColorPaletteDefault,
            [GhosttyColorRgb::default(); GHOSTTY_PALETTE_LEN],
        )?;
        Ok(raw.map(Rgb::from))
    }

    /// Set the cursor style used when a program resets it with `DECSCUSR`.
    pub fn set_default_cursor_style(&mut self, style: CursorStyle) -> Result<()> {
        let value = match style {
            CursorStyle::Bar => GhosttyCursorStyle::Bar,
            CursorStyle::Block => GhosttyCursorStyle::Block,
            CursorStyle::Underline => GhosttyCursorStyle::Underline,
            CursorStyle::BlockHollow => GhosttyCursorStyle::BlockHollow,
        };
        check(
            // SAFETY: option expects a `GhosttyCursorStyle*`; `value` outlives the call.
            unsafe {
                ghostty_terminal_set(
                    self.handle,
                    GhosttyTerminalOption::DefaultCursorStyle,
                    (&value as *const GhosttyCursorStyle).cast(),
                )
            },
            "ghostty_terminal_set(DefaultCursorStyle)",
        )
    }

    /// Set whether the default cursor blinks.
    pub fn set_default_cursor_blink(&mut self, blink: bool) -> Result<()> {
        let value = blink;
        check(
            // SAFETY: option expects a `bool*`; `value` outlives the call.
            unsafe {
                ghostty_terminal_set(
                    self.handle,
                    GhosttyTerminalOption::DefaultCursorBlink,
                    (&value as *const bool).cast(),
                )
            },
            "ghostty_terminal_set(DefaultCursorBlink)",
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

    /// Whether the cursor is at a semantic shell prompt or input area.
    ///
    /// False when the shell sends no OSC 133 marks or the alternate screen is
    /// active.
    pub fn cursor_at_prompt(&self) -> Result<bool> {
        self.get(GhosttyTerminalData::CursorAtPrompt, false)
    }

    /// Scroll to the previous (`delta < 0`) or next (`delta > 0`) prompt.
    pub fn scroll_prompt(&mut self, delta: isize) -> Result<()> {
        check(
            // SAFETY: the terminal is valid and the behavior is a plain value.
            unsafe {
                ghostty_terminal_scroll_viewport(
                    self.handle,
                    GhosttyTerminalScrollViewport::delta_prompt(delta),
                )
            },
            "ghostty_terminal_scroll_viewport(DeltaPrompt)",
        )
    }

    /// Working directory set via OSC 7, if any.
    pub fn pwd(&self) -> Option<String> {
        self.get_string(GhosttyTerminalData::Pwd)
    }

    /// Kitty graphics storage, `None` when the library was built without it.
    pub fn kitty_graphics(&self) -> Option<GhosttyKittyGraphics> {
        let mut graphics: GhosttyKittyGraphics = std::ptr::null_mut();
        // SAFETY: the handle is valid and the output type is a handle.
        let code = unsafe {
            ghostty_terminal_get(
                self.handle,
                GhosttyTerminalData::KittyGraphics,
                (&mut graphics as *mut GhosttyKittyGraphics).cast(),
            )
        };
        (code == GHOSTTY_SUCCESS && !graphics.is_null()).then_some(graphics)
    }

    /// RGBA pixels of a stored Kitty image.
    ///
    /// `None` when the image is unknown or its pixels have not arrived yet.
    /// The library stores every image decoded, so a PNG payload needs no
    /// work here; RGB, gray and gray-alpha are widened to RGBA.
    pub fn image_pixels(&self, image_id: u32) -> Option<Image> {
        let graphics = self.kitty_graphics()?;
        // SAFETY: a valid storage handle; an unknown id returns null.
        let image = unsafe { ghostty_kitty_graphics_image(graphics, image_id) };
        if image.is_null() {
            return None;
        }
        let mut width: u32 = 0;
        let mut height: u32 = 0;
        let mut format = GhosttyKittyImageFormat::Rgba;
        let mut pixels = GhosttyString {
            ptr: std::ptr::null(),
            len: 0,
        };
        // SAFETY: every output matches the documented type for its key.
        unsafe {
            if ghostty_kitty_graphics_image_get(
                image,
                GhosttyKittyGraphicsImageData::Width,
                (&mut width as *mut u32).cast(),
            ) != GHOSTTY_SUCCESS
                || ghostty_kitty_graphics_image_get(
                    image,
                    GhosttyKittyGraphicsImageData::Height,
                    (&mut height as *mut u32).cast(),
                ) != GHOSTTY_SUCCESS
                || ghostty_kitty_graphics_image_get(
                    image,
                    GhosttyKittyGraphicsImageData::Format,
                    (&mut format as *mut GhosttyKittyImageFormat).cast(),
                ) != GHOSTTY_SUCCESS
                || ghostty_kitty_graphics_image_get(
                    image,
                    GhosttyKittyGraphicsImageData::Pixels,
                    (&mut pixels as *mut GhosttyString).cast(),
                ) != GHOSTTY_SUCCESS
            {
                return None;
            }
            if width == 0 || height == 0 || pixels.ptr.is_null() {
                return None;
            }
            let source = std::slice::from_raw_parts(pixels.ptr, pixels.len);
            Some(Image {
                width,
                height,
                rgba: to_rgba(source, width, height, format)?,
            })
        }
    }

    /// Scroll the viewport by `delta` rows; negative is up.
    pub fn scroll_lines(&mut self, delta: isize) -> Result<()> {
        check(
            // SAFETY: the terminal is valid and the behavior is a plain value.
            unsafe {
                ghostty_terminal_scroll_viewport(
                    self.handle,
                    GhosttyTerminalScrollViewport::delta(delta),
                )
            },
            "ghostty_terminal_scroll_viewport",
        )
    }

    /// Return the viewport to the active area.
    pub fn scroll_to_bottom(&mut self) -> Result<()> {
        check(
            // SAFETY: the terminal is valid and the behavior is a plain value.
            unsafe {
                ghostty_terminal_scroll_viewport(
                    self.handle,
                    GhosttyTerminalScrollViewport::bottom(),
                )
            },
            "ghostty_terminal_scroll_viewport",
        )
    }

    /// Scroll the viewport so scrollback row `row` is at its top.
    pub fn scroll_to(&mut self, row: usize) -> Result<()> {
        check(
            // SAFETY: the terminal is valid and the behavior is a plain value.
            unsafe {
                ghostty_terminal_scroll_viewport(
                    self.handle,
                    GhosttyTerminalScrollViewport::row(row),
                )
            },
            "ghostty_terminal_scroll_viewport",
        )
    }

    /// Scrollbar geometry of the scrollable area.
    pub fn scrollbar(&self) -> Result<Scrollbar> {
        let raw: GhosttyTerminalScrollbar = self.get(
            GhosttyTerminalData::Scrollbar,
            GhosttyTerminalScrollbar::default(),
        )?;
        Ok(Scrollbar {
            total: raw.total as usize,
            offset: raw.offset as usize,
            len: raw.len as usize,
        })
    }

    /// Grid reference for a point.
    pub fn grid_ref_at(&self, point: GhosttyPoint) -> Result<GhosttyGridRef> {
        let mut out = empty_grid_ref();
        check(
            // SAFETY: the terminal is valid; `out` is an out pointer.
            unsafe { ghostty_terminal_grid_ref(self.handle, point, &mut out) },
            "ghostty_terminal_grid_ref",
        )?;
        Ok(out)
    }

    /// Convert a grid reference into a coordinate system.
    ///
    /// `None` means the cell has no position in that system, for example a
    /// scrollback cell asked for in active coordinates.
    pub fn point_from_grid_ref(
        &self,
        reference: &GhosttyGridRef,
        tag: GhosttyPointTag,
    ) -> Result<Option<GhosttyPointCoordinate>> {
        let mut out = GhosttyPointCoordinate::default();
        let code = unsafe {
            // SAFETY: the terminal and reference are valid; `out` is an out
            // pointer.
            ghostty_terminal_point_from_grid_ref(self.handle, reference, tag, &mut out)
        };
        match code {
            GHOSTTY_SUCCESS => Ok(Some(out)),
            GHOSTTY_NO_VALUE => Ok(None),
            other => Err(Error {
                code: other,
                context: "ghostty_terminal_point_from_grid_ref",
            }),
        }
    }

    /// The OSC 8 hyperlink URI of the cell at a grid reference.
    ///
    /// `None` means the cell carries no hyperlink, or carries one longer than
    /// [`HYPERLINK_MAX_BYTES`] (output is untrusted, so an oversized URI is
    /// dropped rather than followed).
    pub fn hyperlink_uri(&self, reference: &GhosttyGridRef) -> Result<Option<String>> {
        let mut needed = 0usize;
        let code = unsafe {
            // SAFETY: the reference is valid; a null buffer with length 0
            // queries the size.
            ghostty_grid_ref_hyperlink_uri(reference, std::ptr::null_mut(), 0, &mut needed)
        };
        if code == GHOSTTY_SUCCESS {
            return Ok(None);
        }
        if code != GHOSTTY_OUT_OF_SPACE {
            return Err(Error {
                code,
                context: "ghostty_grid_ref_hyperlink_uri",
            });
        }
        if needed == 0 || needed > HYPERLINK_MAX_BYTES {
            return Ok(None);
        }
        let mut buf = vec![0u8; needed];
        let mut written = 0usize;
        check(
            // SAFETY: `buf` has exactly the requested capacity.
            unsafe {
                ghostty_grid_ref_hyperlink_uri(reference, buf.as_mut_ptr(), buf.len(), &mut written)
            },
            "ghostty_grid_ref_hyperlink_uri",
        )?;
        buf.truncate(written.min(buf.len()));
        Ok(Some(String::from_utf8_lossy(&buf).into_owned()))
    }

    /// Track a point across terminal updates.
    pub fn track(&self, point: GhosttyPoint) -> Result<TrackedRef> {
        TrackedRef::new(self, point)
    }

    /// Install or clear the terminal's selection.
    pub fn set_selection(&mut self, selection: Option<&GhosttySelection>) -> Result<()> {
        let value = selection
            .map(|selection| selection as *const GhosttySelection)
            .unwrap_or(std::ptr::null());
        check(
            // SAFETY: `value` is either a valid selection pointer or null.
            unsafe {
                ghostty_terminal_set(self.handle, GhosttyTerminalOption::Selection, value.cast())
            },
            "ghostty_terminal_set(Selection)",
        )
    }

    /// The terminal's current selection, if any.
    pub fn selection(&self) -> Option<GhosttySelection> {
        let mut out = empty_selection();
        // SAFETY: `out` matches the output type of the Selection data kind.
        let code = unsafe {
            ghostty_terminal_get(
                self.handle,
                GhosttyTerminalData::Selection,
                (&mut out as *mut GhosttySelection).cast(),
            )
        };
        (code == GHOSTTY_SUCCESS).then_some(out)
    }

    /// Derive the word selection around a grid reference.
    pub fn select_word(&self, reference: GhosttyGridRef) -> Result<Option<GhosttySelection>> {
        let options = GhosttyTerminalSelectWordOptions {
            size: std::mem::size_of::<GhosttyTerminalSelectWordOptions>(),
            reference,
            boundary_codepoints: std::ptr::null(),
            boundary_codepoints_len: 0,
        };
        let mut out = empty_selection();
        let code = unsafe {
            // SAFETY: the terminal and options are valid; `out` is an out pointer.
            ghostty_terminal_select_word(self.handle, &options, &mut out)
        };
        match code {
            GHOSTTY_SUCCESS => Ok(Some(out)),
            GHOSTTY_NO_VALUE => Ok(None),
            other => Err(Error {
                code: other,
                context: "ghostty_terminal_select_word",
            }),
        }
    }

    /// Derive the line selection around a grid reference.
    pub fn select_line(&self, reference: GhosttyGridRef) -> Result<Option<GhosttySelection>> {
        let options = GhosttyTerminalSelectLineOptions {
            size: std::mem::size_of::<GhosttyTerminalSelectLineOptions>(),
            reference,
            whitespace: std::ptr::null(),
            whitespace_len: 0,
            semantic_prompt_boundary: false,
        };
        let mut out = empty_selection();
        let code = unsafe {
            // SAFETY: the terminal and options are valid; `out` is an out pointer.
            ghostty_terminal_select_line(self.handle, &options, &mut out)
        };
        match code {
            GHOSTTY_SUCCESS => Ok(Some(out)),
            GHOSTTY_NO_VALUE => Ok(None),
            other => Err(Error {
                code: other,
                context: "ghostty_terminal_select_line",
            }),
        }
    }

    /// Whether a point is inside a selection snapshot.
    pub fn selection_contains(
        &self,
        selection: &GhosttySelection,
        point: GhosttyPoint,
    ) -> Result<bool> {
        let mut contains = false;
        check(
            // SAFETY: all inputs are valid; `contains` is an out pointer.
            unsafe {
                ghostty_terminal_selection_contains(self.handle, selection, point, &mut contains)
            },
            "ghostty_terminal_selection_contains",
        )?;
        Ok(contains)
    }

    /// Format a selection snapshot as plain text.
    pub fn selection_text(&self, selection: &GhosttySelection) -> Result<String> {
        let mut formatter: GhosttyFormatter = std::ptr::null_mut();
        check(
            // SAFETY: the terminal is valid; `formatter` is an out pointer.
            unsafe {
                ghostty_formatter_terminal_new(std::ptr::null(), &mut formatter, self.handle)
            },
            "ghostty_formatter_terminal_new",
        )?;
        let formatter = Formatter(formatter);
        check(
            // SAFETY: the formatter is valid; the option takes a selection pointer.
            unsafe {
                ghostty_formatter_set(
                    formatter.0,
                    GhosttyFormatterOption::Selection,
                    (selection as *const GhosttySelection).cast(),
                )
            },
            "ghostty_formatter_set(Selection)",
        )?;

        let mut needed = 0usize;
        // SAFETY: a null buffer queries the required size.
        let code = unsafe {
            ghostty_formatter_format_buf(formatter.0, std::ptr::null_mut(), 0, &mut needed)
        };
        if code == GHOSTTY_SUCCESS {
            return Ok(String::new());
        }
        if code != GHOSTTY_OUT_OF_SPACE {
            return Err(Error {
                code,
                context: "ghostty_formatter_format_buf",
            });
        }
        let mut buf = vec![0u8; needed];
        let mut written = 0usize;
        check(
            // SAFETY: `buf` has exactly the requested capacity.
            unsafe {
                ghostty_formatter_format_buf(formatter.0, buf.as_mut_ptr(), buf.len(), &mut written)
            },
            "ghostty_formatter_format_buf",
        )?;
        buf.truncate(written.min(buf.len()));
        Ok(String::from_utf8_lossy(&buf).into_owned())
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

/// A stored Kitty graphics image, decoded to RGBA.
#[derive(Clone, PartialEq, Eq)]
pub struct Image {
    pub width: u32,
    pub height: u32,
    /// `width * height * 4` bytes, row-major, top row first.
    pub rgba: Vec<u8>,
}

/// Widen the library's stored pixel format to RGBA.
fn to_rgba(
    source: &[u8],
    width: u32,
    height: u32,
    format: GhosttyKittyImageFormat,
) -> Option<Vec<u8>> {
    let pixels = width as usize * height as usize;
    let expected = match format {
        GhosttyKittyImageFormat::Rgb => pixels * 3,
        GhosttyKittyImageFormat::Rgba => pixels * 4,
        GhosttyKittyImageFormat::GrayAlpha => pixels * 2,
        GhosttyKittyImageFormat::Gray => pixels,
        // PNG never reaches storage: the library decodes it to RGBA.
        GhosttyKittyImageFormat::Png => return None,
    };
    if source.len() < expected {
        return None;
    }
    let mut rgba = Vec::with_capacity(pixels * 4);
    match format {
        GhosttyKittyImageFormat::Rgba => rgba.extend_from_slice(&source[..expected]),
        GhosttyKittyImageFormat::Rgb => {
            for pixel in source[..expected].chunks_exact(3) {
                rgba.extend_from_slice(&[pixel[0], pixel[1], pixel[2], 255]);
            }
        }
        GhosttyKittyImageFormat::GrayAlpha => {
            for pixel in source[..expected].chunks_exact(2) {
                rgba.extend_from_slice(&[pixel[0], pixel[0], pixel[0], pixel[1]]);
            }
        }
        GhosttyKittyImageFormat::Gray => {
            for &value in &source[..expected] {
                rgba.extend_from_slice(&[value, value, value, 255]);
            }
        }
        GhosttyKittyImageFormat::Png => unreachable!(),
    }
    Some(rgba)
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

    /// Whether the cell carries an OSC 8 hyperlink.
    pub fn has_hyperlink(&self) -> Result<bool> {
        self.get(GhosttyCellData::HasHyperlink, false)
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
