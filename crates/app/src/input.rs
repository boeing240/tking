//! Translation of winit key events into the core's [`KeyInput`].

use tking_core::{GhosttyKey, GhosttyMods, KeyAction, KeyInput};
use tking_vt_sys::{GHOSTTY_MODS_ALT, GHOSTTY_MODS_CTRL, GHOSTTY_MODS_SHIFT, GHOSTTY_MODS_SUPER};
use winit::event::{ElementState, KeyEvent};
use winit::keyboard::{Key, KeyCode, ModifiersState, NamedKey, PhysicalKey};
use winit::platform::modifier_supplement::KeyEventExtModifierSupplement;

pub fn modifiers(state: ModifiersState) -> GhosttyMods {
    let mut mods = 0;
    if state.shift_key() {
        mods |= GHOSTTY_MODS_SHIFT;
    }
    if state.control_key() {
        mods |= GHOSTTY_MODS_CTRL;
    }
    if state.alt_key() {
        mods |= GHOSTTY_MODS_ALT;
    }
    if state.super_key() {
        mods |= GHOSTTY_MODS_SUPER;
    }
    mods
}

pub fn key_input(event: &KeyEvent, mods: ModifiersState) -> KeyInput {
    let mods = modifiers(mods);
    let text = text(event);
    let unshifted = unshifted(event);
    KeyInput {
        key: pressed_code(event)
            .map(ghostty_key)
            .unwrap_or(GhosttyKey::Unidentified),
        mods,
        action: action(event),
        consumed_mods: consumed_mods(mods, &text, unshifted),
        text,
        unshifted,
    }
}

/// Modifiers the layout consumed to produce `text`. Shift is consumed when
/// the text differs from the key's unshifted character: `Shift+Slash` on a
/// Russian layout types `,` from `.`, `Shift+A` types `А` from `а`. Ghostty
/// subtracts consumed modifiers from the effective ones, so the character
/// goes out as typed instead of a Kitty `CSI u` key with Shift still held.
/// Ctrl and Alt are left alone: winit strips Ctrl from `text` already, and
/// AltGr is not reported as Ctrl/Alt on layouts that have it.
fn consumed_mods(mods: GhosttyMods, text: &str, unshifted: Option<char>) -> GhosttyMods {
    if mods & GHOSTTY_MODS_SHIFT == 0 || text.is_empty() {
        return 0;
    }
    if unshifted.is_some_and(|c| text == c.to_string()) {
        return 0;
    }
    GHOSTTY_MODS_SHIFT
}

/// The key's character with every modifier removed (`'d'` for Ctrl+D and for
/// Shift+D). The Kitty protocol reports modified keys that carry no text by
/// this codepoint, so Ctrl+D has nothing to encode without it.
fn unshifted(event: &KeyEvent) -> Option<char> {
    match event.key_without_modifiers() {
        Key::Character(text) => text.chars().next().filter(|c| !c.is_control()),
        _ => None,
    }
}

/// The pressed key by physical position, or by its layout value when the
/// platform reports no scan code (injected input, some virtual keyboards).
///
/// Numpad keys with NumLock off report the navigation key they produce, so the
/// numpad cluster keeps working as arrows and Insert/Delete/Home/End.
pub fn pressed_code(event: &KeyEvent) -> Option<KeyCode> {
    let physical = match event.physical_key {
        PhysicalKey::Code(code) => Some(code),
        PhysicalKey::Unidentified(_) => None,
    };
    if let Some(code) = physical
        && let Some(mapped) = numpad_code(code, &event.logical_key)
    {
        return Some(mapped);
    }
    physical.or_else(|| logical_code(&event.key_without_modifiers()))
}

/// Numpad keys with NumLock off report the navigation key they produce, and
/// the numpad Enter reports Enter: Windows consoles send the same key for both
/// Enter keys, while a separate `kpenter` code makes TUI apps insert a newline
/// where the main Enter submits.
fn numpad_code(code: KeyCode, logical: &Key) -> Option<KeyCode> {
    if !is_numpad(code) {
        return None;
    }
    if let Some(navigation) = navigation_code(logical) {
        return Some(navigation);
    }
    match (code, logical) {
        (KeyCode::NumpadEnter, Key::Named(NamedKey::Enter)) => Some(KeyCode::Enter),
        _ => None,
    }
}

fn is_numpad(code: KeyCode) -> bool {
    matches!(
        code,
        KeyCode::Numpad0
            | KeyCode::Numpad1
            | KeyCode::Numpad2
            | KeyCode::Numpad3
            | KeyCode::Numpad4
            | KeyCode::Numpad5
            | KeyCode::Numpad6
            | KeyCode::Numpad7
            | KeyCode::Numpad8
            | KeyCode::Numpad9
            | KeyCode::NumpadDecimal
            | KeyCode::NumpadDivide
            | KeyCode::NumpadMultiply
            | KeyCode::NumpadSubtract
            | KeyCode::NumpadAdd
            | KeyCode::NumpadEnter
            | KeyCode::NumpadEqual
            | KeyCode::NumpadComma
    )
}

fn navigation_code(key: &Key) -> Option<KeyCode> {
    Some(match key {
        Key::Named(NamedKey::Insert) => KeyCode::Insert,
        Key::Named(NamedKey::Delete) => KeyCode::Delete,
        Key::Named(NamedKey::Home) => KeyCode::Home,
        Key::Named(NamedKey::End) => KeyCode::End,
        Key::Named(NamedKey::PageUp) => KeyCode::PageUp,
        Key::Named(NamedKey::PageDown) => KeyCode::PageDown,
        Key::Named(NamedKey::ArrowUp) => KeyCode::ArrowUp,
        Key::Named(NamedKey::ArrowDown) => KeyCode::ArrowDown,
        Key::Named(NamedKey::ArrowLeft) => KeyCode::ArrowLeft,
        Key::Named(NamedKey::ArrowRight) => KeyCode::ArrowRight,
        _ => return None,
    })
}

fn logical_code(key: &Key) -> Option<KeyCode> {
    match key {
        Key::Character(text) => text.chars().next().and_then(character_code),
        Key::Named(named) => named_code(*named),
        _ => None,
    }
}

fn character_code(c: char) -> Option<KeyCode> {
    let lower = c.to_ascii_lowercase();
    Some(match lower {
        'a' => KeyCode::KeyA,
        'b' => KeyCode::KeyB,
        'c' => KeyCode::KeyC,
        'd' => KeyCode::KeyD,
        'e' => KeyCode::KeyE,
        'f' => KeyCode::KeyF,
        'g' => KeyCode::KeyG,
        'h' => KeyCode::KeyH,
        'i' => KeyCode::KeyI,
        'j' => KeyCode::KeyJ,
        'k' => KeyCode::KeyK,
        'l' => KeyCode::KeyL,
        'm' => KeyCode::KeyM,
        'n' => KeyCode::KeyN,
        'o' => KeyCode::KeyO,
        'p' => KeyCode::KeyP,
        'q' => KeyCode::KeyQ,
        'r' => KeyCode::KeyR,
        's' => KeyCode::KeyS,
        't' => KeyCode::KeyT,
        'u' => KeyCode::KeyU,
        'v' => KeyCode::KeyV,
        'w' => KeyCode::KeyW,
        'x' => KeyCode::KeyX,
        'y' => KeyCode::KeyY,
        'z' => KeyCode::KeyZ,
        '0' => KeyCode::Digit0,
        '1' => KeyCode::Digit1,
        '2' => KeyCode::Digit2,
        '3' => KeyCode::Digit3,
        '4' => KeyCode::Digit4,
        '5' => KeyCode::Digit5,
        '6' => KeyCode::Digit6,
        '7' => KeyCode::Digit7,
        '8' => KeyCode::Digit8,
        '9' => KeyCode::Digit9,
        ' ' => KeyCode::Space,
        '-' => KeyCode::Minus,
        '=' => KeyCode::Equal,
        '[' => KeyCode::BracketLeft,
        ']' => KeyCode::BracketRight,
        '\\' => KeyCode::Backslash,
        ';' => KeyCode::Semicolon,
        '\'' => KeyCode::Quote,
        ',' => KeyCode::Comma,
        '.' => KeyCode::Period,
        '/' => KeyCode::Slash,
        '`' => KeyCode::Backquote,
        _ => return None,
    })
}

fn named_code(named: NamedKey) -> Option<KeyCode> {
    Some(match named {
        NamedKey::Enter => KeyCode::Enter,
        NamedKey::Tab => KeyCode::Tab,
        NamedKey::Escape => KeyCode::Escape,
        NamedKey::Backspace => KeyCode::Backspace,
        NamedKey::Delete => KeyCode::Delete,
        NamedKey::Insert => KeyCode::Insert,
        NamedKey::Home => KeyCode::Home,
        NamedKey::End => KeyCode::End,
        NamedKey::PageUp => KeyCode::PageUp,
        NamedKey::PageDown => KeyCode::PageDown,
        NamedKey::ArrowUp => KeyCode::ArrowUp,
        NamedKey::ArrowDown => KeyCode::ArrowDown,
        NamedKey::ArrowLeft => KeyCode::ArrowLeft,
        NamedKey::ArrowRight => KeyCode::ArrowRight,
        NamedKey::Space => KeyCode::Space,
        NamedKey::F1 => KeyCode::F1,
        NamedKey::F2 => KeyCode::F2,
        NamedKey::F3 => KeyCode::F3,
        NamedKey::F4 => KeyCode::F4,
        NamedKey::F5 => KeyCode::F5,
        NamedKey::F6 => KeyCode::F6,
        NamedKey::F7 => KeyCode::F7,
        NamedKey::F8 => KeyCode::F8,
        NamedKey::F9 => KeyCode::F9,
        NamedKey::F10 => KeyCode::F10,
        NamedKey::F11 => KeyCode::F11,
        NamedKey::F12 => KeyCode::F12,
        _ => return None,
    })
}

fn action(event: &KeyEvent) -> KeyAction {
    match event.state {
        ElementState::Released => KeyAction::Release,
        ElementState::Pressed if event.repeat => KeyAction::Repeat,
        ElementState::Pressed => KeyAction::Press,
    }
}

/// The layout text for the event, without control characters: the encoder
/// derives Ctrl/Alt transformations itself and expects an empty string for
/// them.
fn text(event: &KeyEvent) -> String {
    match &event.text {
        Some(text) if !text.chars().any(char::is_control) => text.to_string(),
        _ => String::new(),
    }
}

pub fn ghostty_key(code: KeyCode) -> GhosttyKey {
    use KeyCode as K;
    match code {
        K::Backquote => GhosttyKey::Backquote,
        K::Backslash => GhosttyKey::Backslash,
        K::BracketLeft => GhosttyKey::BracketLeft,
        K::BracketRight => GhosttyKey::BracketRight,
        K::Comma => GhosttyKey::Comma,
        K::Digit0 => GhosttyKey::Digit0,
        K::Digit1 => GhosttyKey::Digit1,
        K::Digit2 => GhosttyKey::Digit2,
        K::Digit3 => GhosttyKey::Digit3,
        K::Digit4 => GhosttyKey::Digit4,
        K::Digit5 => GhosttyKey::Digit5,
        K::Digit6 => GhosttyKey::Digit6,
        K::Digit7 => GhosttyKey::Digit7,
        K::Digit8 => GhosttyKey::Digit8,
        K::Digit9 => GhosttyKey::Digit9,
        K::Equal => GhosttyKey::Equal,
        K::IntlBackslash => GhosttyKey::IntlBackslash,
        K::IntlRo => GhosttyKey::IntlRo,
        K::IntlYen => GhosttyKey::IntlYen,
        K::KeyA => GhosttyKey::A,
        K::KeyB => GhosttyKey::B,
        K::KeyC => GhosttyKey::C,
        K::KeyD => GhosttyKey::D,
        K::KeyE => GhosttyKey::E,
        K::KeyF => GhosttyKey::F,
        K::KeyG => GhosttyKey::G,
        K::KeyH => GhosttyKey::H,
        K::KeyI => GhosttyKey::I,
        K::KeyJ => GhosttyKey::J,
        K::KeyK => GhosttyKey::K,
        K::KeyL => GhosttyKey::L,
        K::KeyM => GhosttyKey::M,
        K::KeyN => GhosttyKey::N,
        K::KeyO => GhosttyKey::O,
        K::KeyP => GhosttyKey::P,
        K::KeyQ => GhosttyKey::Q,
        K::KeyR => GhosttyKey::R,
        K::KeyS => GhosttyKey::S,
        K::KeyT => GhosttyKey::T,
        K::KeyU => GhosttyKey::U,
        K::KeyV => GhosttyKey::V,
        K::KeyW => GhosttyKey::W,
        K::KeyX => GhosttyKey::X,
        K::KeyY => GhosttyKey::Y,
        K::KeyZ => GhosttyKey::Z,
        K::Minus => GhosttyKey::Minus,
        K::Period => GhosttyKey::Period,
        K::Quote => GhosttyKey::Quote,
        K::Semicolon => GhosttyKey::Semicolon,
        K::Slash => GhosttyKey::Slash,
        K::AltLeft => GhosttyKey::AltLeft,
        K::AltRight => GhosttyKey::AltRight,
        K::Backspace => GhosttyKey::Backspace,
        K::CapsLock => GhosttyKey::CapsLock,
        K::ContextMenu => GhosttyKey::ContextMenu,
        K::ControlLeft => GhosttyKey::ControlLeft,
        K::ControlRight => GhosttyKey::ControlRight,
        K::Enter => GhosttyKey::Enter,
        K::SuperLeft => GhosttyKey::MetaLeft,
        K::SuperRight => GhosttyKey::MetaRight,
        K::ShiftLeft => GhosttyKey::ShiftLeft,
        K::ShiftRight => GhosttyKey::ShiftRight,
        K::Space => GhosttyKey::Space,
        K::Tab => GhosttyKey::Tab,
        K::Convert => GhosttyKey::Convert,
        K::KanaMode => GhosttyKey::KanaMode,
        K::NonConvert => GhosttyKey::NonConvert,
        K::Delete => GhosttyKey::Delete,
        K::End => GhosttyKey::End,
        K::Help => GhosttyKey::Help,
        K::Home => GhosttyKey::Home,
        K::Insert => GhosttyKey::Insert,
        K::PageDown => GhosttyKey::PageDown,
        K::PageUp => GhosttyKey::PageUp,
        K::ArrowDown => GhosttyKey::ArrowDown,
        K::ArrowLeft => GhosttyKey::ArrowLeft,
        K::ArrowRight => GhosttyKey::ArrowRight,
        K::ArrowUp => GhosttyKey::ArrowUp,
        K::NumLock => GhosttyKey::NumLock,
        K::Numpad0 => GhosttyKey::Numpad0,
        K::Numpad1 => GhosttyKey::Numpad1,
        K::Numpad2 => GhosttyKey::Numpad2,
        K::Numpad3 => GhosttyKey::Numpad3,
        K::Numpad4 => GhosttyKey::Numpad4,
        K::Numpad5 => GhosttyKey::Numpad5,
        K::Numpad6 => GhosttyKey::Numpad6,
        K::Numpad7 => GhosttyKey::Numpad7,
        K::Numpad8 => GhosttyKey::Numpad8,
        K::Numpad9 => GhosttyKey::Numpad9,
        K::NumpadAdd => GhosttyKey::NumpadAdd,
        K::NumpadBackspace => GhosttyKey::NumpadBackspace,
        K::NumpadClear => GhosttyKey::NumpadClear,
        K::NumpadClearEntry => GhosttyKey::NumpadClearEntry,
        K::NumpadComma => GhosttyKey::NumpadComma,
        K::NumpadDecimal => GhosttyKey::NumpadDecimal,
        K::NumpadDivide => GhosttyKey::NumpadDivide,
        K::NumpadEnter => GhosttyKey::NumpadEnter,
        K::NumpadEqual => GhosttyKey::NumpadEqual,
        K::NumpadMemoryAdd => GhosttyKey::NumpadMemoryAdd,
        K::NumpadMemoryClear => GhosttyKey::NumpadMemoryClear,
        K::NumpadMemoryRecall => GhosttyKey::NumpadMemoryRecall,
        K::NumpadMemoryStore => GhosttyKey::NumpadMemoryStore,
        K::NumpadMemorySubtract => GhosttyKey::NumpadMemorySubtract,
        K::NumpadMultiply | K::NumpadStar => GhosttyKey::NumpadMultiply,
        K::NumpadParenLeft => GhosttyKey::NumpadParenLeft,
        K::NumpadParenRight => GhosttyKey::NumpadParenRight,
        K::NumpadSubtract => GhosttyKey::NumpadSubtract,
        K::Escape => GhosttyKey::Escape,
        K::F1 => GhosttyKey::F1,
        K::F2 => GhosttyKey::F2,
        K::F3 => GhosttyKey::F3,
        K::F4 => GhosttyKey::F4,
        K::F5 => GhosttyKey::F5,
        K::F6 => GhosttyKey::F6,
        K::F7 => GhosttyKey::F7,
        K::F8 => GhosttyKey::F8,
        K::F9 => GhosttyKey::F9,
        K::F10 => GhosttyKey::F10,
        K::F11 => GhosttyKey::F11,
        K::F12 => GhosttyKey::F12,
        K::F13 => GhosttyKey::F13,
        K::F14 => GhosttyKey::F14,
        K::F15 => GhosttyKey::F15,
        K::F16 => GhosttyKey::F16,
        K::F17 => GhosttyKey::F17,
        K::F18 => GhosttyKey::F18,
        K::F19 => GhosttyKey::F19,
        K::F20 => GhosttyKey::F20,
        K::F21 => GhosttyKey::F21,
        K::F22 => GhosttyKey::F22,
        K::F23 => GhosttyKey::F23,
        K::F24 => GhosttyKey::F24,
        K::F25 => GhosttyKey::F25,
        K::Fn => GhosttyKey::Fn,
        K::FnLock => GhosttyKey::FnLock,
        K::PrintScreen => GhosttyKey::PrintScreen,
        K::ScrollLock => GhosttyKey::ScrollLock,
        K::Pause => GhosttyKey::Pause,
        K::BrowserBack => GhosttyKey::BrowserBack,
        K::BrowserFavorites => GhosttyKey::BrowserFavorites,
        K::BrowserForward => GhosttyKey::BrowserForward,
        K::BrowserHome => GhosttyKey::BrowserHome,
        K::BrowserRefresh => GhosttyKey::BrowserRefresh,
        K::BrowserSearch => GhosttyKey::BrowserSearch,
        K::BrowserStop => GhosttyKey::BrowserStop,
        K::Eject => GhosttyKey::Eject,
        K::LaunchApp1 => GhosttyKey::LaunchApp1,
        K::LaunchApp2 => GhosttyKey::LaunchApp2,
        K::LaunchMail => GhosttyKey::LaunchMail,
        K::MediaPlayPause => GhosttyKey::MediaPlayPause,
        K::MediaSelect => GhosttyKey::MediaSelect,
        K::MediaStop => GhosttyKey::MediaStop,
        K::MediaTrackNext => GhosttyKey::MediaTrackNext,
        K::MediaTrackPrevious => GhosttyKey::MediaTrackPrevious,
        K::Power => GhosttyKey::Power,
        K::Sleep => GhosttyKey::Sleep,
        K::AudioVolumeDown => GhosttyKey::AudioVolumeDown,
        K::AudioVolumeMute => GhosttyKey::AudioVolumeMute,
        K::AudioVolumeUp => GhosttyKey::AudioVolumeUp,
        K::WakeUp => GhosttyKey::WakeUp,
        K::Copy => GhosttyKey::Copy,
        K::Cut => GhosttyKey::Cut,
        K::Paste => GhosttyKey::Paste,
        _ => GhosttyKey::Unidentified,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shift_is_consumed_when_it_changes_the_typed_character() {
        assert_eq!(
            consumed_mods(GHOSTTY_MODS_SHIFT, ",", Some('.')),
            GHOSTTY_MODS_SHIFT
        );
        assert_eq!(
            consumed_mods(GHOSTTY_MODS_SHIFT, "А", Some('а')),
            GHOSTTY_MODS_SHIFT
        );
        assert_eq!(
            consumed_mods(GHOSTTY_MODS_SHIFT, "A", Some('a')),
            GHOSTTY_MODS_SHIFT
        );
        assert_eq!(
            consumed_mods(GHOSTTY_MODS_SHIFT, "!", Some('1')),
            GHOSTTY_MODS_SHIFT
        );
        assert_eq!(
            consumed_mods(GHOSTTY_MODS_SHIFT, ":", Some(';')),
            GHOSTTY_MODS_SHIFT
        );
    }

    #[test]
    fn shift_stays_unconsumed_without_text_or_a_changed_character() {
        assert_eq!(consumed_mods(GHOSTTY_MODS_SHIFT, "", None), 0);
        assert_eq!(consumed_mods(GHOSTTY_MODS_SHIFT, "a", Some('a')), 0);
        assert_eq!(consumed_mods(GHOSTTY_MODS_CTRL, "d", Some('d')), 0);
        assert_eq!(consumed_mods(0, "a", Some('a')), 0);
    }

    #[test]
    fn ctrl_shift_consumes_only_shift() {
        assert_eq!(
            consumed_mods(GHOSTTY_MODS_CTRL | GHOSTTY_MODS_SHIFT, "D", Some('d')),
            GHOSTTY_MODS_SHIFT
        );
    }

    #[test]
    fn numpad_enter_reports_enter() {
        let code = numpad_code(KeyCode::NumpadEnter, &Key::Named(NamedKey::Enter));
        assert_eq!(code, Some(KeyCode::Enter));
        assert_eq!(ghostty_key(code.unwrap()), GhosttyKey::Enter);
    }

    #[test]
    fn numpad_navigation_and_plain_enter_keep_their_codes() {
        assert_eq!(
            numpad_code(KeyCode::Numpad5, &Key::Named(NamedKey::ArrowUp)),
            Some(KeyCode::ArrowUp)
        );
        assert_eq!(
            numpad_code(KeyCode::Numpad0, &Key::Character("0".into())),
            None
        );
        assert_eq!(
            numpad_code(KeyCode::Enter, &Key::Named(NamedKey::Enter)),
            None
        );
    }
}
