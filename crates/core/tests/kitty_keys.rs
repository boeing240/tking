//! Ctrl+D and Enter encoding in legacy and Kitty keyboard modes.
//!
//! The Kitty protocol identifies modified keys by their unshifted codepoint;
//! without it Ctrl+D encodes to nothing at all. Plain Enter stays `\r` in every
//! mode: opencode enables the protocol (`\x1b[>5u`) and submits on `\r`, while
//! a separate `kpenter` code would insert a newline instead.

use std::io::Write;
use std::sync::{Arc, Mutex};

use tking_core::{KeyInput, Session};
use tking_vt_sys::{GHOSTTY_MODS_CTRL, GhosttyKey, KeyAction};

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
            text: String::new(),
            unshifted: Some('d'),
        },
    )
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
