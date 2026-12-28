//! The window, the event loop and the PTY wiring.

use std::collections::HashMap;
use std::error::Error;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, mpsc};
use std::time::{Duration, Instant, SystemTime};

use tking_core::{
    Action, AppState, Binding, ClipboardPolicy, CommandSpec, Config, ConfigError, ConfigLoad,
    GhosttyKey, GhosttyMods, KeyInput, PaneId, ProgressState, Pty, PtySize, PtySystem, Rect,
    SearchDirection, Session, SessionEvent, SplitAxis, SplitDirection, SurfaceRef, Value, Version,
    WindowGeometry, WorkArea, Workspace,
};
use tking_pty::WinPtySystem;
use tking_ui::{
    CaptionButton, FindBar, FindBarHit, Frame, Header, HeaderHit, HeaderLayout, HeaderMotion,
    PaneView, ScrollbarHit, ScrollbarLayout, SuggestionPopup, Ui, UiConfig, UiFont,
    scrollbar_layout, scrollbar_visible,
};
use tking_vt_sys::{PasteOutcome, Rgb, SearchStatus};
use windows::Win32::UI::WindowsAndMessaging::HICON;
use winit::application::ApplicationHandler;
use winit::dpi::{PhysicalPosition, PhysicalSize};
use winit::error::ExternalError;
use winit::event::{ElementState, Ime, Modifiers, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop, EventLoopProxy};
use winit::keyboard::ModifiersState;
use winit::platform::windows::WindowAttributesExtWindows;
use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
use winit::window::{CursorIcon, ResizeDirection, Window, WindowId};

use crate::cli::Cli;
use crate::d3d11::SwapChain;
use crate::hotkey::{self, Hotkey};
use crate::instance::{self, InstanceCommand};
use crate::{
    background, bridge, clipboard, dialog, extensions, icon, input, notify, shell, taskbar,
    titlebar, update,
};

const INITIAL_COLS: u16 = 80;
const INITIAL_ROWS: u16 = 24;
const BLINK_INTERVAL: Duration = Duration::from_millis(500);
/// How long a hover, tab-switch or scrollbar transition takes.
const ANIMATION_DURATION: Duration = Duration::from_millis(120);
/// How often a frame is drawn while a transition is in flight.
const ANIMATION_FRAME: Duration = Duration::from_millis(16);
/// How often the config files and the system theme are re-checked.
const CONFIG_POLL: Duration = Duration::from_secs(1);
/// How long an agent may take to connect and say hello before its pane goes
/// back to the shell.
const AGENT_CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
/// How often a starting agent's process is checked for an early exit.
const AGENT_START_POLL: Duration = Duration::from_millis(100);
/// The most suggestions shown in the popup at once.
const MAX_SUGGESTIONS: usize = 8;
const DEFAULT_SHELL: &str = "powershell.exe";
const FALLBACK_SHELL: &str = "cmd.exe";
/// The taskbar identity; it groups the window and makes Windows use the exe
/// icon instead of a generic one.
const APP_USER_MODEL_ID: &str = "boeing240.tking";

/// The lifetime of one window state, independent of its native handle.
#[derive(Clone, Copy, PartialEq, Eq)]
struct WindowOwner(u64);

impl WindowOwner {
    fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        Self(NEXT.fetch_add(1, Ordering::Relaxed))
    }
}

/// Pane IDs are local to a workspace; asynchronous events need both IDs.
#[derive(Clone, Copy)]
struct PaneTarget {
    owner: WindowOwner,
    pane: PaneId,
}

/// What background threads send to the UI thread.
enum UserEvent {
    Pane(PaneTarget, PaneEvent),
    /// A newer release is available.
    Update(update::Update),
    /// A verified installer is downloaded and ready to run.
    UpdateReady(update::ReadyUpdate),
    /// Another launch asked the running window to do something.
    Instance(InstanceCommand),
    /// The global quick terminal hotkey was pressed.
    ToggleQuickTerminal,
    /// The extension catalog was fetched (or failed to load).
    Catalog(Result<tking_core::Catalog, String>),
    /// A background extension install or remove finished.
    ExtensionOp(ExtensionOp),
}

enum PaneEvent {
    /// Bytes produced by the pane's child.
    Output(Vec<u8>),
    /// The pane's child closed its output stream.
    Exited,
    /// A request from an extension surface's bridge.
    Bridge {
        request: bridge::BridgeRequest,
        reply: mpsc::Sender<Value>,
    },
    /// An extension surface's bridge pipe closed.
    BridgeClosed,
    /// A command an extension pushed on its own over its bridge.
    BridgeCommand(bridge::BridgeCommand),
}

/// The outcome of a background extension operation.
enum ExtensionOp {
    Installed {
        id: String,
        result: Result<tking_core::Manifest, String>,
    },
    Removed {
        id: String,
        result: Result<(), String>,
    },
}

/// Run the terminal until the window closes.
pub fn run(cli: Cli) -> Result<(), Box<dyn Error>> {
    set_app_user_model_id();
    let command = if cli.new_tab {
        InstanceCommand::NewTab
    } else {
        InstanceCommand::Activate
    };
    let guard = match instance::claim() {
        Some(guard) => guard,
        None => {
            instance::send(command)?;
            return Ok(());
        }
    };
    // ITaskbarList3 is a COM object created on this thread. A mode mismatch
    // means something already initialized COM here, which is fine.
    // SAFETY: no COM object is in use yet and the thread outlives the call.
    unsafe {
        use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    }
    let event_loop = EventLoop::<UserEvent>::with_user_event().build()?;
    event_loop.set_control_flow(ControlFlow::Wait);
    let proxy = event_loop.create_proxy();
    instance::listen({
        let proxy = proxy.clone();
        move |command| {
            let _ = proxy.send_event(UserEvent::Instance(command));
        }
    });
    let mut app = App {
        proxy,
        windows: HashMap::new(),
        main: None,
        quick: None,
        cli,
        hotkey: None,
        hotkey_spec: None,
    };
    event_loop.run_app(&mut app)?;
    drop(guard);
    Ok(())
}

struct App {
    proxy: EventLoopProxy<UserEvent>,
    windows: HashMap<WindowId, State>,
    main: Option<WindowId>,
    quick: Option<WindowId>,
    cli: Cli,
    hotkey: Option<Hotkey>,
    hotkey_spec: Option<hotkey::Spec>,
}

impl ApplicationHandler<UserEvent> for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.main.is_some() {
            return;
        }
        match State::new(event_loop, self.proxy.clone(), self.cli.clone(), Role::Main) {
            Ok(state) => {
                let id = state.window.id();
                let spec = hotkey::spec_for(&state.config);
                let proxy = self.proxy.clone();
                self.hotkey = Hotkey::spawn(spec, move || {
                    let _ = proxy.send_event(UserEvent::ToggleQuickTerminal);
                });
                self.hotkey_spec = spec;
                self.windows.insert(id, state);
                self.main = Some(id);
            }
            Err(err) => {
                eprintln!("tking: {err}");
                event_loop.exit();
            }
        }
    }

    fn user_event(&mut self, event_loop: &ActiveEventLoop, event: UserEvent) {
        match event {
            UserEvent::Pane(target, event) => {
                dispatch_pane_event(self.windows.values_mut(), target, event);
            }
            UserEvent::Update(update) => {
                if let Some(state) = self.main_state() {
                    state.user_event(UserEvent::Update(update));
                }
            }
            UserEvent::UpdateReady(ready) => {
                if let Some(state) = self.main_state() {
                    state.user_event(UserEvent::UpdateReady(ready));
                }
            }
            UserEvent::Instance(command) => {
                if let Some(state) = self.main_state() {
                    state.user_event(UserEvent::Instance(command));
                }
            }
            UserEvent::ToggleQuickTerminal => self.toggle_quick(event_loop),
            UserEvent::Catalog(result) => {
                if let Some(state) = self.main_state() {
                    state.user_event(UserEvent::Catalog(result));
                }
            }
            UserEvent::ExtensionOp(op) => {
                if let Some(state) = self.main_state() {
                    state.user_event(UserEvent::ExtensionOp(op));
                }
            }
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, id: WindowId, event: WindowEvent) {
        if matches!(event, WindowEvent::CloseRequested) {
            if self.quick == Some(id) {
                if let Some(state) = self.windows.get_mut(&id) {
                    state.hide_quick();
                }
                return;
            }
            if let Some(state) = self.windows.get_mut(&id) {
                if !state.request_close() {
                    return;
                }
                state.shutdown();
            }
            self.windows.remove(&id);
            self.shutdown_quick();
            self.main = None;
            event_loop.exit();
            return;
        }
        let (quit, role) = {
            let Some(state) = self.windows.get_mut(&id) else {
                return;
            };
            match event {
                WindowEvent::Resized(size) => state.resized(size),
                WindowEvent::Moved(position) => state.moved(position),
                WindowEvent::ScaleFactorChanged { scale_factor, .. } => {
                    state.scale_changed(scale_factor);
                }
                WindowEvent::ModifiersChanged(modifiers) => state.modifiers_changed(modifiers),
                WindowEvent::KeyboardInput { event, .. } => state.key(event),
                WindowEvent::CursorMoved { position, .. } => state.cursor_moved(position),
                WindowEvent::MouseInput {
                    state: press,
                    button: MouseButton::Left,
                    ..
                } => state.mouse_left(press),
                WindowEvent::MouseInput {
                    state: press,
                    button: MouseButton::Middle,
                    ..
                } => state.mouse_middle(press),
                WindowEvent::MouseWheel { delta, .. } => state.mouse_wheel(delta),
                WindowEvent::Ime(Ime::Commit(text)) => state.ime_commit(&text),
                WindowEvent::Focused(focused) => {
                    state.focused(focused);
                    if !focused && state.role == Role::Quick && state.config.quick_terminal_autohide
                    {
                        state.hide_quick();
                    }
                }
                WindowEvent::RedrawRequested => state.redraw(),
                _ => {}
            }
            (state.quit, state.role)
        };
        if !quit {
            return;
        }
        if role == Role::Main {
            if let Some(state) = self.windows.get_mut(&id) {
                state.shutdown();
            }
            self.windows.remove(&id);
            self.shutdown_quick();
            self.main = None;
            event_loop.exit();
        } else if let Some(mut state) = self.windows.remove(&id) {
            state.shutdown();
            self.quick = None;
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        self.sync_hotkey();
        let mut deadline: Option<Instant> = None;
        for state in self.windows.values_mut() {
            if let Some(at) = state.about_to_wait() {
                deadline = Some(deadline.map_or(at, |current| current.min(at)));
            }
        }
        match deadline {
            Some(at) => event_loop.set_control_flow(ControlFlow::WaitUntil(at)),
            None => event_loop.set_control_flow(ControlFlow::Wait),
        }
    }
}

impl App {
    fn main_state(&mut self) -> Option<&mut State> {
        let id = self.main?;
        self.windows.get_mut(&id)
    }

    fn sync_hotkey(&mut self) {
        let spec = self
            .main_state()
            .and_then(|state| hotkey::spec_for(&state.config));
        if spec == self.hotkey_spec {
            return;
        }
        if let Some(hotkey) = &self.hotkey {
            hotkey.set(spec);
            self.hotkey_spec = spec;
        }
    }

    fn toggle_quick(&mut self, event_loop: &ActiveEventLoop) {
        if let Some(id) = self.quick
            && let Some(state) = self.windows.get_mut(&id)
        {
            if state.window.is_visible().unwrap_or(false) {
                state.hide_quick();
                return;
            }
            state.place_quick(quick_placement());
            state.activate_window();
            state.refresh();
            return;
        }
        match State::new(
            event_loop,
            self.proxy.clone(),
            self.cli.clone(),
            Role::Quick,
        ) {
            Ok(mut state) => {
                let id = state.window.id();
                state.activate_window();
                state.refresh();
                self.windows.insert(id, state);
                self.quick = Some(id);
            }
            Err(err) => eprintln!("tking: {err}"),
        }
    }

    fn shutdown_quick(&mut self) {
        if let Some(id) = self.quick.take()
            && let Some(mut state) = self.windows.remove(&id)
        {
            state.shutdown();
        }
    }
}

fn dispatch_pane_event<'a>(
    windows: impl IntoIterator<Item = &'a mut State>,
    target: PaneTarget,
    event: PaneEvent,
) {
    if let Some(state) = windows
        .into_iter()
        .find(|state| state.owner == target.owner)
    {
        state.user_event(UserEvent::Pane(target, event));
    }
}

/// Drains a pty reader until EOF, forwarding output to the UI while the
/// pane is open. Once `closed` is set the bytes are dropped: a closed pane
/// keeps reading so `ClosePseudoConsole` cannot block on a full output
/// pipe, but its output no longer reaches the window. Returns whether the
/// pipe ended while the pane was still open (so the UI hears about the
/// exit); a `forward` that returns false stops the reader as well.
fn pump_output(
    reader: &mut dyn Read,
    closed: &AtomicBool,
    mut forward: impl FnMut(&[u8]) -> bool,
) -> bool {
    let mut buffer = [0u8; 8192];
    loop {
        match reader.read(&mut buffer) {
            Ok(0) | Err(_) => break,
            Ok(count) => {
                if closed.load(Ordering::Relaxed) {
                    continue;
                }
                if !forward(&buffer[..count]) {
                    return false;
                }
            }
        }
    }
    !closed.load(Ordering::Relaxed)
}

/// One terminal surface: its VT state and the child it drives.
struct Surface {
    /// The VT currently shown in the pane.
    session: Session,
    /// Physical cell size last applied to the pane's VT sessions.
    cell_pixels: (u32, u32),
    /// The original PTY session, parked here while the agent VT is visible.
    hidden_shell: Option<Box<Session>>,
    /// The pane's pty while it runs the shell or an extension surface.
    pty: Option<Box<dyn Pty>>,
    /// Set when the pane closes: the pty reader keeps draining its pipe
    /// but stops forwarding output to the window.
    closed: Arc<AtomicBool>,
    exited: bool,
    /// The last OSC 9;4 report of this pane.
    progress: Option<(ProgressState, Option<u8>)>,
    /// Image placements the last frame drew; a change means a redraw.
    images: u64,
    /// What this pane runs: the shell or an extension surface.
    kind: SurfaceRef,
    /// The pane the extension action returns to when this pane has focus.
    linked: Option<PaneId>,
    /// The last finished command: `(command, exit, duration_ms)`.
    last_command: Option<(String, i32, u64)>,
}

impl Surface {
    fn pty_session(&self) -> &Session {
        self.hidden_shell.as_deref().unwrap_or(&self.session)
    }

    fn pty_session_mut(&mut self) -> &mut Session {
        self.hidden_shell
            .as_deref_mut()
            .unwrap_or(&mut self.session)
    }

    fn sessions_mut(&mut self) -> impl Iterator<Item = &mut Session> {
        std::iter::once(&mut self.session).chain(self.hidden_shell.as_deref_mut())
    }
}

/// Hands the teardown of closed panes to a background thread: dropping a
/// ConPTY blocks until its console session and process tree are gone, and
/// waiting for an agent process blocks until it exits, so neither may hold
/// up the UI thread while a tab closes.
struct Reaper {
    jobs: mpsc::Sender<ReapJob>,
}

/// One piece of process teardown for the [`Reaper`] thread.
enum ReapJob {
    /// Kill the pty's process tree and drop it (`ClosePseudoConsole` blocks).
    Pty(Box<dyn Pty>),
    /// Kill the agent process and wait for it to exit.
    Agent(std::process::Child),
    /// Tell the sender that every job queued before this one has finished.
    Drain(mpsc::Sender<()>),
}

impl Reaper {
    fn new() -> Reaper {
        let (jobs, inbox) = mpsc::channel::<ReapJob>();
        std::thread::spawn(move || {
            for job in inbox {
                match job {
                    ReapJob::Pty(mut pty) => {
                        let _ = pty.kill();
                        drop(pty);
                    }
                    ReapJob::Agent(mut child) => {
                        let _ = child.kill();
                        let _ = child.wait();
                    }
                    ReapJob::Drain(done) => {
                        let _ = done.send(());
                    }
                }
            }
        });
        Reaper { jobs }
    }

    fn pty(&self, pty: Box<dyn Pty>) {
        let _ = self.jobs.send(ReapJob::Pty(pty));
    }

    fn agent(&self, child: std::process::Child) {
        let _ = self.jobs.send(ReapJob::Agent(child));
    }

    /// Wait until every job queued so far has finished, so no child
    /// outlives the window.
    fn drain(&self) {
        let (done, wait) = mpsc::channel();
        if self.jobs.send(ReapJob::Drain(done)).is_ok() {
            let _ = wait.recv();
        }
    }
}

/// Agent-mode state of one pane: the agent process owns the pane's bridge
/// and draws frames into its VT.
struct AgentPane {
    /// The pane whose bridge carries the agent's commands.
    bridge_pane: PaneId,
    /// Whether the agent has connected and said hello yet.
    status: AgentStatus,
}

/// Whether the agent of a pane has taken over yet.
#[derive(Clone, Copy, PartialEq, Eq)]
enum AgentStatus {
    /// The process was spawned and its pane already shows the agent VT,
    /// but the agent has not connected and said hello yet. It gives
    /// up waiting at `deadline`.
    Starting { deadline: Instant },
    /// The agent said hello: it owns the pane's input and frames.
    Running,
}

/// The extension id and program of the bundled agent companion.
const AGENT_ID: &str = "agent";
const AGENT_EXE: &str = "agent.exe";

/// The child `agent.exe --agent-mode` of one pane.
struct AgentChild {
    child: std::process::Child,
}

/// Starts the agent process; tests substitute it to simulate a failed launch
/// or return a stand-in child.
type AgentSpawn = Box<dyn FnMut(&CommandSpec) -> std::io::Result<std::process::Child>>;

/// Desktop shell that runs `agent.exe` for `--agent-mode`.
#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Start `agent.exe --agent-mode` as a child with no pty and no console:
/// only its bridge talks to tking.
fn spawn_agent_process(command: &CommandSpec) -> std::io::Result<std::process::Child> {
    let mut process = std::process::Command::new(&command.program);
    process
        .args(&command.args)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    if let Some(cwd) = &command.cwd {
        process.current_dir(cwd);
    }
    process.envs(command.env.iter().map(|(key, value)| (key, value)));
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        process.creation_flags(CREATE_NO_WINDOW);
    }
    process.spawn()
}

/// The find bar's state; the drawing data is rebuilt each frame.
struct Find {
    needle: String,
    focused: bool,
    running: bool,
    total: usize,
    selected: Option<usize>,
}

/// The active command suggestion popup over the focused terminal pane.
struct SuggestPopup {
    pane: PaneId,
    query: String,
    anchor_col: u16,
    anchor_row: u32,
    items: Vec<tking_core::Suggestion>,
    selected: usize,
}

/// A scrollbar thumb being dragged.
#[derive(Debug, Clone, Copy)]
struct ScrollbarDrag {
    pane: PaneId,
    /// Pointer y minus the thumb's top, in physical pixels.
    grab: f64,
}

/// What a pointer at `(x, y)` hits on a pane's scrollbar; `None` when the
/// bar is hidden or has no track.
fn scrollbar_hit_at(
    enabled: bool,
    has_overlay: bool,
    rect: Rect,
    bar: tking_vt_sys::Scrollbar,
    scale: f32,
    x: f64,
    y: f64,
) -> Option<(ScrollbarLayout, ScrollbarHit)> {
    if !scrollbar_visible(enabled, has_overlay) {
        return None;
    }
    let layout = scrollbar_layout(rect, bar.total, bar.offset, bar.len, scale)?;
    let hit = layout.hit(x, y)?;
    Some((layout, hit))
}

/// Whether a window is the main one or the quick terminal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Role {
    Main,
    Quick,
}

/// Where the quick terminal docks, in physical pixels.
#[derive(Debug, Clone, Copy)]
struct QuickPlacement {
    x: i32,
    y: i32,
    width: u32,
    height: u32,
}

/// The window operations `State` needs, so local tests can run the real
/// handlers on a headless host.
trait WindowHost {
    fn id(&self) -> WindowId;
    fn inner_size(&self) -> PhysicalSize<u32>;
    fn request_redraw(&self);
    fn set_title(&self, title: &str);
    fn set_visible(&self, visible: bool);
    fn is_visible(&self) -> Option<bool>;
    fn is_minimized(&self) -> Option<bool>;
    fn is_maximized(&self) -> bool;
    fn set_minimized(&self, minimized: bool);
    fn set_maximized(&self, maximized: bool);
    fn focus_window(&self);
    fn set_cursor(&self, icon: CursorIcon);
    fn set_outer_position(&self, position: PhysicalPosition<i32>);
    fn request_inner_size(&self, size: PhysicalSize<u32>) -> Option<PhysicalSize<u32>>;
    fn drag_window(&self) -> Result<(), ExternalError>;
    fn drag_resize_window(&self, direction: ResizeDirection) -> Result<(), ExternalError>;
}

impl WindowHost for Window {
    fn id(&self) -> WindowId {
        Window::id(self)
    }

    fn inner_size(&self) -> PhysicalSize<u32> {
        Window::inner_size(self)
    }

    fn request_redraw(&self) {
        Window::request_redraw(self);
    }

    fn set_title(&self, title: &str) {
        Window::set_title(self, title);
    }

    fn set_visible(&self, visible: bool) {
        Window::set_visible(self, visible);
    }

    fn is_visible(&self) -> Option<bool> {
        Window::is_visible(self)
    }

    fn is_minimized(&self) -> Option<bool> {
        Window::is_minimized(self)
    }

    fn is_maximized(&self) -> bool {
        Window::is_maximized(self)
    }

    fn set_minimized(&self, minimized: bool) {
        Window::set_minimized(self, minimized);
    }

    fn set_maximized(&self, maximized: bool) {
        Window::set_maximized(self, maximized);
    }

    fn focus_window(&self) {
        Window::focus_window(self);
    }

    fn set_cursor(&self, icon: CursorIcon) {
        Window::set_cursor(self, icon);
    }

    fn set_outer_position(&self, position: PhysicalPosition<i32>) {
        Window::set_outer_position(self, position);
    }

    fn request_inner_size(&self, size: PhysicalSize<u32>) -> Option<PhysicalSize<u32>> {
        Window::request_inner_size(self, size)
    }

    fn drag_window(&self) -> Result<(), ExternalError> {
        Window::drag_window(self)
    }

    fn drag_resize_window(&self, direction: ResizeDirection) -> Result<(), ExternalError> {
        Window::drag_resize_window(self, direction)
    }
}

/// Where background threads send their events: the winit loop, or the
/// channel of a headless test.
#[derive(Clone)]
enum Proxy {
    Event(EventLoopProxy<UserEvent>),
    #[cfg(test)]
    Channel(mpsc::Sender<UserEvent>),
}

impl Proxy {
    /// Sends an event; `false` when the receiving end is gone.
    fn send_event(&self, event: UserEvent) -> bool {
        match self {
            Proxy::Event(proxy) => proxy.send_event(event).is_ok(),
            #[cfg(test)]
            Proxy::Channel(tx) => tx.send(event).is_ok(),
        }
    }
}

/// One eased 0.0..=1.0 value that follows its target over a short transition.
#[derive(Debug, Clone, Copy, Default)]
struct Fade {
    value: f32,
    from: f32,
    target: f32,
    start: Option<Instant>,
}

impl Fade {
    fn new(value: f32) -> Fade {
        Fade {
            value,
            from: value,
            target: value,
            start: None,
        }
    }

    /// Aim at `target`; a change starts a transition from the value on screen.
    /// Without animation the value jumps to the target.
    fn retarget(&mut self, now: Instant, target: f32, animate: bool) {
        if !animate {
            self.value = target;
            self.from = target;
            self.target = target;
            self.start = None;
            return;
        }
        if (self.target - target).abs() < 0.0001 {
            return;
        }
        let current = self.sample(now);
        self.from = current;
        self.target = target;
        self.start = Some(now);
    }

    fn sample(&mut self, now: Instant) -> f32 {
        let Some(start) = self.start else {
            self.value = self.target;
            return self.value;
        };
        let elapsed = now.saturating_duration_since(start);
        if elapsed >= ANIMATION_DURATION {
            self.value = self.target;
            self.start = None;
            return self.value;
        }
        let t = elapsed.as_secs_f32() / ANIMATION_DURATION.as_secs_f32();
        let eased = 1.0 - (1.0 - t).powi(3);
        self.value = self.from + (self.target - self.from) * eased;
        self.value
    }

    fn animating(&self) -> bool {
        self.start.is_some()
    }
}

/// Hover, tab-switch and scrollbar transitions of one window.
#[derive(Debug, Default)]
struct Motion {
    tabs: Vec<Fade>,
    closes: Vec<Fade>,
    active: Vec<Fade>,
    new_tab: Fade,
    minimize: Fade,
    maximize: Fade,
    close: Fade,
    scrollbars: HashMap<PaneId, Fade>,
    scrollbar_hovers: HashMap<PaneId, Fade>,
    /// When the next animation frame is due while a transition runs.
    frame_at: Option<Instant>,
}

impl Motion {
    fn sync_header(
        &mut self,
        now: Instant,
        count: usize,
        active: usize,
        hover: Option<HeaderHit>,
        animate: bool,
    ) {
        if self.tabs.len() != count {
            self.tabs.resize_with(count, || Fade::new(0.0));
            self.closes.resize_with(count, || Fade::new(0.0));
            let old = self.active.len();
            self.active.resize_with(count, || Fade::new(0.0));
            for (index, fade) in self.active.iter_mut().enumerate().skip(old) {
                *fade = Fade::new(if index == active { 1.0 } else { 0.0 });
            }
        }
        for index in 0..count {
            let hovered = matches!(
                hover,
                Some(HeaderHit::Tab(hit) | HeaderHit::CloseTab(hit)) if hit == index
            );
            let close_hovered = hover == Some(HeaderHit::CloseTab(index));
            self.tabs[index].retarget(now, if hovered { 1.0 } else { 0.0 }, animate);
            self.closes[index].retarget(now, if close_hovered { 1.0 } else { 0.0 }, animate);
            self.active[index].retarget(now, if index == active { 1.0 } else { 0.0 }, animate);
        }
        self.new_tab.retarget(
            now,
            if hover == Some(HeaderHit::NewTab) {
                1.0
            } else {
                0.0
            },
            animate,
        );
        self.minimize.retarget(
            now,
            if hover == Some(HeaderHit::Caption(CaptionButton::Minimize)) {
                1.0
            } else {
                0.0
            },
            animate,
        );
        self.maximize.retarget(
            now,
            if hover == Some(HeaderHit::Caption(CaptionButton::Maximize)) {
                1.0
            } else {
                0.0
            },
            animate,
        );
        self.close.retarget(
            now,
            if hover == Some(HeaderHit::Caption(CaptionButton::Close)) {
                1.0
            } else {
                0.0
            },
            animate,
        );
    }

    fn sync_scrollbar(
        &mut self,
        pane: PaneId,
        now: Instant,
        visible: bool,
        hovered: bool,
        animate: bool,
    ) {
        self.scrollbars
            .entry(pane)
            .or_insert_with(|| Fade::new(0.0))
            .retarget(now, if visible { 1.0 } else { 0.0 }, animate);
        self.scrollbar_hovers
            .entry(pane)
            .or_insert_with(|| Fade::new(0.0))
            .retarget(now, if hovered { 1.0 } else { 0.0 }, animate);
    }

    fn retain_scrollbars(&mut self, panes: &[(PaneId, Rect)]) {
        self.scrollbars
            .retain(|pane, _| panes.iter().any(|(id, _)| id == pane));
        self.scrollbar_hovers
            .retain(|pane, _| panes.iter().any(|(id, _)| id == pane));
    }

    fn header_motion(&mut self, now: Instant) -> HeaderMotion {
        HeaderMotion {
            tabs: self.tabs.iter_mut().map(|fade| fade.sample(now)).collect(),
            closes: self
                .closes
                .iter_mut()
                .map(|fade| fade.sample(now))
                .collect(),
            active: self
                .active
                .iter_mut()
                .map(|fade| fade.sample(now))
                .collect(),
            new_tab: self.new_tab.sample(now),
            minimize: self.minimize.sample(now),
            maximize: self.maximize.sample(now),
            close: self.close.sample(now),
        }
    }

    fn scrollbar_motion(&mut self, panes: &[PaneId], now: Instant) -> HashMap<PaneId, (f32, f32)> {
        let mut out = HashMap::new();
        for pane in panes {
            let opacity = self.scrollbars.get_mut(pane).map_or(0.0, |f| f.sample(now));
            let hover = self
                .scrollbar_hovers
                .get_mut(pane)
                .map_or(0.0, |f| f.sample(now));
            out.insert(*pane, (opacity, hover));
        }
        out
    }

    fn animating(&self) -> bool {
        self.tabs.iter().any(Fade::animating)
            || self.closes.iter().any(Fade::animating)
            || self.active.iter().any(Fade::animating)
            || self.new_tab.animating()
            || self.minimize.animating()
            || self.maximize.animating()
            || self.close.animating()
            || self.scrollbars.values().any(Fade::animating)
            || self.scrollbar_hovers.values().any(Fade::animating)
    }
}

struct State {
    proxy: Proxy,
    owner: WindowOwner,
    role: Role,
    window: Arc<dyn WindowHost>,
    gpu: Option<SwapChain>,
    ui: Ui,
    workspace: Workspace,
    surfaces: HashMap<PaneId, Surface>,
    /// Background teardown of closed panes' processes.
    reaper: Reaper,
    /// The window and taskbar icons; the window uses them for its lifetime.
    _icons: (Option<HICON>, Option<HICON>),
    /// Where the panes are drawn, from the last layout pass.
    pane_rects: Vec<(PaneId, Rect)>,
    /// Where the header draws its parts, from the last layout pass.
    header_layout: HeaderLayout,
    /// What the pointer is over in the header.
    header_hover: Option<HeaderHit>,
    /// The pane whose scrollbar the pointer is over.
    scrollbar_hover: Option<PaneId>,
    /// Hover, tab-switch and scrollbar transitions.
    motion: Motion,
    /// The pointer shape the window currently shows.
    cursor_icon: CursorIcon,
    /// The last press in empty header space, for double-click maximize.
    header_click: Option<(Instant, PhysicalPosition<f64>)>,
    /// Drop the dummy `CursorMoved(0,0)` winit posts after a header drag.
    ignore_origin_cursor: bool,
    title: Option<String>,
    update: Option<Version>,
    /// The last fetched extension catalog, for the manager.
    catalog: Option<tking_core::Catalog>,
    /// What each pane runs.
    kinds: HashMap<PaneId, SurfaceRef>,
    /// Pane links waiting for the new extension pane to spawn.
    pending_links: HashMap<PaneId, PaneId>,
    /// Installed extension folders, refreshed after install and remove.
    installed: Vec<extensions::Installed>,
    /// Default keybinds from installed manifests; used after config bindings.
    extension_bindings: Vec<Binding>,
    /// Live extension bridges by pane.
    bridges: HashMap<PaneId, bridge::Bridge>,
    /// Panes in agent mode, keyed by the pane the frames appear in.
    agent_panes: HashMap<PaneId, AgentPane>,
    /// The agent process of each pane in agent mode.
    agent_children: HashMap<PaneId, AgentChild>,
    /// Environment the agent pane's bridge hands out; tests override it.
    agent_env: Option<Vec<(String, String)>>,
    /// Whether to start the agent process on entering agent mode; tests
    /// turn it off to drive the state by hand.
    spawn_agent: bool,
    /// Starts the agent process; tests replace it to simulate a failed launch.
    agent_spawn: Option<AgentSpawn>,
    /// How long a starting agent waits for hello; tests shorten it.
    #[cfg(test)]
    agent_connect_timeout: Option<Duration>,
    /// Agent-mode failures the user was told about; tests read them instead
    /// of a modal dialog.
    #[cfg(test)]
    agent_errors: Vec<String>,
    /// Paste dialogs tests would have shown; they record the request instead
    /// of opening a modal window.
    #[cfg(test)]
    paste_dialogs: Vec<String>,
    /// Answer the close confirmation dialog gives in tests; `None` shows
    /// the real dialog.
    #[cfg(test)]
    confirm_close_answer: Option<bool>,
    /// Why the last pane failed to start, when one did.
    launch_error: Option<String>,
    /// The last focused pane announced to extensions.
    last_focus: Option<PaneId>,
    mods: ModifiersState,
    config: Config,
    quit: bool,
    cursor: PhysicalPosition<f64>,
    dragging: bool,
    drag_moved: bool,
    press_cell: (u16, u32),
    press_pane: Option<PaneId>,
    click: Option<(Instant, PhysicalPosition<f64>, u8)>,
    dirty: bool,
    focused: bool,
    blink_visible: bool,
    blink_at: Instant,
    trace: bool,
    /// The find bar over the focused pane, when open.
    find: Option<Find>,
    /// The command suggestion popup over the focused pane, when open.
    suggest: Option<SuggestPopup>,
    /// A query dismissed with Escape, hidden until the query changes.
    suggest_dismissed: Option<(PaneId, String)>,
    /// Command frequencies and history per context.
    suggestions: tking_core::Suggestions,
    /// A search step is owed to the current frame.
    search_pending: bool,
    /// Ctrl is held over a link, so the pointer becomes a hand.
    link_hover: bool,
    /// Balloon notifications through one tray icon.
    notifier: notify::Notifier,
    /// The taskbar button's progress bar.
    taskbar: taskbar::Taskbar,
    /// The window handle, for the title bar colors on a reload.
    hwnd: isize,
    /// `--config-file`, or `None` for the default path.
    config_file: Option<PathBuf>,
    /// `--name=value` settings applied on every load.
    overrides: Vec<(String, String)>,
    /// The config files the last load depended on and their stamps.
    config_watch: ConfigWatch,
    /// Size and mtime of the extension folders, to notice an install done
    /// outside this window (the CLI, or another copy of tking).
    extensions_stamp: Vec<ConfigStamp>,
    /// When the next config and system-theme check is due.
    config_check_at: Instant,
    /// Whether Windows is in dark app mode.
    system_dark: bool,
    /// The last normal (non-maximized) window geometry, saved on exit.
    geometry: WindowGeometry,
    /// Saved working directories waiting for their restored pane to spawn.
    restore_cwds: HashMap<PaneId, String>,
    /// The scrollbar thumb being dragged, when any.
    scroll_drag: Option<ScrollbarDrag>,
    /// The clipboard the app copies to and pastes from; local tests hand in
    /// one in memory instead of the system clipboard.
    clipboard: Arc<dyn tking_core::Clipboard>,
}

impl State {
    fn new(
        event_loop: &ActiveEventLoop,
        proxy: EventLoopProxy<UserEvent>,
        cli: Cli,
        role: Role,
    ) -> Result<State, Box<dyn Error>> {
        let proxy = Proxy::Event(proxy);
        let quick = role == Role::Quick;
        let load = load_config_at(cli.config_file.as_deref(), &cli.overrides);
        let system_dark = crate::system_theme::is_dark();
        let mut config = load.config;
        config.resolve_system_theme(system_dark);
        let config_watch = ConfigWatch::new(load.watched);
        let suggestions = suggestions_path()
            .and_then(|path| tking_core::Suggestions::load(&path))
            .unwrap_or_default();
        let saved_state = if !quick && (config.save_window_state || config.session_restore) {
            state_path().and_then(|path| tking_core::state::load(&path))
        } else {
            None
        };
        let saved_window = config
            .save_window_state
            .then(|| saved_state.as_ref().and_then(|state| state.window))
            .flatten();
        let placement = quick.then(quick_placement);
        let mut attributes = Window::default_attributes()
            .with_title(&config.title)
            .with_decorations(false)
            .with_transparent(true)
            .with_no_redirection_bitmap(true);
        if let Some(placement) = placement {
            attributes = attributes
                .with_inner_size(PhysicalSize::new(placement.width, placement.height))
                .with_position(PhysicalPosition::new(placement.x, placement.y))
                .with_visible(false)
                .with_skip_taskbar(true);
        } else if let Some(saved) = saved_window {
            attributes = attributes
                .with_inner_size(PhysicalSize::new(saved.width, saved.height))
                .with_position(PhysicalPosition::new(saved.x, saved.y));
        }
        let window = Arc::new(event_loop.create_window(attributes)?);
        window.set_ime_allowed(true);
        let scale = window.scale_factor() as f32;
        let mut ui = Ui::new(ui_config(&config, scale))?;
        if quick {
            ui.set_header_height(0);
        }
        ui.set_background_image(load_background(config.background_image.as_deref()));

        let (default_width, grid_height) = ui.grid_area_size(INITIAL_COLS, INITIAL_ROWS);
        let default_height = grid_height.saturating_add(ui.header_height());
        let (min_width, min_grid_height) = ui.grid_area_size(2, 2);

        let hwnd = match window.window_handle()?.as_raw() {
            RawWindowHandle::Win32(handle) => handle.hwnd.get(),
            _ => return Err("the window has no Win32 handle".into()),
        };
        let fitted = saved_window.and_then(|saved| {
            let work = monitor_work_area(
                saved.x,
                saved.y,
                saved.x.saturating_add(saved.width as i32),
                saved.y.saturating_add(saved.height as i32),
            )?;
            tking_core::state::fit_to_work_area(
                &saved,
                work,
                min_width,
                min_grid_height.saturating_add(ui.header_height()),
            )
        });
        let (width, height) = match placement {
            Some(placement) => (placement.width, placement.height),
            None => match fitted {
                Some(fitted) => {
                    let _ =
                        window.request_inner_size(PhysicalSize::new(fitted.width, fitted.height));
                    window.set_outer_position(PhysicalPosition::new(fitted.x, fitted.y));
                    if fitted.maximized {
                        window.set_maximized(true);
                    }
                    (fitted.width, fitted.height)
                }
                None => {
                    let _ =
                        window.request_inner_size(PhysicalSize::new(default_width, default_height));
                    (default_width, default_height)
                }
            },
        };
        let position = match placement {
            Some(placement) => PhysicalPosition::new(placement.x, placement.y),
            None => window
                .outer_position()
                .unwrap_or(PhysicalPosition::new(0, 0)),
        };
        let geometry = WindowGeometry {
            x: position.x,
            y: position.y,
            width,
            height,
            maximized: false,
        };
        titlebar::set_dark(hwnd, config.theme.is_dark());
        titlebar::set_colors(hwnd, config.theme.background, config.theme.foreground);
        if !quick {
            titlebar::set_rounded(hwnd);
            titlebar::set_shadow(hwnd);
        }
        titlebar::set_blur(hwnd, config.background_blur);
        let icons = icon::apply(hwnd);
        let notifier = notify::Notifier::new(hwnd, icons.1);
        let taskbar = taskbar::Taskbar::new(hwnd);
        let gpu = SwapChain::new(hwnd, width, height)?;
        let header_layout = ui.header_layout(width, 1);

        let (mut workspace, restore_cwds, restored_kinds) = if quick {
            (Workspace::new().0, HashMap::new(), HashMap::new())
        } else {
            match saved_state
                .as_ref()
                .and_then(|state| state.workspace.as_ref())
                .filter(|_| config.session_restore)
                .and_then(Workspace::restore)
            {
                Some(restored) => (
                    restored.workspace,
                    restored
                        .cwds
                        .into_iter()
                        .filter_map(|(pane, cwd)| cwd.map(|cwd| (pane, cwd)))
                        .collect(),
                    restored.kinds.into_iter().collect(),
                ),
                None => {
                    let (workspace, _) = Workspace::new();
                    (workspace, HashMap::new(), HashMap::new())
                }
            }
        };
        if cli.new_tab && !quick {
            workspace.new_tab();
        }
        // Extension surfaces are overlay panes; the saved state only records
        // what each leaf runs, so the flag comes back from the kind.
        for (pane, kind) in &restored_kinds {
            if kind.extension_id().is_some() {
                workspace.set_floating(*pane, true);
            }
        }
        let window: Arc<dyn WindowHost> = window;
        let mut state = State {
            proxy,
            owner: WindowOwner::new(),
            role,
            window,
            gpu: Some(gpu),
            ui,
            workspace,
            surfaces: HashMap::new(),
            reaper: Reaper::new(),
            _icons: icons,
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
            kinds: restored_kinds,
            pending_links: HashMap::new(),
            installed: Vec::new(),
            extension_bindings: Vec::new(),
            extensions_stamp: Vec::new(),
            bridges: HashMap::new(),
            agent_panes: HashMap::new(),
            agent_children: HashMap::new(),
            agent_env: None,
            spawn_agent: true,
            agent_spawn: None,
            #[cfg(test)]
            agent_connect_timeout: None,
            #[cfg(test)]
            agent_errors: Vec::new(),
            #[cfg(test)]
            paste_dialogs: Vec::new(),
            #[cfg(test)]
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
            trace: std::env::var_os("TKING_TRACE").is_some(),
            find: None,
            suggest: None,
            suggest_dismissed: None,
            suggestions,
            search_pending: false,
            link_hover: false,
            notifier,
            taskbar,
            hwnd,
            config_file: cli.config_file,
            overrides: cli.overrides,
            config_watch,
            config_check_at: Instant::now() + CONFIG_POLL,
            system_dark,
            geometry,
            restore_cwds,
            scroll_drag: None,
            clipboard: Arc::new(SystemClipboard),
        };
        state.reload_extensions();
        state.apply_layout();
        if state.surfaces.is_empty() {
            return Err(state
                .launch_error
                .take()
                .unwrap_or_else(|| "no terminal could be started".to_owned())
                .into());
        }
        state.launch_error = None;

        if !quick && state.config.update_check {
            let url = state.config.update_url.clone();
            let update_proxy = state.proxy.clone();
            std::thread::spawn(move || {
                if let Ok(Some(update)) = update::check(&url) {
                    let _ = update_proxy.send_event(UserEvent::Update(update));
                }
            });
        }

        Ok(state)
    }

    fn pane_target(&self, pane: PaneId) -> PaneTarget {
        PaneTarget {
            owner: self.owner,
            pane,
        }
    }

    fn user_event(&mut self, event: UserEvent) {
        match event {
            UserEvent::Pane(target, event) => {
                if target.owner != self.owner {
                    return;
                }
                let pane = target.pane;
                match event {
                    PaneEvent::Output(bytes) => {
                        let Some(surface) = self.surfaces.get_mut(&pane) else {
                            return;
                        };
                        let visible = surface.hidden_shell.is_none();
                        let session = surface.pty_session_mut();
                        session.feed(&bytes);
                        let events = session.take_events();
                        let update_window = visible || !events.is_empty();
                        self.handle_events(pane, events);
                        if !update_window {
                            return;
                        }
                        if visible && self.find.is_some() {
                            self.search_pending = true;
                        }
                    }
                    PaneEvent::Exited => {
                        let Some(surface) = self.surfaces.get_mut(&pane) else {
                            return;
                        };
                        surface.exited = true;
                    }
                    PaneEvent::Bridge { request, reply } => {
                        self.handle_bridge(pane, request, reply)
                    }
                    PaneEvent::BridgeClosed => self.bridge_closed(pane),
                    PaneEvent::BridgeCommand(command) => {
                        if !self.bridges.contains_key(&pane) {
                            return;
                        }
                        self.handle_bridge_command(pane, command);
                    }
                }
            }
            UserEvent::Update(update) => {
                self.update = Some(update.latest);
                self.update_title();
                if self.config.auto_update && self.role == Role::Main {
                    let url = self.config.update_url.clone();
                    let proxy = self.proxy.clone();
                    std::thread::spawn(move || match update::prepare(&url) {
                        Ok(Some(ready)) => {
                            let _ = proxy.send_event(UserEvent::UpdateReady(ready));
                        }
                        Ok(None) => {}
                        Err(err) => eprintln!("tking: update download failed: {err}"),
                    });
                }
            }
            UserEvent::UpdateReady(ready) => self.prompt_update(ready),
            UserEvent::Catalog(result) => self.catalog_ready(result),
            UserEvent::ExtensionOp(op) => self.extension_op(op),
            UserEvent::Instance(command) => match command {
                InstanceCommand::Activate => self.activate_window(),
                InstanceCommand::NewTab => {
                    self.new_tab();
                    self.activate_window();
                }
            },
            UserEvent::ToggleQuickTerminal => {}
        }
        self.dirty = true;
        self.window.request_redraw();
    }

    fn bridge_closed(&mut self, pane: PaneId) {
        // A closed notification from a bridge this pane has already
        // replaced must not take the fresh one down.
        if self
            .bridges
            .get(&pane)
            .is_some_and(|bridge| bridge.is_closed())
        {
            self.bridges.remove(&pane);
            // The agent died while the pane was still in agent mode
            // (crash, killed, pipe gone): unfreeze the shell.
            if let Some(agent) = self.agent_panes.get(&pane) {
                let before_hello = matches!(agent.status, AgentStatus::Starting { .. });
                self.leave_agent_mode(pane);
                if before_hello {
                    self.agent_error("The agent closed its connection before connecting.");
                }
            }
        }
    }

    /// Apply what the terminal reported for `pane`.
    fn handle_events(&mut self, pane: PaneId, events: Vec<SessionEvent>) {
        for event in events {
            match event {
                SessionEvent::Bell => {
                    if self.config.bell {
                        beep();
                    }
                }
                SessionEvent::Reset => {
                    if let Some(surface) = self.surfaces.get_mut(&pane) {
                        surface.progress = None;
                    }
                    if pane == self.workspace.focused_pane() && self.config.progress_style {
                        self.taskbar.set(ProgressState::Remove, None);
                    }
                }
                SessionEvent::Notification { title, body } => {
                    if self.config.desktop_notifications {
                        let title = if title.trim().is_empty() {
                            "tking".to_owned()
                        } else {
                            title
                        };
                        self.notifier.show(&title, &body);
                    }
                }
                SessionEvent::Progress { state, percent } => {
                    let focused = pane == self.workspace.focused_pane();
                    if let Some(surface) = self.surfaces.get_mut(&pane) {
                        surface.progress = Some((state, percent));
                    }
                    if focused && self.config.progress_style {
                        self.taskbar.set(state, percent);
                    }
                }
                SessionEvent::CommandFinished {
                    exit,
                    duration,
                    command,
                } => {
                    let ms = duration.as_millis() as u64;
                    if let Some(surface) = self.surfaces.get_mut(&pane) {
                        surface.last_command = Some((command.clone(), exit, ms));
                    }
                    let is_shell = self
                        .surfaces
                        .get(&pane)
                        .is_some_and(|surface| matches!(surface.kind, SurfaceRef::Shell));
                    if is_shell && !command.trim().is_empty() {
                        self.suggestions
                            .record(tking_core::TERMINAL_CONTEXT, &command);
                        self.save_suggestions();
                    }
                    self.emit_event(
                        "command_finished",
                        Value::Object(vec![
                            ("pane".to_owned(), Value::Number(pane.0 as f64)),
                            ("command".to_owned(), Value::String(command.clone())),
                            ("exit".to_owned(), Value::Number(exit as f64)),
                            ("duration_ms".to_owned(), Value::Number(ms as f64)),
                        ]),
                    );
                    if duration < self.config.notify_on_command_finish_after
                        || !self.config.notify_on_command_finish.wants(self.focused)
                    {
                        continue;
                    }
                    let (title, body) = finished_notification(exit, duration, &command);
                    self.notifier.show(&title, &body);
                }
            }
        }
    }

    /// Mirror the focused pane's progress onto the taskbar.
    fn sync_taskbar(&mut self) {
        if !self.config.progress_style {
            return;
        }
        let pane = self.workspace.focused_pane();
        match self
            .surfaces
            .get(&pane)
            .and_then(|surface| surface.progress)
        {
            Some((state, percent)) => self.taskbar.set(state, percent),
            None => self.taskbar.set(ProgressState::Remove, None),
        }
    }

    fn modifiers_changed(&mut self, modifiers: Modifiers) {
        self.mods = modifiers.state();
        self.update_link_hover();
        self.update_cursor();
    }

    fn focused(&mut self, focused: bool) {
        self.focused = focused;
        if !focused {
            self.mods = ModifiersState::empty();
        } else {
            // An install or a removal from another process lands here first:
            // the window has been in the background while it happened.
            self.reload_extensions();
        }
        self.show_cursor(true);
        self.sync_taskbar();
        self.refresh();
    }

    fn show_cursor(&mut self, visible: bool) {
        if self.blink_visible == visible {
            return;
        }
        self.blink_visible = visible;
        self.ui.set_cursor_visible(visible);
        self.dirty = true;
        self.window.request_redraw();
    }

    fn cursor_blinks(&mut self) -> bool {
        let pane = self.workspace.focused_pane();
        let Some(surface) = self.surfaces.get_mut(&pane) else {
            return false;
        };
        let Ok(render) = surface.session.render_mut() else {
            return false;
        };
        render
            .cursor()
            .ok()
            .flatten()
            .is_some_and(|cursor| cursor.visible && cursor.blinking && cursor.in_viewport)
    }

    /// Advance hover, tab-switch and scrollbar transitions to `now`.
    fn sync_motion(&mut self, now: Instant) {
        let animate = self.config.animations;
        self.motion.sync_header(
            now,
            self.workspace.tab_count(),
            self.workspace.active_index(),
            self.header_hover,
            animate,
        );
        let has_overlay = self.has_overlay();
        let shown = scrollbar_visible(self.config.scrollbar, has_overlay);
        let scale = self.ui.scale();
        let targets: Vec<(PaneId, bool, bool)> = self
            .pane_rects
            .iter()
            .map(|(pane, rect)| {
                let visible = shown
                    && self.surfaces.get(pane).is_some_and(|surface| {
                        surface.session.scrollbar().is_ok_and(|bar| {
                            scrollbar_layout(*rect, bar.total, bar.offset, bar.len, scale).is_some()
                        })
                    });
                (
                    *pane,
                    visible,
                    self.scrollbar_hover == Some(*pane) && visible,
                )
            })
            .collect();
        for (pane, visible, hovered) in targets {
            // A floating pane hides every scrollbar at once: no fade may paint
            // a bar over the overlay pane.
            self.motion
                .sync_scrollbar(pane, now, visible, hovered, animate && !has_overlay);
        }
        self.motion.retain_scrollbars(&self.pane_rects);
    }

    fn about_to_wait(&mut self) -> Option<Instant> {
        self.poll_config();
        self.poll_agent_starts();
        let agent_wake = self.agent_start_wake();
        if self.search_pending {
            self.window.request_redraw();
            return Some(Instant::now() + Duration::from_millis(1));
        }
        let mut wake = self.config_check_at;
        if self.focused && self.cursor_blinks() {
            let now = Instant::now();
            if now >= self.blink_at {
                self.blink_at = now + BLINK_INTERVAL;
                self.show_cursor(!self.blink_visible);
            }
            wake = wake.min(self.blink_at);
        } else {
            self.show_cursor(true);
        }
        if let Some(at) = agent_wake {
            wake = wake.min(at);
        }
        if let Some(at) = self.motion.frame_at {
            let now = Instant::now();
            if now >= at {
                self.dirty = true;
                self.window.request_redraw();
                self.motion.frame_at = Some(now + ANIMATION_FRAME);
            }
            if let Some(at) = self.motion.frame_at {
                wake = wake.min(at);
            }
        }
        Some(wake)
    }

    /// Notice an agent that exited before hello or took too long to connect:
    /// the pane goes back to its visible shell with an error.
    fn poll_agent_starts(&mut self) {
        let now = Instant::now();
        let mut failed = Vec::new();
        for (&pane, agent) in &self.agent_panes {
            let AgentStatus::Starting { deadline } = agent.status else {
                continue;
            };
            if now >= deadline {
                failed.push((pane, "The agent did not connect in time.".to_owned()));
                continue;
            }
            if let Some(child) = self.agent_children.get_mut(&pane) {
                match child.child.try_wait() {
                    Ok(Some(status)) => failed.push((
                        pane,
                        format!("The agent exited before connecting ({status})."),
                    )),
                    Ok(None) => {}
                    Err(err) => {
                        failed.push((pane, format!("The agent exited before connecting: {err}.")))
                    }
                }
            }
        }
        for (pane, message) in failed {
            self.leave_agent_mode(pane);
            self.agent_error(&message);
        }
    }

    /// When the loop must wake to check a starting agent's process again or
    /// to time out its hello.
    fn agent_start_wake(&self) -> Option<Instant> {
        let poll = Instant::now() + AGENT_START_POLL;
        self.agent_panes
            .values()
            .filter_map(|agent| match agent.status {
                AgentStatus::Starting { deadline } => Some(deadline.min(poll)),
                AgentStatus::Running => None,
            })
            .min()
    }

    /// Re-read the config files and the system theme once a second.
    fn poll_config(&mut self) {
        let now = Instant::now();
        if now < self.config_check_at {
            return;
        }
        self.config_check_at = now + CONFIG_POLL;
        let dark = crate::system_theme::is_dark();
        let system_changed = dark != self.system_dark;
        self.system_dark = dark;
        let files_changed = self.config_watch.changed();
        let extensions = extensions_stamp();
        let extensions_changed = extensions != self.extensions_stamp;
        self.extensions_stamp = extensions;
        if files_changed || system_changed {
            self.reload_config();
        }
        if extensions_changed {
            self.reload_extensions();
        }
    }

    /// Re-read the files and apply what changed; a broken file keeps the
    /// running config and has already printed its errors.
    fn reload_config(&mut self) {
        let path = self.config_file.as_deref();
        let default = config_path();
        if let Some(config) = reload_config_from(
            &mut self.config_watch,
            path,
            default.as_deref(),
            &self.overrides,
        ) {
            self.apply_config(config);
        }
    }

    /// Apply a reloaded config, touching only what changed.
    fn apply_config(&mut self, mut config: Config) {
        config.resolve_system_theme(self.system_dark);
        let old = std::mem::replace(&mut self.config, config);
        let new = self.config.clone();

        if old.font_size != new.font_size
            || old.font_families != new.font_families
            || old.font_family_bold != new.font_family_bold
            || old.font_family_italic != new.font_family_italic
            || old.font_family_bold_italic != new.font_family_bold_italic
            || old.font_features != new.font_features
        {
            let font = UiFont {
                font_size: new.font_size,
                font_families: new.font_families.clone(),
                font_family_bold: new.font_family_bold.clone(),
                font_family_italic: new.font_family_italic.clone(),
                font_family_bold_italic: new.font_family_bold_italic.clone(),
                font_features: new.font_features.clone(),
            };
            if let Err(err) = self.ui.set_font(font) {
                eprintln!("tking: {err}");
            }
        }
        if old.padding() != new.padding() {
            self.ui.set_padding(new.padding());
        }
        if old.theme != new.theme {
            self.ui.set_colors(
                new.theme.background,
                new.theme.foreground,
                Some(new.theme.selection_background),
                Some(new.theme.selection_foreground),
                new.theme.cursor_text,
            );
            titlebar::set_dark(self.hwnd, new.theme.is_dark());
            titlebar::set_colors(self.hwnd, new.theme.background, new.theme.foreground);
            for session in self.surfaces.values_mut().flat_map(Surface::sessions_mut) {
                if let Err(err) = session.apply_theme(&new.theme) {
                    eprintln!("tking: {err}");
                }
            }
            self.emit_event("theme_changed", theme_value(&new.theme));
        }
        if old.cursor_style != new.cursor_style || old.cursor_blink != new.cursor_blink {
            for session in self.surfaces.values_mut().flat_map(Surface::sessions_mut) {
                if let Err(err) = session.set_cursor(new.cursor_style, new.cursor_blink) {
                    eprintln!("tking: {err}");
                }
            }
        }
        if old.scrollback_lines != new.scrollback_lines {
            for session in self.surfaces.values_mut().flat_map(Surface::sessions_mut) {
                if let Err(err) = session.set_scrollback_lines(new.scrollback_lines) {
                    eprintln!("tking: {err}");
                }
            }
        }
        if old.kitty_graphics != new.kitty_graphics {
            for session in self.surfaces.values_mut().flat_map(Surface::sessions_mut) {
                if let Err(err) = session.set_kitty_graphics(new.kitty_graphics) {
                    eprintln!("tking: {err}");
                }
            }
        }
        if old.clipboard_read != new.clipboard_read || old.clipboard_write != new.clipboard_write {
            let policy = ClipboardPolicy {
                write: new.clipboard_write,
                read: new.clipboard_read,
            };
            let clipboard = Arc::clone(&self.clipboard);
            for session in self.surfaces.values_mut().flat_map(Surface::sessions_mut) {
                if let Err(err) = session.set_clipboard(Arc::clone(&clipboard), policy) {
                    eprintln!("tking: {err}");
                }
            }
        }
        if old.title != new.title {
            self.title = None;
            self.window.set_title(&new.title);
        }
        if old.title_from_shell != new.title_from_shell {
            self.title = None;
        }
        if old.background_opacity != new.background_opacity {
            self.ui.set_background_opacity(new.background_opacity);
        }
        if old.background_image_opacity != new.background_image_opacity {
            self.ui
                .set_background_image_opacity(new.background_image_opacity);
        }
        if old.background_image != new.background_image {
            self.ui
                .set_background_image(load_background(new.background_image.as_deref()));
        }
        if old.background_blur != new.background_blur {
            titlebar::set_blur(self.hwnd, new.background_blur);
        }
        self.apply_layout();
        self.refresh();
    }

    fn key(&mut self, event: winit::event::KeyEvent) {
        if event.state == ElementState::Pressed {
            if self.find_bar_key(&event) {
                return;
            }
            if self.suggestion_key(&event) {
                return;
            }
            let mods = input::modifiers(self.mods);
            if !event.repeat
                && let Some(key) = input::pressed_code(&event).map(input::ghostty_key)
                && self.run_chord(key, mods)
            {
                return;
            }
        }
        self.route_key(input::key_input(&event, self.mods));
    }

    /// Run the binding for `key` with `mods`, if any; `true` when the chord
    /// was consumed instead of reaching the program.
    fn run_chord(&mut self, key: GhosttyKey, mods: GhosttyMods) -> bool {
        let Some(action) = self.binding_for(key, mods) else {
            return false;
        };
        self.run_binding(action, key, mods)
    }

    /// Run a bound chord's action; `false` lets the chord go to the program.
    fn run_binding(&mut self, action: Action, key: GhosttyKey, mods: GhosttyMods) -> bool {
        if action == Action::Copy && copy_passes(key, mods, self.focused_has_selection()) {
            return false;
        }
        self.perform(action);
        true
    }

    /// Whether the focused pane has a selection.
    fn focused_has_selection(&self) -> bool {
        self.surfaces
            .get(&self.workspace.focused_pane())
            .is_some_and(|surface| surface.session.has_selection())
    }

    /// Send one key to the focused pane: an agent-mode pane gets
    /// `agent.input {kind:"key"}`, a terminal pane feeds its VT encoder.
    /// Returns whether the key was delivered.
    fn route_key(&mut self, input: KeyInput) -> bool {
        let pane = self.workspace.focused_pane();
        if self.agent_panes.contains_key(&pane) {
            if self.agent_target(pane).is_some() {
                self.agent_input(pane, crate::agent_input::key_command(&input));
            }
            return true;
        }
        if let Some(surface) = self.surfaces.get_mut(&pane)
            && let Err(err) = surface.session.key(&input)
        {
            eprintln!("tking: {err}");
            return false;
        }
        true
    }

    /// The bridge that carries user input for `pane` while it is in
    /// agent-mode, with a live agent on the other end.
    fn agent_target(&self, pane: PaneId) -> Option<PaneId> {
        let agent = self.agent_panes.get(&pane)?;
        if agent.status != AgentStatus::Running {
            return None;
        }
        Some(agent.bridge_pane)
    }

    /// Queue one `agent.input` line for the agent that owns `pane`.
    fn agent_input(&mut self, pane: PaneId, line: Value) {
        if let Some(target) = self.agent_target(pane)
            && let Some(entry) = self.bridges.get(&target)
        {
            entry.send_command(line);
        }
    }

    /// Let the find bar own typed text and its three keys.
    ///
    /// Chords with ctrl, alt or super still reach the binding table, so the
    /// rest of the window keeps working while the bar is focused.
    fn find_bar_key(&mut self, event: &winit::event::KeyEvent) -> bool {
        let Some(find) = self.find.as_ref() else {
            return false;
        };
        if !find.focused {
            return false;
        }
        let mods = input::modifiers(self.mods);
        if mods
            & (tking_vt_sys::GHOSTTY_MODS_CTRL
                | tking_vt_sys::GHOSTTY_MODS_ALT
                | tking_vt_sys::GHOSTTY_MODS_SUPER)
            != 0
        {
            return false;
        }
        let shift = mods & tking_vt_sys::GHOSTTY_MODS_SHIFT != 0;
        let key = input::pressed_code(event).map(input::ghostty_key);
        match key {
            Some(tking_core::GhosttyKey::Escape) => {
                self.close_find();
                true
            }
            Some(tking_core::GhosttyKey::Enter) => {
                let direction = if shift {
                    SearchDirection::Previous
                } else {
                    SearchDirection::Next
                };
                self.navigate_find(direction);
                true
            }
            Some(tking_core::GhosttyKey::Backspace) => {
                if let Some(find) = self.find.as_mut() {
                    find.needle.pop();
                }
                self.restart_search();
                true
            }
            _ => {
                let Some(text) = event.text.as_deref().filter(|text| !text.is_empty()) else {
                    return false;
                };
                if text.chars().any(char::is_control) {
                    return false;
                }
                if let Some(find) = self.find.as_mut() {
                    find.needle.push_str(text);
                }
                self.restart_search();
                true
            }
        }
    }

    fn suggestion_key(&mut self, event: &winit::event::KeyEvent) -> bool {
        let Some(popup) = self.suggest.as_ref() else {
            return false;
        };
        let pane = popup.pane;
        let query = popup.query.clone();
        let key = input::pressed_code(event).map(input::ghostty_key);
        match suggest_action(input::modifiers(self.mods), key) {
            Some(SuggestAction::Accept) => {
                self.accept_suggestion();
                true
            }
            Some(SuggestAction::Move(delta)) => {
                self.move_suggestion(delta);
                true
            }
            Some(SuggestAction::Dismiss) => {
                self.suggest_dismissed = Some((pane, query));
                self.clear_suggestions();
                true
            }
            None => false,
        }
    }

    fn clear_suggestions(&mut self) {
        if self.suggest.take().is_some() {
            self.dirty = true;
            self.window.request_redraw();
        }
    }

    fn accept_suggestion(&mut self) {
        let Some(popup) = self.suggest.take() else {
            return;
        };
        let Some(item) = popup.items.get(popup.selected) else {
            return;
        };
        let text = item.text.clone();
        self.suggest_dismissed = Some((popup.pane, text.clone()));
        if let Some(surface) = self.surfaces.get_mut(&popup.pane)
            && let Err(err) = surface.session.replace_input(&text)
        {
            eprintln!("tking: {err}");
        }
        self.dirty = true;
        self.window.request_redraw();
    }

    fn move_suggestion(&mut self, delta: isize) {
        let Some(popup) = self.suggest.as_mut() else {
            return;
        };
        let len = popup.items.len();
        if len == 0 {
            return;
        }
        let next = popup.selected as isize + delta;
        popup.selected = if next < 0 {
            len - 1
        } else if next >= len as isize {
            0
        } else {
            next as usize
        };
        self.dirty = true;
        self.window.request_redraw();
    }

    fn refresh_suggestions(&mut self) {
        let pane = self.workspace.focused_pane();
        let Some(surface) = self.surfaces.get_mut(&pane) else {
            self.clear_suggestions();
            return;
        };
        let is_shell = matches!(surface.kind, SurfaceRef::Shell);
        if !is_shell {
            self.clear_suggestions();
            return;
        }
        let Some((query, col, row)) = surface.session.input_text() else {
            self.clear_suggestions();
            return;
        };
        if query.trim().is_empty()
            || self.suggest_dismissed.as_ref() == Some(&(pane, query.clone()))
        {
            self.clear_suggestions();
            return;
        }
        let mut items = self
            .suggestions
            .suggest(tking_core::TERMINAL_CONTEXT, &query);
        items.truncate(MAX_SUGGESTIONS);
        if items.is_empty() {
            self.clear_suggestions();
            return;
        }
        let find_pane = self.find.as_ref().and_then(|_| self.find_rect(pane));
        if !self.pane_rects.iter().any(|&(id, rect)| {
            id == pane
                && self
                    .ui
                    .suggestion_popup_layout(rect, col, row, items.len(), find_pane)
                    .is_some()
        }) {
            self.clear_suggestions();
            return;
        }
        let selected = self
            .suggest
            .as_ref()
            .filter(|old| old.pane == pane && old.query == query)
            .map_or(0, |old| old.selected.min(items.len() - 1));
        let changed = match &self.suggest {
            Some(old) => {
                old.pane != pane
                    || old.query != query
                    || old.selected != selected
                    || old.items != items
                    || old.anchor_col != col
                    || old.anchor_row != row
            }
            None => true,
        };
        if changed {
            self.suggest = Some(SuggestPopup {
                pane,
                query,
                anchor_col: col,
                anchor_row: row,
                items,
                selected,
            });
            self.dirty = true;
        }
    }

    fn save_suggestions(&self) {
        let Some(path) = suggestions_path() else {
            return;
        };
        if let Err(err) = self.suggestions.save(&path) {
            eprintln!("tking: {}: {err}", path.display());
        }
    }

    fn binding_for(&self, key: GhosttyKey, mods: GhosttyMods) -> Option<Action> {
        if let Some(action) = self.config.action_for(key, mods) {
            return Some(action);
        }
        let candidate = self
            .extension_bindings
            .iter()
            .find(|binding| !binding.global && binding.key == key && binding.mods == mods)?;
        if self
            .config
            .bindings
            .iter()
            .any(|binding| binding.action == candidate.action)
        {
            return None;
        }
        Some(candidate.action.clone())
    }

    fn perform(&mut self, action: Action) {
        match action {
            Action::Paste => self.paste_from_clipboard(),
            Action::Copy => self.copy_selection(),
            Action::ScrollPageUp => self.scroll_focused_page(-1),
            Action::ScrollPageDown => self.scroll_focused_page(1),
            Action::ScrollLines(lines) => self.scroll_focused(lines),
            Action::ScrollTop => self.scroll_focused_top(),
            Action::ScrollBottom => self.scroll_focused_bottom(),
            Action::IncreaseFontSize(step) => self.set_font_size(self.ui.font_size() + step),
            Action::DecreaseFontSize(step) => self.set_font_size(self.ui.font_size() - step),
            Action::ResetFontSize => self.set_font_size(self.config.font_size),
            Action::NewTab => self.new_tab(),
            Action::CloseSurface => self.close_focused_surface(),
            Action::NewSplit(axis) => self.new_split(axis),
            Action::GotoSplit(direction) => self.goto_split(direction),
            Action::ResizeSplit(direction, cells) => self.resize_split(direction, cells),
            Action::ToggleSplitZoom => {
                self.workspace.toggle_zoom();
                self.apply_layout();
                self.refresh();
            }
            Action::ToggleAgentMode => self.toggle_agent_mode(),
            Action::GotoTab(number) => {
                if self.workspace.goto_tab(number) {
                    self.after_tab_change();
                }
            }
            Action::LastTab => {
                if self.workspace.last_tab() {
                    self.after_tab_change();
                }
            }
            Action::NextTab => {
                if self.workspace.next_tab() {
                    self.after_tab_change();
                }
            }
            Action::PreviousTab => {
                if self.workspace.previous_tab() {
                    self.after_tab_change();
                }
            }
            Action::Search => self.toggle_find(),
            Action::NavigateSearch(direction) => self.navigate_find(direction),
            Action::EndSearch => self.close_find(),
            Action::JumpToPrompt(delta) => self.jump_prompt(delta),
            Action::ReloadConfig => self.reload_config(),
            Action::ToggleQuickTerminal => {}
            Action::ShowExtensions => self.show_extensions(),
            Action::Extension(name) => self.toggle_extension(&name),
            Action::Quit => self.quit = true,
        }
    }

    fn toggle_find(&mut self) {
        if self.find.as_ref().is_some_and(|find| find.focused) {
            self.close_find();
            return;
        }
        match self.find.as_mut() {
            Some(find) => find.focused = true,
            None => {
                self.find = Some(Find {
                    needle: String::new(),
                    focused: true,
                    running: false,
                    total: 0,
                    selected: None,
                });
            }
        }
        self.refresh();
    }

    fn close_find(&mut self) {
        if self.find.take().is_none() {
            return;
        }
        self.search_pending = false;
        let pane = self.workspace.focused_pane();
        if let Some(surface) = self.surfaces.get_mut(&pane)
            && let Err(err) = surface.session.search_clear()
        {
            eprintln!("tking: {err}");
        }
        self.refresh();
    }

    fn restart_search(&mut self) {
        let Some(needle) = self.find.as_ref().map(|find| find.needle.clone()) else {
            return;
        };
        let pane = self.workspace.focused_pane();
        let Some(surface) = self.surfaces.get_mut(&pane) else {
            return;
        };
        if let Err(err) = surface.session.search_set(&needle) {
            eprintln!("tking: {err}");
            return;
        }
        self.sync_find_progress();
        self.search_pending = true;
        self.refresh();
    }

    fn sync_find_progress(&mut self) {
        if self.find.is_none() {
            return;
        }
        let pane = self.workspace.focused_pane();
        let Some(surface) = self.surfaces.get(&pane) else {
            return;
        };
        let Ok(progress) = surface.session.search_progress() else {
            return;
        };
        if let Some(find) = self.find.as_mut() {
            find.total = progress.total;
            find.selected = progress.selected;
            find.running = progress.running;
        }
    }

    fn navigate_find(&mut self, direction: SearchDirection) {
        let pane = self.workspace.focused_pane();
        let Some(surface) = self.surfaces.get_mut(&pane) else {
            return;
        };
        match surface.session.search_navigate(direction) {
            Ok(progress) => {
                if let Some(find) = self.find.as_mut() {
                    find.total = progress.total;
                    find.selected = progress.selected;
                    find.running = progress.running;
                }
            }
            Err(err) => eprintln!("tking: {err}"),
        }
        self.refresh();
    }

    /// Spend at most 2 ms on the search so a large scrollback never stalls a
    /// frame; the event loop comes back for the rest.
    fn search_tick(&mut self) {
        if !self.search_pending {
            return;
        }
        let pane = self.workspace.focused_pane();
        let Some(surface) = self.surfaces.get_mut(&pane) else {
            self.search_pending = false;
            return;
        };
        let deadline = Instant::now() + Duration::from_millis(2);
        let mut status = SearchStatus::Complete;
        while Instant::now() < deadline {
            match surface.session.search_step(64) {
                Ok(next) => {
                    status = next;
                    if next == SearchStatus::Complete {
                        break;
                    }
                }
                Err(err) => {
                    eprintln!("tking: {err}");
                    break;
                }
            }
        }
        if let Ok(progress) = surface.session.search_progress()
            && let Some(find) = self.find.as_mut()
        {
            find.total = progress.total;
            find.selected = progress.selected;
            find.running = progress.running;
        }
        self.search_pending = status != SearchStatus::Complete;
        self.dirty = true;
    }

    fn find_hit(&self, position: PhysicalPosition<f64>) -> Option<FindBarHit> {
        self.find.as_ref()?;
        let pane = self.workspace.focused_pane();
        let rect = self.find_rect(pane)?;
        self.ui.find_bar_layout(rect).hit(position.x, position.y)
    }

    /// The part of `pane`'s rect the find bar may use: a floating overlay
    /// covers the right side of its sibling, so the bar stays in the part
    /// that is still visible.
    fn find_rect(&self, pane: PaneId) -> Option<Rect> {
        let mut rect = self
            .pane_rects
            .iter()
            .find(|(id, _)| *id == pane)
            .map(|(_, rect)| *rect)?;
        if !self.workspace.is_floating(pane) {
            for (other, cover) in &self.pane_rects {
                if *other != pane
                    && self.workspace.is_floating(*other)
                    && cover.x > rect.x
                    && cover.x < rect.x + rect.width
                    && cover.y < rect.y + rect.height
                    && rect.y < cover.y + cover.height
                {
                    rect.width = cover.x - rect.x;
                }
            }
        }
        Some(rect)
    }

    fn find_bar_click(&mut self, hit: FindBarHit) {
        match hit {
            FindBarHit::Close => self.close_find(),
            FindBarHit::Next => self.navigate_find(SearchDirection::Next),
            FindBarHit::Previous => self.navigate_find(SearchDirection::Previous),
            FindBarHit::Text => {
                if let Some(find) = self.find.as_mut() {
                    find.focused = true;
                }
                self.refresh();
            }
        }
    }

    /// The link under the pointer when ctrl is held.
    fn link_at_cursor(&mut self) -> Option<String> {
        if !self.mods.control_key() {
            return None;
        }
        let (pane, x, y) = self.pane_at(self.cursor)?;
        let surface = self.surfaces.get_mut(&pane)?;
        surface.session.hyperlink_at(x, y).ok().flatten()
    }

    fn update_link_hover(&mut self) {
        self.link_hover = self.link_at_cursor().is_some();
    }

    /// A click with no modifiers, which may move the shell cursor.
    fn plain_click(&self) -> bool {
        !self.mods.shift_key()
            && !self.mods.control_key()
            && !self.mods.alt_key()
            && !self.mods.super_key()
    }

    fn prompt_update(&mut self, ready: update::ReadyUpdate) {
        if !dialog::confirm_update(self.hwnd, &self.config.theme, ready.version) {
            return;
        }
        let mut command = std::process::Command::new(&ready.path);
        command
            .arg("/S")
            .arg(format!("--wait-pid={}", std::process::id()))
            .arg("--launch");
        match command.spawn() {
            Ok(_) => self.quit = true,
            Err(err) => eprintln!("tking: cannot start {}: {err}", ready.path.display()),
        }
    }

    fn show_extensions(&mut self) {
        if self.role == Role::Quick {
            return;
        }
        let url = self.config.extension_catalog.clone();
        let proxy = self.proxy.clone();
        std::thread::spawn(move || {
            let result = extensions::fetch_catalog(&url);
            let _ = proxy.send_event(UserEvent::Catalog(result));
        });
    }

    fn catalog_ready(&mut self, result: Result<tking_core::Catalog, String>) {
        match result {
            Ok(catalog) => {
                self.catalog = Some(catalog);
                self.extension_manager();
            }
            Err(err) => dialog::message(
                self.hwnd,
                &self.config.theme,
                "tking extensions",
                &format!("Cannot load the extension catalog:\n{err}"),
            ),
        }
    }

    fn extension_manager(&mut self) {
        loop {
            let Some(catalog) = self.catalog.clone() else {
                return;
            };
            let Some(root) = extensions::extensions_dir() else {
                dialog::message(
                    self.hwnd,
                    &self.config.theme,
                    "tking extensions",
                    "APPDATA is not set.",
                );
                return;
            };
            let installed = extensions::scan(&root);
            let tking = Version::current();
            let rows: Vec<tking_dialog::ListRow> = catalog
                .extensions
                .iter()
                .map(|entry| {
                    let status = match extensions::status(entry, &installed, tking) {
                        extensions::Status::NotInstalled => "not installed".to_owned(),
                        extensions::Status::Installed(version) => format!("installed {version}"),
                        extensions::Status::UpdateAvailable(old, new) => {
                            format!("installed {old}, update {new}")
                        }
                        extensions::Status::Incompatible => format!(
                            "incompatible (needs tking {}, API {})",
                            entry.min_tking, entry.api
                        ),
                    };
                    tking_dialog::ListRow::new(
                        entry.name.clone(),
                        format!("id: {} — {}", entry.id, entry.summary),
                        status,
                    )
                })
                .collect();
            let message = if rows.is_empty() {
                "The catalog has no extensions."
            } else {
                "Select an extension, then Install, Remove or Update it."
            };
            let result = dialog::extensions_manager(self.hwnd, &self.config.theme, message, rows);
            let Some(index) = result.row else {
                return;
            };
            let Some(entry) = catalog.extensions.get(index).cloned() else {
                return;
            };
            let spawned = match result.button {
                0 => self.install_extension(&entry, &installed, false),
                1 => self.remove_extension(&entry, &installed),
                2 => self.install_extension(&entry, &installed, true),
                _ => return,
            };
            if spawned {
                return;
            }
        }
    }

    fn install_extension(
        &mut self,
        entry: &tking_core::Entry,
        installed: &[extensions::Installed],
        update_only: bool,
    ) -> bool {
        match extensions::status(entry, installed, Version::current()) {
            extensions::Status::Incompatible => {
                dialog::message(
                    self.hwnd,
                    &self.config.theme,
                    "tking extensions",
                    &format!(
                        "{} {} needs tking {} (API {}).",
                        entry.name, entry.version, entry.min_tking, entry.api
                    ),
                );
                return false;
            }
            extensions::Status::NotInstalled if update_only => {
                dialog::message(
                    self.hwnd,
                    &self.config.theme,
                    "tking extensions",
                    &format!("{} is not installed.", entry.name),
                );
                return false;
            }
            extensions::Status::Installed(version) => {
                let text = if update_only {
                    format!("{} {version} is up to date.", entry.name)
                } else {
                    format!("{} {version} is already installed.", entry.name)
                };
                dialog::message(self.hwnd, &self.config.theme, "tking extensions", &text);
                return false;
            }
            extensions::Status::UpdateAvailable(old, new) if !update_only => {
                dialog::message(
                    self.hwnd,
                    &self.config.theme,
                    "tking extensions",
                    &format!(
                        "{} {old} is installed; use Update to get {new}.",
                        entry.name
                    ),
                );
                return false;
            }
            _ => {}
        }
        let verb = if update_only { "Update to" } else { "Install" };
        if !dialog::confirm_extension(self.hwnd, &self.config.theme, entry, verb) {
            return false;
        }
        let Some(root) = extensions::extensions_dir() else {
            return false;
        };
        let temp = extensions::temp_dir().unwrap_or_else(std::env::temp_dir);
        let entry = entry.clone();
        let id = entry.id.clone();
        let proxy = self.proxy.clone();
        std::thread::spawn(move || {
            let result = extensions::download_zip(&entry, &temp).and_then(|zip| {
                let result = extensions::install_zip(&zip, &entry, &root, &temp);
                let _ = std::fs::remove_file(&zip);
                result
            });
            let _ = proxy.send_event(UserEvent::ExtensionOp(ExtensionOp::Installed {
                id,
                result,
            }));
        });
        true
    }

    fn remove_extension(
        &mut self,
        entry: &tking_core::Entry,
        installed: &[extensions::Installed],
    ) -> bool {
        if !matches!(
            extensions::status(entry, installed, Version::current()),
            extensions::Status::Installed(_) | extensions::Status::UpdateAvailable(_, _)
        ) {
            dialog::message(
                self.hwnd,
                &self.config.theme,
                "tking extensions",
                &format!("{} is not installed.", entry.name),
            );
            return false;
        }
        if !dialog::confirm_remove_extension(self.hwnd, &self.config.theme, entry) {
            return false;
        }
        self.close_extension_panes(&entry.id);
        let Some(root) = extensions::extensions_dir() else {
            return false;
        };
        let id = entry.id.clone();
        let proxy = self.proxy.clone();
        std::thread::spawn(move || {
            let result = extensions::remove(&id, &root);
            let _ = proxy.send_event(UserEvent::ExtensionOp(ExtensionOp::Removed { id, result }));
        });
        true
    }

    fn extension_op(&mut self, op: ExtensionOp) {
        match op {
            ExtensionOp::Installed { id, result } => {
                if let Err(err) = result {
                    dialog::message(
                        self.hwnd,
                        &self.config.theme,
                        "tking extensions",
                        &format!("Could not install `{id}`:\n{err}"),
                    );
                }
            }
            ExtensionOp::Removed { id, result } => {
                if let Err(err) = result {
                    dialog::message(
                        self.hwnd,
                        &self.config.theme,
                        "tking extensions",
                        &format!("Could not remove `{id}`:\n{err}"),
                    );
                }
            }
        }
        if self.catalog.is_some() {
            self.reload_extensions();
            self.extension_manager();
        } else {
            self.reload_extensions();
        }
    }

    fn activate_window(&mut self) {
        use windows::Win32::UI::WindowsAndMessaging::{
            SW_RESTORE, SW_SHOW, SetForegroundWindow, ShowWindow,
        };
        let hwnd = windows::Win32::Foundation::HWND(self.hwnd as *mut core::ffi::c_void);
        if self.role == Role::Quick {
            self.window.set_visible(true);
        }
        // SAFETY: `hwnd` is the live window handle of this process.
        unsafe {
            if self.role == Role::Main {
                if self.window.is_minimized().unwrap_or(false) {
                    let _ = ShowWindow(hwnd, SW_RESTORE);
                } else {
                    let _ = ShowWindow(hwnd, SW_SHOW);
                }
            }
            let _ = SetForegroundWindow(hwnd);
        }
        self.window.focus_window();
    }

    fn place_quick(&mut self, placement: QuickPlacement) {
        self.window
            .set_outer_position(PhysicalPosition::new(placement.x, placement.y));
        let _ = self
            .window
            .request_inner_size(PhysicalSize::new(placement.width, placement.height));
    }

    fn hide_quick(&mut self) {
        self.window.set_visible(false);
    }

    fn new_tab(&mut self) {
        if self.role == Role::Quick {
            return;
        }
        self.workspace.new_tab();
        self.apply_layout();
        if self.workspace.tab_count() == 0 {
            self.quit = true;
            return;
        }
        self.refresh();
    }

    fn new_split(&mut self, axis: SplitAxis) {
        if self.workspace.new_split(axis).is_some() {
            self.apply_layout();
            self.refresh();
        }
    }

    fn after_tab_change(&mut self) {
        self.apply_layout();
        if self.find.is_some() {
            self.restart_search();
        }
        self.sync_taskbar();
        self.refresh();
    }

    fn jump_prompt(&mut self, delta: isize) {
        let pane = self.workspace.focused_pane();
        if let Some(surface) = self.surfaces.get_mut(&pane)
            && let Err(err) = surface.session.jump_to_prompt(delta)
        {
            eprintln!("tking: {err}");
        }
        self.refresh();
    }

    fn goto_split(&mut self, direction: SplitDirection) {
        let (area, min_width, min_height) = self.split_area();
        if self.workspace.focus(direction, area, min_width, min_height) {
            self.sync_taskbar();
            self.refresh();
        }
    }

    fn resize_split(&mut self, direction: SplitDirection, cells: u16) {
        let cell = self.ui.cell_metrics();
        let amount = cells as u32
            * match direction {
                SplitDirection::Left | SplitDirection::Right => cell.cell_width,
                _ => cell.cell_height,
            };
        let (area, min_width, min_height) = self.split_area();
        if self
            .workspace
            .resize(direction, amount, area, min_width, min_height)
        {
            self.apply_layout();
            self.refresh();
        }
    }

    fn close_focused_surface(&mut self) {
        let pane = self.workspace.focused_pane();
        if !self.confirm_close(pane) {
            return;
        }
        self.close_pane(pane);
    }

    fn confirm_close(&self, pane: PaneId) -> bool {
        let live = self
            .surfaces
            .get(&pane)
            .is_some_and(|surface| !surface.exited);
        self.confirm_close_live(live)
    }

    /// Ask before closing a live surface or a window with one: the setting
    /// can turn the question off.
    fn confirm_close_live(&self, live: bool) -> bool {
        if !self.config.confirm_close_surface {
            return true;
        }
        !live || self.confirm_close_dialog()
    }

    fn confirm_close_dialog(&self) -> bool {
        #[cfg(test)]
        if let Some(answer) = self.confirm_close_answer {
            return answer;
        }
        dialog::confirm_close(self.hwnd, &self.config.theme)
    }

    fn close_pane(&mut self, pane: PaneId) {
        let effect = self.workspace.close_surface(pane);
        if !effect.pane_closed {
            return;
        }
        self.close_surface_handle(pane);
        if effect.window_empty {
            self.quit = true;
            return;
        }
        self.apply_layout();
        if self.find.is_some() {
            self.restart_search();
        }
        self.refresh();
    }

    fn close_tab(&mut self, index: usize) {
        if index >= self.workspace.tab_count() {
            return;
        }
        let live = self.workspace.tabs()[index]
            .layout
            .panes()
            .iter()
            .any(|pane| {
                self.surfaces
                    .get(pane)
                    .is_some_and(|surface| !surface.exited)
            });
        if !self.confirm_close_live(live) {
            return;
        }
        let panes = self.workspace.close_tab(index);
        for pane in panes {
            self.close_surface_handle(pane);
        }
        if self.workspace.tab_count() == 0 {
            self.quit = true;
            return;
        }
        self.apply_layout();
        self.refresh();
    }

    fn close_surface_handle(&mut self, pane: PaneId) {
        self.emit_event(
            "pane_closed",
            Value::Object(vec![("pane".to_owned(), Value::Number(pane.0 as f64))]),
        );
        self.bridges.remove(&pane);
        self.end_agent_mode(pane);
        self.kinds.remove(&pane);
        self.pending_links.remove(&pane);
        if let Some(mut surface) = self.surfaces.remove(&pane) {
            // The session stays on the UI thread and closes the input side
            // here; the pty's process tree is torn down in the background,
            // since dropping a ConPTY blocks until the console is gone.
            surface.closed.store(true, Ordering::Relaxed);
            if let Some(pty) = surface.pty.take() {
                self.reaper.pty(pty);
            }
        }
    }

    fn close_extension_panes(&mut self, id: &str) {
        let panes: Vec<PaneId> = self
            .kinds
            .iter()
            .filter_map(|(pane, kind)| (kind.extension_id() == Some(id)).then_some(*pane))
            .collect();
        for pane in panes {
            self.close_pane(pane);
        }
    }

    fn emit_event(&self, name: &str, params: Value) {
        for entry in self.bridges.values() {
            if entry.wants(name) {
                entry.send_event(name, params.clone());
            }
        }
    }

    /// Apply a push command from an agent-mode bridge: `agent.frame` feeds
    /// the ANSI frame into the pane's VT, `agent.exit` leaves agent-mode.
    /// Anything else (including bad params) is logged and ignored.
    fn handle_bridge_command(&mut self, pane: PaneId, command: bridge::BridgeCommand) {
        match crate::agent_input::parse_command(&command) {
            Some(crate::agent_input::AgentCommand::Frame(ansi)) => self.agent_frame(pane, &ansi),
            Some(crate::agent_input::AgentCommand::Exit(_)) => {
                if self.agent_panes.contains_key(&pane) {
                    self.leave_agent_mode(pane);
                }
            }
            None => eprintln!("tking: bridge {}: unknown command", command.command),
        }
    }

    /// Feed one ANSI frame from the agent into the pane's VT. Only an
    /// agent-mode pane accepts frames, and the frame goes to the pane itself:
    /// the agent owns the pane's bridge.
    fn agent_frame(&mut self, pane: PaneId, ansi: &str) {
        if !self.agent_panes.contains_key(&pane) {
            return;
        }
        let Some(surface) = self.surfaces.get_mut(&pane) else {
            return;
        };
        surface.session.feed(ansi.as_bytes());
        // Frame-side window events must not be attributed to the shell.
        let _ = surface.session.take_events();
        let _ = surface.session.refresh();
    }

    fn toggle_agent_mode(&mut self) {
        if self.role == Role::Quick {
            return;
        }
        let pane = self.workspace.focused_pane();
        if !self.surfaces.contains_key(&pane) {
            return;
        }
        if self.agent_panes.contains_key(&pane) {
            self.leave_agent_mode(pane);
        } else {
            self.enter_agent_mode(pane);
        }
    }

    /// Hand the pane over to the agent: the agent drives the pane's VT
    /// through the pane's bridge, and the live shell stays in its own VT
    /// until the agent leaves.
    fn enter_agent_mode(&mut self, pane: PaneId) {
        let Some(surface) = self.surfaces.get(&pane) else {
            return;
        };
        if surface.kind.extension_id().is_some() || surface.hidden_shell.is_some() {
            return;
        }
        // Check the program before anything on screen changes: a pane whose
        // agent cannot start keeps its visible shell.
        let program = if !self.spawn_agent {
            None
        } else {
            let Some(item) = self
                .installed
                .iter()
                .find(|item| item.manifest.id == AGENT_ID)
            else {
                self.agent_error(
                    "The agent extension is not installed. Run `tking extension install agent` and try again.",
                );
                return;
            };
            let program = item.dir.join(AGENT_EXE);
            if !program.is_file() {
                self.agent_error(
                    "The agent extension is installed without agent.exe. Reinstall the extension and try again.",
                );
                return;
            }
            Some(program)
        };
        let agent_session = surface
            .session
            .size()
            .and_then(|(cols, rows)| self.new_pane_session(cols, rows));
        let agent_session = match agent_session {
            Ok(session) => session,
            Err(err) => {
                self.agent_error(&format!("The agent screen could not be created: {err}"));
                return;
            }
        };
        // The bridge first: a pane whose pipe cannot start keeps its shell.
        let had_bridge = self.bridges.contains_key(&pane);
        let env_override = self.agent_env.clone();
        let endpoint = match self.ensure_agent_bridge(pane) {
            Ok(endpoint) => endpoint,
            Err(err) => {
                self.agent_error(&format!("The agent bridge could not start: {err}"));
                return;
            }
        };
        let env = env_override.unwrap_or_else(|| agent_env(&self.config.theme, pane, &endpoint));
        // Start the agent before the screen changes: a launch that fails
        // frees the fresh bridge and leaves the shell on screen.
        let child = match program {
            Some(program) => {
                let command = CommandSpec {
                    program: program.to_string_lossy().into_owned(),
                    args: vec!["--agent-mode".to_owned()],
                    cwd: None,
                    env,
                };
                let spawned = match self.agent_spawn.as_mut() {
                    Some(spawn) => spawn(&command),
                    None => spawn_agent_process(&command),
                };
                match spawned {
                    Ok(child) => Some(child),
                    Err(err) => {
                        if !had_bridge && let Some(entry) = self.bridges.remove(&pane) {
                            entry.close();
                        }
                        self.agent_error(&format!("The agent could not be started: {err}"));
                        return;
                    }
                }
            }
            None => None,
        };
        let Some(surface) = self.surfaces.get_mut(&pane) else {
            return;
        };
        if let Err(err) = surface.session.clear_selection() {
            eprintln!("tking: {err}");
        }
        if let Err(err) = surface.session.search_clear() {
            eprintln!("tking: {err}");
        }
        surface.hidden_shell = Some(Box::new(std::mem::replace(
            &mut surface.session,
            agent_session,
        )));
        surface.images = 0;
        self.agent_panes.insert(
            pane,
            AgentPane {
                bridge_pane: pane,
                status: AgentStatus::Starting {
                    deadline: Instant::now() + self.agent_connect_timeout(),
                },
            },
        );
        if let Some(child) = child {
            self.agent_children.insert(pane, AgentChild { child });
        }
        self.refresh_swapped_screen(pane);
    }

    /// Tell the user why agent mode did not start; the shell stays visible.
    fn agent_error(&mut self, message: &str) {
        #[cfg(test)]
        self.agent_errors.push(message.to_owned());
        #[cfg(not(test))]
        dialog::message(self.hwnd, &self.config.theme, "tking agent", message);
    }

    /// How long a starting agent may take to connect and say hello.
    fn agent_connect_timeout(&self) -> Duration {
        #[cfg(test)]
        if let Some(timeout) = self.agent_connect_timeout {
            return timeout;
        }
        AGENT_CONNECT_TIMEOUT
    }

    /// Start the pane's bridge when it has none and return the endpoint its
    /// agent connects to.
    fn ensure_agent_bridge(&mut self, pane: PaneId) -> Result<bridge::Endpoint, String> {
        if let Some(existing) = self.bridges.get(&pane) {
            return Ok(existing.endpoint().clone());
        }
        let manifest = agent_manifest();
        let surface = manifest
            .surface(None)
            .cloned()
            .ok_or_else(|| "the agent manifest has no surface".to_owned())?;
        let endpoint = bridge::Endpoint::new();
        self.start_pane_bridge(pane, endpoint.clone(), &manifest, &surface)?;
        Ok(endpoint)
    }

    fn start_pane_bridge(
        &mut self,
        pane: PaneId,
        endpoint: bridge::Endpoint,
        manifest: &tking_core::Manifest,
        surface: &tking_core::Surface,
    ) -> Result<(), String> {
        let target = self.pane_target(pane);
        let proxy = self.proxy.clone();
        let on_request = move |request: bridge::BridgeRequest, reply: mpsc::Sender<Value>| {
            let _ = proxy.send_event(UserEvent::Pane(
                target,
                PaneEvent::Bridge { request, reply },
            ));
        };
        let closed_proxy = self.proxy.clone();
        let on_closed = move || {
            let _ = closed_proxy.send_event(UserEvent::Pane(target, PaneEvent::BridgeClosed));
        };
        let command_proxy = self.proxy.clone();
        let on_command = move |command: bridge::BridgeCommand| {
            let _ = command_proxy
                .send_event(UserEvent::Pane(target, PaneEvent::BridgeCommand(command)));
        };
        let handle = bridge::Bridge::start_with_commands(
            endpoint, manifest, surface, on_request, on_command, on_closed,
        )?;
        self.bridges.insert(pane, handle);
        Ok(())
    }

    /// Leave agent mode: the agent dies and the live shell's VT takes over
    /// the pane again, including anything it drew while hidden.
    /// A shell that exited meanwhile is replaced by a fresh one.
    fn leave_agent_mode(&mut self, pane: PaneId) {
        self.end_agent_mode(pane);
        let Some(surface) = self.surfaces.get_mut(&pane) else {
            return;
        };
        let Some(shell) = surface.hidden_shell.take() else {
            return;
        };
        surface.session = *shell;
        surface.images = 0;
        if (surface.pty.is_none() || surface.exited)
            && let Ok((cols, rows)) = surface.session.size()
            && let Err(err) = self.spawn_surface(pane, cols, rows)
        {
            eprintln!("tking: {err}");
        }
        self.refresh_swapped_screen(pane);
    }

    fn refresh_swapped_screen(&mut self, pane: PaneId) {
        if pane == self.workspace.focused_pane() && self.find.is_some() {
            self.restart_search();
        } else {
            self.refresh();
        }
    }

    /// Stop the agent that serves `pane` and forget its bridge.
    fn end_agent_mode(&mut self, pane: PaneId) {
        let Some(agent) = self.agent_panes.remove(&pane) else {
            return;
        };
        if let Some(agent) = self.agent_children.remove(&pane) {
            // Kill and reap the agent off the UI thread: waiting for it
            // must not hold up leaving agent mode or closing the pane.
            self.reaper.agent(agent.child);
        }
        if let Some(entry) = self.bridges.remove(&agent.bridge_pane) {
            entry.close();
        }
    }

    fn handle_bridge(
        &mut self,
        pane: PaneId,
        request: bridge::BridgeRequest,
        reply: mpsc::Sender<Value>,
    ) {
        if request.method == "hello" {
            let outcome = match self.bridges.get_mut(&pane) {
                Some(entry) => entry.authenticate(&request.params),
                None => return,
            };
            let mut rejected = None;
            let value = match outcome {
                Ok(()) => {
                    if let Some(agent) = self.agent_panes.get_mut(&pane)
                        && matches!(agent.status, AgentStatus::Starting { .. })
                    {
                        agent.status = AgentStatus::Running;
                    }
                    let Some(entry) = self.bridges.get(&pane) else {
                        return;
                    };
                    let manifest = entry.manifest();
                    let surface = entry.surface();
                    let linked = self
                        .surfaces
                        .get(&pane)
                        .and_then(|surface| surface.linked)
                        .map(|pane| Value::Number(pane.0 as f64))
                        .unwrap_or(Value::Null);
                    let permissions = manifest
                        .permissions
                        .iter()
                        .map(|permission| Value::String(permission.as_str().to_owned()))
                        .collect();
                    bridge::reply_value(
                        request.id,
                        Value::Object(vec![
                            (
                                "api".to_owned(),
                                Value::Number(f64::from(tking_core::extension::API_VERSION)),
                            ),
                            (
                                "tking".to_owned(),
                                Value::String(Version::current().to_string()),
                            ),
                            (
                                "extension".to_owned(),
                                Value::Object(vec![
                                    ("id".to_owned(), Value::String(manifest.id.clone())),
                                    (
                                        "version".to_owned(),
                                        Value::String(manifest.version.to_string()),
                                    ),
                                ]),
                            ),
                            (
                                "surface".to_owned(),
                                Value::Object(vec![
                                    ("id".to_owned(), Value::String(surface.id.clone())),
                                    ("title".to_owned(), Value::String(surface.title.clone())),
                                ]),
                            ),
                            ("pane".to_owned(), Value::Number(pane.0 as f64)),
                            ("linked".to_owned(), linked),
                            ("permissions".to_owned(), Value::Array(permissions)),
                            ("theme".to_owned(), theme_value(&self.config.theme)),
                        ]),
                    )
                }
                Err(err) => {
                    let reply = bridge::error_value(Some(request.id), &err);
                    if err == "bad token" {
                        if let Some(entry) = self.bridges.remove(&pane) {
                            entry.close();
                        }
                    }
                    rejected = Some(err);
                    reply
                }
            };
            let _ = reply.send(value);
            if let Some(err) = rejected
                && self
                    .agent_panes
                    .get(&pane)
                    .is_some_and(|agent| matches!(agent.status, AgentStatus::Starting { .. }))
            {
                self.leave_agent_mode(pane);
                self.agent_error(&format!("The agent's hello was rejected: {err}."));
            }
            return;
        }
        let authorized = match self.bridges.get(&pane) {
            Some(entry) => entry.authorize(&request.method),
            None => return,
        };
        if let Err(err) = authorized {
            let _ = reply.send(bridge::error_value(Some(request.id), &err));
            return;
        }
        let result = match request.method.as_str() {
            "events.subscribe" => self.bridge_subscribe(pane, &request.params),
            "context.pane" => self.bridge_context_pane(pane, &request.params),
            "pane.type" => self.bridge_pane_write(pane, &request.params, false),
            "pane.run" => self.bridge_pane_write(pane, &request.params, true),
            "pane.keys" => self.bridge_pane_keys(pane, &request.params),
            "workspace.list" => Ok(self.bridge_workspace_list()),
            "workspace.open" => self.bridge_workspace_open(pane, &request.params),
            "workspace.focus" => self.bridge_workspace_focus(&request.params),
            "workspace.close" => self.bridge_workspace_close(pane, &request.params),
            "workspace.zoom" => self.bridge_workspace_zoom(pane, &request.params),
            "dialog.confirm" => self.bridge_dialog_confirm(&request.params),
            "dialog.message" => self.bridge_dialog_message(&request.params),
            "dialog.choose" => self.bridge_dialog_choose(&request.params),
            "notify" => self.bridge_notify(&request.params),
            _ => Err(format!("unknown method `{}`", request.method)),
        };
        let value = match result {
            Ok(result) => bridge::reply_value(request.id, result),
            Err(err) => bridge::error_value(Some(request.id), &err),
        };
        let _ = reply.send(value);
    }

    fn bridge_subscribe(&mut self, pane: PaneId, params: &Value) -> Result<Value, String> {
        let events = params
            .get("events")
            .and_then(Value::as_array)
            .ok_or_else(|| "`events` must be an array".to_owned())?;
        let mut names = Vec::new();
        for item in events {
            let name = item
                .as_str()
                .ok_or_else(|| "`events` entries must be strings".to_owned())?;
            names.push(name.to_owned());
        }
        let Some(entry) = self.bridges.get_mut(&pane) else {
            return Err("bridge closed".to_owned());
        };
        let accepted = entry.set_subscriptions(names)?;
        Ok(Value::Object(vec![(
            "subscribed".to_owned(),
            Value::Array(accepted.into_iter().map(Value::String).collect()),
        )]))
    }

    fn bridge_target(&self, extension_pane: PaneId, params: &Value) -> Result<PaneId, String> {
        if let Some(pane) = bridge::params_pane(params)? {
            if self.surfaces.contains_key(&pane) {
                return Ok(pane);
            }
            return Err(format!("no pane {}", pane.0));
        }
        if let Some(linked) = self
            .surfaces
            .get(&extension_pane)
            .and_then(|surface| surface.linked)
            && self.surfaces.contains_key(&linked)
        {
            return Ok(linked);
        }
        let focused = self.workspace.focused_pane();
        if self.surfaces.contains_key(&focused) {
            return Ok(focused);
        }
        if self.surfaces.contains_key(&extension_pane) {
            return Ok(extension_pane);
        }
        Err("no pane".to_owned())
    }

    fn bridge_context_pane(
        &mut self,
        extension_pane: PaneId,
        params: &Value,
    ) -> Result<Value, String> {
        let pane = self.bridge_target(extension_pane, params)?;
        let Some(surface) = self.surfaces.get_mut(&pane) else {
            return Err(format!("no pane {}", pane.0));
        };
        let (cols, rows) = surface.session.size().map_err(|err| err.to_string())?;
        let viewport = surface
            .session
            .text()
            .map_err(|err| err.to_string())?
            .into_iter()
            .map(Value::String)
            .collect();
        let selection = if surface.session.has_selection() {
            surface
                .session
                .selection_text()
                .ok()
                .filter(|text| !text.is_empty())
                .map(Value::String)
                .unwrap_or(Value::Null)
        } else {
            Value::Null
        };
        let cwd = surface
            .pty_session()
            .working_dir()
            .map(Value::String)
            .unwrap_or(Value::Null);
        let title = surface
            .pty_session()
            .title()
            .map(Value::String)
            .unwrap_or(Value::Null);
        let last_command = match &surface.last_command {
            Some((command, exit, duration_ms)) => Value::Object(vec![
                ("command".to_owned(), Value::String(command.clone())),
                ("exit".to_owned(), Value::Number(*exit as f64)),
                ("duration_ms".to_owned(), Value::Number(*duration_ms as f64)),
            ]),
            None => Value::Null,
        };
        Ok(Value::Object(vec![
            ("pane".to_owned(), Value::Number(pane.0 as f64)),
            ("cwd".to_owned(), cwd),
            ("viewport".to_owned(), Value::Array(viewport)),
            ("selection".to_owned(), selection),
            ("title".to_owned(), title),
            ("cols".to_owned(), Value::Number(f64::from(cols))),
            ("rows".to_owned(), Value::Number(f64::from(rows))),
            ("last_command".to_owned(), last_command),
        ]))
    }

    fn bridge_pane_write(
        &mut self,
        extension_pane: PaneId,
        params: &Value,
        run: bool,
    ) -> Result<Value, String> {
        let pane = self.bridge_target(extension_pane, params)?;
        let text = bridge::required_string(params, "text")?;
        let Some(surface) = self.surfaces.get_mut(&pane) else {
            return Err(format!("no pane {}", pane.0));
        };
        let session = surface.pty_session_mut();
        session
            .write(text.as_bytes())
            .map_err(|err| err.to_string())?;
        if run {
            session.write(b"\r").map_err(|err| err.to_string())?;
        }
        self.refresh();
        Ok(Value::Object(vec![(
            "pane".to_owned(),
            Value::Number(pane.0 as f64),
        )]))
    }

    fn bridge_pane_keys(
        &mut self,
        extension_pane: PaneId,
        params: &Value,
    ) -> Result<Value, String> {
        let pane = self.bridge_target(extension_pane, params)?;
        let chords: Vec<String> = match params.get("keys") {
            Some(Value::String(text)) => vec![text.clone()],
            Some(Value::Array(items)) => {
                let mut chords = Vec::new();
                for item in items {
                    let chord = item
                        .as_str()
                        .ok_or_else(|| "`keys` entries must be strings".to_owned())?;
                    chords.push(chord.to_owned());
                }
                chords
            }
            _ => return Err("`keys` must be a string or an array of strings".to_owned()),
        };
        let mut bytes = Vec::new();
        for chord in &chords {
            bytes.extend(bridge::key_bytes(chord)?);
        }
        let Some(surface) = self.surfaces.get_mut(&pane) else {
            return Err(format!("no pane {}", pane.0));
        };
        surface
            .pty_session_mut()
            .write(&bytes)
            .map_err(|err| err.to_string())?;
        self.refresh();
        Ok(Value::Object(vec![(
            "pane".to_owned(),
            Value::Number(pane.0 as f64),
        )]))
    }

    fn bridge_workspace_list(&self) -> Value {
        let active = self.workspace.active_index();
        let focused = self.workspace.focused_pane();
        let mut panes = Vec::new();
        for (tab_index, tab) in self.workspace.tabs().iter().enumerate() {
            for pane in tab.layout.panes() {
                let kind = self.kinds.get(&pane).cloned().unwrap_or(SurfaceRef::Shell);
                let (cwd, title) = match self.surfaces.get(&pane) {
                    Some(surface) => (
                        surface
                            .pty_session()
                            .working_dir()
                            .map(Value::String)
                            .unwrap_or(Value::Null),
                        surface
                            .pty_session()
                            .title()
                            .filter(|title| !title.is_empty())
                            .or_else(|| self.extension_title(&kind))
                            .map(Value::String)
                            .unwrap_or(Value::Null),
                    ),
                    None => (Value::Null, Value::Null),
                };
                panes.push(Value::Object(vec![
                    ("pane".to_owned(), Value::Number(pane.0 as f64)),
                    ("tab".to_owned(), Value::Number(tab_index as f64)),
                    ("active_tab".to_owned(), Value::Bool(tab_index == active)),
                    ("focused".to_owned(), Value::Bool(pane == focused)),
                    ("title".to_owned(), title),
                    ("cwd".to_owned(), cwd),
                    (
                        "extension".to_owned(),
                        kind.extension_id()
                            .map(|id| Value::String(id.to_owned()))
                            .unwrap_or(Value::Null),
                    ),
                    (
                        "surface".to_owned(),
                        kind.surface_id()
                            .map(|id| Value::String(id.to_owned()))
                            .unwrap_or(Value::Null),
                    ),
                ]));
            }
        }
        Value::Object(vec![
            ("focused".to_owned(), Value::Number(focused.0 as f64)),
            ("active_tab".to_owned(), Value::Number(active as f64)),
            ("panes".to_owned(), Value::Array(panes)),
        ])
    }

    fn bridge_workspace_open(
        &mut self,
        extension_pane: PaneId,
        params: &Value,
    ) -> Result<Value, String> {
        let cwd = match params.get("cwd") {
            None | Some(Value::Null) => None,
            Some(value) => {
                let text = value
                    .as_str()
                    .ok_or_else(|| "`cwd` must be a string".to_owned())?;
                let path = PathBuf::from(text);
                if !path.is_dir() {
                    return Err(format!("`{text}` is not a directory"));
                }
                Some(path)
            }
        };
        let kind = match (
            params.get("extension").and_then(Value::as_str),
            params.get("surface").and_then(Value::as_str),
        ) {
            (Some(id), surface) => {
                let resolved = self
                    .installed
                    .iter()
                    .find(|item| item.manifest.id == id)
                    .and_then(|item| item.manifest.surface(surface).map(|s| s.id.clone()));
                let Some(surface_id) = resolved else {
                    return Err(format!("extension `{id}` has no matching surface"));
                };
                SurfaceRef::Extension {
                    id: id.to_owned(),
                    surface: surface_id,
                }
            }
            (None, None) => SurfaceRef::Shell,
            (None, Some(_)) => return Err("`surface` needs `extension`".to_owned()),
        };
        let fullscreen = match params.get("fullscreen") {
            None | Some(Value::Null) => false,
            Some(value) => value
                .as_bool()
                .ok_or_else(|| "`fullscreen` must be a boolean".to_owned())?,
        };
        let previous = self.workspace.focused_pane();
        let Some(pane) = self.workspace.new_split(SplitAxis::Horizontal) else {
            return Err("cannot split the focused pane".to_owned());
        };
        if kind.extension_id().is_some() && !fullscreen {
            self.workspace.set_floating(pane, true);
        }
        self.kinds.insert(pane, kind);
        if let Some(cwd) = cwd {
            self.restore_cwds.insert(pane, cwd.display().to_string());
        }
        self.pending_links.insert(pane, previous);
        if fullscreen {
            self.workspace.focus_pane(pane);
            if !self.workspace.zoomed() {
                self.workspace.toggle_zoom();
            }
        }
        self.apply_layout();
        if !self.surfaces.contains_key(&pane) {
            self.kinds.remove(&pane);
            self.pending_links.remove(&pane);
            if fullscreen {
                self.workspace.close_surface(pane);
            }
            self.apply_layout();
            return Err("cannot start the new pane".to_owned());
        }
        if let Some(entry) = self.bridges.get_mut(&extension_pane) {
            entry.opened_insert(pane);
        }
        self.update_title();
        self.sync_taskbar();
        self.refresh();
        Ok(Value::Object(vec![
            ("pane".to_owned(), Value::Number(pane.0 as f64)),
            (
                "fullscreen".to_owned(),
                Value::Bool(self.workspace.zoomed()),
            ),
        ]))
    }

    fn bridge_workspace_focus(&mut self, params: &Value) -> Result<Value, String> {
        let id = bridge::params_pane(params)?.ok_or_else(|| "`pane` is required".to_owned())?;
        let Some(tab_index) = self
            .workspace
            .tabs()
            .iter()
            .position(|tab| tab.layout.contains(id))
        else {
            return Err(format!("no pane {}", id.0));
        };
        if tab_index != self.workspace.active_index() {
            self.workspace.goto_tab(tab_index + 1);
        }
        self.workspace.focus_pane(id);
        self.update_title();
        self.sync_taskbar();
        self.refresh();
        Ok(Value::Object(vec![(
            "pane".to_owned(),
            Value::Number(id.0 as f64),
        )]))
    }

    fn bridge_workspace_close(
        &mut self,
        extension_pane: PaneId,
        params: &Value,
    ) -> Result<Value, String> {
        let id = bridge::params_pane(params)?.ok_or_else(|| "`pane` is required".to_owned())?;
        let allowed = self
            .bridges
            .get_mut(&extension_pane)
            .is_some_and(|entry| entry.opened_remove(id));
        if !allowed {
            return Err("not opened by this extension".to_owned());
        }
        if !self
            .workspace
            .tabs()
            .iter()
            .any(|tab| tab.layout.contains(id))
        {
            return Err(format!("no pane {}", id.0));
        }
        self.close_pane(id);
        Ok(Value::Object(vec![(
            "pane".to_owned(),
            Value::Number(id.0 as f64),
        )]))
    }

    fn bridge_workspace_zoom(
        &mut self,
        extension_pane: PaneId,
        params: &Value,
    ) -> Result<Value, String> {
        let id = bridge::params_pane(params)?.unwrap_or(extension_pane);
        if !self.surfaces.contains_key(&id) {
            return Err(format!("no pane {}", id.0));
        }
        if self.workspace.active_tab().layout.contains(id) {
            self.workspace.focus_pane(id);
        }
        let target = match params.get("on") {
            None | Some(Value::Null) => !self.workspace.zoomed(),
            Some(value) => value
                .as_bool()
                .ok_or_else(|| "`on` must be a boolean".to_owned())?,
        };
        if target != self.workspace.zoomed() {
            self.workspace.toggle_zoom();
            self.apply_layout();
        }
        self.update_title();
        self.sync_taskbar();
        self.refresh();
        Ok(Value::Object(vec![
            ("pane".to_owned(), Value::Number(id.0 as f64)),
            ("zoomed".to_owned(), Value::Bool(self.workspace.zoomed())),
        ]))
    }

    fn bridge_dialog_confirm(&mut self, params: &Value) -> Result<Value, String> {
        let title = params
            .get("title")
            .and_then(Value::as_str)
            .unwrap_or("tking extension");
        let message = bridge::required_string(params, "message")?;
        let confirmed = dialog::confirm(self.hwnd, &self.config.theme, title, &message);
        Ok(Value::Object(vec![(
            "confirmed".to_owned(),
            Value::Bool(confirmed),
        )]))
    }

    fn bridge_dialog_message(&mut self, params: &Value) -> Result<Value, String> {
        let title = params
            .get("title")
            .and_then(Value::as_str)
            .unwrap_or("tking extension");
        let message = bridge::required_string(params, "message")?;
        dialog::message(self.hwnd, &self.config.theme, title, &message);
        Ok(Value::Object(Vec::new()))
    }

    fn bridge_dialog_choose(&mut self, params: &Value) -> Result<Value, String> {
        let (title, message, options) = bridge::choose_params(params)?;
        let index = dialog::choose(self.hwnd, &self.config.theme, &title, &message, &options);
        Ok(Value::Object(vec![(
            "index".to_owned(),
            index
                .map(|index| Value::Number(index as f64))
                .unwrap_or(Value::Null),
        )]))
    }

    fn bridge_notify(&mut self, params: &Value) -> Result<Value, String> {
        let title = params
            .get("title")
            .and_then(Value::as_str)
            .unwrap_or("tking extension");
        let body = params
            .get("body")
            .or_else(|| params.get("message"))
            .and_then(Value::as_str)
            .unwrap_or("");
        self.notifier.show(title, body);
        Ok(Value::Object(Vec::new()))
    }

    fn shutdown(&mut self) {
        self.save_state();
        for (_, agent) in self.agent_children.drain() {
            self.reaper.agent(agent.child);
        }
        for (_, mut surface) in self.surfaces.drain() {
            surface.closed.store(true, Ordering::Relaxed);
            if let Some(pty) = surface.pty.take() {
                self.reaper.pty(pty);
            }
        }
        // Wait for the background teardown so no child outlives the window.
        self.reaper.drain();
    }

    fn save_state(&self) {
        if self.role != Role::Main {
            return;
        }
        if !self.config.save_window_state && !self.config.session_restore {
            return;
        }
        let Some(path) = state_path() else {
            return;
        };
        let window = self.config.save_window_state.then(|| WindowGeometry {
            maximized: self.window.is_maximized(),
            ..self.geometry
        });
        let workspace = self
            .config
            .session_restore
            .then(|| {
                self.workspace.snapshot(
                    |pane| {
                        self.surfaces
                            .get(&pane)
                            .and_then(|surface| surface.pty_session().working_dir())
                            .or_else(|| self.restore_cwds.get(&pane).cloned())
                    },
                    |pane| self.kinds.get(&pane).cloned().unwrap_or(SurfaceRef::Shell),
                )
            })
            .filter(|snapshot| !snapshot.tabs.is_empty());
        let state = AppState { window, workspace };
        if let Err(err) = tking_core::state::save(&path, &state) {
            eprintln!("tking: {}: {err}", path.display());
        }
    }

    fn new_pane_session(&self, cols: u16, rows: u16) -> tking_vt_sys::Result<Session> {
        let mut session = Session::new(cols, rows)?;
        let cell = self.ui.cell_metrics();
        session.resize(cols, rows, cell.cell_width, cell.cell_height)?;
        session.set_resize_pull_scrollback(false)?;
        session.set_scrollback_lines(self.config.scrollback_lines)?;
        session.apply_theme(&self.config.theme)?;
        session.set_cursor(self.config.cursor_style, self.config.cursor_blink)?;
        session.set_kitty_graphics(self.config.kitty_graphics)?;
        session.set_clipboard(
            Arc::clone(&self.clipboard),
            ClipboardPolicy {
                write: self.config.clipboard_write,
                read: self.config.clipboard_read,
            },
        )?;
        Ok(session)
    }

    fn spawn_surface(&mut self, pane: PaneId, cols: u16, rows: u16) -> Result<(), Box<dyn Error>> {
        let mut session = self.new_pane_session(cols, rows)?;

        let system = WinPtySystem;
        let size = PtySize { cols, rows };
        let kind = self.kinds.get(&pane).cloned().unwrap_or(SurfaceRef::Shell);
        let mut extension = false;
        let mut pending_bridge = None;
        let mut command = match &kind {
            SurfaceRef::Extension { id, surface } => {
                match self.extension_command(pane, id, surface) {
                    Some((command, endpoint, manifest, surface)) => {
                        extension = true;
                        pending_bridge = Some((endpoint, manifest, surface));
                        command
                    }
                    None => {
                        self.kinds.insert(pane, SurfaceRef::Shell);
                        shell_command(&self.config)
                    }
                }
            }
            SurfaceRef::Shell => shell_command(&self.config),
        };
        if !extension {
            if let Some(cwd) = self.restore_cwds.remove(&pane) {
                let path = PathBuf::from(cwd);
                if path.is_dir() {
                    command.cwd = Some(path);
                }
            }
            if self.config.shell_integration {
                shell::inject(&mut command);
            }
        }
        let mut pty = match system.spawn(&command, size) {
            Ok(pty) => pty,
            Err(err) if !extension && self.config.command.is_none() => {
                let fallback = fallback_shell();
                match system.spawn(&fallback, size) {
                    Ok(pty) => pty,
                    Err(fallback_err) => {
                        return Err(format!(
                            "could not start `{}` ({err}) or `{}` ({fallback_err})",
                            command.program, fallback.program
                        )
                        .into());
                    }
                }
            }
            Err(err) => {
                return Err(format!("could not start `{}`: {err}", command.program).into());
            }
        };
        let writer = pty.take_writer()?;
        session.attach_writer(writer)?;

        let closed = Arc::new(AtomicBool::new(false));
        let reader_closed = Arc::clone(&closed);
        let mut reader = pty.try_clone_reader()?;
        let proxy = self.proxy.clone();
        let target = self.pane_target(pane);
        std::thread::spawn(move || {
            let exited = {
                let send = |bytes: &[u8]| {
                    proxy.send_event(UserEvent::Pane(target, PaneEvent::Output(bytes.to_vec())))
                };
                pump_output(&mut *reader, &reader_closed, send)
            };
            if exited {
                let _ = proxy.send_event(UserEvent::Pane(target, PaneEvent::Exited));
            }
        });

        let linked = self.pending_links.remove(&pane);
        let kind = self.kinds.get(&pane).cloned().unwrap_or(SurfaceRef::Shell);
        let cell = self.ui.cell_metrics();
        let replaced = self.surfaces.insert(
            pane,
            Surface {
                session,
                cell_pixels: (cell.cell_width, cell.cell_height),
                hidden_shell: None,
                pty: Some(pty),
                closed,
                exited: false,
                progress: None,
                images: 0,
                kind,
                linked,
                last_command: None,
            },
        );
        if let Some(mut old) = replaced {
            // A respawned pane replaces an exited surface; its pty is torn
            // down in the background like any closed one.
            old.closed.store(true, Ordering::Relaxed);
            if let Some(pty) = old.pty.take() {
                self.reaper.pty(pty);
            }
        }
        if let Some((endpoint, manifest, surface)) = pending_bridge
            && let Err(err) = self.start_pane_bridge(pane, endpoint, &manifest, &surface)
        {
            eprintln!("tking: {err}");
        }
        Ok(())
    }

    fn extension_command(
        &mut self,
        pane: PaneId,
        id: &str,
        surface_id: &str,
    ) -> Option<(
        CommandSpec,
        bridge::Endpoint,
        tking_core::Manifest,
        tking_core::Surface,
    )> {
        let item = self
            .installed
            .iter()
            .find(|item| item.manifest.id == id)?
            .clone();
        let surface = item.manifest.surface(Some(surface_id))?.clone();
        let program_path = item.dir.join(&surface.program);
        if !program_path.is_file() {
            return None;
        }
        let (program, args) = extension_program(&program_path, &surface.args);
        let mut cwd = self
            .restore_cwds
            .remove(&pane)
            .map(PathBuf::from)
            .filter(|path| path.is_dir());
        if cwd.is_none()
            && let Some(linked) = self.pending_links.get(&pane)
            && let Some(dir) = self
                .surfaces
                .get(linked)
                .and_then(|surface| surface.pty_session().working_dir())
        {
            let path = PathBuf::from(dir);
            if path.is_dir() {
                cwd = Some(path);
            }
        }
        if cwd.is_none() {
            cwd = std::env::var_os("USERPROFILE")
                .map(PathBuf::from)
                .filter(|path| path.is_dir());
        }
        let endpoint = bridge::Endpoint::new();
        let mut env = theme_env(&self.config.theme);
        env.push((
            "TKING_SURFACE".to_owned(),
            format!("{}.{}", item.manifest.id, surface.id),
        ));
        env.push(("TKING_PANE".to_owned(), pane.0.to_string()));
        env.push(("TKING_BRIDGE".to_owned(), endpoint.pipe.clone()));
        env.push(("TKING_BRIDGE_TOKEN".to_owned(), endpoint.token.clone()));
        Some((
            CommandSpec {
                program,
                args,
                cwd,
                env: merged_env(env),
            },
            endpoint,
            item.manifest,
            surface,
        ))
    }

    fn reload_extensions(&mut self) {
        self.installed = extensions::extensions_dir()
            .map(|root| extensions::scan(&root))
            .unwrap_or_default();
        self.extension_bindings = manifest_bindings(&self.installed);
        self.extensions_stamp = extensions_stamp();
    }

    fn extension_title(&self, kind: &SurfaceRef) -> Option<String> {
        let id = kind.extension_id()?;
        let surface = kind.surface_id();
        self.installed
            .iter()
            .find(|item| item.manifest.id == id)
            .and_then(|item| item.manifest.surface(surface))
            .map(|surface| surface.title.clone())
            .or_else(|| surface.map(str::to_owned))
    }

    fn toggle_extension(&mut self, name: &str) {
        if self.role == Role::Quick {
            return;
        }
        let (id, surface_id) = match tking_core::extension::parse_surface_name(name) {
            Ok(parts) => parts,
            Err(err) => {
                eprintln!("tking: {err}");
                return;
            }
        };
        let Some(item) = self.installed.iter().find(|item| item.manifest.id == id) else {
            dialog::message(
                self.hwnd,
                &self.config.theme,
                "tking extensions",
                &format!("Extension `{id}` is not installed."),
            );
            return;
        };
        let Some(surface) = item.manifest.surface(surface_id.as_deref()) else {
            dialog::message(
                self.hwnd,
                &self.config.theme,
                "tking extensions",
                &format!(
                    "Extension `{id}` has no surface `{}`.",
                    surface_id.unwrap_or_default()
                ),
            );
            return;
        };
        let target = SurfaceRef::Extension {
            id: id.clone(),
            surface: surface.id.clone(),
        };
        let tab_panes = self.workspace.active_tab().layout.panes();
        let matching = tab_panes
            .iter()
            .copied()
            .find(|pane| self.kinds.get(pane) == Some(&target));
        if let Some(pane) = matching {
            let focused = self.workspace.focused_pane();
            if focused == pane {
                if let Some(linked) = self.surfaces.get(&pane).and_then(|surface| surface.linked)
                    && tab_panes.contains(&linked)
                    && self.workspace.focus_pane(linked)
                {
                    self.update_title();
                    self.sync_taskbar();
                    self.refresh();
                }
            } else if self.workspace.focus_pane(pane) {
                self.update_title();
                self.sync_taskbar();
                self.refresh();
            }
            return;
        }
        let previous = self.workspace.focused_pane();
        let Some(pane) = self.workspace.new_split(SplitAxis::Horizontal) else {
            return;
        };
        self.workspace.set_floating(pane, true);
        self.kinds.insert(pane, target);
        self.pending_links.insert(pane, previous);
        self.apply_layout();
        self.refresh();
    }

    fn split_area(&self) -> (Rect, u32, u32) {
        let size = self.window.inner_size();
        let header = self.ui.header_height();
        let area = Rect {
            x: 0,
            y: header,
            width: size.width,
            height: size.height.saturating_sub(header),
        };
        let (min_width, min_height) = self.ui.grid_area_size(2, 2);
        (area, min_width, min_height)
    }

    fn apply_layout(&mut self) {
        if self.workspace.tab_count() == 0 {
            self.pane_rects.clear();
            self.scroll_drag = None;
            return;
        }
        let tabs = self.workspace.tab_count();
        let (area, min_width, min_height) = self.split_area();
        self.header_layout = self.ui.header_layout(area.width, tabs);
        let cell = self.ui.cell_metrics();
        let cell_pixels = (cell.cell_width, cell.cell_height);
        self.pane_rects = self.workspace.visible_rects(area, min_width, min_height);
        if !self.scrollbars_shown() {
            self.scroll_drag = None;
        }
        self.header_hover = self.header_hit(self.cursor);
        self.scrollbar_hover = self.scrollbar_hit(self.cursor).map(|(pane, _, _)| pane);
        self.update_cursor();

        let rects = self.pane_rects.clone();
        let mut resized: Vec<(PaneId, u16, u16)> = Vec::new();
        for (pane, rect) in rects {
            let (cols, rows) = self.ui.grid_size(rect.width, rect.height);
            let Some(surface) = self.surfaces.get_mut(&pane) else {
                if let Err(err) = self.spawn_surface(pane, cols, rows) {
                    let message = err.to_string();
                    eprintln!("tking: {message}");
                    self.launch_error = Some(message);
                    self.kinds.remove(&pane);
                    self.pending_links.remove(&pane);
                    self.restore_cwds.remove(&pane);
                    let effect = self.workspace.close_surface(pane);
                    if effect.window_empty {
                        self.pane_rects.clear();
                        return;
                    }
                    self.apply_layout();
                    return;
                }
                continue;
            };
            let grid_changed = surface.session.size().ok() != Some((cols, rows));
            if !grid_changed && surface.cell_pixels == cell_pixels {
                continue;
            }
            let mut updated = true;
            for session in surface.sessions_mut() {
                if let Err(err) = session.resize(cols, rows, cell.cell_width, cell.cell_height) {
                    eprintln!("tking: {err}");
                    updated = false;
                }
            }
            if updated {
                surface.cell_pixels = cell_pixels;
            }
            if !grid_changed {
                continue;
            }
            if let Some(pty) = surface.pty.as_mut()
                && let Err(err) = pty.resize(PtySize { cols, rows })
            {
                eprintln!("tking: {err}");
            }
            resized.push((pane, cols, rows));
        }
        for (pane, cols, rows) in resized {
            if self.agent_target(pane).is_some() {
                self.agent_input(pane, crate::agent_input::resize_command(cols, rows));
            }
        }
    }

    fn refresh(&mut self) {
        self.dirty = true;
        self.window.request_redraw();
        self.notify_focus();
    }

    fn notify_focus(&mut self) {
        let focused = self.workspace.focused_pane();
        if self.last_focus == Some(focused) {
            return;
        }
        let Some(previous) = self.last_focus.replace(focused) else {
            return;
        };
        if previous == focused {
            return;
        }
        self.emit_event(
            "focus_changed",
            Value::Object(vec![
                ("pane".to_owned(), Value::Number(focused.0 as f64)),
                ("previous".to_owned(), Value::Number(previous.0 as f64)),
            ]),
        );
    }

    fn paste_from_clipboard(&mut self) {
        // A clipboard without text (a screenshot, say) is not an error: omo
        // pastes images on its own `Alt+V` binding, and `Ctrl+V` with nothing
        // to paste does nothing instead of raising a modal dialog.
        let Some(text) = self.clipboard.read_text().filter(|text| !text.is_empty()) else {
            return;
        };
        let pane = self.workspace.focused_pane();
        if self.agent_panes.contains_key(&pane) {
            if self.agent_target(pane).is_some() {
                // The agent applies its own paste rules (confirmation, blocks).
                self.agent_input(pane, crate::agent_input::paste_command(&text));
            }
            return;
        }
        let Some(surface) = self.surfaces.get_mut(&pane) else {
            return;
        };
        match surface.session.paste(&text, false) {
            Ok(PasteOutcome::Written) => return,
            Ok(PasteOutcome::Unsafe) => {}
            Ok(PasteOutcome::Nothing) => return,
            Err(err) => {
                self.paste_dialog(err.to_string());
                return;
            }
        }
        // Windows Terminal's trimPaste: a copied line often ends with a line
        // break, and that break alone is what made the paste unsafe.
        let trimmed = text.trim_end_matches([' ', '\t', '\r', '\n']);
        if trimmed.is_empty() {
            return;
        }
        if trimmed != text
            && let Some(surface) = self.surfaces.get_mut(&pane)
            && let Ok(PasteOutcome::Written) = surface.session.paste(trimmed, false)
        {
            return;
        }
        if !self.confirm_paste() {
            return;
        }
        if let Some(surface) = self.surfaces.get_mut(&pane)
            && let Err(err) = surface.session.paste(trimmed, true)
        {
            self.paste_dialog(err.to_string());
        }
    }

    /// Report a paste failure to the user; tests record it instead of
    /// opening a modal window.
    fn paste_dialog(&mut self, text: String) {
        #[cfg(test)]
        self.paste_dialogs.push(text);
        #[cfg(not(test))]
        dialog::message(self.hwnd, &self.config.theme, "tking", &text);
    }

    /// Ask before a paste that could run commands; tests record the question
    /// and cancel.
    fn confirm_paste(&mut self) -> bool {
        #[cfg(test)]
        {
            self.paste_dialogs.push("confirm paste".to_owned());
            false
        }
        #[cfg(not(test))]
        {
            dialog::confirm_paste(self.hwnd, &self.config.theme)
        }
    }

    fn copy_selection(&mut self) {
        let pane = self.workspace.focused_pane();
        let Some(surface) = self.surfaces.get_mut(&pane) else {
            return;
        };
        match surface.session.selection_text() {
            Ok(text) if !text.is_empty() => {
                self.clipboard.write_text(&text);
            }
            Ok(_) => {}
            Err(err) => eprintln!("tking: {err}"),
        }
    }

    fn pane_at(&self, position: PhysicalPosition<f64>) -> Option<(PaneId, u16, u32)> {
        let (pane, rect) = self
            .pane_rects
            .iter()
            .rev()
            .find(|(_, rect)| rect.contains(position.x, position.y))?;
        let (x, y) = self.ui.cell_at(
            position.x - rect.x as f64,
            position.y - rect.y as f64,
            rect.width,
            rect.height,
        );
        Some((*pane, x, y))
    }

    fn header_hit(&self, position: PhysicalPosition<f64>) -> Option<HeaderHit> {
        self.header_layout.hit(position.x, position.y)
    }

    /// The edge under `position`, when the window can be resized from there.
    ///
    /// The window has no native frame, so DefWindowProc reports `HTCLIENT`
    /// everywhere and the edges need their own band.
    fn resize_direction(&self, position: PhysicalPosition<f64>) -> Option<ResizeDirection> {
        if self.window.is_maximized() {
            return None;
        }
        let size = self.window.inner_size();
        let band = (5.0 * self.ui.scale() as f64).round().max(4.0);
        edge_at(position.x, position.y, size.width, size.height, band)
    }

    fn update_cursor(&mut self) {
        let icon = match self.resize_direction(self.cursor) {
            Some(direction) => resize_cursor(direction),
            None if self.link_hover => CursorIcon::Pointer,
            None => cursor_icon(self.header_hover),
        };
        if icon != self.cursor_icon {
            self.window.set_cursor(icon);
            self.cursor_icon = icon;
        }
    }

    fn caption(&mut self, button: CaptionButton) {
        match button {
            CaptionButton::Minimize => self.window.set_minimized(true),
            CaptionButton::Maximize => {
                let maximized = self.window.is_maximized();
                self.window.set_maximized(!maximized);
                self.refresh();
            }
            CaptionButton::Close => {
                if self.request_close() {
                    self.quit = true;
                }
            }
        }
    }

    /// Ask before closing the window while a child is still running.
    fn request_close(&self) -> bool {
        let live = self.surfaces.values().any(|surface| !surface.exited);
        self.confirm_close_live(live)
    }

    fn drag_header(&mut self) {
        let now = Instant::now();
        let double_click = is_double_click(self.header_click, now, self.cursor);
        self.header_click = Some((now, self.cursor));
        if double_click {
            let maximized = self.window.is_maximized();
            self.window.set_maximized(!maximized);
            self.refresh();
            return;
        }
        // winit answers WM_NCLBUTTONDOWN/HTCAPTION with a dummy WM_MOUSEMOVE
        // at (0,0), which arrives as CursorMoved(0,0) after the drag; keeping
        // it would turn the next header press into a NorthWest resize.
        self.ignore_origin_cursor = true;
        if let Err(err) = self.window.drag_window() {
            eprintln!("tking: {err}");
        }
    }

    fn activate_tab(&mut self, index: usize) {
        if index == self.workspace.active_index() {
            return;
        }
        self.workspace.goto_tab(index + 1);
        self.after_tab_change();
    }

    fn cursor_moved(&mut self, position: PhysicalPosition<f64>) {
        if self.ignore_origin_cursor {
            self.ignore_origin_cursor = false;
            if position.x == 0.0 && position.y == 0.0 {
                return;
            }
        }
        self.cursor = position;
        if let Some(drag) = self.scroll_drag {
            if self.scrollbars_shown() {
                self.scrollbar_drag_to(drag, position.y);
                return;
            }
            self.scroll_drag = None;
        }
        let hover = if self.resize_direction(position).is_some() {
            None
        } else {
            self.header_hit(position)
        };
        let hover_changed = hover != self.header_hover;
        self.header_hover = hover;
        let bar_hover = self.scrollbar_hit(position).map(|(pane, _, _)| pane);
        let bar_changed = bar_hover != self.scrollbar_hover;
        self.scrollbar_hover = bar_hover;
        self.update_link_hover();
        self.update_cursor();
        if hover_changed || bar_changed {
            self.refresh();
        }
        if !self.dragging {
            return;
        }
        let Some(pane) = self.press_pane else {
            return;
        };
        let Some((found, x, y)) = self.pane_at(position) else {
            return;
        };
        if found != pane {
            self.drag_moved = true;
            return;
        }
        if (x, y) != self.press_cell {
            self.drag_moved = true;
        }
        let Some(surface) = self.surfaces.get_mut(&pane) else {
            return;
        };
        if let Err(err) = surface.session.extend_selection(x, y) {
            eprintln!("tking: {err}");
            return;
        }
        self.refresh();
    }

    fn mouse_left(&mut self, press: ElementState) {
        match press {
            ElementState::Pressed => {
                if let Some(direction) = self.resize_direction(self.cursor) {
                    if let Err(err) = self.window.drag_resize_window(direction) {
                        eprintln!("tking: {err}");
                    }
                    return;
                }
                match self.header_hit(self.cursor) {
                    Some(HeaderHit::Tab(index)) => {
                        self.activate_tab(index);
                        return;
                    }
                    Some(HeaderHit::CloseTab(index)) => {
                        self.close_tab(index);
                        return;
                    }
                    Some(HeaderHit::NewTab) => {
                        self.new_tab();
                        return;
                    }
                    Some(HeaderHit::Caption(button)) => {
                        self.caption(button);
                        return;
                    }
                    Some(HeaderHit::Drag) => {
                        self.drag_header();
                        return;
                    }
                    None => {}
                }
                let Some((pane, x, y)) = self.pane_at(self.cursor) else {
                    return;
                };
                if let Some(hit) = self.find_hit(self.cursor) {
                    self.find_bar_click(hit);
                    return;
                }
                if let Some((bar_pane, layout, hit)) = self.scrollbar_hit(self.cursor) {
                    self.scrollbar_hover = Some(bar_pane);
                    if self.workspace.focus_pane(bar_pane) {
                        self.update_title();
                        self.sync_taskbar();
                    }
                    match hit {
                        ScrollbarHit::Thumb => {
                            self.scroll_drag = Some(ScrollbarDrag {
                                pane: bar_pane,
                                grab: self.cursor.y - layout.thumb.y as f64,
                            });
                        }
                        ScrollbarHit::Track(fraction) => {
                            self.scroll_drag = Some(ScrollbarDrag {
                                pane: bar_pane,
                                grab: layout.thumb.height as f64 / 2.0,
                            });
                            self.scroll_to_fraction(bar_pane, fraction);
                        }
                    }
                    self.refresh();
                    return;
                }
                if self.mods.control_key()
                    && let Some(url) = self
                        .surfaces
                        .get_mut(&pane)
                        .and_then(|surface| surface.session.hyperlink_at(x, y).ok().flatten())
                {
                    if self.workspace.focus_pane(pane) {
                        self.update_title();
                    }
                    open_url(&url);
                    return;
                }
                if let Some(find) = self.find.as_mut() {
                    find.focused = false;
                }
                if self.workspace.focus_pane(pane) {
                    self.update_title();
                    self.sync_taskbar();
                }
                let count = self.next_click_count();
                let plain = self.plain_click();
                let Some(surface) = self.surfaces.get_mut(&pane) else {
                    return;
                };
                if count == 1 && plain && surface.session.move_cursor_to(x, y).unwrap_or(false) {
                    self.refresh();
                    return;
                }
                let result = match count {
                    2 => surface.session.select_word_at(x, y),
                    3 => surface.session.select_line_at(x, y),
                    _ => surface.session.begin_selection(x, y),
                };
                if let Err(err) = result {
                    eprintln!("tking: {err}");
                }
                self.dragging = count == 1;
                self.drag_moved = false;
                self.press_cell = (x, y);
                self.press_pane = Some(pane);
            }
            ElementState::Released => {
                self.scroll_drag = None;
                self.scrollbar_hover = self.scrollbar_hit(self.cursor).map(|(pane, _, _)| pane);
                let plain_click = self.dragging && !self.drag_moved;
                self.dragging = false;
                if let Some(pane) = self.press_pane.take()
                    && let Some(surface) = self.surfaces.get_mut(&pane)
                {
                    if plain_click {
                        if let Err(err) = surface.session.clear_selection() {
                            eprintln!("tking: {err}");
                        }
                    } else {
                        surface.session.end_selection();
                    }
                }
            }
        }
        self.refresh();
    }

    fn mouse_middle(&mut self, press: ElementState) {
        if press == ElementState::Pressed
            && let Some(HeaderHit::Tab(index) | HeaderHit::CloseTab(index)) =
                self.header_hit(self.cursor)
        {
            self.close_tab(index);
        }
    }

    fn next_click_count(&mut self) -> u8 {
        let now = Instant::now();
        let repeated = self.click.is_some_and(|(at, position, _)| {
            now.duration_since(at) < Duration::from_millis(400)
                && (position.x - self.cursor.x).abs() < 4.0
                && (position.y - self.cursor.y).abs() < 4.0
        });
        let count = if repeated {
            self.click.map_or(1, |(_, _, count)| count % 3 + 1)
        } else {
            1
        };
        self.click = Some((now, self.cursor, count));
        count
    }

    fn scrollbar_hit(
        &self,
        position: PhysicalPosition<f64>,
    ) -> Option<(PaneId, ScrollbarLayout, ScrollbarHit)> {
        let (pane, rect) = self
            .pane_rects
            .iter()
            .rev()
            .find(|(_, rect)| rect.contains(position.x, position.y))?;
        let surface = self.surfaces.get(pane)?;
        let bar = surface.session.scrollbar().ok()?;
        let (layout, hit) = scrollbar_hit_at(
            self.config.scrollbar,
            self.has_overlay(),
            *rect,
            bar,
            self.ui.scale(),
            position.x,
            position.y,
        )?;
        Some((*pane, layout, hit))
    }

    /// Whether a floating pane hides every scrollbar.
    fn has_overlay(&self) -> bool {
        self.pane_rects
            .iter()
            .any(|(pane, _)| self.workspace.is_floating(*pane))
    }

    /// Whether scrollbars draw and take the mouse.
    fn scrollbars_shown(&self) -> bool {
        scrollbar_visible(self.config.scrollbar, self.has_overlay())
    }

    fn scrollbar_drag_to(&mut self, drag: ScrollbarDrag, y: f64) {
        let scale = self.ui.scale();
        let Some((_, rect)) = self
            .pane_rects
            .iter()
            .find(|(pane, _)| *pane == drag.pane)
            .copied()
        else {
            return;
        };
        let fraction = {
            let Some(surface) = self.surfaces.get(&drag.pane) else {
                return;
            };
            let Ok(bar) = surface.session.scrollbar() else {
                return;
            };
            let Some(layout) = scrollbar_layout(rect, bar.total, bar.offset, bar.len, scale) else {
                return;
            };
            let travel = layout.track.height.saturating_sub(layout.thumb.height) as f64;
            if travel <= 0.0 {
                return;
            }
            ((y - drag.grab - layout.track.y as f64) / travel).clamp(0.0, 1.0)
        };
        self.scroll_to_fraction(drag.pane, fraction);
    }

    fn scroll_to_fraction(&mut self, pane: PaneId, fraction: f64) {
        let Some(surface) = self.surfaces.get_mut(&pane) else {
            return;
        };
        let Ok(bar) = surface.session.scrollbar() else {
            return;
        };
        let range = bar.total.saturating_sub(bar.len);
        if range == 0 {
            return;
        }
        let row = (fraction.clamp(0.0, 1.0) * range as f64).round() as usize;
        if row == bar.offset {
            return;
        }
        if let Err(err) = surface.session.scroll_to(row) {
            eprintln!("tking: {err}");
            return;
        }
        self.refresh();
    }

    fn mouse_wheel(&mut self, delta: MouseScrollDelta) {
        let lines = match delta {
            MouseScrollDelta::LineDelta(_, y) => (y * 3.0) as isize,
            MouseScrollDelta::PixelDelta(position) => {
                (position.y / self.ui.cell_metrics().cell_height as f64) as isize
            }
        };
        if lines == 0 {
            return;
        }
        let Some((pane, _, _)) = self.pane_at(self.cursor) else {
            return;
        };
        self.scroll_pane(pane, -lines);
    }

    fn scroll_focused_page(&mut self, direction: isize) {
        let pane = self.workspace.focused_pane();
        let rows = self
            .surfaces
            .get(&pane)
            .and_then(|surface| surface.session.size().ok())
            .map_or(1, |(_, rows)| rows) as isize;
        self.scroll_pane(pane, direction * rows);
    }

    fn scroll_focused(&mut self, delta: isize) {
        let pane = self.workspace.focused_pane();
        self.scroll_pane(pane, delta);
    }

    fn scroll_focused_top(&mut self) {
        let pane = self.workspace.focused_pane();
        let offset = match self.surfaces.get(&pane) {
            Some(surface) => match surface.session.scrollbar() {
                Ok(scrollbar) => scrollbar.offset as isize,
                Err(err) => {
                    eprintln!("tking: {err}");
                    return;
                }
            },
            None => return,
        };
        self.scroll_pane(pane, -offset);
    }

    fn scroll_focused_bottom(&mut self) {
        let pane = self.workspace.focused_pane();
        let Some(surface) = self.surfaces.get_mut(&pane) else {
            return;
        };
        if let Err(err) = surface.session.scroll_to_bottom() {
            eprintln!("tking: {err}");
            return;
        }
        self.refresh();
    }

    fn scroll_pane(&mut self, pane: PaneId, delta: isize) {
        let Some(surface) = self.surfaces.get_mut(&pane) else {
            return;
        };
        if let Err(err) = surface.session.scroll(delta) {
            eprintln!("tking: {err}");
            return;
        }
        self.refresh();
    }

    fn set_font_size(&mut self, font_size: f32) {
        if let Err(err) = self.ui.set_font_size(font_size.max(4.0)) {
            eprintln!("tking: {err}");
            return;
        }
        self.apply_layout();
        self.refresh();
    }

    fn ime_commit(&mut self, text: &str) {
        if text.is_empty() {
            return;
        }
        let pane = self.workspace.focused_pane();
        if self.agent_panes.contains_key(&pane) {
            if self.agent_target(pane).is_some() {
                self.agent_input(pane, crate::agent_input::paste_command(text));
            }
            return;
        }
        if let Some(surface) = self.surfaces.get_mut(&pane)
            && let Err(err) = surface.session.write(text.as_bytes())
        {
            eprintln!("tking: {err}");
        }
    }

    fn resized(&mut self, size: PhysicalSize<u32>) {
        if !self.window.is_maximized() && size.width > 0 && size.height > 0 {
            self.geometry.width = size.width;
            self.geometry.height = size.height;
        }
        if let Some(gpu) = self.gpu.as_mut()
            && let Err(err) = gpu.resize(size.width, size.height)
        {
            eprintln!("tking: {err}");
        }
        self.apply_layout();
        self.refresh();
    }

    fn moved(&mut self, position: PhysicalPosition<i32>) {
        if !self.window.is_maximized() {
            self.geometry.x = position.x;
            self.geometry.y = position.y;
        }
    }

    fn scale_changed(&mut self, scale_factor: f64) {
        if let Err(err) = self.ui.set_scale(scale_factor as f32) {
            eprintln!("tking: {err}");
        }
        self.apply_layout();
        self.refresh();
    }

    fn redraw(&mut self) {
        self.refresh_suggestions();
        self.search_tick();
        let visible: Vec<PaneId> = self.pane_rects.iter().map(|(pane, _)| *pane).collect();
        let mut render_dirty = false;
        for pane in &visible {
            if let Some(surface) = self.surfaces.get_mut(pane) {
                let dirty = surface
                    .session
                    .render_mut()
                    .map(|render| render.dirty().unwrap_or(true))
                    .unwrap_or(true);
                render_dirty |= dirty;
                // A placement can move without touching a cell, so the row
                // dirty flag alone would keep the image off screen.
                let images = surface.session.image_generation().unwrap_or(0);
                render_dirty |= images != surface.images;
                surface.images = images;
            }
        }
        if !self.dirty && !render_dirty {
            return;
        }
        self.dirty = false;
        let start = Instant::now();
        self.sync_motion(start);
        let header_motion = self.motion.header_motion(start);
        let panes_with_bars: Vec<PaneId> = self.pane_rects.iter().map(|(pane, _)| *pane).collect();
        let scrollbar_motion = self.motion.scrollbar_motion(&panes_with_bars, start);
        if self.motion.animating() {
            self.motion.frame_at = Some(start + ANIMATION_FRAME);
        } else {
            self.motion.frame_at = None;
        }

        let size = self.window.inner_size();
        let titles: Vec<String> = (0..self.workspace.tab_count())
            .map(|index| self.tab_title(index))
            .collect();
        let header = Header {
            titles: &titles,
            active: self.workspace.active_index(),
            hover: self.header_hover,
            motion: Some(&header_motion),
            maximized: self.window.is_maximized(),
            focused: self.focused,
        };

        let find = self.find.as_ref().map(|find| FindView {
            needle: find.needle.clone(),
            focused: find.focused,
            total: find.total,
            selected: find.selected,
            running: find.running,
        });

        let scene = {
            let focused = self.workspace.focused_pane();
            let find_pane = self.find_rect(focused);
            let rects: HashMap<PaneId, Rect> = self.pane_rects.iter().copied().collect();
            let suggest = self.suggest.as_ref().and_then(|popup| {
                let pane = *rects.get(&popup.pane)?;
                Some(SuggestView {
                    items: popup.items.clone(),
                    selected: popup.selected,
                    col: popup.anchor_col,
                    row: popup.anchor_row,
                    pane,
                })
            });
            let mut panes = Vec::with_capacity(self.pane_rects.len());
            for (pane, surface) in self.surfaces.iter_mut() {
                if let Some(rect) = rects.get(pane) {
                    let (scrollbar, scrollbar_hover) =
                        scrollbar_motion.get(pane).copied().unwrap_or((0.0, 0.0));
                    panes.push(PaneView {
                        id: *pane,
                        rect: *rect,
                        session: &mut surface.session,
                        focused: *pane == focused,
                        scrollbar,
                        scrollbar_hover,
                        overlay: self.workspace.is_floating(*pane),
                    });
                }
            }
            // Floating panes paint over their siblings, so they go last.
            panes.sort_by_key(|pane| pane.overlay);
            let bar = find.as_ref().and_then(|bar| {
                Some(FindBar {
                    needle: &bar.needle,
                    focused: bar.focused,
                    total: bar.total,
                    selected: bar.selected,
                    running: bar.running,
                    pane: find_pane?,
                })
            });
            let suggestions = suggest.as_ref().map(|view| SuggestionPopup {
                pane: view.pane,
                col: view.col,
                row: view.row,
                items: &view.items,
                selected: view.selected,
            });
            let mut frame = Frame {
                width: size.width,
                height: size.height,
                panes,
                header: (self.role != Role::Quick).then_some(header),
                find: bar,
                suggestions,
            };
            match self.ui.build_frame(&mut frame) {
                Ok(scene) => scene,
                Err(err) => {
                    eprintln!("tking: {err}");
                    return;
                }
            }
        };

        let built = start.elapsed();
        if let Some(gpu) = self.gpu.as_mut() {
            if let Err(err) = gpu.draw(&self.ui, &scene) {
                eprintln!("tking: {err}");
                return;
            }
            let drawn = start.elapsed();
            if let Err(err) = gpu.present() {
                eprintln!("tking: {err}");
            }
            if self.trace {
                eprintln!(
                    "frame: build {:?} draw {:?} present {:?} ({} solids, {} glyphs)",
                    built,
                    drawn - built,
                    start.elapsed() - drawn,
                    scene.solids.len(),
                    scene.glyphs.len()
                );
            }
        }
        for pane in &visible {
            if let Some(surface) = self.surfaces.get_mut(pane)
                && let Ok(render) = surface.session.render_mut()
            {
                let _ = render.clean();
            }
        }
        self.update_title();
    }

    fn tab_title(&self, index: usize) -> String {
        let tab = &self.workspace.tabs()[index];
        let surface = self.surfaces.get(&tab.focused);
        let mut title = surface
            .and_then(|surface| surface.pty_session().title())
            .filter(|title| !title.is_empty() && !names_the_shell(title))
            .or_else(|| surface.and_then(|surface| self.extension_title(&surface.kind)))
            .or_else(|| {
                surface
                    .and_then(|surface| surface.pty_session().working_dir())
                    .and_then(|dir| {
                        dir.rsplit(['\\', '/'])
                            .next()
                            .filter(|name| !name.is_empty())
                            .map(str::to_owned)
                    })
            })
            .unwrap_or_else(|| self.config.title.clone());
        if surface.is_some_and(|surface| surface.exited) {
            title.push_str(" (exited)");
        }
        title
    }

    fn update_title(&mut self) {
        let base = if self.config.title_from_shell {
            let pane = self.workspace.focused_pane();
            self.surfaces
                .get(&pane)
                .and_then(|surface| surface.pty_session().title())
                .filter(|title| !title.is_empty())
                .unwrap_or_else(|| self.config.title.clone())
        } else {
            self.config.title.clone()
        };
        let mut title = base;
        if let Some(version) = self.update {
            title = format!("{title} — update {version} available");
        }
        if self.title.as_deref() == Some(title.as_str()) {
            return;
        }
        self.window.set_title(&title);
        self.title = Some(title);
    }
}

/// The program and arguments for an extension surface; PowerShell scripts
/// run through `powershell.exe -File`.
fn extension_program(path: &Path, args: &[String]) -> (String, Vec<String>) {
    let extension = path
        .extension()
        .and_then(|ext| ext.to_str())
        .map(|ext| ext.to_ascii_lowercase());
    match extension.as_deref() {
        Some("ps1") => {
            let mut all = vec![
                "-NoProfile".to_owned(),
                "-ExecutionPolicy".to_owned(),
                "Bypass".to_owned(),
                "-File".to_owned(),
                path.display().to_string(),
            ];
            all.extend(args.iter().cloned());
            ("powershell.exe".to_owned(), all)
        }
        Some("cmd") | Some("bat") => {
            let mut all = vec!["/C".to_owned(), path.display().to_string()];
            all.extend(args.iter().cloned());
            ("cmd.exe".to_owned(), all)
        }
        _ => (path.display().to_string(), args.to_vec()),
    }
}

fn color_hex(rgb: Rgb) -> String {
    format!("#{:02x}{:02x}{:02x}", rgb.r, rgb.g, rgb.b)
}

fn theme_env(theme: &tking_core::Theme) -> Vec<(String, String)> {
    let mut env = vec![
        (
            "TKING_THEME_BACKGROUND".to_owned(),
            color_hex(theme.background),
        ),
        (
            "TKING_THEME_FOREGROUND".to_owned(),
            color_hex(theme.foreground),
        ),
        ("TKING_THEME_CURSOR".to_owned(), color_hex(theme.cursor)),
        (
            "TKING_THEME_SELECTION_BACKGROUND".to_owned(),
            color_hex(theme.selection_background),
        ),
        (
            "TKING_THEME_SELECTION_FOREGROUND".to_owned(),
            color_hex(theme.selection_foreground),
        ),
    ];
    for (index, color) in theme.ansi.iter().enumerate() {
        env.push((format!("TKING_THEME_ANSI_{index}"), color_hex(*color)));
    }
    env
}

fn theme_value(theme: &tking_core::Theme) -> Value {
    Value::Object(
        theme_env(theme)
            .into_iter()
            .map(|(key, value)| (key, Value::String(value)))
            .collect(),
    )
}

/// The environment `agent.exe --agent-mode` starts with: the theme, its
/// pane, and the bridge endpoint it connects to.
fn agent_env(
    theme: &tking_core::Theme,
    pane: PaneId,
    endpoint: &bridge::Endpoint,
) -> Vec<(String, String)> {
    let mut env = theme_env(theme);
    env.push(("TKING_SURFACE".to_owned(), format!("{AGENT_ID}.agent")));
    env.push(("TKING_PANE".to_owned(), pane.0.to_string()));
    env.push(("TKING_BRIDGE".to_owned(), endpoint.pipe.clone()));
    env.push(("TKING_BRIDGE_TOKEN".to_owned(), endpoint.token.clone()));
    merged_env(env)
}

fn agent_manifest() -> tking_core::Manifest {
    tking_core::Manifest {
        id: AGENT_ID.to_owned(),
        name: "tking agent".to_owned(),
        version: tking_core::Version::parse("0.0.0").expect("version"),
        api: tking_core::extension::API_VERSION,
        min_tking: tking_core::Version::parse("0.0.0").expect("version"),
        summary: String::new(),
        author: String::new(),
        homepage: None,
        permissions: vec![
            tking_core::extension::Permission::TerminalRead,
            tking_core::extension::Permission::TerminalInput,
            tking_core::extension::Permission::Workspace,
            tking_core::extension::Permission::Dialogs,
            tking_core::extension::Permission::Notify,
        ],
        surfaces: vec![tking_core::Surface {
            id: "agent".to_owned(),
            title: "Agent".to_owned(),
            program: AGENT_EXE.to_owned(),
            args: vec!["--agent-mode".to_owned()],
            default_keybind: None,
        }],
    }
}

/// The parent environment plus `extra`, replacing keys case-insensitively.
///
/// Windows keeps hidden per-drive working directory entries such as `=C:`
/// and `=ExitCode` in its environment block; their names contain `=`, which
/// a child environment block rejects, so they are left out.
fn merged_env(extra: Vec<(String, String)>) -> Vec<(String, String)> {
    let parent = std::env::vars_os().map(|(key, value)| {
        (
            key.to_string_lossy().into_owned(),
            value.to_string_lossy().into_owned(),
        )
    });
    merge_env(parent, extra)
}

fn merge_env(
    parent: impl IntoIterator<Item = (String, String)>,
    extra: Vec<(String, String)>,
) -> Vec<(String, String)> {
    let mut env: Vec<(String, String)> = parent
        .into_iter()
        .filter(|(key, _)| !key.is_empty() && !key.contains('='))
        .collect();
    for (key, value) in extra {
        env.retain(|(existing, _)| !existing.eq_ignore_ascii_case(&key));
        env.push((key, value));
    }
    env
}

fn manifest_bindings(installed: &[extensions::Installed]) -> Vec<Binding> {
    let mut bindings: Vec<Binding> = Vec::new();
    for item in installed {
        for surface in &item.manifest.surfaces {
            let Some(chord) = &surface.default_keybind else {
                continue;
            };
            let Ok((mods, key)) = tking_core::config::parse_trigger(chord) else {
                continue;
            };
            if bindings
                .iter()
                .any(|binding| binding.key == key && binding.mods == mods)
            {
                continue;
            }
            bindings.push(Binding {
                mods,
                key,
                action: Action::Extension(format!("{}.{}", item.manifest.id, surface.id)),
                global: false,
            });
        }
    }
    bindings
}

/// The find bar's data for one frame, owned so the frame can borrow it.
struct FindView {
    needle: String,
    focused: bool,
    total: usize,
    selected: Option<usize>,
    running: bool,
}

/// What a key press does to the open suggestion popup.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SuggestAction {
    Accept,
    Move(isize),
    Dismiss,
}

/// Map a key press to a suggestion-popup action. Plain arrows are left to the
/// shell so they keep browsing command history; Ctrl+arrows move the selection.
fn suggest_action(
    mods: tking_core::GhosttyMods,
    key: Option<tking_core::GhosttyKey>,
) -> Option<SuggestAction> {
    if mods & (tking_vt_sys::GHOSTTY_MODS_ALT | tking_vt_sys::GHOSTTY_MODS_SUPER) != 0 {
        return None;
    }
    let ctrl = mods & tking_vt_sys::GHOSTTY_MODS_CTRL != 0;
    let shift = mods & tking_vt_sys::GHOSTTY_MODS_SHIFT != 0;
    match key? {
        tking_core::GhosttyKey::Tab if !ctrl && !shift => Some(SuggestAction::Accept),
        tking_core::GhosttyKey::ArrowUp if ctrl && !shift => Some(SuggestAction::Move(-1)),
        tking_core::GhosttyKey::ArrowDown if ctrl && !shift => Some(SuggestAction::Move(1)),
        tking_core::GhosttyKey::Escape if !ctrl => Some(SuggestAction::Dismiss),
        _ => None,
    }
}

/// Whether a chord bound to `Action::Copy` goes to the program instead of
/// copying.
///
/// `Ctrl+C` is the interrupt every terminal program expects, so it copies
/// only when the focused pane has a selection and otherwise passes through
/// (in omo a `^C` clears the input line). The other copy chords
/// (`Ctrl+Shift+C`, `Ctrl+Insert`) always stay copy chords.
fn copy_passes(key: GhosttyKey, mods: GhosttyMods, has_selection: bool) -> bool {
    key == GhosttyKey::C && mods == tking_vt_sys::GHOSTTY_MODS_CTRL && !has_selection
}

/// The suggestion popup's data for one frame, owned so the frame can borrow it.
struct SuggestView {
    items: Vec<tking_core::Suggestion>,
    selected: usize,
    col: u16,
    row: u32,
    pane: Rect,
}

/// The system clipboard behind the core trait.
struct SystemClipboard;

impl tking_core::Clipboard for SystemClipboard {
    fn read_text(&self) -> Option<String> {
        clipboard::read_text()
    }

    fn write_text(&self, text: &str) -> bool {
        clipboard::write_text(text)
    }
}

/// Whether a terminal title is only the shell's own executable path.
///
/// A console host names its window after itself when it starts, which says
/// nothing about the session; the tab shows the directory instead.
fn names_the_shell(title: &str) -> bool {
    let lower = title.to_ascii_lowercase();
    lower.ends_with(".exe") && lower.contains(['\\', '/'])
}

/// Title and body for a finished-command notification.
fn finished_notification(exit: i32, duration: Duration, command: &str) -> (String, String) {
    let title = if exit == 0 {
        "Command finished"
    } else {
        "Command failed"
    };
    let mut body = String::new();
    let command = command.trim();
    if !command.is_empty() {
        body.push_str(&truncate_text(command, 120));
        body.push_str(" — ");
    }
    let seconds = duration.as_secs().max(1);
    if exit == 0 {
        body.push_str(&format!("done in {seconds}s"));
    } else {
        body.push_str(&format!("exit {exit} after {seconds}s"));
    }
    (title.to_owned(), body)
}

fn truncate_text(text: &str, max: usize) -> String {
    let mut out: String = text.chars().take(max).collect();
    if text.chars().count() > max {
        out.push('…');
    }
    out
}

/// The system notification sound for BEL.
fn beep() {
    use windows::Win32::System::Diagnostics::Debug::MessageBeep;
    use windows::Win32::UI::WindowsAndMessaging::MB_OK;
    // SAFETY: MB_OK is a valid sound alias; the call takes no pointers.
    unsafe {
        let _ = MessageBeep(MB_OK);
    }
}

/// Open a link in the default browser.
///
/// The scheme is checked again here: a `file:` or custom URI in terminal
/// output must never reach the shell.
fn open_url(url: &str) {
    use windows::Win32::UI::Shell::ShellExecuteW;
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
    use windows::core::{HSTRING, PCWSTR};

    if !tking_core::links::openable(url) {
        return;
    }
    let operation = HSTRING::from("open");
    let target = HSTRING::from(url);
    // SAFETY: both strings are NUL-terminated and live for the call; the
    // remaining parameters are null, which ShellExecuteW accepts.
    unsafe {
        ShellExecuteW(
            None,
            PCWSTR(operation.as_ptr()),
            PCWSTR(target.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        );
    }
}

/// Which window edge `(x, y)` is within `band` pixels of, for resizing.
fn edge_at(x: f64, y: f64, width: u32, height: u32, band: f64) -> Option<ResizeDirection> {
    let width = width as f64;
    let height = height as f64;
    let left = x < band;
    let right = x >= width - band;
    let top = y < band;
    let bottom = y >= height - band;
    match (left, right, top, bottom) {
        (true, _, true, _) => Some(ResizeDirection::NorthWest),
        (true, _, _, true) => Some(ResizeDirection::SouthWest),
        (_, true, true, _) => Some(ResizeDirection::NorthEast),
        (_, true, _, true) => Some(ResizeDirection::SouthEast),
        (true, ..) => Some(ResizeDirection::West),
        (_, true, ..) => Some(ResizeDirection::East),
        (_, _, true, _) => Some(ResizeDirection::North),
        (_, _, _, true) => Some(ResizeDirection::South),
        _ => None,
    }
}

/// Whether `position` is the second press of a double click on the header.
fn is_double_click(
    previous: Option<(Instant, PhysicalPosition<f64>)>,
    now: Instant,
    position: PhysicalPosition<f64>,
) -> bool {
    previous.is_some_and(|(at, last)| {
        now.duration_since(at) < Duration::from_millis(400)
            && (last.x - position.x).abs() < 4.0
            && (last.y - position.y).abs() < 4.0
    })
}

/// The pointer shape over a clickable part of the header.
fn cursor_icon(hover: Option<HeaderHit>) -> CursorIcon {
    match hover {
        Some(HeaderHit::Tab(_) | HeaderHit::CloseTab(_) | HeaderHit::NewTab) => CursorIcon::Pointer,
        _ => CursorIcon::Default,
    }
}

/// The pointer shape for resizing from a window edge.
fn resize_cursor(direction: ResizeDirection) -> CursorIcon {
    match direction {
        ResizeDirection::East | ResizeDirection::West => CursorIcon::EwResize,
        ResizeDirection::North | ResizeDirection::South => CursorIcon::NsResize,
        ResizeDirection::NorthEast | ResizeDirection::SouthWest => CursorIcon::NeswResize,
        ResizeDirection::NorthWest | ResizeDirection::SouthEast => CursorIcon::NwseResize,
    }
}

/// The shell to launch: the configured command, else PowerShell.
fn shell_command(config: &Config) -> CommandSpec {
    let mut spec = config.command.clone().unwrap_or_else(|| CommandSpec {
        program: DEFAULT_SHELL.to_owned(),
        ..Default::default()
    });
    if spec.cwd.is_none() {
        spec.cwd = home_dir();
    }
    spec
}

fn fallback_shell() -> CommandSpec {
    CommandSpec {
        program: FALLBACK_SHELL.to_owned(),
        cwd: home_dir(),
        ..Default::default()
    }
}

fn home_dir() -> Option<PathBuf> {
    std::env::var_os("USERPROFILE").map(PathBuf::from)
}

/// The UI settings built from the app config.
fn ui_config(config: &Config, scale: f32) -> UiConfig {
    UiConfig {
        scale,
        font_size: config.font_size,
        padding: config.padding(),
        font_families: config.font_families.clone(),
        font_family_bold: config.font_family_bold.clone(),
        font_family_italic: config.font_family_italic.clone(),
        font_family_bold_italic: config.font_family_bold_italic.clone(),
        font_features: config.font_features.clone(),
        selection_background: Some(config.theme.selection_background),
        selection_foreground: Some(config.theme.selection_foreground),
        cursor_text: config.theme.cursor_text,
        background: config.theme.background,
        foreground: config.theme.foreground,
        background_opacity: config.background_opacity,
        background_image_opacity: config.background_image_opacity,
        ..Default::default()
    }
}

fn load_background(path: Option<&Path>) -> Option<tking_core::Image> {
    let path = path?;
    match background::load(path) {
        Ok(image) => Some(image),
        Err(err) => {
            eprintln!("tking: background image: {err}");
            None
        }
    }
}

/// Give the process one taskbar identity.
fn set_app_user_model_id() {
    use windows::Win32::UI::Shell::SetCurrentProcessExplicitAppUserModelID;
    use windows::core::PCWSTR;

    let app_id: Vec<u16> = APP_USER_MODEL_ID.encode_utf16().chain(Some(0)).collect();
    // SAFETY: the string is null-terminated and alive for the call; the call
    // only registers process state and a failure is harmless.
    unsafe {
        let _ = SetCurrentProcessExplicitAppUserModelID(PCWSTR(app_id.as_ptr()));
    }
}

/// Read the default config file, print its errors and apply no overrides.
pub fn load_config() -> Config {
    load_config_at(None, &[]).config
}

/// Read `path` (or the default config) and apply CLI overrides; a missing
/// default file is not an error.
pub fn load_config_at(path: Option<&Path>, overrides: &[(String, String)]) -> ConfigLoad {
    load_config_with(path, config_path().as_deref(), overrides)
}

/// Read `path` (explicit `--config-file`) or `default`, keeping whichever
/// root is used watched even while it is missing, and apply CLI overrides.
fn load_config_with(
    path: Option<&Path>,
    default: Option<&Path>,
    overrides: &[(String, String)],
) -> ConfigLoad {
    let mut load = match path {
        Some(path) => ConfigLoad::load(path),
        None => match default {
            Some(path) if path.exists() => ConfigLoad::load(path),
            Some(path) => ConfigLoad {
                watched: vec![path.to_path_buf()],
                ..ConfigLoad::default()
            },
            None => ConfigLoad::default(),
        },
    };
    for (name, value) in overrides {
        if let Err(message) = load.config.set(name, value) {
            load.errors.push(ConfigError {
                file: None,
                line: 0,
                message: format!("--{name}: {message}"),
            });
        }
    }
    for error in &load.errors {
        eprintln!("tking: {error}");
    }
    load
}

/// Size and modification time of every watched config file.
type ConfigStamp = (PathBuf, Option<(u64, SystemTime)>);

/// Stamps for the extensions folder and each installed manifest: an install,
/// an update or a removal done by another process changes one of them.
fn extensions_stamp() -> Vec<ConfigStamp> {
    let Some(root) = extensions::extensions_dir() else {
        return Vec::new();
    };
    let mut stamp = config_stamp(std::slice::from_ref(&root));
    let Ok(entries) = std::fs::read_dir(&root) else {
        return stamp;
    };
    let mut manifests: Vec<PathBuf> = entries
        .flatten()
        .map(|entry| entry.path().join("manifest.json"))
        .collect();
    manifests.sort();
    stamp.extend(config_stamp(&manifests));
    stamp
}

/// Watch stamps for `files`; a missing file is `None` and still watched.
fn config_stamp(files: &[PathBuf]) -> Vec<ConfigStamp> {
    files
        .iter()
        .map(|path| {
            let stamp = std::fs::metadata(path)
                .ok()
                .and_then(|meta| Some((meta.len(), meta.modified().ok()?)));
            (path.clone(), stamp)
        })
        .collect()
}

/// Watches the files a config load depended on: the root (or the default
/// config path when no `--config-file` is given) and every discovered
/// include, read or not.
struct ConfigWatch {
    files: Vec<PathBuf>,
    stamp: Vec<ConfigStamp>,
}

impl ConfigWatch {
    /// Watch `files` as they are now.
    fn new(files: Vec<PathBuf>) -> Self {
        let stamp = config_stamp(&files);
        Self { files, stamp }
    }

    /// Whether a watched file appeared, changed or vanished.
    fn changed(&self) -> bool {
        config_stamp(&self.files) != self.stamp
    }

    /// Watch what a load depended on, even when it failed, so a fix to a
    /// broken file is noticed; the caller keeps its working config then.
    fn record(&mut self, files: Vec<PathBuf>) {
        self.files = files;
        self.stamp = config_stamp(&self.files);
    }
}

/// Re-read the config after a watched file changed; `None` keeps the working
/// config because the load had errors, and still records what it depended on.
fn reload_config_from(
    watch: &mut ConfigWatch,
    path: Option<&Path>,
    default: Option<&Path>,
    overrides: &[(String, String)],
) -> Option<Config> {
    let load = load_config_with(path, default, overrides);
    watch.record(load.watched);
    if !load.errors.is_empty() {
        return None;
    }
    Some(load.config)
}

/// `%APPDATA%\tking\config`.
pub fn config_path() -> Option<PathBuf> {
    std::env::var_os("APPDATA").map(|dir| PathBuf::from(dir).join("tking").join("config"))
}

/// `%APPDATA%\tking\state`.
pub fn state_path() -> Option<PathBuf> {
    std::env::var_os("APPDATA").map(|dir| PathBuf::from(dir).join("tking").join("state"))
}

/// `%APPDATA%\tking\suggestions`.
pub fn suggestions_path() -> Option<PathBuf> {
    std::env::var_os("APPDATA").map(|dir| PathBuf::from(dir).join("tking").join("suggestions"))
}

fn quick_placement() -> QuickPlacement {
    use windows::Win32::Foundation::POINT;
    use windows::Win32::Graphics::Gdi::{
        GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromPoint,
    };
    use windows::Win32::UI::WindowsAndMessaging::GetCursorPos;
    let mut point = POINT { x: 0, y: 0 };
    // SAFETY: `point` is a valid out pointer.
    let _ = unsafe { GetCursorPos(&mut point) };
    // SAFETY: MonitorFromPoint takes its point by value.
    let monitor = unsafe { MonitorFromPoint(point, MONITOR_DEFAULTTONEAREST) };
    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    // SAFETY: `info` is initialized with its size.
    if unsafe { GetMonitorInfoW(monitor, &mut info) }.as_bool() {
        let work = info.rcWork;
        QuickPlacement {
            x: work.left,
            y: work.top,
            width: (work.right - work.left).max(0) as u32,
            height: ((work.bottom - work.top) / 2).max(1) as u32,
        }
    } else {
        QuickPlacement {
            x: 0,
            y: 0,
            width: 800,
            height: 400,
        }
    }
}

fn monitor_work_area(left: i32, top: i32, right: i32, bottom: i32) -> Option<WorkArea> {
    use windows::Win32::Foundation::RECT;
    use windows::Win32::Graphics::Gdi::{
        GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromRect,
    };
    let rect = RECT {
        left,
        top,
        right,
        bottom,
    };
    // SAFETY: `rect` is valid for the call and `info` is initialized with its size.
    let monitor = unsafe { MonitorFromRect(&rect, MONITOR_DEFAULTTONEAREST) };
    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    if unsafe { GetMonitorInfoW(monitor, &mut info) }.as_bool() {
        let work = info.rcWork;
        Some(WorkArea {
            x: work.left,
            y: work.top,
            width: (work.right - work.left).max(0) as u32,
            height: (work.bottom - work.top).max(0) as u32,
        })
    } else {
        None
    }
}

/// A pty whose teardown blocks until the test releases it (bounded at
/// five seconds so a test that waits on the UI thread fails instead of
/// hanging forever).
#[cfg(test)]
struct BlockingPty {
    kill: Arc<AtomicBool>,
    started: mpsc::Sender<()>,
    finished: Arc<AtomicBool>,
    release: Arc<(std::sync::Mutex<bool>, std::sync::Condvar)>,
}

#[cfg(test)]
impl Pty for BlockingPty {
    fn try_clone_reader(&self) -> std::io::Result<Box<dyn Read + Send>> {
        Err(std::io::Error::other("not used"))
    }

    fn take_writer(&mut self) -> std::io::Result<Box<dyn std::io::Write + Send>> {
        Err(std::io::Error::other("not used"))
    }

    fn resize(&self, _size: PtySize) -> std::io::Result<()> {
        Ok(())
    }

    fn try_wait(&mut self) -> std::io::Result<Option<i32>> {
        Ok(None)
    }

    fn kill(&mut self) -> std::io::Result<()> {
        self.kill.store(true, Ordering::SeqCst);
        Ok(())
    }
}

#[cfg(test)]
impl Drop for BlockingPty {
    fn drop(&mut self) {
        let _ = self.started.send(());
        let (lock, cv) = &*self.release;
        let mut released = lock.lock().unwrap();
        let until = Instant::now() + Duration::from_secs(5);
        while !*released {
            let now = Instant::now();
            if now >= until {
                break;
            }
            released = cv.wait_timeout(released, until - now).unwrap().0;
        }
        self.finished.store(true, Ordering::SeqCst);
    }
}

#[cfg(all(test, windows))]
mod agent_tests {
    use super::*;

    use winit::application::ApplicationHandler;
    use winit::event::WindowEvent;
    use winit::event_loop::{ActiveEventLoop, ControlFlow};
    use winit::window::WindowId;

    fn rows(state: &mut State, pane: PaneId) -> Vec<String> {
        state
            .surfaces
            .get_mut(&pane)
            .and_then(|surface| surface.session.text().ok())
            .unwrap_or_default()
    }

    fn debug_log() -> String {
        std::env::var_os("TKING_AGENT_DEBUG")
            .and_then(|path| std::fs::read_to_string(path).ok())
            .unwrap_or_default()
    }

    fn key(code: tking_core::GhosttyKey, ch: char) -> KeyInput {
        KeyInput {
            key: code,
            mods: 0,
            action: tking_core::KeyAction::Press,
            consumed_mods: 0,
            text: ch.to_string(),
            unshifted: (!ch.is_control()).then_some(ch),
        }
    }

    /// Replace a pane's input sink with a capture buffer: keys routed to
    /// the pane land there instead of the pty.
    fn capture_writer(
        state: &mut State,
        pane: PaneId,
    ) -> std::sync::Arc<std::sync::Mutex<Vec<u8>>> {
        struct Capture(std::sync::Arc<std::sync::Mutex<Vec<u8>>>);
        impl std::io::Write for Capture {
            fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
                self.0.lock().unwrap().extend_from_slice(buf);
                Ok(buf.len())
            }
            fn flush(&mut self) -> std::io::Result<()> {
                Ok(())
            }
        }
        let sink = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        state
            .surfaces
            .get_mut(&pane)
            .unwrap()
            .session
            .attach_writer(Box::new(Capture(std::sync::Arc::clone(&sink))))
            .unwrap();
        sink
    }

    fn panic_message(payload: Box<dyn std::any::Any + Send>) -> String {
        payload
            .downcast_ref::<String>()
            .cloned()
            .or_else(|| payload.downcast_ref::<&str>().map(|s| (*s).to_owned()))
            .unwrap_or_else(|| "panic".to_owned())
    }

    fn isolated_cli(config_file: &Path, command: Option<&str>) -> Cli {
        let mut overrides = vec![
            ("window-save-state".to_owned(), "never".to_owned()),
            ("session-restore".to_owned(), "false".to_owned()),
            ("update-check".to_owned(), "false".to_owned()),
        ];
        if let Some(command) = command {
            overrides.push(("command".to_owned(), command.to_owned()));
        }
        Cli {
            config_file: Some(config_file.to_path_buf()),
            overrides,
            ..Cli::default()
        }
    }

    /// After the agent leaves: nothing tracked, the bridge is gone, a shell
    /// runs in the pane and the agent's screen is not shown.
    fn left_agent_mode(state: &mut State, pane: PaneId) -> Result<(), String> {
        let visible = rows(state, pane);
        let mut problems = Vec::new();
        if state.agent_children.contains_key(&pane) {
            problems.push("agent child still tracked".to_owned());
        }
        if state.bridges.contains_key(&pane) {
            problems.push("bridge still open".to_owned());
        }
        if state
            .surfaces
            .get(&pane)
            .is_none_or(|surface| surface.pty.is_none())
        {
            problems.push("shell was not restarted".to_owned());
        }
        if visible.iter().any(|row| row.contains("mode: exec")) {
            problems.push(format!("agent screen still visible: {visible:?}"));
        }
        if problems.is_empty() {
            Ok(())
        } else {
            Err(problems.join("; "))
        }
    }

    /// Agent mode on a real window: first the state and bridge driven by hand
    /// (no agent process), then pane launch failures (a missing shell must
    /// not panic the layout), then the real `agent.exe --agent-mode`
    /// installed in the profile (the QA profile env): its frames reach the
    /// pane's VT, keys typed in the pane reach the agent, and `/exit` brings
    /// the shell back. Resumed runs inside `run_app`, so the checks happen
    /// there and leave the result for the test to assert.
    #[test]
    #[ignore = "owns the process event loop; run --ignored agent_tests::"]
    fn agent_mode_lifecycle_on_a_real_window() {
        struct Harness {
            proxy: EventLoopProxy<UserEvent>,
            state: Option<State>,
            phase: u8,
            deadline: Option<Instant>,
            result: Option<Result<(), String>>,
        }
        impl Harness {
            fn finish(&mut self, event_loop: &ActiveEventLoop, result: Result<(), String>) {
                if let Some(state) = self.state.as_mut() {
                    state.shutdown();
                }
                self.result = Some(result);
                event_loop.exit();
            }

            fn hand_driven(&self, event_loop: &ActiveEventLoop) -> Result<(), String> {
                let check = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    let cli = Cli::default();
                    let mut state =
                        State::new(event_loop, self.proxy.clone(), cli, Role::Main).unwrap();
                    // No real agent here: this test drives the bridge by hand.
                    state.spawn_agent = false;
                    let pane = state.workspace.focused_pane();
                    assert!(state.surfaces.contains_key(&pane));
                    // The shell's screen before agent mode: it must be back
                    // when the agent leaves.
                    state
                        .surfaces
                        .get_mut(&pane)
                        .unwrap()
                        .session
                        .feed(b"shell marker\r\n");
                    state.toggle_agent_mode();
                    assert!(state.agent_panes.contains_key(&pane));
                    assert!(state.bridges.contains_key(&pane));
                    let rows = state
                        .surfaces
                        .get_mut(&pane)
                        .unwrap()
                        .session
                        .text()
                        .unwrap();
                    assert!(rows.iter().all(|row| row.trim().is_empty()), "{rows:?}");
                    // Before hello the agent is not ready: no target yet.
                    assert!(state.agent_target(pane).is_none());
                    let line = crate::agent_input::resize_command(80, 24);
                    state.agent_input(pane, line);
                    assert!(state.agent_target(pane).is_none());
                    // With a live agent on the pane's bridge, keys are pushed
                    // to the agent and the pane's VT stays untouched.
                    drop(state.bridges.remove(&pane));
                    let endpoint = state.ensure_agent_bridge(pane).unwrap();
                    let (reply_tx, reply_rx) = mpsc::channel();
                    state.handle_bridge(
                        pane,
                        bridge::BridgeRequest {
                            id: 1,
                            method: "hello".to_owned(),
                            params: Value::Object(vec![
                                ("token".to_owned(), Value::String(endpoint.token.clone())),
                                ("api".to_owned(), Value::Number(2.0)),
                            ]),
                        },
                        reply_tx,
                    );
                    assert!(reply_rx.try_recv().is_ok());
                    // Hello marks the agent ready: it takes the keys now.
                    assert!(state.agent_target(pane).is_some());
                    let mut client = std::fs::OpenOptions::new()
                        .read(true)
                        .write(true)
                        .open(&endpoint.pipe)
                        .unwrap();
                    let line = crate::agent_input::resize_command(80, 24);
                    state.agent_input(pane, line);
                    let input = KeyInput {
                        key: tking_core::GhosttyKey::G,
                        mods: 0,
                        action: tking_core::KeyAction::Press,
                        consumed_mods: 0,
                        text: "a".to_owned(),
                        unshifted: Some('a'),
                    };
                    assert!(state.route_key(input));
                    // Give the bridge writer a moment to flush the queue.
                    std::thread::sleep(Duration::from_millis(200));
                    let rows = state
                        .surfaces
                        .get_mut(&pane)
                        .unwrap()
                        .session
                        .text()
                        .unwrap();
                    assert!(rows.iter().all(|row| row.trim().is_empty()), "{rows:?}");
                    // A real client on the pipe receives resize, then key.
                    let resize = bridge::read_line_within(&mut client, Duration::from_secs(3));
                    assert!(resize.contains(r#""command":"agent.input""#), "{resize}");
                    assert!(
                        resize.contains(r#""kind":"resize","cols":80,"rows":24"#),
                        "{resize}"
                    );
                    let key = bridge::read_line_within(&mut client, Duration::from_secs(3));
                    assert!(key.contains(r#""kind":"key""#), "{key}");
                    assert!(
                        key.contains(&format!(r#""key":{}"#, tking_core::GhosttyKey::G as i32)),
                        "{key}"
                    );
                    assert!(key.contains(r#""text":"a""#), "{key}");
                    assert!(key.contains(r#""unshifted":"a""#), "{key}");
                    // The agent pushes frames back on the same pipe: the
                    // bridge parses each line and hands it to the handler.
                    let frame = r#"{"command":"agent.frame","params":{"ansi":"\u001b[2J\u001b[1;1Hagent frame"}}"#;
                    let stray = r#"{"command":"agent.frame","params":{"ansi":"\u001b[2Jstray"}}"#;
                    let exit = r#"{"command":"agent.exit","params":{"code":0}}"#;
                    state.handle_bridge_command(pane, bridge::parse_command(frame).unwrap());
                    let rows = state
                        .surfaces
                        .get_mut(&pane)
                        .unwrap()
                        .session
                        .text()
                        .unwrap();
                    assert_eq!(rows[0].trim_end(), "agent frame", "{rows:?}");
                    // Leaving agent-mode restores the shell's screen, and a
                    // frame for a pane outside agent-mode is ignored.
                    state.toggle_agent_mode();
                    assert!(!state.agent_panes.contains_key(&pane));
                    let rows = state
                        .surfaces
                        .get_mut(&pane)
                        .unwrap()
                        .session
                        .text()
                        .unwrap();
                    assert!(
                        rows.iter()
                            .all(|row| !row.contains("stray") && !row.contains("agent frame")),
                        "{rows:?}"
                    );
                    assert!(
                        rows.iter().any(|row| row.contains("shell marker")),
                        "the shell's screen is back: {rows:?}"
                    );
                    state.handle_bridge_command(pane, bridge::parse_command(stray).unwrap());
                    let rows = state
                        .surfaces
                        .get_mut(&pane)
                        .unwrap()
                        .session
                        .text()
                        .unwrap();
                    assert!(rows.iter().all(|row| !row.contains("stray")), "{rows:?}");
                    // agent.exit leaves agent-mode from inside it.
                    state.toggle_agent_mode();
                    assert!(state.agent_panes.contains_key(&pane));
                    assert!(state.bridges.contains_key(&pane));
                    state.handle_bridge_command(pane, bridge::parse_command(exit).unwrap());
                    assert!(!state.agent_panes.contains_key(&pane));
                    assert!(!state.bridges.contains_key(&pane));
                    assert!(state.surfaces.get(&pane).is_some_and(|s| s.pty.is_some()));
                    drop(client);
                    // The agent dies without agent.exit (crash, killed, pipe
                    // gone): the bridge's closed notification hands the pane
                    // back to a shell.
                    state.toggle_agent_mode();
                    assert!(state.agent_panes.contains_key(&pane));
                    let closed = state.bridges.remove(&pane).unwrap();
                    closed.close();
                    assert!(closed.is_closed());
                    state.bridges.insert(pane, closed);
                    state.bridge_closed(pane);
                    assert!(!state.agent_panes.contains_key(&pane), "agent-mode left");
                    assert!(!state.bridges.contains_key(&pane), "bridge forgotten");
                    assert!(state.surfaces.get(&pane).is_some_and(|s| s.pty.is_some()));
                    // A stale notification from a bridge this pane already
                    // replaced must not touch the fresh one.
                    state.toggle_agent_mode();
                    assert!(state.agent_panes.contains_key(&pane));
                    assert!(state.bridges.contains_key(&pane));
                    state.bridge_closed(pane);
                    assert!(state.agent_panes.contains_key(&pane), "fresh agent kept");
                    assert!(state.bridges.contains_key(&pane), "fresh bridge kept");
                    state.toggle_agent_mode();
                    assert!(!state.agent_panes.contains_key(&pane));
                    // Closing the pane stops the agent and closes its bridge.
                    state.toggle_agent_mode();
                    assert!(state.agent_panes.contains_key(&pane));
                    state.close_surface_handle(pane);
                    assert!(!state.agent_panes.contains_key(&pane));
                    assert!(!state.agent_children.contains_key(&pane));
                    assert!(!state.bridges.contains_key(&pane));
                    state.shutdown();
                }));
                check.map_err(panic_message)
            }

            /// An agent that cannot start keeps the visible shell, its input
            /// and leaves no record behind; installing it afterwards works
            /// on the same pane.
            fn failed_launch(&self, event_loop: &ActiveEventLoop) -> Result<(), String> {
                let check = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    let cli = Cli::default();
                    let mut state =
                        State::new(event_loop, self.proxy.clone(), cli, Role::Main).unwrap();
                    let pane = state.workspace.focused_pane();
                    assert!(state.surfaces.contains_key(&pane));
                    // Replace the pane's pty sink: keys and pastes that reach
                    // the shell land in `sink`.
                    struct Capture(std::sync::Arc<std::sync::Mutex<Vec<u8>>>);
                    impl std::io::Write for Capture {
                        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
                            self.0.lock().unwrap().extend_from_slice(buf);
                            Ok(buf.len())
                        }
                        fn flush(&mut self) -> std::io::Result<()> {
                            Ok(())
                        }
                    }
                    let sink = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
                    state
                        .surfaces
                        .get_mut(&pane)
                        .unwrap()
                        .session
                        .attach_writer(Box::new(Capture(std::sync::Arc::clone(&sink))))
                        .unwrap();
                    state
                        .surfaces
                        .get_mut(&pane)
                        .unwrap()
                        .session
                        .feed(b"shell marker\r\n");
                    // 1. No agent installed: the chord leaves the shell
                    // visible, tells the user why and keeps the input.
                    struct ClipboardRestore(Option<String>);
                    impl Drop for ClipboardRestore {
                        fn drop(&mut self) {
                            let text = self.0.as_deref().unwrap_or("");
                            let _ = crate::clipboard::write_text(text);
                        }
                    }
                    let _clipboard = ClipboardRestore(crate::clipboard::read_text());
                    state.installed.retain(|item| item.manifest.id != AGENT_ID);
                    state.toggle_agent_mode();
                    let visible = rows(&mut state, pane);
                    assert!(
                        visible.iter().any(|row| row.contains("shell marker")),
                        "the shell stays visible: {visible:?}"
                    );
                    assert!(
                        !state.agent_panes.contains_key(&pane),
                        "no agent-mode record"
                    );
                    assert!(!state.bridges.contains_key(&pane), "no bridge left behind");
                    assert!(state.agent_children.is_empty(), "no child tracked");
                    let errors = state.agent_errors.join("; ");
                    assert!(errors.contains("not installed"), "clear error: {errors:?}");
                    assert!(state.route_key(key(tking_core::GhosttyKey::E, 'e')));
                    assert!(
                        !sink.lock().unwrap().is_empty(),
                        "the key reached the shell"
                    );
                    let before = sink.lock().unwrap().len();
                    assert!(crate::clipboard::write_text("probe"), "clipboard busy");
                    state.paste_from_clipboard();
                    assert!(
                        sink.lock().unwrap().len() > before,
                        "the paste reached the shell"
                    );
                    // 2. The agent is installed but cannot start: the fresh
                    // bridge is freed, the shell stays and the error is shown.
                    struct TempDir(std::path::PathBuf);
                    impl Drop for TempDir {
                        fn drop(&mut self) {
                            let _ = std::fs::remove_dir_all(&self.0);
                        }
                    }
                    let dir = TempDir(
                        std::env::temp_dir()
                            .join(format!("tking-agent-launch-{}", std::process::id())),
                    );
                    std::fs::create_dir_all(&dir.0).unwrap();
                    std::fs::write(dir.0.join(AGENT_EXE), b"stub").unwrap();
                    state.installed.push(extensions::Installed {
                        manifest: agent_manifest(),
                        dir: dir.0.clone(),
                    });
                    state.agent_spawn = Some(Box::new(|_| {
                        Err(std::io::Error::other("simulated launch failure"))
                    }));
                    state.toggle_agent_mode();
                    let visible = rows(&mut state, pane);
                    assert!(
                        visible.iter().any(|row| row.contains("shell marker")),
                        "the shell stays visible: {visible:?}"
                    );
                    assert!(
                        !state.agent_panes.contains_key(&pane),
                        "no agent-mode record"
                    );
                    assert!(
                        !state.bridges.contains_key(&pane),
                        "the fresh bridge is freed"
                    );
                    assert!(state.agent_children.is_empty(), "no child tracked");
                    let errors = state.agent_errors.join("; ");
                    assert!(
                        errors.contains("could not be started"),
                        "clear error: {errors:?}"
                    );
                    let before = sink.lock().unwrap().len();
                    assert!(state.route_key(key(tking_core::GhosttyKey::B, 'b')));
                    assert!(
                        sink.lock().unwrap().len() > before,
                        "the key reached the shell after a failed launch"
                    );
                    let before = sink.lock().unwrap().len();
                    state.paste_from_clipboard();
                    assert!(
                        sink.lock().unwrap().len() > before,
                        "the paste reached the shell after a failed launch"
                    );
                    // 3. Retrying with a working launch enters agent mode on
                    // the same pane.
                    state.agent_spawn = Some(Box::new(|_| {
                        std::process::Command::new("ping")
                            .args(["-n", "10", "127.0.0.1"])
                            .stdin(std::process::Stdio::null())
                            .stdout(std::process::Stdio::null())
                            .stderr(std::process::Stdio::null())
                            .spawn()
                    }));
                    state.toggle_agent_mode();
                    assert!(state.agent_panes.contains_key(&pane), "agent mode entered");
                    assert!(state.agent_target(pane).is_none(), "not ready before hello");
                    assert!(state.bridges.contains_key(&pane), "bridge kept");
                    assert!(state.agent_children.contains_key(&pane), "child tracked");
                    let visible = rows(&mut state, pane);
                    assert!(
                        visible.iter().all(|row| row.trim().is_empty()),
                        "the agent screen: {visible:?}"
                    );
                    let before = sink.lock().unwrap().len();
                    assert!(state.route_key(key(tking_core::GhosttyKey::A, 'a')));
                    assert_eq!(
                        sink.lock().unwrap().len(),
                        before,
                        "the key waited for the agent, not the shell"
                    );
                    // Hello marks the agent ready: it takes the keys now.
                    let endpoint = state.bridges.get(&pane).unwrap().endpoint().clone();
                    let (reply_tx, reply_rx) = mpsc::channel();
                    state.handle_bridge(
                        pane,
                        bridge::BridgeRequest {
                            id: 1,
                            method: "hello".to_owned(),
                            params: Value::Object(vec![
                                ("token".to_owned(), Value::String(endpoint.token.clone())),
                                ("api".to_owned(), Value::Number(2.0)),
                            ]),
                        },
                        reply_tx,
                    );
                    assert!(reply_rx.try_recv().is_ok());
                    assert!(state.agent_target(pane).is_some(), "the agent takes input");
                    let before = sink.lock().unwrap().len();
                    assert!(state.route_key(key(tking_core::GhosttyKey::A, 'a')));
                    assert_eq!(
                        sink.lock().unwrap().len(),
                        before,
                        "the key went to the agent, not the shell"
                    );
                    // Leaving agent mode returns the same shell's screen.
                    state.toggle_agent_mode();
                    assert!(!state.agent_panes.contains_key(&pane));
                    let visible = rows(&mut state, pane);
                    assert!(
                        visible.iter().any(|row| row.contains("shell marker")),
                        "the pane was not recreated: {visible:?}"
                    );
                    state.shutdown();
                }));
                check.map_err(panic_message)
            }

            /// A shell that cannot start must not panic the layout: with
            /// the only pane failing `State::new` returns the launch error,
            /// with a second pane failing the first pane keeps the window,
            /// the focus and the layout.
            fn failed_panes(&self, event_loop: &ActiveEventLoop) -> Result<(), String> {
                struct TempDir(std::path::PathBuf);
                impl Drop for TempDir {
                    fn drop(&mut self) {
                        let _ = std::fs::remove_dir_all(&self.0);
                    }
                }
                let dir = TempDir(
                    std::env::temp_dir().join(format!("tking-launch-{}", std::process::id())),
                );
                std::fs::create_dir_all(&dir.0).unwrap();
                let config_file = dir.0.join("config");
                std::fs::write(&config_file, "").unwrap();
                let check = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    // 1. The only pane cannot start: no panic, the launch
                    // error comes back to the caller.
                    let cli = isolated_cli(&config_file, Some("tking-nonexistent.exe"));
                    let error = match State::new(event_loop, self.proxy.clone(), cli, Role::Main) {
                        Ok(_) => panic!("a missing shell must not start"),
                        Err(error) => error.to_string(),
                    };
                    assert!(
                        error.contains("tking-nonexistent.exe") && error.contains("os error 2"),
                        "launch error names the program: {error:?}"
                    );
                    // 2. A split whose pane cannot start keeps the first pane.
                    let cli = isolated_cli(&config_file, None);
                    let mut state =
                        State::new(event_loop, self.proxy.clone(), cli, Role::Main).unwrap();
                    let first = state.workspace.focused_pane();
                    assert!(state.surfaces.contains_key(&first));
                    state.config.command = Some(CommandSpec {
                        program: "tking-nonexistent.exe".to_owned(),
                        ..CommandSpec::default()
                    });
                    state.new_split(SplitAxis::Horizontal);
                    assert_eq!(state.workspace.tab_count(), 1);
                    assert_eq!(state.workspace.active_tab().layout.panes(), vec![first]);
                    assert_eq!(state.workspace.focused_pane(), first);
                    assert_eq!(state.surfaces.len(), 1);
                    assert!(state.surfaces.contains_key(&first));
                    assert_eq!(state.pane_rects.len(), 1);
                    assert_eq!(state.pane_rects[0].0, first);
                    let error = state.launch_error.clone().unwrap_or_default();
                    assert!(
                        error.contains("tking-nonexistent.exe") && error.contains("os error 2"),
                        "the split error is recorded: {error:?}"
                    );
                    state.shutdown();
                }));
                check.map_err(panic_message)
            }

            /// The agent is not ready when the process is spawned: it is
            /// ready after hello. A child that exits before connecting must
            /// hand the pane back to the visible shell with an error, and
            /// input typed while starting must not reach the hidden shell.
            fn agent_readiness(&self, event_loop: &ActiveEventLoop) -> Result<(), String> {
                struct TempDir(std::path::PathBuf);
                impl Drop for TempDir {
                    fn drop(&mut self) {
                        let _ = std::fs::remove_dir_all(&self.0);
                    }
                }
                struct ClipboardRestore(Option<String>);
                impl Drop for ClipboardRestore {
                    fn drop(&mut self) {
                        let text = self.0.as_deref().unwrap_or("");
                        let _ = crate::clipboard::write_text(text);
                    }
                }
                let check = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    let cli = Cli::default();
                    let mut state =
                        State::new(event_loop, self.proxy.clone(), cli, Role::Main).unwrap();
                    let pane = state.workspace.focused_pane();
                    struct Capture(std::sync::Arc<std::sync::Mutex<Vec<u8>>>);
                    impl std::io::Write for Capture {
                        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
                            self.0.lock().unwrap().extend_from_slice(buf);
                            Ok(buf.len())
                        }
                        fn flush(&mut self) -> std::io::Result<()> {
                            Ok(())
                        }
                    }
                    let sink = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
                    state
                        .surfaces
                        .get_mut(&pane)
                        .unwrap()
                        .session
                        .attach_writer(Box::new(Capture(std::sync::Arc::clone(&sink))))
                        .unwrap();
                    state
                        .surfaces
                        .get_mut(&pane)
                        .unwrap()
                        .session
                        .feed(b"shell marker\r\n");
                    let dir = TempDir(
                        std::env::temp_dir()
                            .join(format!("tking-agent-ready-{}", std::process::id())),
                    );
                    std::fs::create_dir_all(&dir.0).unwrap();
                    std::fs::write(dir.0.join(AGENT_EXE), b"stub").unwrap();
                    state.installed.retain(|item| item.manifest.id != AGENT_ID);
                    state.installed.push(extensions::Installed {
                        manifest: agent_manifest(),
                        dir: dir.0.clone(),
                    });
                    let _clipboard = ClipboardRestore(crate::clipboard::read_text());
                    assert!(crate::clipboard::write_text("probe"), "clipboard busy");
                    // 1. A child that exits before connecting leaves agent
                    // mode: the shell is visible again and takes input.
                    state.agent_spawn = Some(Box::new(|_| {
                        std::process::Command::new("cmd")
                            .args(["/C", "exit", "3"])
                            .stdin(std::process::Stdio::null())
                            .stdout(std::process::Stdio::null())
                            .stderr(std::process::Stdio::null())
                            .spawn()
                    }));
                    state.toggle_agent_mode();
                    assert!(state.agent_panes.contains_key(&pane), "agent mode entered");
                    assert!(state.agent_target(pane).is_none(), "not ready before hello");
                    let visible = rows(&mut state, pane);
                    assert!(
                        visible.iter().all(|row| row.trim().is_empty()),
                        "{visible:?}"
                    );
                    let before = sink.lock().unwrap().len();
                    assert!(state.route_key(key(tking_core::GhosttyKey::A, 'a')));
                    assert_eq!(
                        sink.lock().unwrap().len(),
                        before,
                        "keys wait for the agent"
                    );
                    state.paste_from_clipboard();
                    assert_eq!(
                        sink.lock().unwrap().len(),
                        before,
                        "paste waits for the agent"
                    );
                    let until = Instant::now() + Duration::from_secs(3);
                    while state.agent_panes.contains_key(&pane) && Instant::now() < until {
                        let _ = state.about_to_wait();
                        std::thread::sleep(Duration::from_millis(20));
                    }
                    assert!(
                        !state.agent_panes.contains_key(&pane),
                        "early exit leaves agent mode"
                    );
                    assert!(!state.bridges.contains_key(&pane), "bridge freed");
                    assert!(state.agent_children.is_empty(), "child reaped");
                    let errors = state.agent_errors.join("; ");
                    assert!(
                        errors.contains("exited before connecting"),
                        "clear error: {errors:?}"
                    );
                    let visible = rows(&mut state, pane);
                    assert!(
                        visible.iter().any(|row| row.contains("shell marker")),
                        "shell screen back: {visible:?}"
                    );
                    let before = sink.lock().unwrap().len();
                    assert!(state.route_key(key(tking_core::GhosttyKey::B, 'b')));
                    assert!(
                        sink.lock().unwrap().len() > before,
                        "input returns to the shell"
                    );
                    // 2. An agent that hangs before hello is given up after
                    // the connect timeout: input waits, then the shell is
                    // back with an error.
                    state.agent_errors.clear();
                    state.agent_connect_timeout = Some(Duration::from_millis(500));
                    state.agent_spawn = Some(Box::new(|_| {
                        std::process::Command::new("ping")
                            .args(["-n", "30", "127.0.0.1"])
                            .stdin(std::process::Stdio::null())
                            .stdout(std::process::Stdio::null())
                            .stderr(std::process::Stdio::null())
                            .spawn()
                    }));
                    state.toggle_agent_mode();
                    assert!(state.agent_panes.contains_key(&pane), "agent mode entered");
                    assert!(state.agent_target(pane).is_none(), "not ready before hello");
                    let before = sink.lock().unwrap().len();
                    assert!(state.route_key(key(tking_core::GhosttyKey::C, 'c')));
                    assert_eq!(
                        sink.lock().unwrap().len(),
                        before,
                        "keys wait for the agent"
                    );
                    state.paste_from_clipboard();
                    assert_eq!(
                        sink.lock().unwrap().len(),
                        before,
                        "paste waits for the agent"
                    );
                    state.ime_commit("z");
                    assert_eq!(
                        sink.lock().unwrap().len(),
                        before,
                        "ime waits for the agent"
                    );
                    let wake = state.about_to_wait();
                    let checked = Instant::now();
                    if state.agent_panes.contains_key(&pane) {
                        assert!(
                            wake.is_some_and(|at| at <= checked + Duration::from_millis(150)),
                            "the wait is bounded: {wake:?}"
                        );
                    }
                    let until = Instant::now() + Duration::from_secs(3);
                    while state.agent_panes.contains_key(&pane) && Instant::now() < until {
                        let _ = state.about_to_wait();
                        std::thread::sleep(Duration::from_millis(20));
                    }
                    assert!(
                        !state.agent_panes.contains_key(&pane),
                        "timeout leaves agent mode"
                    );
                    assert!(!state.bridges.contains_key(&pane), "bridge freed");
                    assert!(!state.agent_children.contains_key(&pane), "child killed");
                    let errors = state.agent_errors.join("; ");
                    assert!(
                        errors.contains("did not connect in time"),
                        "clear error: {errors:?}"
                    );
                    let visible = rows(&mut state, pane);
                    assert!(
                        visible.iter().any(|row| row.contains("shell marker")),
                        "shell screen back after timeout: {visible:?}"
                    );
                    let before = sink.lock().unwrap().len();
                    assert!(state.route_key(key(tking_core::GhosttyKey::D, 'd')));
                    assert!(
                        sink.lock().unwrap().len() > before,
                        "input returns after timeout"
                    );
                    // 3. A normal hello makes the agent ready; a late close
                    // of an old channel is ignored and a fresh entry works.
                    state.agent_errors.clear();
                    state.agent_connect_timeout = Some(Duration::from_secs(5));
                    state.toggle_agent_mode();
                    assert!(
                        state.agent_panes.contains_key(&pane),
                        "agent mode entered again"
                    );
                    assert!(state.agent_target(pane).is_none(), "not ready before hello");
                    state.bridge_closed(pane);
                    assert!(
                        state.agent_panes.contains_key(&pane),
                        "a late close is ignored"
                    );
                    assert!(state.bridges.contains_key(&pane), "the new bridge is kept");
                    let endpoint = state.bridges.get(&pane).unwrap().endpoint().clone();
                    let (reply_tx, reply_rx) = mpsc::channel();
                    state.handle_bridge(
                        pane,
                        bridge::BridgeRequest {
                            id: 1,
                            method: "hello".to_owned(),
                            params: Value::Object(vec![
                                ("token".to_owned(), Value::String(endpoint.token.clone())),
                                ("api".to_owned(), Value::Number(2.0)),
                            ]),
                        },
                        reply_tx,
                    );
                    assert!(reply_rx.try_recv().is_ok());
                    assert!(state.agent_target(pane).is_some(), "ready after hello");
                    let before = sink.lock().unwrap().len();
                    assert!(state.route_key(key(tking_core::GhosttyKey::E, 'e')));
                    assert_eq!(
                        sink.lock().unwrap().len(),
                        before,
                        "the key goes to the agent"
                    );
                    state.toggle_agent_mode();
                    assert!(!state.agent_panes.contains_key(&pane));
                    assert!(!state.bridges.contains_key(&pane));
                    let visible = rows(&mut state, pane);
                    assert!(
                        visible.iter().any(|row| row.contains("shell marker")),
                        "shell screen back after leaving: {visible:?}"
                    );
                    // 4. Entering again after leaving starts from scratch.
                    state.toggle_agent_mode();
                    assert!(state.agent_panes.contains_key(&pane), "re-entered");
                    assert!(
                        state.agent_target(pane).is_none(),
                        "waiting for hello again"
                    );
                    state.toggle_agent_mode();
                    assert!(!state.agent_panes.contains_key(&pane));
                    // 5. A rejected hello frees the pane at once with the
                    // bridge's reason instead of waiting for the timeout.
                    state.agent_errors.clear();
                    state.agent_connect_timeout = Some(Duration::from_secs(5));
                    state.toggle_agent_mode();
                    assert!(state.agent_panes.contains_key(&pane), "re-entered");
                    let (reply_tx, reply_rx) = mpsc::channel();
                    state.handle_bridge(
                        pane,
                        bridge::BridgeRequest {
                            id: 1,
                            method: "hello".to_owned(),
                            params: Value::Object(vec![
                                ("token".to_owned(), Value::String("wrong".to_owned())),
                                ("api".to_owned(), Value::Number(2.0)),
                            ]),
                        },
                        reply_tx,
                    );
                    assert!(reply_rx.try_recv().is_ok());
                    assert!(
                        !state.agent_panes.contains_key(&pane),
                        "a rejected hello leaves agent mode"
                    );
                    assert!(!state.bridges.contains_key(&pane), "bridge freed");
                    assert!(!state.agent_children.contains_key(&pane), "child killed");
                    let errors = state.agent_errors.join("; ");
                    assert!(errors.contains("bad token"), "clear error: {errors:?}");
                    let visible = rows(&mut state, pane);
                    assert!(
                        visible.iter().any(|row| row.contains("shell marker")),
                        "shell screen back after rejected hello: {visible:?}"
                    );
                    // 6. A bridge that closes before hello reports it instead
                    // of returning silently.
                    state.agent_errors.clear();
                    state.toggle_agent_mode();
                    assert!(state.agent_panes.contains_key(&pane), "re-entered");
                    state.bridges.get(&pane).unwrap().close();
                    state.bridge_closed(pane);
                    assert!(
                        !state.agent_panes.contains_key(&pane),
                        "a closed bridge leaves agent mode"
                    );
                    let errors = state.agent_errors.join("; ");
                    assert!(
                        errors.contains("before connecting"),
                        "clear error: {errors:?}"
                    );
                    state.shutdown();
                }));
                check.map_err(panic_message)
            }

            /// Closing a tab removes it and leaves the window responsive
            /// while the closed panes' processes are torn down: cancelling
            /// the confirmation closes nothing, a pty whose teardown blocks
            /// does not hold up the UI, the remaining pane takes input, and
            /// shutdown waits for the teardown so no child outlives the
            /// window.
            fn close_tab_teardown(&self, event_loop: &ActiveEventLoop) -> Result<(), String> {
                struct TempDir(std::path::PathBuf);
                impl Drop for TempDir {
                    fn drop(&mut self) {
                        let _ = std::fs::remove_dir_all(&self.0);
                    }
                }
                let dir = TempDir(
                    std::env::temp_dir().join(format!("tking-close-{}", std::process::id())),
                );
                std::fs::create_dir_all(&dir.0).unwrap();
                let config_file = dir.0.join("config");
                std::fs::write(&config_file, "").unwrap();
                let check = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    let cli = isolated_cli(&config_file, None);
                    let mut state =
                        State::new(event_loop, self.proxy.clone(), cli, Role::Main).unwrap();
                    assert!(state.config.confirm_close_surface);
                    // A second tab runs a real ConPTY shell; queue a command
                    // so the shell has work in flight while it closes.
                    state.new_tab();
                    assert_eq!(state.workspace.tab_count(), 2);
                    let closing = state.workspace.focused_pane();
                    assert!(state.surfaces.contains_key(&closing));
                    let first = state.workspace.tabs()[0].layout.panes()[0];
                    state.ime_commit("1..200 | % { 'x' * 30 }\r");
                    // Cancelling the confirmation closes nothing.
                    state.confirm_close_answer = Some(false);
                    state.close_tab(1);
                    assert_eq!(
                        state.workspace.tab_count(),
                        2,
                        "a cancelled close keeps the tab"
                    );
                    assert!(state.surfaces.contains_key(&closing), "the pane stays");
                    // Confirming removes the tab; the remaining pane takes
                    // input.
                    state.confirm_close_answer = Some(true);
                    let begin = Instant::now();
                    state.close_tab(1);
                    let elapsed = begin.elapsed();
                    assert_eq!(state.workspace.tab_count(), 1, "the tab is gone");
                    assert!(!state.surfaces.contains_key(&closing), "the pane is gone");
                    assert!(state.surfaces.contains_key(&first), "the other pane stays");
                    assert!(
                        elapsed < Duration::from_millis(500),
                        "closing the real shell returned in {elapsed:?}"
                    );
                    let sink = capture_writer(&mut state, first);
                    assert!(state.route_key(key(tking_core::GhosttyKey::E, 'e')));
                    assert!(
                        !sink.lock().unwrap().is_empty(),
                        "the remaining pane takes input"
                    );
                    // A pane whose pty teardown blocks: closing its tab
                    // returns at once and the UI keeps taking input while
                    // the teardown is still stuck.
                    state.new_tab();
                    let slow_pane = state.workspace.focused_pane();
                    assert_eq!(state.workspace.tab_count(), 2);
                    let (started, drop_started) = mpsc::channel();
                    let finished = Arc::new(AtomicBool::new(false));
                    let release =
                        Arc::new((std::sync::Mutex::new(false), std::sync::Condvar::new()));
                    let killed = Arc::new(AtomicBool::new(false));
                    let real = state
                        .surfaces
                        .get_mut(&slow_pane)
                        .unwrap()
                        .pty
                        .replace(Box::new(BlockingPty {
                            kill: Arc::clone(&killed),
                            started,
                            finished: Arc::clone(&finished),
                            release: Arc::clone(&release),
                        }))
                        .expect("the pane has a pty");
                    state.reaper.pty(real);
                    let begin = Instant::now();
                    state.close_tab(1);
                    let elapsed = begin.elapsed();
                    assert!(
                        !state.surfaces.contains_key(&slow_pane),
                        "the slow pane is gone"
                    );
                    assert!(
                        elapsed < Duration::from_millis(500),
                        "closing waited for the teardown: {elapsed:?}"
                    );
                    drop_started
                        .recv_timeout(Duration::from_secs(5))
                        .expect("the reaper started the slow teardown");
                    assert!(killed.load(Ordering::SeqCst), "the pty was killed");
                    assert!(
                        !finished.load(Ordering::SeqCst),
                        "the teardown is still blocked"
                    );
                    // Input still reaches the remaining pane while blocked.
                    sink.lock().unwrap().clear();
                    assert!(state.route_key(key(tking_core::GhosttyKey::F, 'f')));
                    assert!(
                        !sink.lock().unwrap().is_empty(),
                        "input reaches the remaining pane while the teardown blocks"
                    );
                    assert!(!finished.load(Ordering::SeqCst), "still blocked");
                    // Releasing the teardown lets the reaper finish it.
                    let (lock, cv) = &*release;
                    *lock.lock().unwrap() = true;
                    cv.notify_all();
                    state.reaper.drain();
                    assert!(finished.load(Ordering::SeqCst), "the teardown finished");
                    // Shutdown waits for the teardown: no child outlives the
                    // window.
                    let (started, drop_started) = mpsc::channel();
                    let finished = Arc::new(AtomicBool::new(false));
                    let release =
                        Arc::new((std::sync::Mutex::new(false), std::sync::Condvar::new()));
                    let killed = Arc::new(AtomicBool::new(false));
                    let remaining = state.workspace.focused_pane();
                    let real = state
                        .surfaces
                        .get_mut(&remaining)
                        .unwrap()
                        .pty
                        .replace(Box::new(BlockingPty {
                            kill: Arc::clone(&killed),
                            started,
                            finished: Arc::clone(&finished),
                            release: Arc::clone(&release),
                        }))
                        .expect("the pane has a pty");
                    state.reaper.pty(real);
                    let releaser = Arc::clone(&release);
                    std::thread::spawn(move || {
                        // Release only once the teardown is inside Drop, so an
                        // early return from shutdown is caught.
                        if drop_started.recv_timeout(Duration::from_secs(5)).is_ok() {
                            std::thread::sleep(Duration::from_millis(200));
                        }
                        let (lock, cv) = &*releaser;
                        *lock.lock().unwrap() = true;
                        cv.notify_all();
                    });
                    let begin = Instant::now();
                    state.shutdown();
                    assert!(killed.load(Ordering::SeqCst), "shutdown killed the pty");
                    assert!(
                        finished.load(Ordering::SeqCst),
                        "shutdown waited for the teardown"
                    );
                    assert!(
                        begin.elapsed() >= Duration::from_millis(150),
                        "shutdown returned before the teardown finished"
                    );
                    assert!(state.surfaces.is_empty(), "no surface is left");
                }));
                check.map_err(panic_message)
            }

            /// Start the real `agent.exe --agent-mode` installed in the
            /// profile on the focused pane's bridge.
            fn start_live(&mut self, event_loop: &ActiveEventLoop) -> Result<(), String> {
                let proxy = self.proxy.clone();
                let check = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    let cli = Cli::default();
                    let mut state = State::new(event_loop, proxy, cli, Role::Main).unwrap();
                    let pane = state.workspace.focused_pane();
                    state.toggle_agent_mode();
                    assert!(state.agent_panes.contains_key(&pane));
                    assert!(
                        state.agent_target(pane).is_none(),
                        "the agent is not ready before hello"
                    );
                    state
                        .surfaces
                        .get_mut(&pane)
                        .unwrap()
                        .session
                        .feed(b"shell marker\r\n");
                    state
                }));
                match check {
                    Ok(state) => {
                        self.state = Some(state);
                        Ok(())
                    }
                    Err(payload) => Err(panic_message(payload)),
                }
            }

            fn advance(&mut self, state: &mut State) -> Option<Result<(), String>> {
                let deadline = self.deadline?;
                let pane = state.workspace.focused_pane();
                if Instant::now() > deadline {
                    let visible = rows(state, pane);
                    return Some(Err(format!(
                        "timed out in phase {}: rows={visible:?} log={:?}",
                        self.phase,
                        debug_log()
                    )));
                }
                match self.phase {
                    0 => {
                        let visible = rows(state, pane);
                        if visible.iter().any(|row| row.contains("mode: exec")) {
                            if state.agent_target(pane).is_none() {
                                return Some(Err("the agent drew before saying hello".to_owned()));
                            }
                            let log = debug_log();
                            if !log.contains("agent-mode bridge frontend") {
                                return Some(Err(format!(
                                    "agent log has no agent-mode line: {log}"
                                )));
                            }
                            for (code, ch) in [
                                (tking_core::GhosttyKey::Slash, '/'),
                                (tking_core::GhosttyKey::E, 'e'),
                                (tking_core::GhosttyKey::X, 'x'),
                                (tking_core::GhosttyKey::I, 'i'),
                                (tking_core::GhosttyKey::T, 't'),
                            ] {
                                if !state.route_key(key(code, ch)) {
                                    return Some(Err(format!("{ch} not routed")));
                                }
                            }
                            self.phase = 1;
                        }
                    }
                    1 => {
                        let visible = rows(state, pane);
                        if visible.iter().any(|row| row.contains("/exit")) {
                            if !state.route_key(key(tking_core::GhosttyKey::Enter, '\r')) {
                                return Some(Err("Enter not routed".to_owned()));
                            }
                            self.phase = 2;
                        }
                    }
                    2 if !state.agent_panes.contains_key(&pane) => {
                        if let Err(problem) = left_agent_mode(state, pane) {
                            return Some(Err(problem));
                        }
                        // Ctrl+Shift+A again with a live agent: toggling off
                        // must stop the agent and bring the shell back.
                        state.toggle_agent_mode();
                        if !state.agent_panes.contains_key(&pane) {
                            return Some(Err("the agent did not start again".to_owned()));
                        }
                        self.phase = 3;
                    }
                    3 => {
                        let visible = rows(state, pane);
                        if visible.iter().any(|row| row.contains("mode: exec")) {
                            if state.agent_target(pane).is_none() {
                                return Some(Err(
                                    "the second agent drew before saying hello".to_owned()
                                ));
                            }
                            state.toggle_agent_mode();
                            self.phase = 4;
                        }
                    }
                    4 if !state.agent_panes.contains_key(&pane) => {
                        return Some(match left_agent_mode(state, pane) {
                            Ok(()) => Ok(()),
                            Err(problem) => Err(problem),
                        });
                    }
                    _ => {}
                }
                None
            }
        }
        impl ApplicationHandler<UserEvent> for Harness {
            fn resumed(&mut self, event_loop: &ActiveEventLoop) {
                self.deadline = Some(Instant::now() + Duration::from_secs(20));
                if let Err(message) = self.hand_driven(event_loop) {
                    self.finish(event_loop, Err(message));
                    return;
                }
                if let Err(message) = self.failed_launch(event_loop) {
                    self.finish(event_loop, Err(message));
                    return;
                }
                if let Err(message) = self.failed_panes(event_loop) {
                    self.finish(event_loop, Err(message));
                    return;
                }
                if let Err(message) = self.agent_readiness(event_loop) {
                    self.finish(event_loop, Err(message));
                    return;
                }
                if let Err(message) = self.close_tab_teardown(event_loop) {
                    self.finish(event_loop, Err(message));
                    return;
                }
                if let Err(message) = self.start_live(event_loop) {
                    self.finish(event_loop, Err(message));
                }
            }
            fn user_event(&mut self, _event_loop: &ActiveEventLoop, event: UserEvent) {
                if let Some(state) = self.state.as_mut() {
                    state.user_event(event);
                }
            }
            fn window_event(
                &mut self,
                _event_loop: &ActiveEventLoop,
                _id: WindowId,
                _event: WindowEvent,
            ) {
            }
            fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
                if self.result.is_some() {
                    return;
                }
                let Some(mut state) = self.state.take() else {
                    return;
                };
                let _ = state.about_to_wait();
                let outcome = self.advance(&mut state);
                self.state = Some(state);
                if let Some(result) = outcome {
                    self.finish(event_loop, result);
                    return;
                }
                event_loop.set_control_flow(ControlFlow::WaitUntil(
                    Instant::now() + Duration::from_millis(50),
                ));
            }
        }
        use winit::platform::windows::EventLoopBuilderExtWindows;

        let event_loop = EventLoop::<UserEvent>::with_user_event()
            .with_any_thread(true)
            .build()
            .expect("event loop");
        let proxy = event_loop.create_proxy();
        let mut harness = Harness {
            proxy,
            state: None,
            phase: 0,
            deadline: None,
            result: None,
        };
        event_loop.run_app(&mut harness).expect("run");
        match harness.result.expect("resumed ran") {
            Ok(()) => {}
            Err(message) => panic!("{message}"),
        }
    }
}

#[cfg(test)]
mod headless;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shell_defaults_to_powershell_and_the_config_wins() {
        let config = Config::default();
        let spec = shell_command(&config);
        assert_eq!(spec.program, DEFAULT_SHELL);
        assert!(spec.args.is_empty());

        let (config, errors) = Config::parse("command = pwsh -NoLogo\n");
        assert!(errors.is_empty(), "{errors:?}");
        let spec = shell_command(&config);
        assert_eq!(spec.program, "pwsh");
        assert_eq!(spec.args, ["-NoLogo"]);
    }

    #[test]
    fn plain_arrows_browse_history_while_the_popup_is_open() {
        use tking_core::GhosttyKey;
        use tking_vt_sys::{GHOSTTY_MODS_CTRL, GHOSTTY_MODS_SHIFT};

        assert_eq!(suggest_action(0, Some(GhosttyKey::ArrowUp)), None);
        assert_eq!(suggest_action(0, Some(GhosttyKey::ArrowDown)), None);
        assert_eq!(
            suggest_action(GHOSTTY_MODS_CTRL, Some(GhosttyKey::ArrowUp)),
            Some(SuggestAction::Move(-1))
        );
        assert_eq!(
            suggest_action(GHOSTTY_MODS_CTRL, Some(GhosttyKey::ArrowDown)),
            Some(SuggestAction::Move(1))
        );
        // Ctrl+Shift+Arrow stays a window binding (jump to prompt).
        assert_eq!(
            suggest_action(
                GHOSTTY_MODS_CTRL | GHOSTTY_MODS_SHIFT,
                Some(GhosttyKey::ArrowUp)
            ),
            None
        );
        assert_eq!(
            suggest_action(0, Some(GhosttyKey::Tab)),
            Some(SuggestAction::Accept)
        );
        assert_eq!(
            suggest_action(GHOSTTY_MODS_CTRL, Some(GhosttyKey::Tab)),
            None
        );
        assert_eq!(
            suggest_action(0, Some(GhosttyKey::Escape)),
            Some(SuggestAction::Dismiss)
        );
    }

    #[test]
    fn ctrl_c_copies_only_when_there_is_a_selection() {
        use tking_core::GhosttyKey;
        use tking_vt_sys::{GHOSTTY_MODS_CTRL, GHOSTTY_MODS_SHIFT};

        assert!(copy_passes(GhosttyKey::C, GHOSTTY_MODS_CTRL, false));
        assert!(!copy_passes(GhosttyKey::C, GHOSTTY_MODS_CTRL, true));
        assert!(!copy_passes(
            GhosttyKey::C,
            GHOSTTY_MODS_CTRL | GHOSTTY_MODS_SHIFT,
            false
        ));
        assert!(!copy_passes(GhosttyKey::C, 0, false));
        assert!(!copy_passes(GhosttyKey::V, GHOSTTY_MODS_CTRL, false));
    }

    #[test]
    fn the_edges_of_a_frameless_window_resize_it() {
        let band = 5.0;
        assert_eq!(
            edge_at(1.0, 100.0, 800, 600, band),
            Some(ResizeDirection::West)
        );
        assert_eq!(
            edge_at(798.0, 100.0, 800, 600, band),
            Some(ResizeDirection::East)
        );
        assert_eq!(
            edge_at(400.0, 1.0, 800, 600, band),
            Some(ResizeDirection::North)
        );
        assert_eq!(
            edge_at(400.0, 598.0, 800, 600, band),
            Some(ResizeDirection::South)
        );
        assert_eq!(
            edge_at(1.0, 1.0, 800, 600, band),
            Some(ResizeDirection::NorthWest)
        );
        assert_eq!(
            edge_at(798.0, 598.0, 800, 600, band),
            Some(ResizeDirection::SouthEast)
        );
        assert_eq!(edge_at(400.0, 300.0, 800, 600, band), None);
    }

    #[test]
    fn a_shell_executable_title_is_not_a_tab_name() {
        assert!(names_the_shell(
            "C:\\Windows\\System32\\WindowsPowerShell\\v1.0\\powershell.exe"
        ));
        assert!(names_the_shell("C:\\Windows\\system32\\cmd.exe"));
        assert!(!names_the_shell("PS C:\\Users\\me"));
        assert!(!names_the_shell("tking"));
        assert!(!names_the_shell("build.exe"));
    }

    #[test]
    fn a_finished_command_names_the_exit_status() {
        let (title, body) = finished_notification(0, Duration::from_secs(7), "cargo build");
        assert_eq!(title, "Command finished");
        assert!(body.contains("cargo build"), "{body}");
        assert!(body.contains("7s"), "{body}");

        let (title, body) = finished_notification(2, Duration::from_secs(3), "");
        assert_eq!(title, "Command failed");
        assert!(body.contains("exit 2"), "{body}");
        assert!(!body.starts_with(" — "), "no empty command: {body}");
    }

    #[test]
    fn long_commands_are_truncated_for_the_balloon() {
        let long = "x".repeat(500);
        let (_, body) = finished_notification(0, Duration::from_secs(5), &long);
        assert!(body.chars().count() < 200, "{body}");
        assert!(body.contains('…'), "{body}");
    }

    #[test]
    fn a_second_header_press_within_the_threshold_maximizes() {
        let now = Instant::now();
        let at = PhysicalPosition::new(120.0, 18.0);
        assert!(is_double_click(
            Some((now, at)),
            now + Duration::from_millis(120),
            at
        ));
        assert!(!is_double_click(
            Some((now, at)),
            now + Duration::from_millis(900),
            at
        ));
        assert!(!is_double_click(
            Some((now, at)),
            now + Duration::from_millis(120),
            PhysicalPosition::new(400.0, 18.0)
        ));
        assert!(!is_double_click(None, now, at));
    }

    #[test]
    fn windows_pseudo_variables_are_dropped_from_the_extension_env() {
        let env = merge_env(
            [
                ("=C:".to_owned(), "C:\\work".to_owned()),
                ("=::".to_owned(), "=::\\".to_owned()),
                ("=ExitCode".to_owned(), "00000000".to_owned()),
                ("PATH".to_owned(), "C:\\bin".to_owned()),
            ],
            vec![
                ("PATH".to_owned(), "C:\\ext".to_owned()),
                ("TKING_PANE".to_owned(), "2".to_owned()),
            ],
        );
        assert_eq!(
            env,
            vec![
                ("PATH".to_owned(), "C:\\ext".to_owned()),
                ("TKING_PANE".to_owned(), "2".to_owned()),
            ]
        );
    }

    struct TempConfigDir(PathBuf);

    impl TempConfigDir {
        fn new(name: &str) -> Self {
            let path =
                std::env::temp_dir().join(format!("tking-reload-{}-{name}", std::process::id()));
            let _ = std::fs::remove_dir_all(&path);
            std::fs::create_dir_all(&path).unwrap();
            Self(path)
        }

        fn write(&self, name: &str, text: &str) -> PathBuf {
            let path = self.0.join(name);
            std::fs::write(&path, text).unwrap();
            path
        }
    }

    impl Drop for TempConfigDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn config_reload_notices_a_deleted_and_recreated_default() {
        let dir = TempConfigDir::new("recreate");
        let root = dir.write("config", "background = #102030\n");
        let first = load_config_with(None, Some(&root), &[]);
        assert!(first.errors.is_empty(), "{:?}", first.errors);
        assert_eq!(first.watched, std::slice::from_ref(&root));
        let first_color = first.config.theme.background;
        let mut watch = ConfigWatch::new(first.watched);
        assert!(!watch.changed());

        // The default file vanishes: the next poll falls back to defaults
        // and must keep watching the path so a new file is noticed.
        std::fs::remove_file(&root).unwrap();
        assert!(watch.changed());
        let fallback = reload_config_from(&mut watch, None, Some(&root), &[]).unwrap();
        assert_eq!(
            fallback.theme.background,
            Config::default().theme.background
        );
        assert!(!watch.changed(), "a missing default is not reloaded again");

        std::fs::write(&root, "background = #405060\n").unwrap();
        assert!(watch.changed());
        let again = reload_config_from(&mut watch, None, Some(&root), &[]).unwrap();
        assert_ne!(again.theme.background, first_color);
        assert_eq!(
            again.theme.background,
            tking_core::parse_color("#405060").unwrap()
        );
        assert!(!watch.changed(), "the applied config is not reloaded again");
    }

    #[test]
    fn config_reload_notices_a_broken_include_fixed_on_its_own() {
        let dir = TempConfigDir::new("include");
        let root = dir.write("config", "background = #102030\n");
        let first = load_config_with(None, Some(&root), &[]);
        let mut watch = ConfigWatch::new(first.watched);
        assert_eq!(
            first.config.theme.background,
            tking_core::parse_color("#102030").unwrap()
        );

        // A new include with a parse error: the working config stays, but
        // the broken file is watched.
        let extra = dir.write("extra.conf", "font-size = huge\n");
        dir.write("config", "background = #102030\nconfig-file = extra.conf\n");
        assert!(watch.changed());
        assert_eq!(reload_config_from(&mut watch, None, Some(&root), &[]), None);
        assert!(
            !watch.changed(),
            "a broken include is not retried unchanged"
        );

        // Fixing only the include is noticed even though the root is quiet.
        std::fs::write(&extra, "background = #405060\n").unwrap();
        assert!(watch.changed());
        let fixed = reload_config_from(&mut watch, None, Some(&root), &[]).unwrap();
        assert_eq!(
            fixed.theme.background,
            tking_core::parse_color("#405060").unwrap()
        );
        assert!(!watch.changed());
    }

    #[test]
    fn config_reload_notices_an_optional_include_that_appears() {
        let dir = TempConfigDir::new("optional");
        let root = dir.write(
            "config",
            "background = #102030\nconfig-file = ?extra.conf\n",
        );
        let first = load_config_with(None, Some(&root), &[]);
        assert!(first.errors.is_empty(), "{:?}", first.errors);
        let extra = dir.0.join("extra.conf");
        assert_eq!(first.watched, [root.clone(), extra.clone()]);
        let mut watch = ConfigWatch::new(first.watched);
        assert!(!watch.changed());

        std::fs::write(&extra, "background = #405060\n").unwrap();
        assert!(watch.changed());
        let config = reload_config_from(&mut watch, None, Some(&root), &[]).unwrap();
        assert_eq!(
            config.theme.background,
            tking_core::parse_color("#405060").unwrap()
        );
        assert!(!watch.changed());
    }

    #[test]
    fn config_reload_notices_a_missing_explicit_file_that_appears() {
        let dir = TempConfigDir::new("explicit");
        let root = dir.0.join("explicit.conf");
        let default = dir.0.join("ignored.conf");
        let first = load_config_with(Some(&root), Some(&default), &[]);
        assert!(!first.errors.is_empty());
        assert_eq!(first.watched, std::slice::from_ref(&root));
        let mut watch = ConfigWatch::new(first.watched);
        assert!(!watch.changed());

        std::fs::write(&root, "font-size = 21\n").unwrap();
        assert!(watch.changed());
        let config = reload_config_from(&mut watch, Some(&root), Some(&default), &[]).unwrap();
        assert_eq!(config.font_size, 21.0);
        assert!(!watch.changed());
    }

    #[test]
    fn a_hidden_scrollbar_takes_no_mouse() {
        let rect = Rect {
            x: 0,
            y: 0,
            width: 400,
            height: 200,
        };
        let bar = tking_vt_sys::Scrollbar {
            total: 124,
            offset: 50,
            len: 24,
        };
        let layout = scrollbar_layout(rect, bar.total, bar.offset, bar.len, 1.0).expect("bar");
        let x = layout.thumb.x as f64 + 1.0;
        let thumb_y = layout.thumb.y as f64 + 1.0;
        let track_y = layout.track.y as f64 + 1.0;

        let thumb = scrollbar_hit_at(true, false, rect, bar, 1.0, x, thumb_y);
        assert_eq!(thumb.map(|(_, hit)| hit), Some(ScrollbarHit::Thumb));
        let track = scrollbar_hit_at(true, false, rect, bar, 1.0, x, track_y);
        assert!(matches!(track, Some((_, ScrollbarHit::Track(_)))));

        assert_eq!(
            scrollbar_hit_at(false, false, rect, bar, 1.0, x, thumb_y),
            None,
            "scrollbar = false takes no mouse"
        );
        assert_eq!(
            scrollbar_hit_at(true, true, rect, bar, 1.0, x, thumb_y),
            None,
            "a floating pane hides every scrollbar"
        );
        assert_eq!(
            scrollbar_hit_at(true, true, rect, bar, 1.0, x, track_y),
            None
        );
    }

    /// A pty reader over fixed chunks; the empty read at the end is EOF.
    struct ChunkReader {
        chunks: std::collections::VecDeque<Vec<u8>>,
    }

    impl ChunkReader {
        fn new(chunks: &[&[u8]]) -> Self {
            ChunkReader {
                chunks: chunks.iter().map(|chunk| chunk.to_vec()).collect(),
            }
        }
    }

    impl std::io::Read for ChunkReader {
        fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
            let Some(chunk) = self.chunks.pop_front() else {
                return Ok(0);
            };
            let count = chunk.len().min(buf.len());
            buf[..count].copy_from_slice(&chunk[..count]);
            if count < chunk.len() {
                self.chunks.push_front(chunk[count..].to_vec());
            }
            Ok(count)
        }
    }

    #[test]
    fn a_closed_pane_drains_its_pty_without_forwarding_output() {
        // An open pane forwards every chunk and reports the exit at EOF.
        let closed = AtomicBool::new(false);
        let mut reader = ChunkReader::new(&[b"hello ", b"world"]);
        let mut forwarded = Vec::new();
        let exited = pump_output(&mut reader, &closed, |bytes| {
            forwarded.extend_from_slice(bytes);
            true
        });
        assert!(exited, "an open pane reports the exit");
        assert_eq!(forwarded, b"hello world");
        assert!(reader.chunks.is_empty(), "drained to EOF");

        // A closed pane keeps reading to EOF but drops the bytes.
        let closed = AtomicBool::new(true);
        let mut reader = ChunkReader::new(&[b"late ", b"output"]);
        let mut forwarded = Vec::new();
        let exited = pump_output(&mut reader, &closed, |bytes| {
            forwarded.extend_from_slice(bytes);
            true
        });
        assert!(!exited, "a closed pane reports no exit");
        assert!(forwarded.is_empty(), "no output reaches the UI");
        assert!(reader.chunks.is_empty(), "the pipe is drained to EOF");

        // A pane closed mid-stream stops forwarding at once, drains the
        // rest and reports no exit.
        let closed = AtomicBool::new(false);
        let mut reader = ChunkReader::new(&[b"before", b"after"]);
        let mut forwarded = Vec::new();
        let exited = pump_output(&mut reader, &closed, |bytes| {
            forwarded.extend_from_slice(bytes);
            closed.store(true, Ordering::Relaxed);
            true
        });
        assert!(!exited, "a pane closed mid-stream reports no exit");
        assert_eq!(
            forwarded, b"before",
            "only the open-pane chunk is forwarded"
        );
        assert!(reader.chunks.is_empty(), "the rest is drained to EOF");

        // A forward that fails stops the reader at once.
        let closed = AtomicBool::new(false);
        let mut reader = ChunkReader::new(&[b"one", b"two"]);
        let exited = pump_output(&mut reader, &closed, |_| false);
        assert!(!exited, "a dead UI gets no exit either");
        assert_eq!(reader.chunks.len(), 1, "the reader stopped after one chunk");
    }

    /// A pty whose teardown blocks until the test releases it.
    #[test]
    fn a_blocked_pty_teardown_does_not_hold_up_the_reaper_caller() {
        let reaper = Reaper::new();
        let (started, drop_started) = mpsc::channel();
        let finished = Arc::new(AtomicBool::new(false));
        let release = Arc::new((std::sync::Mutex::new(false), std::sync::Condvar::new()));
        let killed = Arc::new(AtomicBool::new(false));
        let begin = Instant::now();
        reaper.pty(Box::new(BlockingPty {
            kill: Arc::clone(&killed),
            started,
            finished: Arc::clone(&finished),
            release: Arc::clone(&release),
        }));
        assert!(
            begin.elapsed() < Duration::from_millis(100),
            "handing a pty to the reaper returns at once"
        );
        drop_started
            .recv_timeout(Duration::from_secs(5))
            .expect("the reaper started the teardown");
        assert!(killed.load(Ordering::SeqCst), "the pty is killed first");
        assert!(
            !finished.load(Ordering::SeqCst),
            "the teardown still blocks"
        );
        // Work on the caller's thread goes on while the teardown is stuck.
        let mut forwarded = Vec::new();
        let mut reader = ChunkReader::new(&[b"still typing"]);
        let closed = AtomicBool::new(false);
        assert!(pump_output(&mut reader, &closed, |bytes| {
            forwarded.extend_from_slice(bytes);
            true
        }));
        assert_eq!(forwarded, b"still typing");
        assert!(!finished.load(Ordering::SeqCst), "still blocked");
        // Releasing the teardown lets drain() wait for it to finish.
        let (lock, cv) = &*release;
        *lock.lock().unwrap() = true;
        cv.notify_all();
        reaper.drain();
        assert!(
            finished.load(Ordering::SeqCst),
            "drain waited for the teardown"
        );
    }

    /// Whether `pid` has exited: `OpenProcess` fails for a gone process, and
    /// a live handle answers the wait at once.
    fn process_exited(pid: u32) -> bool {
        use windows::Win32::Foundation::{CloseHandle, WAIT_OBJECT_0};
        use windows::Win32::System::Threading::{
            OpenProcess, PROCESS_SYNCHRONIZE, WaitForSingleObject,
        };
        // SAFETY: the handle is closed before returning.
        unsafe {
            match OpenProcess(PROCESS_SYNCHRONIZE, false, pid) {
                Ok(handle) => {
                    let status = WaitForSingleObject(handle, 0);
                    let _ = CloseHandle(handle);
                    status == WAIT_OBJECT_0
                }
                Err(_) => true,
            }
        }
    }

    #[test]
    fn the_reaper_kills_and_reaps_an_agent_process() {
        let reaper = Reaper::new();
        let child = std::process::Command::new("ping")
            .args(["-n", "30", "127.0.0.1"])
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .expect("ping starts");
        let pid = child.id();
        assert!(!process_exited(pid), "the agent runs before the reap");
        reaper.agent(child);
        let begin = Instant::now();
        reaper.drain();
        assert!(
            begin.elapsed() < Duration::from_secs(5),
            "the reap did not wait out the 30 s ping"
        );
        assert!(process_exited(pid), "the agent process is gone after drain");
    }
}
