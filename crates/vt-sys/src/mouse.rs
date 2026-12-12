//! Mouse events and the mouse encoder.
//!
//! Like the key encoder, the mouse encoder follows the terminal's tracking
//! mode and output format; call [`MouseEncoder::sync_from_terminal`] before
//! encoding, then set the geometry so cell coordinates can be computed.

use std::ffi::c_void;
use std::fmt;

use crate::ffi::*;
use crate::terminal::Terminal;
use crate::{Error, GHOSTTY_SUCCESS, Result, check};

/// Mouse action.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MouseAction {
    Press,
    Release,
    Motion,
}

impl From<MouseAction> for GhosttyMouseAction {
    fn from(action: MouseAction) -> Self {
        match action {
            MouseAction::Press => GhosttyMouseAction::Press,
            MouseAction::Release => GhosttyMouseAction::Release,
            MouseAction::Motion => GhosttyMouseAction::Motion,
        }
    }
}

/// Mouse button identity.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MouseButton {
    Left,
    Right,
    Middle,
    Four,
    Five,
    Six,
    Seven,
    Eight,
    Nine,
    Ten,
    Eleven,
}

impl From<MouseButton> for GhosttyMouseButton {
    fn from(button: MouseButton) -> Self {
        match button {
            MouseButton::Left => GhosttyMouseButton::Left,
            MouseButton::Right => GhosttyMouseButton::Right,
            MouseButton::Middle => GhosttyMouseButton::Middle,
            MouseButton::Four => GhosttyMouseButton::Four,
            MouseButton::Five => GhosttyMouseButton::Five,
            MouseButton::Six => GhosttyMouseButton::Six,
            MouseButton::Seven => GhosttyMouseButton::Seven,
            MouseButton::Eight => GhosttyMouseButton::Eight,
            MouseButton::Nine => GhosttyMouseButton::Nine,
            MouseButton::Ten => GhosttyMouseButton::Ten,
            MouseButton::Eleven => GhosttyMouseButton::Eleven,
        }
    }
}

/// Pointer position in surface-space pixels.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct MousePosition {
    pub x: f32,
    pub y: f32,
}

impl From<MousePosition> for GhosttyMousePosition {
    fn from(position: MousePosition) -> Self {
        GhosttyMousePosition {
            x: position.x,
            y: position.y,
        }
    }
}

/// Mouse tracking mode the terminal has requested.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MouseTracking {
    #[default]
    None,
    X10,
    Normal,
    Button,
    Any,
}

/// One mouse event.
pub struct MouseEvent {
    handle: GhosttyMouseEvent,
}

impl MouseEvent {
    pub fn new() -> Result<MouseEvent> {
        let mut handle: GhosttyMouseEvent = std::ptr::null_mut();
        check(
            // SAFETY: null allocator, valid out pointer.
            unsafe { ghostty_mouse_event_new(std::ptr::null(), &mut handle) },
            "ghostty_mouse_event_new",
        )?;
        Ok(MouseEvent { handle })
    }

    pub fn set_action(&mut self, action: MouseAction) -> Result<()> {
        check(
            // SAFETY: valid handle.
            unsafe { ghostty_mouse_event_set_action(self.handle, action.into()) },
            "ghostty_mouse_event_set_action",
        )
    }

    pub fn set_button(&mut self, button: MouseButton) -> Result<()> {
        check(
            // SAFETY: valid handle.
            unsafe { ghostty_mouse_event_set_button(self.handle, button.into()) },
            "ghostty_mouse_event_set_button",
        )
    }

    /// Clear the button (normal for motion with nothing held).
    pub fn clear_button(&mut self) -> Result<()> {
        check(
            // SAFETY: valid handle.
            unsafe { ghostty_mouse_event_clear_button(self.handle) },
            "ghostty_mouse_event_clear_button",
        )
    }

    pub fn set_mods(&mut self, mods: GhosttyMods) -> Result<()> {
        check(
            // SAFETY: valid handle.
            unsafe { ghostty_mouse_event_set_mods(self.handle, mods) },
            "ghostty_mouse_event_set_mods",
        )
    }

    pub fn set_position(&mut self, position: MousePosition) -> Result<()> {
        let raw: GhosttyMousePosition = position.into();
        check(
            // SAFETY: valid handle.
            unsafe { ghostty_mouse_event_set_position(self.handle, raw) },
            "ghostty_mouse_event_set_position",
        )
    }
}

impl Drop for MouseEvent {
    fn drop(&mut self) {
        // SAFETY: we own the handle and free it exactly once.
        unsafe { ghostty_mouse_event_free(self.handle) }
    }
}

impl fmt::Debug for MouseEvent {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("MouseEvent")
            .field("handle", &self.handle)
            .finish()
    }
}

/// Encodes mouse events into terminal input bytes.
pub struct MouseEncoder {
    handle: GhosttyMouseEncoder,
}

impl MouseEncoder {
    pub fn new() -> Result<MouseEncoder> {
        let mut handle: GhosttyMouseEncoder = std::ptr::null_mut();
        check(
            // SAFETY: null allocator, valid out pointer.
            unsafe { ghostty_mouse_encoder_new(std::ptr::null(), &mut handle) },
            "ghostty_mouse_encoder_new",
        )?;
        let mut encoder = MouseEncoder { handle };
        // Most programs expect motion only when the cell changes.
        encoder.set_track_last_cell(true)?;
        Ok(encoder)
    }

    /// Copy tracking mode and output format from the terminal.
    pub fn sync_from_terminal(&mut self, terminal: &Terminal) -> Result<()> {
        check(
            // SAFETY: both handles are valid.
            unsafe { ghostty_mouse_encoder_set_from_terminal(self.handle, terminal.raw()) },
            "ghostty_mouse_encoder_set_from_terminal",
        )
    }

    /// Report only the first motion event per cell.
    pub fn set_track_last_cell(&mut self, enabled: bool) -> Result<()> {
        check(
            // SAFETY: option expects a `bool`.
            unsafe {
                ghostty_mouse_encoder_set(
                    self.handle,
                    GhosttyMouseEncoderOption::TrackLastCell,
                    (&enabled as *const bool).cast::<c_void>(),
                )
            },
            "ghostty_mouse_encoder_set(TrackLastCell)",
        )
    }

    /// Tell the encoder the current geometry: screen size in pixels and the
    /// cell size, so positions map to cells.
    pub fn set_size(
        &mut self,
        screen_width: u32,
        screen_height: u32,
        cell_width: u32,
        cell_height: u32,
    ) -> Result<()> {
        let mut size = GhosttyMouseEncoderSize::new();
        size.screen_width = screen_width;
        size.screen_height = screen_height;
        size.cell_width = cell_width.max(1);
        size.cell_height = cell_height.max(1);
        check(
            // SAFETY: sized struct with `size` set, as the library requires.
            unsafe {
                ghostty_mouse_encoder_set(
                    self.handle,
                    GhosttyMouseEncoderOption::Size,
                    (&size as *const GhosttyMouseEncoderSize).cast(),
                )
            },
            "ghostty_mouse_encoder_set(Size)",
        )
    }

    /// Encode one event. An empty result means nothing should be sent.
    pub fn encode(&mut self, event: &MouseEvent) -> Result<Vec<u8>> {
        let mut buf = [0u8; 128];
        let mut written: usize = 0;
        let code = unsafe {
            // SAFETY: valid handles; the buffer and out pointer live for the call.
            ghostty_mouse_encoder_encode(
                self.handle,
                event.handle,
                buf.as_mut_ptr(),
                buf.len(),
                &mut written,
            )
        };
        match code {
            GHOSTTY_SUCCESS => Ok(buf[..written.min(buf.len())].to_vec()),
            GHOSTTY_OUT_OF_SPACE => {
                let mut big = vec![0u8; written];
                let mut written2: usize = 0;
                check(
                    // SAFETY: `big` is exactly the requested size.
                    unsafe {
                        ghostty_mouse_encoder_encode(
                            self.handle,
                            event.handle,
                            big.as_mut_ptr(),
                            big.len(),
                            &mut written2,
                        )
                    },
                    "ghostty_mouse_encoder_encode",
                )?;
                big.truncate(written2.min(big.len()));
                Ok(big)
            }
            other => Err(Error {
                code: other,
                context: "ghostty_mouse_encoder_encode",
            }),
        }
    }
}

impl Drop for MouseEncoder {
    fn drop(&mut self) {
        // SAFETY: we own the handle and free it exactly once.
        unsafe { ghostty_mouse_encoder_free(self.handle) }
    }
}

impl fmt::Debug for MouseEncoder {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("MouseEncoder")
            .field("handle", &self.handle)
            .finish()
    }
}
