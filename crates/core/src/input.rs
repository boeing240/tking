//! Keyboard input as the platform layer reports it.

use tking_vt_sys::{GhosttyKey, GhosttyMods, KeyAction};

/// One key event ready for the encoder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyInput {
    /// Physical key, independent of the active layout.
    pub key: GhosttyKey,
    /// Modifiers held while the event happened.
    pub mods: GhosttyMods,
    /// Press, release or auto-repeat.
    pub action: KeyAction,
    /// Modifiers the layout consumed to produce `text`, e.g. Shift for
    /// `Shift+Slash` typing `,` on a Russian layout. Empty when `text` is
    /// empty. The encoder subtracts them from the effective modifiers, so a
    /// shifted character goes out as text instead of a Kitty `CSI u` key;
    /// `mods` keeps the original modifiers for bindings and reporting.
    pub consumed_mods: GhosttyMods,
    /// Text the key produces in the current layout, before Ctrl/Alt
    /// transformation (e.g. `"a"` for Ctrl+A, `"ф"` on a Russian layout).
    /// Empty for control characters and for keys that produce no text.
    pub text: String,
    /// The key's character with every modifier removed (e.g. `'d'` for Ctrl+D
    /// and for Shift+D), before Ctrl/Alt transformation. `None` for keys that
    /// produce no character. The Kitty protocol reports modified keys that
    /// carry no text by this codepoint.
    pub unshifted: Option<char>,
}
