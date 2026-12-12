#![cfg(windows)]

use std::io::{Read, Write};
use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant};

use tking_core::pty::{CommandSpec, Pty, PtySize, PtySystem};
use tking_pty::WinPtySystem;

const SIZE: PtySize = PtySize { cols: 80, rows: 24 };

fn spawn(program: &str, args: &[&str]) -> Box<dyn Pty> {
    WinPtySystem
        .spawn(
            &CommandSpec {
                program: program.to_string(),
                args: args.iter().map(|arg| arg.to_string()).collect(),
                ..Default::default()
            },
            SIZE,
        )
        .expect("spawn pty")
}

fn reader_thread(pty: &dyn Pty) -> Receiver<Vec<u8>> {
    let mut reader = pty.try_clone_reader().expect("clone reader");
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let mut buffer = [0u8; 4096];
        loop {
            match reader.read(&mut buffer) {
                Ok(0) | Err(_) => break,
                Ok(n) => {
                    if tx.send(buffer[..n].to_vec()).is_err() {
                        break;
                    }
                }
            }
        }
    });
    rx
}

fn collect_until(rx: &Receiver<Vec<u8>>, needle: &str, timeout: Duration) -> String {
    let deadline = Instant::now() + timeout;
    let mut text = String::new();
    while let Some(left) = deadline.checked_duration_since(Instant::now()) {
        match rx.recv_timeout(left) {
            Ok(chunk) => {
                text.push_str(&String::from_utf8_lossy(&chunk));
                if text.contains(needle) {
                    break;
                }
            }
            Err(_) => break,
        }
    }
    text
}

fn wait_for_exit(pty: &mut dyn Pty, timeout: Duration) -> Option<i32> {
    let deadline = Instant::now() + timeout;
    while Instant::now() < deadline {
        if let Some(code) = pty.try_wait().expect("try_wait") {
            return Some(code);
        }
        std::thread::sleep(Duration::from_millis(25));
    }
    None
}

#[test]
fn echo_writes_output_and_exits_cleanly() {
    let mut pty = spawn("cmd", &["/c", "echo", "hi"]);
    let rx = reader_thread(&*pty);
    let text = collect_until(&rx, "hi", Duration::from_secs(10));
    assert!(text.contains("hi"), "output: {text:?}");
    assert_eq!(wait_for_exit(&mut *pty, Duration::from_secs(10)), Some(0));
}

#[test]
fn resize_is_accepted_and_output_continues() {
    let mut pty = spawn("cmd", &[]);
    let rx = reader_thread(&*pty);
    pty.resize(PtySize {
        cols: 100,
        rows: 30,
    })
    .expect("resize");
    let mut writer = pty.take_writer().expect("writer");
    writer.write_all(b"echo resized\r").expect("write");
    writer.flush().expect("flush");
    let text = collect_until(&rx, "resized", Duration::from_secs(10));
    assert!(text.contains("resized"), "output: {text:?}");
    pty.kill().expect("kill");
}

#[test]
fn kill_terminates_the_child() {
    let mut pty = spawn("cmd", &["/c", "ping", "-t", "127.0.0.1"]);
    std::thread::sleep(Duration::from_millis(500));
    assert_eq!(pty.try_wait().expect("try_wait"), None);
    pty.kill().expect("kill");
    let code = wait_for_exit(&mut *pty, Duration::from_secs(10)).expect("child exits");
    assert_ne!(code, 0);
}

#[test]
fn taking_the_writer_twice_fails() {
    let mut pty = spawn("cmd", &["/c", "echo", "hi"]);
    let _writer = pty.take_writer().expect("first writer");
    assert!(pty.take_writer().is_err());
}

#[test]
fn invalid_size_is_rejected() {
    let err = match WinPtySystem.spawn(
        &CommandSpec {
            program: "cmd".to_string(),
            ..Default::default()
        },
        PtySize { cols: 0, rows: 24 },
    ) {
        Ok(_) => panic!("zero columns must fail"),
        Err(err) => err,
    };
    assert_eq!(err.kind(), std::io::ErrorKind::InvalidInput);
}
