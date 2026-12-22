//! VM-only scenarios: these tests write the system clipboard, so they are
//! compiled only with `--features vm-tests` and run on a dedicated Windows VM.
//!
//! Run: cargo test -p tking-app --features vm-tests --test vm

#![cfg(all(windows, feature = "vm-tests"))]

use std::sync::{Mutex, MutexGuard};

static CLIPBOARD: Mutex<()> = Mutex::new(());

fn lock() -> MutexGuard<'static, ()> {
    CLIPBOARD
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

#[test]
fn clipboard_round_trips_unicode_text() {
    let _guard = lock();
    let text = "tking clipboard тест";
    tking_app::clipboard::write_text(text);
    assert_eq!(tking_app::clipboard::read_text().as_deref(), Some(text));
}

#[test]
fn reads_text_written_by_another_process() {
    let _guard = lock();
    let text = "tking cross-process тест";
    let status = std::process::Command::new("powershell")
        .args([
            "-NoProfile",
            "-Command",
            &format!("Set-Clipboard -Value '{text}'"),
        ])
        .status()
        .expect("run powershell");
    assert!(status.success());

    assert_eq!(tking_app::clipboard::read_text().as_deref(), Some(text));
}

const HOLD_SCRIPT: &str = r#"
Add-Type @"
using System;
using System.Runtime.InteropServices;
public static class ClipboardHold {
    [DllImport("user32.dll")] public static extern bool OpenClipboard(IntPtr owner);
    [DllImport("user32.dll")] public static extern bool CloseClipboard();
}
"@
if (-not [ClipboardHold]::OpenClipboard([IntPtr]::Zero)) { exit 1 }
[IO.File]::WriteAllText($args[0], 'open')
Start-Sleep -Milliseconds 150
[ClipboardHold]::CloseClipboard() | Out-Null
"#;

#[test]
fn reads_text_while_another_process_holds_the_clipboard_open() {
    let _guard = lock();
    let text = "tking busy clipboard тест";
    assert!(tking_app::clipboard::write_text(text));

    let dir = std::env::temp_dir().join(format!("tking-clipboard-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("create temp dir");
    let script = dir.join("hold.ps1");
    let marker = dir.join("open");
    std::fs::write(&script, HOLD_SCRIPT).expect("write helper");

    let mut helper = std::process::Command::new("powershell")
        .args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-File"])
        .arg(&script)
        .arg(&marker)
        .spawn()
        .expect("run powershell");

    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
    while !marker.exists() && std::time::Instant::now() < deadline {
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert!(marker.exists(), "helper never opened the clipboard");

    assert_eq!(tking_app::clipboard::read_text().as_deref(), Some(text));

    let status = helper.wait().expect("wait helper");
    assert!(status.success(), "helper failed: {status}");
    let _ = std::fs::remove_dir_all(&dir);
}
