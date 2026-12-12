#![cfg(windows)]

#[test]
fn clipboard_round_trips_unicode_text() {
    let text = "tking clipboard тест";
    tking_app::clipboard::write_text(text);
    assert_eq!(tking_app::clipboard::read_text().as_deref(), Some(text));
}

#[test]
fn reads_text_written_by_another_process() {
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
