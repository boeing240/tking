//! EXT-06: the shell keeps processing output behind an agent pane.

use std::fs;
use std::io::{self, Write};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use winit::dpi::PhysicalSize;

use super::{Child, READY_ECHO_SCRIPT, TestWindow, pane_has_line, pane_screen, type_text};
use crate::app::{PaneEvent, UserEvent};

const SCRIPT: &str = r#"
$ErrorActionPreference = 'Stop'
$release = Join-Path $PSScriptRoot 'release'
Write-Output 'shell ready'
Write-Output "pid:$PID"
$deadline = [DateTime]::UtcNow.AddSeconds(25)
while (-not (Test-Path -LiteralPath $release)) {
    if ([DateTime]::UtcNow -ge $deadline) { throw 'release timed out' }
    Start-Sleep -Milliseconds 20
}
Write-Output 'background shell marker'
$line = [Console]::ReadLine()
if ($null -ne $line) { Write-Output "got:$line pid:$PID" }
"#;

#[test]
fn ext_06_local_shell_output_survives_agent_mode_without_leaking_into_it() {
    let mut child = Child::start("tking-ext06", SCRIPT);
    let pane = child.state.workspace.focused_pane();
    let mut pid = None;
    child.wait_for("shell PID", |state| {
        pid = pane_screen(state, pane)
            .iter()
            .find_map(|line| line.trim_end().strip_prefix("pid:").map(str::to_owned));
        pid.is_some()
    });
    let pid = pid.unwrap();

    child.state.enter_agent_mode(pane);
    assert!(child.state.agent_panes.contains_key(&pane));
    let before = child.state.surfaces[&pane].session.size().unwrap();
    let size = PhysicalSize::new(700, 340);
    child.state.window = Arc::new(TestWindow::new(size));
    child.state.resized(size);
    let surface = &child.state.surfaces[&pane];
    let after = surface.session.size().unwrap();
    assert_ne!(before, after);
    assert_eq!(surface.pty_session().size().unwrap(), after);
    child.state.agent_frame(pane, "agent frame");
    fs::write(child.dir.path().join("release"), b"").unwrap();

    let marker = b"background shell marker";
    let deadline = Instant::now() + Duration::from_secs(10);
    let mut output = Vec::new();
    loop {
        let event = child
            .rx
            .recv_timeout(deadline.saturating_duration_since(Instant::now()))
            .expect("shell output while agent is active");
        if let UserEvent::Pane(target, PaneEvent::Output(bytes)) = &event {
            assert_eq!(target.pane, pane);
            output.extend_from_slice(bytes);
        }
        child.state.user_event(event);
        if output.windows(marker.len()).any(|bytes| bytes == marker) {
            break;
        }
    }

    assert!(pane_has_line(&mut child.state, pane, "agent frame"));
    assert!(!pane_has_line(
        &mut child.state,
        pane,
        "background shell marker"
    ));
    child.state.leave_agent_mode(pane);
    let marker_restored = pane_has_line(&mut child.state, pane, "background shell marker");
    assert!(!pane_has_line(&mut child.state, pane, "agent frame"));

    type_text(&mut child.state, "ok\r");
    let response = format!("got:ok pid:{pid}");
    child.wait_for("original shell input after agent mode", |state| {
        pane_has_line(state, pane, &response)
    });
    child.finish();
    assert!(marker_restored, "background shell output was lost");
}

#[test]
fn ext_06_local_only_shell_queries_reach_its_pty_writer_during_agent_mode() {
    struct Sink(Arc<Mutex<Vec<u8>>>);

    impl Write for Sink {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(buf);
            Ok(buf.len())
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    let mut child = Child::start("tking-ext06-replies", READY_ECHO_SCRIPT);
    let pane = child.state.workspace.focused_pane();
    child.wait_for("shell ready", |state| pane_has_line(state, pane, "ready"));
    let replies = Arc::new(Mutex::new(Vec::new()));
    child
        .state
        .surfaces
        .get_mut(&pane)
        .unwrap()
        .session
        .attach_writer(Box::new(Sink(Arc::clone(&replies))))
        .unwrap();
    child.state.enter_agent_mode(pane);

    let target = child.state.pane_target(pane);
    child.state.agent_frame(pane, "\x1b[?25$p");
    assert!(replies.lock().unwrap().is_empty());
    child.state.user_event(UserEvent::Pane(
        target,
        PaneEvent::Output(b"\x1b[?7$p".to_vec()),
    ));
    assert!(replies.lock().unwrap().starts_with(b"\x1b[?7;"));
    child.finish();
}
