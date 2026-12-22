//! Headless app fixture for local regression tests
//! (`docs/plans/integration-regression.md`): the real `State` handlers over a
//! real ConPTY and VT, with no window, pointer or system clipboard.

mod clipboard;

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
use winit::dpi::{PhysicalPosition, PhysicalSize};
use winit::error::ExternalError;
use winit::keyboard::ModifiersState;
use winit::window::{CursorIcon, ResizeDirection, WindowId};

use super::{
    BLINK_INTERVAL, CONFIG_POLL, ConfigWatch, Proxy, Reaper, Role, State, UserEvent, WindowHost,
    notify, taskbar, ui_config,
};

/// A window that keeps its size and ignores every OS call.
struct TestWindow {
    size: PhysicalSize<u32>,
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
        Ok(())
    }

    fn drag_resize_window(&self, _direction: ResizeDirection) -> Result<(), ExternalError> {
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
) -> (State, mpsc::Receiver<UserEvent>) {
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
    let window: Arc<dyn WindowHost> = Arc::new(TestWindow { size });
    let (workspace, _) = Workspace::new();
    let header_layout = ui.header_layout(size.width, 1);
    let mut state = State {
        proxy: Proxy::Channel(tx),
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
        cursor_icon: CursorIcon::Default,
        header_click: None,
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
    (state, rx)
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
    let padding = state.ui.padding() as f64;
    PhysicalPosition::new(
        rect.x as f64 + padding + (f64::from(col) + 0.5) * f64::from(cell.cell_width),
        rect.y as f64 + padding + (f64::from(row) + 0.5) * f64::from(cell.cell_height),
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
