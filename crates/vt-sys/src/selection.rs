//! Tracked grid references: cells that follow the terminal as it changes.

use crate::ffi::*;
use crate::terminal::Terminal;
use crate::{Result, check};

/// An owned grid reference that tracks its cell across terminal updates.
///
/// Unlike a plain [`GhosttyGridRef`], a tracked reference stays meaningful
/// when output arrives or the viewport scrolls, so it is safe to hold from a
/// mouse press until the drag ends. It may outlive the terminal and is freed
/// on drop.
pub struct TrackedRef {
    handle: GhosttyTrackedGridRef,
}

impl TrackedRef {
    pub fn new(terminal: &Terminal, point: GhosttyPoint) -> Result<TrackedRef> {
        let mut handle: GhosttyTrackedGridRef = std::ptr::null_mut();
        check(
            // SAFETY: the terminal is valid and `handle` is an out pointer.
            unsafe { ghostty_terminal_grid_ref_track(terminal.raw(), point, &mut handle) },
            "ghostty_terminal_grid_ref_track",
        )?;
        Ok(TrackedRef { handle })
    }

    /// Snapshot the tracked cell as a plain reference.
    pub fn snapshot(&self) -> Result<GhosttyGridRef> {
        let mut out = GhosttyGridRef {
            node: std::ptr::null_mut(),
            x: 0,
            y: 0,
        };
        check(
            // SAFETY: the handle is valid; `out` is an out pointer.
            unsafe { ghostty_tracked_grid_ref_snapshot(self.handle, &mut out) },
            "ghostty_tracked_grid_ref_snapshot",
        )?;
        Ok(out)
    }
}

impl Drop for TrackedRef {
    fn drop(&mut self) {
        // SAFETY: we own the handle and free it exactly once.
        unsafe { ghostty_tracked_grid_ref_free(self.handle) }
    }
}
