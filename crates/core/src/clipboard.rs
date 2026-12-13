//! The clipboard as the session sees it: a trait plus the OSC 52 policy.
//!
//! The platform implementation lives in `crates/app`; this crate only decides
//! what a program is allowed to do with the clipboard.

/// Whether a clipboard direction is allowed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Access {
    /// The program may use the clipboard.
    #[default]
    Allow,
    /// The request is answered with `DENIED`.
    Deny,
}

impl Access {
    pub fn is_allowed(self) -> bool {
        self == Access::Allow
    }
}

/// What programs may do with the clipboard.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClipboardPolicy {
    /// OSC 52 writes (and OSC 1337 `Copy`).
    pub write: Access,
    /// OSC 52 reads, the direction that exposes the user's clipboard.
    pub read: Access,
}

impl Default for ClipboardPolicy {
    fn default() -> ClipboardPolicy {
        ClipboardPolicy {
            write: Access::Allow,
            read: Access::Deny,
        }
    }
}

/// Read and write the system clipboard.
pub trait Clipboard {
    /// The clipboard text, or `None` when it holds none.
    fn read_text(&self) -> Option<String>;
    /// Replace the clipboard with `text`; `false` when the clipboard was busy.
    fn write_text(&self, text: &str) -> bool;
}
