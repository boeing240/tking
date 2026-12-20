#![cfg(windows)]

use std::io::Read;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use tking_core::pty::{CommandSpec, PtySize, PtySystem};
use tking_core::{GhosttyKey, KeyAction, KeyInput, Session};
use tking_pty::WinPtySystem;

#[test]
fn shell_input_and_output_round_trip_through_the_session() {
    let mut pty = WinPtySystem
        .spawn(
            &CommandSpec {
                program: "cmd".to_string(),
                ..Default::default()
            },
            PtySize { cols: 80, rows: 24 },
        )
        .expect("spawn");
    let mut session = Session::new(80, 24).expect("session");
    session
        .attach_writer(pty.take_writer().expect("writer"))
        .expect("attach writer");

    let mut reader = pty.try_clone_reader().expect("reader");
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let mut buffer = [0u8; 4096];
        while let Ok(n) = reader.read(&mut buffer) {
            if n == 0 || tx.send(buffer[..n].to_vec()).is_err() {
                break;
            }
        }
    });

    session.write(b"echo tking-e2e\r").expect("write input");

    let deadline = Instant::now() + Duration::from_secs(10);
    let mut found = false;
    while Instant::now() < deadline {
        let left = deadline.saturating_duration_since(Instant::now());
        match rx.recv_timeout(left) {
            Ok(chunk) => session.feed(&chunk),
            Err(_) => break,
        }
        found = session
            .text()
            .expect("grid text")
            .iter()
            .any(|line| line.trim_end() == "tking-e2e");
        if found {
            break;
        }
    }

    let lines = session.text().expect("grid text");
    assert!(found, "grid: {lines:?}");
}

const LETTERS: [GhosttyKey; 26] = [
    GhosttyKey::A,
    GhosttyKey::B,
    GhosttyKey::C,
    GhosttyKey::D,
    GhosttyKey::E,
    GhosttyKey::F,
    GhosttyKey::G,
    GhosttyKey::H,
    GhosttyKey::I,
    GhosttyKey::J,
    GhosttyKey::K,
    GhosttyKey::L,
    GhosttyKey::M,
    GhosttyKey::N,
    GhosttyKey::O,
    GhosttyKey::P,
    GhosttyKey::Q,
    GhosttyKey::R,
    GhosttyKey::S,
    GhosttyKey::T,
    GhosttyKey::U,
    GhosttyKey::V,
    GhosttyKey::W,
    GhosttyKey::X,
    GhosttyKey::Y,
    GhosttyKey::Z,
];

fn key_for(c: char) -> GhosttyKey {
    match c {
        'a'..='z' => LETTERS[(c as u8 - b'a') as usize],
        ' ' => GhosttyKey::Space,
        '-' => GhosttyKey::Minus,
        _ => GhosttyKey::Unidentified,
    }
}

fn press(key: GhosttyKey, text: &str) -> KeyInput {
    KeyInput {
        key,
        mods: 0,
        action: KeyAction::Press,
        consumed_mods: 0,
        text: text.to_owned(),
        unshifted: None,
    }
}

#[test]
fn pasted_cyrillic_reaches_the_shell() {
    let mut pty = WinPtySystem
        .spawn(
            &CommandSpec {
                program: "cmd".to_string(),
                ..Default::default()
            },
            PtySize { cols: 80, rows: 24 },
        )
        .expect("spawn");
    let mut session = Session::new(80, 24).expect("session");
    session
        .attach_writer(pty.take_writer().expect("writer"))
        .expect("attach writer");

    let mut reader = pty.try_clone_reader().expect("reader");
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let mut buffer = [0u8; 4096];
        while let Ok(n) = reader.read(&mut buffer) {
            if n == 0 || tx.send(buffer[..n].to_vec()).is_err() {
                break;
            }
        }
    });

    session.paste("echo привет", false).expect("paste");
    session.write(b"\r").expect("enter");

    let deadline = Instant::now() + Duration::from_secs(10);
    let mut found = false;
    while Instant::now() < deadline {
        let left = deadline.saturating_duration_since(Instant::now());
        match rx.recv_timeout(left) {
            Ok(chunk) => session.feed(&chunk),
            Err(_) => break,
        }
        found = session
            .text()
            .expect("grid text")
            .iter()
            .any(|line| line.contains("привет"));
        if found {
            break;
        }
    }

    let lines = session.text().expect("grid text");
    assert!(found, "grid: {lines:?}");
}

#[test]
fn encoded_keys_reach_the_shell() {
    let mut pty = WinPtySystem
        .spawn(
            &CommandSpec {
                program: "cmd".to_string(),
                ..Default::default()
            },
            PtySize { cols: 80, rows: 24 },
        )
        .expect("spawn");
    let mut session = Session::new(80, 24).expect("session");
    session
        .attach_writer(pty.take_writer().expect("writer"))
        .expect("attach writer");

    let mut reader = pty.try_clone_reader().expect("reader");
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let mut buffer = [0u8; 4096];
        while let Ok(n) = reader.read(&mut buffer) {
            if n == 0 || tx.send(buffer[..n].to_vec()).is_err() {
                break;
            }
        }
    });

    for c in "echo tking-keys".chars() {
        session
            .key(&press(key_for(c), &c.to_string()))
            .expect("encode key");
    }
    session.key(&press(GhosttyKey::Enter, "")).expect("enter");

    let deadline = Instant::now() + Duration::from_secs(10);
    let mut found = false;
    while Instant::now() < deadline {
        let left = deadline.saturating_duration_since(Instant::now());
        match rx.recv_timeout(left) {
            Ok(chunk) => session.feed(&chunk),
            Err(_) => break,
        }
        found = session
            .text()
            .expect("grid text")
            .iter()
            .any(|line| line.trim_end() == "tking-keys");
        if found {
            break;
        }
    }

    let lines = session.text().expect("grid text");
    assert!(found, "grid: {lines:?}");
}
