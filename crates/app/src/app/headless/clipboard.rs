use std::fs;
use std::sync::Arc;
use std::time::Duration;

use tking_core::{CommandSpec, GhosttyKey};
use winit::dpi::PhysicalSize;
use winit::event::ElementState;
use winit::keyboard::ModifiersState;

use super::{MemoryClipboard, TempDir, cell_position, locate_word, pump, state, type_text};
use crate::input;

/// The controlled console program: prints a Unicode line, then echoes the
/// first line it receives into the observation file.
const CHILD_SCRIPT: &str = "\
$ErrorActionPreference = 'Stop'
Write-Output 'привет мир'
$line = [Console]::ReadLine()
[IO.File]::WriteAllText($args[0], $line, [System.Text.UTF8Encoding]::new($false))
";

#[test]
fn clip_01_local_drag_and_ctrl_c_copies_the_unicode_word() {
    let dir = TempDir::new("tking-clip01");
    let script = dir.path().join("child.ps1");
    let observed = dir.path().join("input.txt");
    // Windows PowerShell 5.1 reads a script without a BOM as ANSI.
    fs::write(&script, format!("\u{feff}{CHILD_SCRIPT}")).expect("script");

    let clipboard = Arc::new(MemoryClipboard::default());
    let command = CommandSpec {
        program: "powershell.exe".to_owned(),
        args: vec![
            "-NoProfile".to_owned(),
            "-ExecutionPolicy".to_owned(),
            "Bypass".to_owned(),
            "-File".to_owned(),
            script.to_string_lossy().into_owned(),
            observed.to_string_lossy().into_owned(),
        ],
        // Outside the fixture directory, so the dying child cannot keep the
        // directory open while cleanup runs.
        cwd: Some(std::env::temp_dir()),
        env: Vec::new(),
    };
    let (mut state, rx) = state(command, clipboard.clone(), PhysicalSize::new(800, 400));

    pump(
        &mut state,
        &rx,
        "child line",
        Duration::from_secs(20),
        |state| locate_word(state, "привет").is_some(),
    );
    let (pane, col, row) = locate_word(&mut state, "привет").expect("word on screen");
    let start = cell_position(&state, pane, col, row);
    let end = cell_position(&state, pane, col + 5, row);

    state.cursor_moved(start);
    state.mouse_left(ElementState::Pressed);
    state.cursor_moved(end);
    state.mouse_left(ElementState::Released);
    assert!(state.focused_has_selection(), "drag selected cells");
    state.redraw();

    let mods = input::modifiers(ModifiersState::CONTROL);
    assert!(state.run_chord(GhosttyKey::C, mods));
    assert_eq!(clipboard.text().as_deref(), Some("привет"));

    type_text(&mut state, "ok\r");
    pump(
        &mut state,
        &rx,
        "child input",
        Duration::from_secs(10),
        |_| fs::read_to_string(&observed).is_ok_and(|text| text == "ok"),
    );

    state.shutdown();
    let path = dir.path().to_path_buf();
    drop(dir);
    assert!(!path.exists(), "temp dir removed: {}", path.display());
}
