//! Opt-in measurement for PANE-07/TAB-04, not a timing gate in CI.

use std::io::{BufRead, BufReader};
use std::process::{Command, Stdio};
use std::thread;

use super::*;
use crate::app::PaneEvent;

const SCRIPT: &str = r#"$ErrorActionPreference = 'Stop'
$dir = Split-Path -Parent $args[0]
[IO.File]::WriteAllText((Join-Path $dir "pid-$PID"), '')
Write-Output "ready-$PID"
while ($true) {
    $line = [Console]::ReadLine()
    if ($null -eq $line) { break }
    if ($line -eq 'o') {
        $block = ("0123456789abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ`r`n" * 64)
        $until = [DateTime]::UtcNow.AddSeconds(25)
        while ([DateTime]::UtcNow -lt $until) {
            [Console]::Write($block)
        }
    } else {
        Write-Output "got:$line"
    }
}
"#;

fn ready(state: &mut State, pane: PaneId) -> Option<u32> {
    pane_screen(state, pane)
        .iter()
        .find_map(|line| line.trim().strip_prefix("ready-")?.parse().ok())
}

fn report(label: &str, values: &mut [Duration]) {
    if values.is_empty() {
        println!("{label}: no samples");
        return;
    }
    values.sort_unstable();
    let p95 = (values.len() * 95).div_ceil(100) - 1;
    println!(
        "{label}: n={} p50={:?} p95={:?} max={:?}",
        values.len(),
        values[(values.len() - 1) / 2],
        values[p95],
        values[values.len() - 1]
    );
}

#[test]
#[ignore = "opt-in local measurement; use an external deadline"]
fn pane_07_tab_04_local_measurement() {
    let mut child = Child::start("tking-pane07", SCRIPT);
    let flood = child.state.workspace.focused_pane();
    let mut flood_pid = None;
    child.wait_for("output pane ready", |state| {
        flood_pid = ready(state, flood);
        flood_pid.is_some()
    });

    let split = input::modifiers(ModifiersState::CONTROL | ModifiersState::SHIFT);
    assert!(child.state.run_chord(GhosttyKey::O, split));
    let echo = child.state.workspace.focused_pane();
    assert_ne!(flood, echo);
    let mut echo_pid = None;
    child.wait_for("input pane ready", |state| {
        echo_pid = ready(state, echo);
        echo_pid.is_some()
    });
    let pids = [flood_pid.unwrap(), echo_pid.unwrap()];

    // Sample the test process from a separate process, not in the timed loop.
    let self_pid = std::process::id();
    println!("probe PID={self_pid}; ConPTY child PIDs={pids:?}");
    let mut sampler = Command::new("powershell.exe")
        .args([
            "-NoProfile",
            "-Command",
            &format!(
                "0..21 | ForEach-Object {{ \
                 $p = Get-Process -Id {self_pid} -ErrorAction Stop; \
                 \"$($_),$($p.WorkingSet64),$($p.PrivateMemorySize64)\"; \
                 Start-Sleep -Seconds 1 }}"
            ),
        ])
        .stdout(Stdio::piped())
        .spawn()
        .expect("memory sampler");
    let mut memory = BufReader::new(sampler.stdout.take().unwrap()).lines();
    println!("memory s,working_set_bytes,private_bytes");
    println!("{}", memory.next().expect("baseline memory").unwrap());
    let sampling = thread::spawn(move || {
        for sample in memory {
            println!("{}", sample.expect("memory sample"));
        }
        assert!(sampler.wait().expect("memory sampler exit").success());
    });

    let mut max_batch = 0;
    let mut active_intervals = 0;
    let mut load_bytes = 0;
    let mut load_events = 0;
    let mut probes_missed = 0;
    let begin = Instant::now();
    for (phase, count) in [("idle", 12), ("flood", 68)] {
        if phase == "flood" {
            assert!(child.state.run_chord(
                GhosttyKey::ArrowLeft,
                input::modifiers(ModifiersState::CONTROL | ModifiersState::ALT)
            ));
            assert_eq!(child.state.workspace.focused_pane(), flood);
            type_text(&mut child.state, "o\r");
            assert!(child.state.run_chord(
                GhosttyKey::ArrowRight,
                input::modifiers(ModifiersState::CONTROL | ModifiersState::ALT)
            ));
            assert_eq!(child.state.workspace.focused_pane(), echo);
        }
        let mut input_times = Vec::new();
        let mut frame_times = Vec::new();
        let phase_start = Instant::now();

        for i in 0..count {
            let tick = phase_start + Duration::from_millis(i * 250);
            let deadline = tick + Duration::from_millis(250);
            while Instant::now() < tick {
                thread::sleep(tick.saturating_duration_since(Instant::now()));
            }
            let token: String = (0..7)
                .map(|bit| if i & (1 << bit) == 0 { 'k' } else { 'o' })
                .collect();
            let text = format!("{}{}", if phase == "idle" { 'k' } else { 'o' }, token);
            type_text(&mut child.state, &format!("{text}\r"));

            let size = PhysicalSize::new(if i % 2 == 0 { 900 } else { 800 }, 400);
            child.state.window = Arc::new(TestWindow::new(size));
            child.state.resized(size);
            child.state.redraw();
            frame_times.push(tick.elapsed());

            let expected = format!("got:{text}");
            let mut arrived = false;
            let mut batch = 0;
            while Instant::now() < deadline {
                let wait = deadline.saturating_duration_since(Instant::now());
                let Ok(event) = child.rx.recv_timeout(wait) else {
                    break;
                };
                let from_echo = if let UserEvent::Pane(target, PaneEvent::Output(bytes)) = &event {
                    if phase == "flood" && target.pane == flood {
                        load_bytes += bytes.len();
                        load_events += 1;
                        batch += 1;
                    }
                    target.pane == echo
                } else {
                    false
                };
                child.state.user_event(event);
                if !arrived && from_echo && pane_has_line(&mut child.state, echo, &expected) {
                    input_times.push(tick.elapsed());
                    arrived = true;
                }
            }
            max_batch = max_batch.max(batch);
            active_intervals += usize::from(batch != 0);
            probes_missed += usize::from(!arrived);
        }
        report(
            &format!("{phase} scheduled input to VT echo"),
            &mut input_times,
        );
        report(
            &format!("{phase} scheduled resize to scene"),
            &mut frame_times,
        );
    }

    println!(
        "load: {load_bytes} PTY bytes, {load_events} events handled; {active_intervals}/68 intervals with output, max {max_batch} output events processed in one 250-ms interval; {probes_missed} input deadlines missed"
    );
    assert!(load_bytes > 0, "the output pane did not create load");
    assert!(pids.into_iter().all(process_alive));
    assert!(!child.state.surfaces.values().any(|surface| surface.exited));
    child.state.config.confirm_close_surface = true;
    child.state.confirm_close_answer = Some(false);
    assert!(
        !child.state.request_close(),
        "live children require confirmation"
    );
    child.state.confirm_close_answer = Some(true);
    let close = Instant::now();
    assert!(child.state.request_close());
    child.state.shutdown();
    let at_return = close.elapsed();
    let survivors: Vec<_> = pids.into_iter().filter(|&pid| process_alive(pid)).collect();
    let mut remaining = survivors.clone();
    while !remaining.is_empty() && close.elapsed() < Duration::from_secs(5) {
        thread::sleep(Duration::from_millis(5));
        remaining.retain(|&pid| process_alive(pid));
    }
    println!(
        "shutdown: {at_return:?}, live at return={survivors:?}, after {:?}={remaining:?}",
        close.elapsed()
    );
    println!("probe phases and shutdown: {:?}", begin.elapsed());
    sampling.join().expect("memory sampler");
    assert!(remaining.is_empty(), "children survived shutdown");
}
