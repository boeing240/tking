//! Safe wrappers around the libghostty-vt C ABI.
//!
//! Only what `tking` needs is wrapped. The raw ABI lives in [`ffi`].
//!
//! # Safety model
//!
//! `Terminal`, `RenderState`, `KeyEncoder`, `MouseEncoder`, `KeyEvent` and
//! `MouseEvent` own their library handle and free it on drop. Handles are not
//! `Send`/`Sync` (the library is single-threaded per handle), and the mutating
//! methods take `&mut self`. Data borrowed from a handle (strings, grid
//! references) is copied out immediately.
//!
//! # Layout
//!
//! - [`terminal`] — the terminal, its callbacks and `paste`.
//! - [`render`] — render-state snapshots, cells and styles.
//! - [`search`] — incremental search over the screen and scrollback.
//! - [`key`] — key events and the key encoder.
//! - [`mouse`] — mouse events and the mouse encoder.

pub mod ffi;
pub mod key;
pub mod mouse;
pub mod render;
pub mod search;
pub mod selection;
pub mod terminal;

use std::fmt;

pub use ffi::{
    GHOSTTY_MODS_ALT, GHOSTTY_MODS_CTRL, GHOSTTY_MODS_SHIFT, GHOSTTY_MODS_SUPER,
    GhosttyClipboardLocation, GhosttyGridRef, GhosttyImageLayer, GhosttyKey, GhosttyMods,
    GhosttyPoint, GhosttyPointCoordinate, GhosttyPointTag, GhosttySelection, GhosttySgrUnderline,
};
pub use key::{KeyAction, KeyEncoder, KeyEvent};
pub use mouse::{MouseAction, MouseButton, MouseEncoder, MouseEvent, MousePosition, MouseTracking};
pub use render::{Cursor, CursorStyle, ImagePlacement, RenderState, Style, StyleColor, StyledCell};
pub use search::{Search, SearchStatus};
pub use selection::TrackedRef;
pub use terminal::{
    ClipboardContent, ClipboardReadOutcome, ClipboardReadReply, ClipboardReadRequest,
    ClipboardWrite, ClipboardWriteOutcome, DesktopNotification, HYPERLINK_MAX_BYTES, Image,
    NotificationFn, NotifyFn, PasteOutcome, PasteSource, ProgressFn, ProgressReport, ProgressState,
    PromptKind, PromptStep, Scrollbar, SemanticPromptEvent, SemanticPromptFn, Terminal,
    TerminalCallbacks, WritePtyFn,
};

use ffi::*;

#[cfg(test)]
mod tests;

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
    unsafe { std::ffi::CStr::from_ptr(ghostty_version()) }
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

impl From<Rgb> for GhosttyColorRgb {
    fn from(c: Rgb) -> Self {
        GhosttyColorRgb {
            r: c.r,
            g: c.g,
            b: c.b,
        }
    }
}

/// Copy a borrowed `GhosttyString` into a `String`.
///
/// # Safety
///
/// `string.ptr` must be valid for `string.len` bytes for the duration of the
/// call, or null with `len == 0`.
unsafe fn copy_string(string: GhosttyString) -> Option<String> {
    if string.ptr.is_null() || string.len == 0 {
        return None;
    }
    // SAFETY: guaranteed by the caller.
    let bytes = unsafe { std::slice::from_raw_parts(string.ptr, string.len) };
    Some(String::from_utf8_lossy(bytes).into_owned())
}
