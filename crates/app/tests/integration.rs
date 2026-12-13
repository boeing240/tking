#![cfg(windows)]

use std::io::Read;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use tking_app::shell;
use tking_core::pty::{CommandSpec, PtySize, PtySystem};
use tking_core::{PromptMarkKind, Session};
use tking_pty::WinPtySystem;

/// A path the shell can be started in, compared the way PowerShell prints
/// it: without a trailing separator and case-insensitively.
fn comparable(path: &str) -> String {
    path.trim_end_matches(['\\', '/']).to_ascii_lowercase()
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

    let deadline = Instant::now() + Duration::from_secs(20);
    let mut prompts = 0;
    while Instant::now() < deadline && prompts < 2 {
        let left = deadline.saturating_duration_since(Instant::now());
        match rx.recv_timeout(left) {
            Ok(chunk) => {
                raw.extend_from_slice(&chunk);
                session.feed(&chunk);
            }
            Err(_) => break,
        }
        prompts = session
            .text()
            .expect("grid text")
            .iter()
            .filter(|line| line.trim_start().starts_with("PS "))
            .count();
    }

    let marks = session.prompt_marks();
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
