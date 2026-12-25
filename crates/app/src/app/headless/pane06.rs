//! Local slow-close scenario (`docs/plans/integration-regression.md`,
//! PANE-06): closing a pane whose child takes time to terminate.

use std::fs;
use std::path::Path;
use std::time::{Duration, Instant};

use tking_core::GhosttyKey;
use winit::keyboard::ModifiersState;

use super::{Child, pane_has_line, process_alive, type_text};
use crate::input;

/// Starts a grandchild attached to the pane's console and echoes input lines
/// with a `got:` prefix; `grand-<parent>.pid` records the grandchild's pid.
const PANE_06_SCRIPT: &str = r#"$ErrorActionPreference = 'Stop'
$dir = Split-Path -Parent $args[0]
$grand = Join-Path $dir 'grand.ps1'
$p = Start-Process -FilePath 'powershell.exe' -ArgumentList @('-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', "`"$grand`"", "`"$($args[0])`"") -PassThru -NoNewWindow
[IO.File]::WriteAllText((Join-Path $dir "grand-$PID.pid"), "$($p.Id)", [System.Text.UTF8Encoding]::new($false))
Write-Output 'ready'
while ($true) {
    $line = [Console]::ReadLine()
    if ($null -eq $line) { break }
    Write-Output "got:$line"
}
"#;

/// The grandchild of `PANE_06_SCRIPT`: holds its `CTRL_CLOSE` handling until
/// the fixture writes `release` (bounded at four seconds) and reports that
/// the close request arrived.
const SLOW_CHILD_SCRIPT: &str = r#"$ErrorActionPreference = 'Stop'
$dir = Split-Path -Parent $args[0]
Add-Type @"
using System;
using System.IO;
using System.Runtime.InteropServices;
using System.Threading;

public static class SlowClose {
    private delegate bool Handler(uint ctrlType);
    private static Handler _handler;
    private static string _dir;
    private static string _self;

    [DllImport("kernel32.dll", SetLastError = true)]
    private static extern bool SetConsoleCtrlHandler(Handler handler, bool add);

    private static bool OnClose(uint ctrlType) {
        if (ctrlType != 2) return false;
        File.WriteAllText(Path.Combine(_dir, "closing-" + _self), "1");
        DateTime until = DateTime.UtcNow.AddSeconds(4);
        while (DateTime.UtcNow < until && !File.Exists(Path.Combine(_dir, "release"))) {
            Thread.Sleep(20);
        }
        return true;
    }

    public static void Install(string dir, string self) {
        _dir = dir;
        _self = self;
        _handler = OnClose;
        SetConsoleCtrlHandler(_handler, true);
    }
}
"@
[SlowClose]::Install($dir, "$PID")
[IO.File]::WriteAllText((Join-Path $dir "grand-ready-$PID"), "$PID", [System.Text.UTF8Encoding]::new($false))
Start-Sleep -Seconds 60
"#;

/// The direct-child pids of the fixture's panes, from their
/// `grand-<parent>.pid` files.
fn grand_parents(dir: &Path) -> Vec<u32> {
    let mut pids: Vec<u32> = fs::read_dir(dir)
        .expect("read fixture dir")
        .filter_map(|entry| {
            let name = entry.ok()?.file_name().into_string().ok()?;
            name.strip_prefix("grand-")?
                .strip_suffix(".pid")?
                .parse()
                .ok()
        })
        .collect();
    pids.sort_unstable();
    pids
}

#[test]
fn pane_06_local_close_pane_with_slow_child_keeps_ui_and_cleans_up() {
    let mut child = Child::start_with_files(
        "tking-pane06",
        PANE_06_SCRIPT,
        &[("grand.ps1", SLOW_CHILD_SCRIPT)],
    );
    let first = child.state.workspace.focused_pane();
    let dir = child.dir.path().to_path_buf();
    child.wait_for("first pane ready", |state| {
        pane_has_line(state, first, "ready") && grand_parents(&dir).len() == 1
    });
    let first_parent = grand_parents(&dir)[0];

    // Split right: the new pane takes focus and runs the same slow child.
    let split = input::modifiers(ModifiersState::CONTROL | ModifiersState::SHIFT);
    assert!(
        child.state.run_chord(GhosttyKey::O, split),
        "Ctrl+Shift+O splits right"
    );
    let slow = child.state.workspace.focused_pane();
    assert_ne!(slow, first, "the right split takes focus");
    child.wait_for("slow pane ready", |state| {
        pane_has_line(state, slow, "ready") && grand_parents(&dir).len() == 2
    });
    let slow_parent = grand_parents(&dir)
        .into_iter()
        .find(|pid| *pid != first_parent)
        .expect("slow pane's direct child");
    let slow_pid: u32 = fs::read_to_string(dir.join(format!("grand-{slow_parent}.pid")))
        .expect("slow grandchild pid file")
        .trim()
        .parse()
        .expect("slow grandchild pid");
    child.wait_for("slow child ready", |_| {
        dir.join(format!("grand-ready-{slow_pid}")).exists()
    });
    assert!(process_alive(slow_parent), "the slow pane's child runs");
    assert!(process_alive(slow_pid), "the slow grandchild runs");

    // Closing the focused pane returns at once; the child tree is torn down
    // in the background.
    child.state.confirm_close_answer = Some(true);
    let begin = Instant::now();
    child.state.close_focused_surface();
    let elapsed = begin.elapsed();
    assert!(
        elapsed < Duration::from_millis(500),
        "closing waited for the slow child: {elapsed:?}"
    );
    assert!(
        !child.state.surfaces.contains_key(&slow),
        "the slow pane is gone"
    );
    assert_eq!(
        child.state.workspace.focused_pane(),
        first,
        "focus returns to the remaining pane"
    );
    assert_eq!(
        child.state.workspace.active_tab().layout.panes(),
        vec![first],
        "one pane is left"
    );

    // The background teardown reaches the slow child, which holds its close.
    child.wait_for("slow child asked to close", |_| {
        dir.join(format!("closing-{slow_pid}")).exists()
    });
    child.wait_for("direct child exits", |_| !process_alive(slow_parent));
    assert!(
        process_alive(slow_pid),
        "the slow child is still terminating"
    );

    // The window keeps processing input while the slow child is closing.
    type_text(&mut child.state, "ok\r");
    child.wait_for("remaining pane got input during cleanup", |state| {
        pane_has_line(state, first, "got:ok")
    });
    assert!(
        process_alive(slow_pid),
        "the slow child is still terminating while input was handled"
    );

    // Letting the slow child finish completes the background cleanup.
    fs::write(dir.join("release"), "1").expect("release file");
    child.wait_for("slow child exits", |_| !process_alive(slow_pid));
    child.state.reaper.drain();
    assert!(
        process_alive(first_parent),
        "the remaining child is still alive"
    );

    type_text(&mut child.state, "k\r");
    child.wait_for("remaining pane still works", |state| {
        pane_has_line(state, first, "got:k")
    });
    child.finish();
}
