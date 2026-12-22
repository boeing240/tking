use std::fs;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use tking_core::{Clipboard, CommandSpec, GhosttyKey, KeyAction, KeyInput, PaneId};
use winit::dpi::PhysicalSize;
use winit::event::{ElementState, MouseScrollDelta};
use winit::keyboard::ModifiersState;

use super::{
    MemoryClipboard, State, TempDir, UserEvent, cell_position, locate_word, mpsc, pane_screen,
    pump, state, type_text,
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

/// Waits in a command loop for a Ctrl+C key press, records the interrupt and
/// then reads one more line, echoing it after the interrupt.
const INTERRUPT_SCRIPT: &str = "\
$ErrorActionPreference = 'Stop'
$utf8 = [System.Text.UTF8Encoding]::new($false)
[Console]::TreatControlCAsInput = $true
[IO.File]::WriteAllText($args[0], 'running', $utf8)
while ($true) {
    if ([Console]::KeyAvailable) {
        $key = [Console]::ReadKey($true)
        if ($key.Key -eq [ConsoleKey]::C -and ($key.Modifiers -band [ConsoleModifiers]::Control)) {
            break
        }
    }
    Start-Sleep -Milliseconds 20
}
[Console]::TreatControlCAsInput = $false
[IO.File]::WriteAllText($args[0], 'interrupted', $utf8)
$line = [Console]::ReadLine()
[IO.File]::WriteAllText($args[0], \"after:$line\", $utf8)
";

/// Prints more numbered lines than fit on screen, then waits for a line and
/// echoes it into the observation file.
const HISTORY_SCRIPT: &str = "\
$ErrorActionPreference = 'Stop'
for ($i = 1; $i -le 60; $i++) {
    Write-Output ('строка {0:d2}' -f $i)
}
$line = [Console]::ReadLine()
[IO.File]::WriteAllText($args[0], $line, [System.Text.UTF8Encoding]::new($false))
";

/// Prints a ready marker, then echoes every input line back with a `got:`
/// prefix, so a test can tell which pane received which text.
const PASTE_SCRIPT: &str = "\
$ErrorActionPreference = 'Stop'
Write-Output 'ready'
while ($true) {
    $line = [Console]::ReadLine()
    if ($null -eq $line) { break }
    Write-Output \"got:$line\"
}
";

/// Enables bracketed paste, prints `ready`, then reads raw input until the
/// paste end marker and writes the received text into the observation file.
const BRACKETED_PASTE_SCRIPT: &str = "\
$ErrorActionPreference = 'Stop'
Add-Type @\"
using System;
using System.Runtime.InteropServices;
public static class RawConsole {
    [DllImport(\"kernel32.dll\", SetLastError = true)]
    public static extern IntPtr GetStdHandle(int handle);
    [DllImport(\"kernel32.dll\", SetLastError = true)]
    public static extern bool GetConsoleMode(IntPtr handle, out uint mode);
    [DllImport(\"kernel32.dll\", SetLastError = true)]
    public static extern bool SetConsoleMode(IntPtr handle, uint mode);
}
\"@
$stdin = [RawConsole]::GetStdHandle(-10)
$mode = [uint32]0
[void][RawConsole]::GetConsoleMode($stdin, [ref]$mode)
$raw = [uint32](($mode -band 0xFFFFFFF8) -bor 0x200)
[void][RawConsole]::SetConsoleMode($stdin, $raw)
[Console]::Out.Write(\"$([char]27)[?2004h\")
[Console]::Out.Flush()
Write-Output 'ready'
$text = ''
while (-not $text.EndsWith(\"$([char]27)[201~\")) {
    $ch = [Console]::In.Read()
    if ($ch -lt 0) { break }
    $text += [char]$ch
}
[IO.File]::WriteAllText($args[0], $text, [System.Text.UTF8Encoding]::new($false))
";

/// The visible rows of `pane`, independent of focus.
fn pane_has_line(state: &mut State, pane: PaneId, line: &str) -> bool {
    pane_screen(state, pane)
        .iter()
        .any(|row| row.trim_end() == line)
}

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

    /// Ctrl+C without a selection is not consumed by the copy binding and
    /// reaches the program as `^C`, the way `State::key` routes a chord the
    /// binding lets pass.
    fn ctrl_c_to_program(&mut self) {
        let mods = input::modifiers(ModifiersState::CONTROL);
        assert!(
            !self.state.run_chord(GhosttyKey::C, mods),
            "Ctrl+C passes to the program"
        );
        let input = KeyInput {
            key: GhosttyKey::C,
            mods,
            action: KeyAction::Press,
            consumed_mods: 0,
            text: String::new(),
            unshifted: Some('c'),
        };
        assert!(self.state.route_key(input), "Ctrl+C delivered");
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

#[test]
fn clip_03_local_ctrl_c_without_selection_interrupts_the_command() {
    let mut child = Child::start("tking-clip03", INTERRUPT_SCRIPT);
    child.wait_observed("running");
    assert!(
        !child.state.focused_has_selection(),
        "nothing selected, so Ctrl+C is not a copy"
    );

    child.ctrl_c_to_program();
    child.wait_observed("interrupted");
    assert_eq!(child.clipboard.text(), None, "nothing copied");

    type_text(&mut child.state, "ok\r");
    child.wait_observed("after:ok");
    child.finish();
}

#[test]
fn clip_04_local_paste_goes_once_to_the_focused_pane() {
    let mut child = Child::start("tking-clip04", PASTE_SCRIPT);
    let first = child.state.workspace.focused_pane();
    child.wait_for("first child ready", |state| {
        pane_has_line(state, first, "ready")
    });

    let mods = input::modifiers(ModifiersState::CONTROL | ModifiersState::SHIFT);
    assert!(
        child.state.run_chord(GhosttyKey::O, mods),
        "Ctrl+Shift+O splits the pane"
    );
    let second = child.state.workspace.focused_pane();
    assert_ne!(first, second, "the new pane takes focus");
    child.wait_for("second child ready", |state| {
        pane_has_line(state, second, "ready")
    });

    child.clipboard.write_text("привет мир");
    let mods = input::modifiers(ModifiersState::CONTROL);
    assert!(child.state.run_chord(GhosttyKey::V, mods), "Ctrl+V pastes");
    type_text(&mut child.state, "\r");
    child.wait_for("focused pane got the paste", |state| {
        pane_has_line(state, second, "got:привет мир")
    });
    let got: Vec<String> = pane_screen(&mut child.state, second)
        .into_iter()
        .filter(|row| row.trim_end().starts_with("got:"))
        .map(|row| row.trim_end().to_owned())
        .collect();
    assert_eq!(got, ["got:привет мир"], "the paste arrives once");
    assert!(
        !pane_screen(&mut child.state, first)
            .iter()
            .any(|row| row.contains("got:")),
        "the other pane got nothing"
    );

    // Focus the first pane and submit: an empty line proves the paste never
    // reached its ConPTY.
    let mods = input::modifiers(ModifiersState::CONTROL | ModifiersState::ALT);
    assert!(
        child.state.run_chord(GhosttyKey::ArrowLeft, mods),
        "Ctrl+Alt+Left focuses the first pane"
    );
    assert_eq!(child.state.workspace.focused_pane(), first);
    type_text(&mut child.state, "\r");
    child.wait_for("first pane got an empty line", |state| {
        pane_has_line(state, first, "got:")
    });
    let got: Vec<String> = pane_screen(&mut child.state, first)
        .into_iter()
        .filter(|row| row.trim_end().starts_with("got:"))
        .map(|row| row.trim_end().to_owned())
        .collect();
    assert_eq!(got, ["got:"], "the first pane never got the paste");
    child.finish();
}

#[test]
fn clip_05_local_ctrl_v_without_text_pastes_nothing() {
    let mut child = Child::start("tking-clip05", PASTE_SCRIPT);
    let pane = child.state.workspace.focused_pane();
    child.wait_for("child ready", |state| pane_has_line(state, pane, "ready"));

    // Ctrl+V is consumed by the paste binding in every case; the control
    // input that follows proves nothing reached the child.
    let mods = input::modifiers(ModifiersState::CONTROL);
    let paste = |child: &mut Child, typed: &str| {
        assert!(
            child.state.run_chord(GhosttyKey::V, mods),
            "Ctrl+V is bound"
        );
        assert!(
            child.state.paste_dialogs.is_empty(),
            "no dialog: {:?}",
            child.state.paste_dialogs
        );
        type_text(&mut child.state, typed);
    };

    // An empty clipboard has nothing to paste.
    paste(&mut child, "ok\r");
    child.wait_for("control input after the empty paste", |state| {
        pane_has_line(state, pane, "got:ok")
    });

    // Text that is empty once read is skipped too.
    child.clipboard.write_text("");
    paste(&mut child, "k\r");
    child.wait_for("control input after the empty text", |state| {
        pane_has_line(state, pane, "got:k")
    });

    // An image carries no text.
    child.clipboard.write_image();
    paste(&mut child, "o\r");
    child.wait_for("control input after the image", |state| {
        pane_has_line(state, pane, "got:o")
    });

    let got: Vec<String> = pane_screen(&mut child.state, pane)
        .into_iter()
        .filter(|row| row.trim_end().starts_with("got:"))
        .map(|row| row.trim_end().to_owned())
        .collect();
    assert_eq!(
        got,
        ["got:ok", "got:k", "got:o"],
        "only typed lines arrived"
    );
    child.finish();
}

#[test]
fn clip_06_local_double_and_triple_click_copy_the_word_and_line() {
    let mut child = Child::start("tking-clip06", ECHO_SCRIPT);
    child.wait_for("child line", |state| {
        locate_word(state, "привет мир").is_some()
    });

    // Two clicks in the same cell select the word under the pointer.
    let (pane, col, row) = locate_word(&mut child.state, "мир").expect("word on screen");
    let at = cell_position(&child.state, pane, col, row);
    child.state.cursor_moved(at);
    for _ in 0..2 {
        child.state.mouse_left(ElementState::Pressed);
        child.state.mouse_left(ElementState::Released);
    }
    assert!(
        child.state.focused_has_selection(),
        "double click selected the word"
    );
    assert_eq!(child.ctrl_c().as_deref(), Some("мир"));

    // A click in another cell restarts the count, so three clicks select
    // the whole line.
    let (_, col, row) = locate_word(&mut child.state, "привет").expect("line on screen");
    let at = cell_position(&child.state, pane, col, row);
    child.state.cursor_moved(at);
    for _ in 0..3 {
        child.state.mouse_left(ElementState::Pressed);
        child.state.mouse_left(ElementState::Released);
    }
    assert!(
        child.state.focused_has_selection(),
        "triple click selected the line"
    );
    assert_eq!(child.ctrl_c().as_deref(), Some("привет мир"));

    type_text(&mut child.state, "ok\r");
    child.wait_observed("ok");
    child.finish();
}

#[test]
fn clip_07_local_multiline_selection_survives_history_scroll() {
    let mut child = Child::start("tking-clip07", HISTORY_SCRIPT);
    child.wait_for("last line", |state| {
        locate_word(state, "строка 60").is_some()
    });
    assert!(
        locate_word(&mut child.state, "строка 01").is_none(),
        "the first lines are in history"
    );

    // Put the pointer over the pane, then wheel up until the history top is
    // in view.
    let (pane, _, _) = locate_word(&mut child.state, "строка 60").expect("last line");
    let inside = cell_position(&child.state, pane, 0, 0);
    child.state.cursor_moved(inside);
    let mut notches = 0;
    while locate_word(&mut child.state, "строка 01").is_none() {
        child
            .state
            .mouse_wheel(MouseScrollDelta::LineDelta(0.0, 1.0));
        notches += 1;
        assert!(
            notches < 100,
            "history top reached within 100 wheel notches"
        );
    }

    // Drag from the start of one history line to the end of the third.
    let (pane, col, row) = locate_word(&mut child.state, "строка 05").expect("first line");
    let start = cell_position(&child.state, pane, col, row);
    let (end_pane, end_col, end_row) =
        locate_word(&mut child.state, "строка 07").expect("last line");
    assert_eq!(pane, end_pane);
    let end = cell_position(
        &child.state,
        end_pane,
        end_col + "строка 07".chars().count() as u16 - 1,
        end_row,
    );
    child.state.cursor_moved(start);
    child.state.mouse_left(ElementState::Pressed);
    child.state.cursor_moved(end);
    child.state.mouse_left(ElementState::Released);
    assert!(
        child.state.focused_has_selection(),
        "drag selected the range"
    );

    // Scroll back to the bottom: the selection keeps the selected range.
    for _ in 0..notches {
        child
            .state
            .mouse_wheel(MouseScrollDelta::LineDelta(0.0, -1.0));
    }
    assert!(locate_word(&mut child.state, "строка 60").is_some());
    assert!(
        child.state.focused_has_selection(),
        "selection survives the scroll"
    );
    assert_eq!(
        child.ctrl_c().as_deref(),
        Some("строка 05\nстрока 06\nстрока 07")
    );

    type_text(&mut child.state, "ok\r");
    child.wait_observed("ok");
    child.finish();
}

#[test]
fn clip_08_local_multiline_paste_is_bracketed() {
    let mut child = Child::start("tking-clip08", BRACKETED_PASTE_SCRIPT);
    let pane = child.state.workspace.focused_pane();
    child.wait_for("child ready", |state| pane_has_line(state, pane, "ready"));

    let payload = "первая строка\nвторая строка\nтретья строка";
    child.clipboard.write_text(payload);
    let mods = input::modifiers(ModifiersState::CONTROL);
    assert!(child.state.run_chord(GhosttyKey::V, mods), "Ctrl+V pastes");
    assert!(
        child.state.paste_dialogs.is_empty(),
        "no dialog: {:?}",
        child.state.paste_dialogs
    );

    let expected = format!("\u{1b}[200~{payload}\u{1b}[201~");
    child.wait_observed(&expected);
    assert_eq!(child.clipboard.text().as_deref(), Some(payload));
    child.finish();
}
