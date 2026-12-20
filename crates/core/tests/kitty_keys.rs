//! Ctrl+D and Enter encoding in legacy and Kitty keyboard modes.
//!
//! The Kitty protocol identifies modified keys by their unshifted codepoint;
//! without it Ctrl+D encodes to nothing at all. Plain Enter stays `\r` in every
//! mode: opencode enables the protocol (`\x1b[>5u`) and submits on `\r`, while
//! a separate `kpenter` code would insert a newline instead.

use std::io::Write;
use std::sync::{Arc, Mutex};

use tking_core::{KeyInput, Session};
use tking_vt_sys::{GHOSTTY_MODS_CTRL, GHOSTTY_MODS_SHIFT, GhosttyKey, KeyAction};

#[derive(Clone, Default)]
struct Sink(Arc<Mutex<Vec<u8>>>);

impl Write for Sink {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(bytes);
        Ok(bytes.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// Encode one key event after feeding `mode_sequence` (the mode-setting
/// sequence a program such as a TUI editor would send) to the terminal.
fn encode(mode_sequence: &[u8], input: KeyInput) -> Vec<u8> {
    let sink = Sink::default();
    let mut session = Session::new(80, 24).expect("session");
    session
        .attach_writer(Box::new(sink.clone()))
        .expect("writer");
    session.feed(mode_sequence);
    session.key(&input).expect("encode key");
    sink.0.lock().unwrap().clone()
}

fn enter() -> KeyInput {
    KeyInput {
        key: GhosttyKey::Enter,
        mods: 0,
        action: KeyAction::Press,
        consumed_mods: 0,
        text: String::new(),
        unshifted: None,
    }
}

/// Encode Ctrl+D after feeding `enable` (the mode-setting sequence) to the
/// terminal, as a program such as a TUI editor would.
fn ctrl_d(mode_sequence: &[u8]) -> Vec<u8> {
    encode(
        mode_sequence,
        KeyInput {
            key: GhosttyKey::D,
            mods: GHOSTTY_MODS_CTRL,
            action: KeyAction::Press,
            consumed_mods: 0,
            text: String::new(),
            unshifted: Some('d'),
        },
    )
}

fn shifted(key: GhosttyKey, text: &str, unshifted: char) -> KeyInput {
    KeyInput {
        key,
        mods: GHOSTTY_MODS_SHIFT,
        action: KeyAction::Press,
        consumed_mods: GHOSTTY_MODS_SHIFT,
        text: text.to_owned(),
        unshifted: Some(unshifted),
    }
}

#[test]
fn enter_stays_carriage_return_in_every_mode() {
    for mode_sequence in [&b""[..], &b"\x1b[>1u"[..], &b"\x1b[>5u"[..]] {
        assert_eq!(
            encode(mode_sequence, enter()),
            b"\r",
            "mode {mode_sequence:?}"
        );
    }
}

#[test]
fn ctrl_d_is_eot_in_legacy_mode() {
    assert_eq!(ctrl_d(b""), b"\x04");
}

#[test]
fn ctrl_d_reports_its_codepoint_under_the_kitty_protocol() {
    for mode_sequence in [&b"\x1b[>1u"[..], &b"\x1b[>31u"[..]] {
        assert_eq!(
            ctrl_d(mode_sequence),
            b"\x1b[100;5u",
            "mode {mode_sequence:?}"
        );
    }
}

#[test]
fn shifted_printable_text_is_typed_as_text() {
    let cases = [
        // Russian layout: physical Slash is `.` unshifted and `,` with Shift;
        // physical F is `а`/`А`, physical A is `ф`/`Ф`.
        (GhosttyKey::Slash, ",", '.', ","),
        (GhosttyKey::F, "А", 'а', "А"),
        (GhosttyKey::A, "Ф", 'ф', "Ф"),
        // English layout: Shift+; is `:`, Shift+1 is `!`, Shift+A is `A`.
        (GhosttyKey::A, "A", 'a', "A"),
        (GhosttyKey::Digit1, "!", '1', "!"),
    ];
    for mode_sequence in [
        &b""[..],
        &b"\x1b[>1u"[..],
        &b"\x1b[>5u"[..],
        &b"\x1b[>7u"[..],
    ] {
        for (key, text, unshifted, expected) in cases {
            assert_eq!(
                encode(mode_sequence, shifted(key, text, unshifted)),
                expected.as_bytes(),
                "mode {mode_sequence:?} key {key:?} text {text:?}"
            );
        }
    }
}

#[test]
fn report_all_still_reports_shifted_keys_as_sequences() {
    let cases = [
        (GhosttyKey::Slash, ",", '.', "\x1b[46:44:47;2;44u"),
        (GhosttyKey::F, "А", 'а', "\x1b[1072:1040:102;2;1040u"),
        (GhosttyKey::A, "Ф", 'ф', "\x1b[1092:1060:97;2;1060u"),
        (GhosttyKey::A, "A", 'a', "\x1b[97:65;2;65u"),
        (GhosttyKey::Digit1, "!", '1', "\x1b[49:33;2;33u"),
    ];
    for (key, text, unshifted, expected) in cases {
        assert_eq!(
            encode(b"\x1b[>31u", shifted(key, text, unshifted)),
            expected.as_bytes(),
            "key {key:?} text {text:?}"
        );
    }
}

#[test]
fn modifiers_keep_their_meaning() {
    // Shift+Enter has no text, so Shift is not consumed.
    let shift_enter = KeyInput {
        key: GhosttyKey::Enter,
        mods: GHOSTTY_MODS_SHIFT,
        action: KeyAction::Press,
        consumed_mods: 0,
        text: String::new(),
        unshifted: None,
    };
    assert_eq!(encode(b"", shift_enter.clone()), b"\x1b[27;2;13~");
    assert_eq!(encode(b"\x1b[>7u", shift_enter.clone()), b"\x1b[13;2u");
    assert_eq!(encode(b"\x1b[>31u", shift_enter), b"\x1b[13;2u");

    // Ctrl+Shift+D keeps both modifiers even though Shift was consumed for "D".
    let ctrl_shift_d = KeyInput {
        key: GhosttyKey::D,
        mods: GHOSTTY_MODS_CTRL | GHOSTTY_MODS_SHIFT,
        action: KeyAction::Press,
        consumed_mods: GHOSTTY_MODS_SHIFT,
        text: "D".to_owned(),
        unshifted: Some('d'),
    };
    assert_eq!(encode(b"", ctrl_shift_d.clone()), b"\x1b[100;6u");
    assert_eq!(encode(b"\x1b[>7u", ctrl_shift_d), b"\x1b[100:68;6u");

    // AltGr types a character with no Ctrl/Alt in mods on layouts that have it.
    let altgr_a = KeyInput {
        key: GhosttyKey::A,
        mods: 0,
        action: KeyAction::Press,
        consumed_mods: 0,
        text: "ą".to_owned(),
        unshifted: Some('a'),
    };
    assert_eq!(encode(b"", altgr_a.clone()), "ą".as_bytes());
    assert_eq!(encode(b"\x1b[>7u", altgr_a), "ą".as_bytes());
}
