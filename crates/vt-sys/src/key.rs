//! Key events and the key encoder.
//!
//! The encoder turns a physical key plus modifiers into the bytes a program
//! expects. Its options (cursor-key application mode, Kitty keyboard protocol,
//! `modifyOtherKeys`, …) mirror the terminal's modes, so call
//! [`KeyEncoder::sync_from_terminal`] before encoding.

use std::ffi::c_void;
use std::fmt;

use crate::ffi::*;
use crate::terminal::Terminal;
use crate::{Error, GHOSTTY_SUCCESS, Result, check};

/// Key event action.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyAction {
    Press,
    Release,
    Repeat,
}

impl From<KeyAction> for GhosttyKeyAction {
    fn from(action: KeyAction) -> Self {
        match action {
            KeyAction::Press => GhosttyKeyAction::Press,
            KeyAction::Release => GhosttyKeyAction::Release,
            KeyAction::Repeat => GhosttyKeyAction::Repeat,
        }
    }
}

/// One keyboard event.
///
/// The text is copied into the event when set, so `KeyEvent` owns everything
/// it needs.
pub struct KeyEvent {
    handle: GhosttyKeyEvent,
    // The library borrows the text until the next `set_utf8` or `free`; we
    // keep the owned copy alive next to the handle.
    text: Vec<u8>,
}

impl KeyEvent {
    /// A new event: action `Release`, key `Unidentified`, no modifiers.
    pub fn new() -> Result<KeyEvent> {
        let mut handle: GhosttyKeyEvent = std::ptr::null_mut();
        check(
            // SAFETY: null allocator, valid out pointer.
            unsafe { ghostty_key_event_new(std::ptr::null(), &mut handle) },
            "ghostty_key_event_new",
        )?;
        Ok(KeyEvent {
            handle,
            text: Vec::new(),
        })
    }

    /// Convenience constructor for a press.
    pub fn press(key: GhosttyKey, mods: GhosttyMods) -> Result<KeyEvent> {
        let mut event = KeyEvent::new()?;
        event.set_action(KeyAction::Press)?;
        event.set_key(key)?;
        event.set_mods(mods)?;
        Ok(event)
    }

    pub fn set_action(&mut self, action: KeyAction) -> Result<()> {
        check(
            // SAFETY: valid handle.
            unsafe { ghostty_key_event_set_action(self.handle, action.into()) },
            "ghostty_key_event_set_action",
        )
    }

    pub fn set_key(&mut self, key: GhosttyKey) -> Result<()> {
        check(
            // SAFETY: valid handle.
            unsafe { ghostty_key_event_set_key(self.handle, key) },
            "ghostty_key_event_set_key",
        )
    }

    pub fn set_mods(&mut self, mods: GhosttyMods) -> Result<()> {
        check(
            // SAFETY: valid handle.
            unsafe { ghostty_key_event_set_mods(self.handle, mods) },
            "ghostty_key_event_set_mods",
        )
    }

    /// Set the modifiers the layout consumed to produce the event's text
    /// (e.g. Shift for `Shift+Slash` typing `,` on a Russian layout). The
    /// encoder subtracts them from the effective modifiers, so the text is
    /// sent as typed instead of a Kitty `CSI u` sequence with Shift still on.
    pub fn set_consumed_mods(&mut self, mods: GhosttyMods) -> Result<()> {
        check(
            // SAFETY: valid handle.
            unsafe { ghostty_key_event_set_consumed_mods(self.handle, mods) },
            "ghostty_key_event_set_consumed_mods",
        )
    }

    /// Set the key's character with every modifier removed (e.g. `'d'` for
    /// Ctrl+D, Shift+D and Caps Lock+D). The Kitty protocol reports modified
    /// keys that carry no text by this codepoint, so it must be set for keys
    /// like Ctrl+D to encode at all.
    pub fn set_unshifted_codepoint(&mut self, codepoint: char) -> Result<()> {
        check(
            // SAFETY: valid handle.
            unsafe { ghostty_key_event_set_unshifted_codepoint(self.handle, codepoint as u32) },
            "ghostty_key_event_set_unshifted_codepoint",
        )
    }

    /// Set the text the key produced in the current keyboard layout, before
    /// any Ctrl/Alt transformation (e.g. `"a"` for Ctrl+A). Do not pass C0
    /// control characters; pass an empty string for those.
    pub fn set_text(&mut self, text: &str) -> Result<()> {
        self.text.clear();
        self.text.extend_from_slice(text.as_bytes());
        let string = GhosttyString {
            ptr: self.text.as_ptr(),
            len: self.text.len(),
        };
        check(
            // SAFETY: the bytes live in `self.text` until the next set or drop.
            unsafe { ghostty_key_event_set_utf8(self.handle, string) },
            "ghostty_key_event_set_utf8",
        )
    }
}

impl Drop for KeyEvent {
    fn drop(&mut self) {
        // SAFETY: we own the handle and free it exactly once. The text buffer
        // outlives the handle within `Drop`.
        unsafe { ghostty_key_event_free(self.handle) }
    }
}

impl fmt::Debug for KeyEvent {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("KeyEvent")
            .field("handle", &self.handle)
            .field("text", &String::from_utf8_lossy(&self.text))
            .finish()
    }
}

/// Encodes key events into terminal input bytes.
pub struct KeyEncoder {
    handle: GhosttyKeyEncoder,
}

impl KeyEncoder {
    pub fn new() -> Result<KeyEncoder> {
        let mut handle: GhosttyKeyEncoder = std::ptr::null_mut();
        check(
            // SAFETY: null allocator, valid out pointer.
            unsafe { ghostty_key_encoder_new(std::ptr::null(), &mut handle) },
            "ghostty_key_encoder_new",
        )?;
        Ok(KeyEncoder { handle })
    }

    /// Copy the terminal's modes (cursor keys, keypad, backarrow, Kitty
    /// protocol flags, …) into the encoder.
    pub fn sync_from_terminal(&mut self, terminal: &Terminal) -> Result<()> {
        check(
            // SAFETY: both handles are valid.
            unsafe { ghostty_key_encoder_set_from_terminal(self.handle, terminal.raw()) },
            "ghostty_key_encoder_set_from_terminal",
        )
    }

    /// `DECCKM` (cursor keys in application mode).
    pub fn set_cursor_key_application(&mut self, enabled: bool) -> Result<()> {
        self.set_bool(GhosttyKeyEncoderOption::CursorKeyApplication, enabled)
    }

    /// DEC mode 1036: Alt sends an ESC prefix.
    pub fn set_alt_esc_prefix(&mut self, enabled: bool) -> Result<()> {
        self.set_bool(GhosttyKeyEncoderOption::AltEscPrefix, enabled)
    }

    /// DEC mode 67: backspace sends 0x08 instead of 0x7f.
    pub fn set_backarrow_key_mode(&mut self, enabled: bool) -> Result<()> {
        self.set_bool(GhosttyKeyEncoderOption::BackarrowKeyMode, enabled)
    }

    /// win32-input-mode (mode 9001): encode keys as Windows key records.
    pub fn set_win32_input(&mut self, enabled: bool) -> Result<()> {
        self.set_bool(GhosttyKeyEncoderOption::Win32Input, enabled)
    }

    /// Kitty keyboard protocol flags.
    pub fn set_kitty_flags(&mut self, flags: GhosttyKittyKeyFlags) -> Result<()> {
        check(
            // SAFETY: option expects a `GhosttyKittyKeyFlags` (`uint8_t`).
            unsafe {
                ghostty_key_encoder_set(
                    self.handle,
                    GhosttyKeyEncoderOption::KittyFlags,
                    (&flags as *const GhosttyKittyKeyFlags).cast(),
                )
            },
            "ghostty_key_encoder_set(KittyFlags)",
        )
    }

    fn set_bool(&mut self, option: GhosttyKeyEncoderOption, value: bool) -> Result<()> {
        check(
            // SAFETY: these options expect a `bool`.
            unsafe {
                ghostty_key_encoder_set(
                    self.handle,
                    option,
                    (&value as *const bool).cast::<c_void>(),
                )
            },
            "ghostty_key_encoder_set",
        )
    }

    /// Encode one event. An empty result means the key produces no output.
    pub fn encode(&mut self, event: &KeyEvent) -> Result<Vec<u8>> {
        let mut buf = [0u8; 128];
        let mut written: usize = 0;
        let code = unsafe {
            // SAFETY: valid handles; the buffer and out pointer live for the call.
            ghostty_key_encoder_encode(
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
                        ghostty_key_encoder_encode(
                            self.handle,
                            event.handle,
                            big.as_mut_ptr(),
                            big.len(),
                            &mut written2,
                        )
                    },
                    "ghostty_key_encoder_encode",
                )?;
                big.truncate(written2.min(big.len()));
                Ok(big)
            }
            other => Err(Error {
                code: other,
                context: "ghostty_key_encoder_encode",
            }),
        }
    }

    /// Encode a press of `key` with `mods` and optional layout text.
    pub fn encode_press(
        &mut self,
        key: GhosttyKey,
        mods: GhosttyMods,
        text: &str,
    ) -> Result<Vec<u8>> {
        let mut event = KeyEvent::press(key, mods)?;
        event.set_text(text)?;
        self.encode(&event)
    }
}

impl Drop for KeyEncoder {
    fn drop(&mut self) {
        // SAFETY: we own the handle and free it exactly once.
        unsafe { ghostty_key_encoder_free(self.handle) }
    }
}

impl fmt::Debug for KeyEncoder {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("KeyEncoder")
            .field("handle", &self.handle)
            .finish()
    }
}
