//! Headless app fixture for local regression tests
//! (`docs/plans/integration-regression.md`): the real `State` handlers over a
//! real ConPTY and VT, with no window, pointer or system clipboard.

mod agent_bridge;
mod clipboard;
mod ext06;
mod pane06;
mod pane07;
mod panes;
mod tabs;
mod win09;
mod win_drag;

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, mpsc};
use std::time::{Duration, Instant};

use tking_core::{
    Clipboard, CommandSpec, Config, GhosttyKey, KeyAction, KeyInput, PaneId, Suggestions,
    WindowGeometry, Workspace,
};
use tking_ui::Ui;
use windows::Win32::Foundation::{CloseHandle, STILL_ACTIVE};
use windows::Win32::System::Threading::{
    GetExitCodeProcess, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
};
use winit::dpi::{PhysicalPosition, PhysicalSize};
use winit::error::ExternalError;
use winit::event::ElementState;
use winit::keyboard::ModifiersState;
use winit::window::{CursorIcon, ResizeDirection, WindowId};

use super::{
    BLINK_INTERVAL, CONFIG_POLL, ConfigWatch, Motion, Proxy, Reaper, Role, State, UserEvent,
    WindowHost, WindowOwner, notify, taskbar, ui_config,
};
use crate::input;

/// What the window host was asked to do: drag the window or resize it.
#[derive(Debug, Default)]
struct WindowCalls {
    drags: usize,
    resizes: Vec<ResizeDirection>,
}

/// A window that keeps its size and records drag requests.
struct TestWindow {
    size: PhysicalSize<u32>,
    calls: Arc<Mutex<WindowCalls>>,
}

impl TestWindow {
    fn new(size: PhysicalSize<u32>) -> TestWindow {
        TestWindow {
            size,
            calls: Arc::new(Mutex::new(WindowCalls::default())),
        }
    }
}

impl WindowHost for TestWindow {
    fn id(&self) -> WindowId {
        WindowId::dummy()
    }

    fn inner_size(&self) -> PhysicalSize<u32> {
        self.size
    }

    fn request_redraw(&self) {}

    fn set_title(&self, _title: &str) {}

    fn set_visible(&self, _visible: bool) {}

    fn is_visible(&self) -> Option<bool> {
        Some(true)
    }

    fn is_minimized(&self) -> Option<bool> {
        Some(false)
    }

    fn is_maximized(&self) -> bool {
        false
    }

    fn set_minimized(&self, _minimized: bool) {}

    fn set_maximized(&self, _maximized: bool) {}

    fn focus_window(&self) {}

    fn set_cursor(&self, _icon: CursorIcon) {}

    fn set_outer_position(&self, _position: PhysicalPosition<i32>) {}

    fn request_inner_size(&self, _size: PhysicalSize<u32>) -> Option<PhysicalSize<u32>> {
        None
    }

    fn drag_window(&self) -> Result<(), ExternalError> {
        self.calls.lock().unwrap().drags += 1;
        Ok(())
    }

    fn drag_resize_window(&self, direction: ResizeDirection) -> Result<(), ExternalError> {
        self.calls.lock().unwrap().resizes.push(direction);
        Ok(())
    }
}

/// What the clipboard in memory holds: local tests never touch the system
/// one.
#[derive(Default)]
enum MemoryContent {
    #[default]
    Empty,
    Text(String),
    /// Content without text, the way `read_text` sees a copied image.
    Image,
}

/// The clipboard in memory: local tests never touch the system one.
#[derive(Default)]
struct MemoryClipboard(Mutex<MemoryContent>);

impl MemoryClipboard {
    fn text(&self) -> Option<String> {
        match &*self.0.lock().unwrap() {
            MemoryContent::Text(text) => Some(text.clone()),
            MemoryContent::Empty | MemoryContent::Image => None,
        }
    }

    fn write_image(&self) {
        *self.0.lock().unwrap() = MemoryContent::Image;
    }
}

impl Clipboard for MemoryClipboard {
    fn read_text(&self) -> Option<String> {
        self.text()
    }

    fn write_text(&self, text: &str) -> bool {
        *self.0.lock().unwrap() = MemoryContent::Text(text.to_owned());
        true
    }
}

/// A one-pane app state running `command`, plus the channel its background
/// events arrive on.
fn state(
    command: CommandSpec,
    clipboard: Arc<dyn Clipboard>,
    size: PhysicalSize<u32>,
) -> (State, mpsc::Receiver<UserEvent>, Arc<Mutex<WindowCalls>>) {
    let mut config = Config::default();
    config.command = Some(command);
    config.update_check = false;
    config.auto_update = false;
    config.session_restore = false;
    config.save_window_state = false;
    config.shell_integration = false;
    config.scrollbar = false;
    let ui = Ui::new(ui_config(&config, 1.0)).expect("headless ui");
    let (tx, rx) = mpsc::channel();
    let calls = Arc::new(Mutex::new(WindowCalls::default()));
    let window: Arc<dyn WindowHost> = Arc::new(TestWindow {
        size,
        calls: Arc::clone(&calls),
    });
    let (workspace, _) = Workspace::new();
    let header_layout = ui.header_layout(size.width, 1);
    let mut state = State {
        proxy: Proxy::Channel(tx),
        owner: WindowOwner::new(),
        role: Role::Main,
        window,
        gpu: None,
        ui,
        workspace,
        surfaces: HashMap::new(),
        reaper: Reaper::new(),
        _icons: (None, None),
        pane_rects: Vec::new(),
        header_layout,
        header_hover: None,
        scrollbar_hover: None,
        motion: Motion::default(),
        cursor_icon: CursorIcon::Default,
        header_click: None,
        ignore_origin_cursor: false,
        title: None,
        update: None,
        catalog: None,
        kinds: HashMap::new(),
        pending_links: HashMap::new(),
        installed: Vec::new(),
        extension_bindings: Vec::new(),
        extensions_stamp: Vec::new(),
        bridges: HashMap::new(),
        agent_panes: HashMap::new(),
        agent_children: HashMap::new(),
        agent_env: None,
        spawn_agent: false,
        agent_spawn: None,
        agent_connect_timeout: None,
        agent_errors: Vec::new(),
        paste_dialogs: Vec::new(),
        confirm_close_answer: None,
        launch_error: None,
        last_focus: None,
        mods: ModifiersState::empty(),
        config,
        quit: false,
        cursor: PhysicalPosition::new(0.0, 0.0),
        dragging: false,
        drag_moved: false,
        press_cell: (0, 0),
        press_pane: None,
        click: None,
        dirty: true,
        focused: true,
        blink_visible: true,
        blink_at: Instant::now() + BLINK_INTERVAL,
        trace: false,
        find: None,
        suggest: None,
        suggest_dismissed: None,
        suggestions: Suggestions::default(),
        search_pending: false,
        link_hover: false,
        notifier: notify::Notifier::new(0, None),
        taskbar: taskbar::Taskbar::headless(),
        hwnd: 0,
        config_file: None,
        overrides: Vec::new(),
        config_watch: ConfigWatch::new(Vec::new()),
        config_check_at: Instant::now() + CONFIG_POLL,
        system_dark: false,
        geometry: WindowGeometry {
            x: 0,
            y: 0,
            width: size.width,
            height: size.height,
            maximized: false,
        },
        restore_cwds: HashMap::new(),
        scroll_drag: None,
        clipboard,
    };
    state.apply_layout();
    (state, rx, calls)
}

fn pane_screen(state: &mut State, pane: PaneId) -> Vec<String> {
    state
        .surfaces
        .get_mut(&pane)
        .and_then(|surface| surface.session.text().ok())
        .unwrap_or_default()
}

fn screen(state: &mut State) -> Vec<String> {
    let pane = state.workspace.focused_pane();
    pane_screen(state, pane)
}

/// Feeds background events to `state` until `done` holds or `timeout` passes.
fn pump(
    state: &mut State,
    rx: &mpsc::Receiver<UserEvent>,
    what: &str,
    timeout: Duration,
    mut done: impl FnMut(&mut State) -> bool,
) {
    let deadline = Instant::now() + timeout;
    loop {
        while let Ok(event) = rx.try_recv() {
            state.user_event(event);
        }
        if done(state) {
            return;
        }
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            let rows = screen(state);
            panic!(
                "{what}: timed out; launch_error: {:?}; screen: {:?}",
                state.launch_error, rows
            );
        }
        if let Ok(event) = rx.recv_timeout(left.min(Duration::from_millis(50))) {
            state.user_event(event);
        }
    }
}

/// The pane and cell where `word` starts on the focused pane's screen.
fn locate_word(state: &mut State, word: &str) -> Option<(PaneId, u16, u32)> {
    let pane = state.workspace.focused_pane();
    let rows = state.surfaces.get_mut(&pane)?.session.text().ok()?;
    for (row, line) in rows.iter().enumerate() {
        if let Some(byte) = line.find(word) {
            let col = line[..byte].chars().count();
            return Some((pane, col as u16, row as u32));
        }
    }
    None
}

/// The center of a cell in physical pixels, the inverse of `Ui::cell_at`.
fn cell_position(state: &State, pane: PaneId, col: u16, row: u32) -> PhysicalPosition<f64> {
    let (_, rect) = state
        .pane_rects
        .iter()
        .find(|(id, _)| *id == pane)
        .expect("pane rect");
    let cell = state.ui.cell_metrics();
    let (padding_x, padding_y) = state.ui.pane_padding(rect.width, rect.height);
    PhysicalPosition::new(
        rect.x as f64 + f64::from(padding_x) + (f64::from(col) + 0.5) * f64::from(cell.cell_width),
        rect.y as f64 + f64::from(padding_y) + (f64::from(row) + 0.5) * f64::from(cell.cell_height),
    )
}

fn type_text(state: &mut State, text: &str) {
    for ch in text.chars() {
        let (key, layout_text, unshifted) = match ch {
            '\r' => (GhosttyKey::Enter, String::new(), None),
            'o' => (GhosttyKey::O, "o".to_owned(), Some('o')),
            'k' => (GhosttyKey::K, "k".to_owned(), Some('k')),
            other => panic!("unsupported character {other:?}"),
        };
        let input = KeyInput {
            key,
            mods: 0,
            action: KeyAction::Press,
            consumed_mods: 0,
            text: layout_text,
            unshifted,
        };
        state.route_key(input);
    }
}

/// Prints a ready marker, then echoes every input line back with a `got:`
/// prefix, reading Unicode independent of the runner's console code page.
const READY_ECHO_SCRIPT: &str = "\
$ErrorActionPreference = 'Stop'
[Console]::InputEncoding = [System.Text.Encoding]::Unicode
Write-Output 'ready'
while ($true) {
    $line = [Console]::ReadLine()
    if ($null -eq $line) { break }
    Write-Output \"got:$line\"
}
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
    window_calls: Arc<Mutex<WindowCalls>>,
    observed: PathBuf,
    dir: TempDir,
}

impl Child {
    fn start(name: &str, script: &str) -> Child {
        Child::start_with_files(name, script, &[])
    }

    /// Like `start`, with extra fixture scripts written next to the main
    /// one (each gets a UTF-8 BOM).
    fn start_with_files(name: &str, script: &str, files: &[(&str, &str)]) -> Child {
        let dir = TempDir::new(name);
        for (file, content) in files {
            fs::write(dir.path().join(file), format!("\u{feff}{content}")).expect("fixture file");
        }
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
        let (state, rx, window_calls) =
            state(command, clipboard.clone(), PhysicalSize::new(800, 400));
        Child {
            state,
            rx,
            clipboard,
            window_calls,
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

/// A temp directory that retries removal, so a failed test leaves nothing.
struct TempDir(PathBuf);

impl TempDir {
    fn new(name: &str) -> TempDir {
        let dir = std::env::temp_dir().join(format!("{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("temp dir");
        TempDir(dir)
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        for _ in 0..40 {
            if fs::remove_dir_all(&self.0).is_ok() || !self.0.exists() {
                return;
            }
            std::thread::sleep(Duration::from_millis(25));
        }
    }
}
