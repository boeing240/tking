#![cfg(windows)]

use std::io::Read;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use tking_core::Session;
use tking_core::pty::{CommandSpec, PtySize, PtySystem};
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
