#![cfg(windows)]

use std::io::Read;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use tking_app::shell;
use tking_core::pty::{CommandSpec, PtySize, PtySystem};
use tking_core::{PromptMarkKind, Session};
use tking_pty::WinPtySystem;

/// A path in the form PowerShell and Rust both agree on: absolute, without a
/// verbatim prefix or a trailing separator, and case-insensitive. The runner
/// hands out the 8.3 form of the temp directory, the shell reports the long
/// one.
fn comparable(path: &str) -> String {
    let resolved = std::fs::canonicalize(path).unwrap_or_else(|_| path.into());
    let text = resolved.to_string_lossy();
    text.trim_start_matches(r"\\?\")
        .trim_end_matches(['\\', '/'])
        .to_ascii_lowercase()
}

#[test]
fn powershell_integration_marks_prompt_rows_and_exit_codes() {
    let dir = std::env::temp_dir();
    let mut command = CommandSpec {
        program: "powershell.exe".to_string(),
        args: vec!["-NoProfile".to_string()],
        cwd: Some(dir.clone()),
        ..Default::default()
    };
    assert!(shell::inject(&mut command));

    let mut pty = WinPtySystem
        .spawn(&command, PtySize { cols: 80, rows: 24 })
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

    let deadline = Instant::now() + Duration::from_secs(20);
    let mut prompt_seen = false;
    let mut dir_seen = false;
    let mut raw = Vec::new();
    while Instant::now() < deadline && !(prompt_seen && dir_seen) {
        let left = deadline.saturating_duration_since(Instant::now());
        match rx.recv_timeout(left) {
            Ok(chunk) => {
                raw.extend_from_slice(&chunk);
                session.feed(&chunk);
            }
            Err(_) => break,
        }
        prompt_seen = session
            .text()
            .expect("grid text")
            .iter()
            .any(|line| line.trim_start().starts_with("PS "));
        dir_seen = session.working_dir().is_some();
    }
    assert!(
        prompt_seen,
        "the integration did not run: {:?}",
        session.text().expect("grid")
    );
    assert_eq!(
        session.working_dir().as_deref().map(comparable),
        Some(comparable(&dir.to_string_lossy())),
        "OSC 9;9 reports the shell's directory"
    );
    session.write(b"cmd /c exit 7\r").expect("write input");

    // The exit code and the second prompt arrive in either order — the marks
    // go out after the prompt text when PSReadLine is loaded and before it
    // otherwise — so wait until both marks are there and the first one has a
    // status.
    let deadline = Instant::now() + Duration::from_secs(20);
    let mut marks = session.prompt_marks();
    while Instant::now() < deadline {
        if marks.len() >= 2 && marks[0].kind != PromptMarkKind::Prompt {
            break;
        }
        let left = deadline.saturating_duration_since(Instant::now());
        match rx.recv_timeout(left) {
            Ok(chunk) => {
                raw.extend_from_slice(&chunk);
                session.feed(&chunk);
            }
            Err(_) => break,
        }
        marks = session.prompt_marks();
    }

    let lines = session.text().expect("grid text");
    let escaped = String::from_utf8_lossy(&raw)
        .replace('\x1b', "<E>")
        .replace('\x07', "<B>")
        .replace('\r', "<CR>")
        .replace('\n', "<LF>\n");
    assert_eq!(
        marks.len(),
        2,
        "marks {marks:?}\ngrid: {lines:#?}\nraw:\n{escaped}"
    );
    assert_eq!(marks[0].row, 0);
    assert_eq!(
        marks[0].kind,
        PromptMarkKind::Failed,
        "the first command failed"
    );
    assert_eq!(marks[1].kind, PromptMarkKind::Prompt);
}
