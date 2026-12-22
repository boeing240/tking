use std::fs;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use tking_core::{CommandSpec, GhosttyKey};
use winit::dpi::PhysicalSize;
use winit::event::ElementState;
use winit::keyboard::ModifiersState;

use super::{
    MemoryClipboard, State, TempDir, UserEvent, cell_position, locate_word, mpsc, pump, state,
    type_text,
};
use crate::input;

/// The controlled console program: prints a Unicode line, then echoes the
/// first line it receives into the observation file.
const ECHO_SCRIPT: &str = "\
$ErrorActionPreference = 'Stop'
Write-Output 'привет мир'
$line = [Console]::ReadLine()
[IO.File]::WriteAllText($args[0], $line, [System.Text.UTF8Encoding]::new($false))
";

/// Prints a line, then after one input line repaints the same cells in place
/// and waits for another line before echoing it into the observation file.
const REDRAW_SCRIPT: &str = "\
$ErrorActionPreference = 'Stop'
Write-Output 'привет мир'
$null = [Console]::ReadLine()
[Console]::SetCursorPosition(0, 0)
[Console]::Write('XXXXXX мир')
$line = [Console]::ReadLine()
[IO.File]::WriteAllText($args[0], $line, [System.Text.UTF8Encoding]::new($false))
";

/// A one-pane headless app running a controlled PowerShell child, with the
/// observation file the child writes its input into.
struct Child {
    state: State,
    rx: mpsc::Receiver<UserEvent>,
    clipboard: Arc<MemoryClipboard>,
    observed: PathBuf,
    dir: TempDir,
}

impl Child {
    fn start(name: &str, script: &str) -> Child {
        let dir = TempDir::new(name);
        let script_path = dir.path().join("child.ps1");
        let observed = dir.path().join("input.txt");
        // Windows PowerShell 5.1 reads a script without a BOM as ANSI.
        fs::write(&script_path, format!("\u{feff}{script}")).expect("script");
        let clipboard = Arc::new(MemoryClipboard::default());
        let command = CommandSpec {
            program: "powershell.exe".to_owned(),
            args: vec![
                "-NoProfile".to_owned(),
                "-ExecutionPolicy".to_owned(),
                "Bypass".to_owned(),
                "-File".to_owned(),
                script_path.to_string_lossy().into_owned(),
                observed.to_string_lossy().into_owned(),
            ],
            // Outside the fixture directory, so the dying child cannot keep
            // the directory open while cleanup runs.
            cwd: Some(std::env::temp_dir()),
            env: Vec::new(),
        };
        let (state, rx) = state(command, clipboard.clone(), PhysicalSize::new(800, 400));
        Child {
            state,
            rx,
            clipboard,
            observed,
            dir,
        }
    }

    fn wait_for(&mut self, what: &str, done: impl FnMut(&mut State) -> bool) {
        pump(
            &mut self.state,
            &self.rx,
            what,
            Duration::from_secs(20),
            done,
        );
    }

    fn wait_observed(&mut self, text: &str) {
        let observed = &self.observed;
        pump(
            &mut self.state,
            &self.rx,
            "child input",
            Duration::from_secs(10),
            |_| fs::read_to_string(observed).is_ok_and(|line| line == text),
        );
    }

    fn drag_over_word(&mut self, word: &str) {
        let (pane, col, row) = locate_word(&mut self.state, word).expect("word on screen");
        let start = cell_position(&self.state, pane, col, row);
        let end = cell_position(
            &self.state,
            pane,
            col + word.chars().count() as u16 - 1,
            row,
        );
        self.state.cursor_moved(start);
        self.state.mouse_left(ElementState::Pressed);
        self.state.cursor_moved(end);
        self.state.mouse_left(ElementState::Released);
        assert!(self.state.focused_has_selection(), "drag selected cells");
        self.state.redraw();
    }

    fn ctrl_c(&mut self) -> Option<String> {
        let mods = input::modifiers(ModifiersState::CONTROL);
        assert!(self.state.run_chord(GhosttyKey::C, mods));
        self.clipboard.text()
    }

    fn finish(self) {
        let Child { mut state, dir, .. } = self;
        state.shutdown();
        let path = dir.path().to_path_buf();
        drop(dir);
        assert!(!path.exists(), "temp dir removed: {}", path.display());
    }
}

#[test]
fn clip_01_local_drag_and_ctrl_c_copies_the_unicode_word() {
    let mut child = Child::start("tking-clip01", ECHO_SCRIPT);
    child.wait_for("child line", |state| locate_word(state, "привет").is_some());
    child.drag_over_word("привет");
    assert_eq!(child.ctrl_c().as_deref(), Some("привет"));

    type_text(&mut child.state, "ok\r");
    child.wait_observed("ok");
    child.finish();
}

#[test]
fn clip_02_local_ctrl_c_copies_the_text_selected_before_a_repaint() {
    let mut child = Child::start("tking-clip02", REDRAW_SCRIPT);
    child.wait_for("child line", |state| locate_word(state, "привет").is_some());
    child.drag_over_word("привет");

    type_text(&mut child.state, "ok\r");
    child.wait_for("repainted cells", |state| {
        locate_word(state, "XXXXXX").is_some() && locate_word(state, "привет").is_none()
    });
    assert!(
        child.state.focused_has_selection(),
        "selection survives the repaint"
    );
    child.state.redraw();

    assert_eq!(child.ctrl_c().as_deref(), Some("привет"));

    type_text(&mut child.state, "ok\r");
    child.wait_observed("ok");
    child.finish();
}
