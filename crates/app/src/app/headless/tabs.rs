//! Local lifecycle scenarios (`docs/plans/integration-regression.md`):
//! closing tabs and panes with live processes.

use std::fs;
use std::path::Path;

use windows::Win32::Foundation::{CloseHandle, STILL_ACTIVE};
use windows::Win32::System::Threading::{
    GetExitCodeProcess, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
};

use super::{Child, pane_has_line, type_text};

/// Records its process id next to the observation file, prints `ready`,
/// then echoes every input line back with a `got:` prefix.
const TAB_SCRIPT: &str = "\
$ErrorActionPreference = 'Stop'
$dir = Split-Path -Parent $args[0]
[IO.File]::WriteAllText((Join-Path $dir \"pid-$PID\"), \"$PID\", [System.Text.UTF8Encoding]::new($false))
Write-Output 'ready'
while ($true) {
    $line = [Console]::ReadLine()
    if ($null -eq $line) { break }
    Write-Output \"got:$line\"
}
";

/// The process ids the controlled children of a fixture reported.
fn pids_in(dir: &Path) -> Vec<u32> {
    let mut pids: Vec<u32> = fs::read_dir(dir)
        .expect("read fixture dir")
        .filter_map(|entry| {
            let name = entry.ok()?.file_name().into_string().ok()?;
            name.strip_prefix("pid-")?.parse().ok()
        })
        .collect();
    pids.sort_unstable();
    pids
}

/// Whether `pid` is still a running process.
fn process_alive(pid: u32) -> bool {
    // SAFETY: a plain query on a pid the fixture's own child reported; the
    // handle is closed before returning.
    unsafe {
        let Ok(handle) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
            return false;
        };
        let mut code = 0u32;
        let ok = GetExitCodeProcess(handle, &mut code).is_ok();
        let _ = CloseHandle(handle);
        ok && code == STILL_ACTIVE.0 as u32
    }
}

#[test]
fn tab_02_local_close_tab_with_live_process_cancel_keeps_and_confirm_ends_it() {
    let mut child = Child::start("tking-tab02", TAB_SCRIPT);
    let first = child.state.workspace.focused_pane();
    let dir = child.dir.path().to_path_buf();
    child.wait_for("first tab ready", |state| {
        pane_has_line(state, first, "ready")
    });
    let first_pids = pids_in(&dir);
    assert_eq!(first_pids.len(), 1, "one child: {first_pids:?}");
    let first_pid = first_pids[0];
    assert!(process_alive(first_pid), "first child {first_pid} is alive");

    child.state.new_tab();
    assert_eq!(child.state.workspace.tab_count(), 2);
    let second = child.state.workspace.focused_pane();
    assert_ne!(first, second, "the new tab takes focus");
    child.wait_for("second tab ready", |state| {
        pane_has_line(state, second, "ready") && pids_in(&dir).len() == 2
    });
    let second_pid = pids_in(&dir)
        .into_iter()
        .find(|pid| *pid != first_pid)
        .expect("second child pid");
    assert!(
        process_alive(second_pid),
        "second child {second_pid} is alive"
    );

    // Cancel: the live tab keeps its session and its child.
    child.state.confirm_close_answer = Some(false);
    child.state.close_tab(1);
    assert_eq!(child.state.workspace.tab_count(), 2, "cancel keeps the tab");
    assert_eq!(child.state.workspace.focused_pane(), second);
    type_text(&mut child.state, "ok\r");
    child.wait_for("cancelled tab still takes input", |state| {
        pane_has_line(state, second, "got:ok")
    });
    assert!(
        process_alive(second_pid),
        "the cancelled tab's child {second_pid} is alive"
    );

    // Confirm: the tab closes, its child ends, focus returns to the first tab.
    child.state.confirm_close_answer = Some(true);
    child.state.close_tab(1);
    assert_eq!(
        child.state.workspace.tab_count(),
        1,
        "confirm closes the tab"
    );
    assert_eq!(child.state.workspace.active_index(), 0);
    assert_eq!(child.state.workspace.focused_pane(), first, "focus returns");
    assert!(
        !child.state.surfaces.contains_key(&second),
        "the closed surface is gone"
    );
    child.state.reaper.drain();
    assert!(
        !process_alive(second_pid),
        "the closed tab's child {second_pid} ended"
    );
    assert!(
        process_alive(first_pid),
        "the remaining child {first_pid} is alive"
    );

    type_text(&mut child.state, "ok\r");
    child.wait_for("remaining tab takes input", |state| {
        pane_has_line(state, first, "got:ok")
    });
    child.finish();
}
