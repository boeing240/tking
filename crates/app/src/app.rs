//! The window, the event loop and the PTY wiring.

use std::error::Error;
use std::io::Read;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use tking_core::{Action, CommandSpec, Config, Pty, PtySize, PtySystem, Session, Version};
use tking_pty::WinPtySystem;
use tking_ui::{Ui, UiConfig};
use tking_vt_sys::PasteOutcome;
use windows::Win32::UI::WindowsAndMessaging::HICON;
use winit::application::ApplicationHandler;
use winit::dpi::{PhysicalPosition, PhysicalSize};
use winit::event::{ElementState, Ime, Modifiers, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop, EventLoopProxy};
use winit::keyboard::ModifiersState;
use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
use winit::window::{Window, WindowId};

use crate::d3d11::SwapChain;
use crate::{clipboard, icon, input, titlebar, update};

const INITIAL_COLS: u16 = 80;
const INITIAL_ROWS: u16 = 24;
const BLINK_INTERVAL: Duration = Duration::from_millis(500);
const DEFAULT_SHELL: &str = "powershell.exe";
const FALLBACK_SHELL: &str = "cmd.exe";
/// The taskbar identity; it groups the window and makes Windows use the exe
/// icon instead of a generic one.
const APP_USER_MODEL_ID: &str = "boeing240.tking";

/// What the PTY reader thread sends to the UI thread.
enum UserEvent {
    /// Bytes produced by the child.
    Output(Vec<u8>),
    /// The child's output stream closed.
    Exited,
    /// A newer release is available.
    Update(update::Update),
}

/// Run the terminal until the window closes.
pub fn run() -> Result<(), Box<dyn Error>> {
    set_app_user_model_id();
    let event_loop = EventLoop::<UserEvent>::with_user_event().build()?;
    event_loop.set_control_flow(ControlFlow::Wait);
    let proxy = event_loop.create_proxy();
    let mut app = App { proxy, state: None };
    event_loop.run_app(&mut app)?;
    Ok(())
}

struct App {
    proxy: EventLoopProxy<UserEvent>,
    state: Option<State>,
}

impl ApplicationHandler<UserEvent> for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.state.is_some() {
            return;
        }
        match State::new(event_loop, self.proxy.clone()) {
            Ok(state) => self.state = Some(state),
            Err(err) => {
                eprintln!("tking: {err}");
                event_loop.exit();
            }
        }
    }

    fn user_event(&mut self, _event_loop: &ActiveEventLoop, event: UserEvent) {
        if let Some(state) = &mut self.state {
            state.user_event(event);
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        if matches!(event, WindowEvent::CloseRequested) {
            self.state = None;
            event_loop.exit();
            return;
        }
        let Some(state) = &mut self.state else {
            return;
        };
        match event {
            WindowEvent::Resized(size) => state.resized(size),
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
            WindowEvent::MouseWheel { delta, .. } => state.mouse_wheel(delta),
            WindowEvent::Ime(Ime::Commit(text)) => state.ime_commit(&text),
            WindowEvent::Focused(focused) => state.focused(focused),
            WindowEvent::RedrawRequested => state.redraw(),
            _ => {}
        }
        if self.state.as_ref().is_some_and(|state| state.quit) {
            self.state = None;
            event_loop.exit();
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        if let Some(state) = &mut self.state {
            state.about_to_wait(event_loop);
        }
    }
}

struct State {
    window: Arc<Window>,
    gpu: SwapChain,
    ui: Ui,
    session: Session,
    pty: Box<dyn Pty>,
    /// The window and taskbar icons; the window uses them for its lifetime.
    _icons: (Option<HICON>, Option<HICON>),
    cols: u16,
    rows: u16,
    title: Option<String>,
    update: Option<Version>,
    mods: ModifiersState,
    config: Config,
    quit: bool,
    cursor: PhysicalPosition<f64>,
    dragging: bool,
    drag_moved: bool,
    press_cell: (u16, u32),
    click: Option<(Instant, PhysicalPosition<f64>, u8)>,
    dirty: bool,
    focused: bool,
    blink_visible: bool,
    blink_at: Instant,
    trace: bool,
}

impl State {
    fn new(
        event_loop: &ActiveEventLoop,
        proxy: EventLoopProxy<UserEvent>,
    ) -> Result<State, Box<dyn Error>> {
        let config = load_config();
        let window = Arc::new(
            event_loop.create_window(Window::default_attributes().with_title(&config.title))?,
        );
        window.set_ime_allowed(true);
        let scale = window.scale_factor() as f32;
        let ui = Ui::new(UiConfig {
            scale,
            font_size: config.font_size,
            padding: config.padding,
            font_family: config.font_family.clone(),
            selection_background: Some(config.theme.selection_background),
            selection_foreground: Some(config.theme.selection_foreground),
            ..Default::default()
        })?;

        let cell = ui.cell_metrics();
        let width = INITIAL_COLS as u32 * cell.cell_width;
        let height = INITIAL_ROWS as u32 * cell.cell_height;
        let _ = window.request_inner_size(PhysicalSize::new(width, height));

        let hwnd = match window.window_handle()?.as_raw() {
            RawWindowHandle::Win32(handle) => handle.hwnd.get(),
            _ => return Err("the window has no Win32 handle".into()),
        };
        titlebar::set_dark(hwnd, config.theme.is_dark());
        titlebar::set_colors(hwnd, config.theme.background, config.theme.foreground);
        titlebar::set_rounded(hwnd);
        let icons = icon::apply(hwnd);
        let gpu = SwapChain::new(hwnd, width, height)?;

        let mut session = Session::new(INITIAL_COLS, INITIAL_ROWS)?;
        session.set_scrollback_lines(config.scrollback_lines)?;
        session.apply_theme(&config.theme)?;
        session.set_cursor(config.cursor_style, config.cursor_blink)?;
        let system = WinPtySystem;
        let size = PtySize {
            cols: INITIAL_COLS,
            rows: INITIAL_ROWS,
        };
        let mut pty = match system.spawn(&shell_command(&config), size) {
            Ok(pty) => pty,
            Err(err) if config.command.is_none() => {
                system.spawn(&fallback_shell(), size).map_err(|_| err)?
            }
            Err(err) => return Err(err.into()),
        };
        let writer = pty.take_writer()?;
        session.attach_writer(writer)?;

        let mut reader = pty.try_clone_reader()?;
        let update_proxy = proxy.clone();
        std::thread::spawn(move || {
            let mut buffer = [0u8; 8192];
            loop {
                match reader.read(&mut buffer) {
                    Ok(0) | Err(_) => break,
                    Ok(count) => {
                        if proxy
                            .send_event(UserEvent::Output(buffer[..count].to_vec()))
                            .is_err()
                        {
                            return;
                        }
                    }
                }
            }
            let _ = proxy.send_event(UserEvent::Exited);
        });

        if config.update_check {
            let url = config.update_url.clone();
            std::thread::spawn(move || {
                if let Ok(Some(update)) = update::check(&url) {
                    let _ = update_proxy.send_event(UserEvent::Update(update));
                }
            });
        }

        Ok(State {
            window,
            gpu,
            ui,
            session,
            pty,
            _icons: icons,
            cols: INITIAL_COLS,
            rows: INITIAL_ROWS,
            title: None,
            update: None,
            mods: ModifiersState::empty(),
            config,
            quit: false,
            cursor: PhysicalPosition::new(0.0, 0.0),
            dragging: false,
            drag_moved: false,
            press_cell: (0, 0),
            click: None,
            dirty: true,
            focused: true,
            blink_visible: true,
            blink_at: Instant::now() + BLINK_INTERVAL,
            trace: std::env::var_os("TKING_TRACE").is_some(),
        })
    }

    fn user_event(&mut self, event: UserEvent) {
        match event {
            UserEvent::Output(bytes) => self.session.feed(&bytes),
            UserEvent::Exited => {}
            UserEvent::Update(update) => {
                self.update = Some(update.latest);
                self.update_title();
            }
        }
        self.dirty = true;
        self.window.request_redraw();
    }

    fn modifiers_changed(&mut self, modifiers: Modifiers) {
        self.mods = modifiers.state();
    }

    fn focused(&mut self, focused: bool) {
        self.focused = focused;
        if !focused {
            self.mods = ModifiersState::empty();
        }
        self.show_cursor(true);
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
        let Ok(render) = self.session.render_mut() else {
            return false;
        };
        render
            .cursor()
            .ok()
            .flatten()
            .is_some_and(|cursor| cursor.visible && cursor.blinking && cursor.in_viewport)
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        if !self.focused || !self.cursor_blinks() {
            self.show_cursor(true);
            event_loop.set_control_flow(ControlFlow::Wait);
            return;
        }
        let now = Instant::now();
        if now >= self.blink_at {
            self.blink_at = now + BLINK_INTERVAL;
            self.show_cursor(!self.blink_visible);
        }
        event_loop.set_control_flow(ControlFlow::WaitUntil(self.blink_at));
    }

    fn key(&mut self, event: winit::event::KeyEvent) {
        if event.state == ElementState::Pressed
            && !event.repeat
            && let Some(action) = self.binding_for(&event)
        {
            self.perform(action);
            return;
        }
        if let Err(err) = self.session.key(&input::key_input(&event, self.mods)) {
            eprintln!("tking: {err}");
        }
    }

    fn binding_for(&self, event: &winit::event::KeyEvent) -> Option<Action> {
        let key = input::ghostty_key(input::pressed_code(event)?);
        self.config.action_for(key, input::modifiers(self.mods))
    }

    fn perform(&mut self, action: Action) {
        match action {
            Action::Paste => self.paste_from_clipboard(),
            Action::Copy => self.copy_selection(),
            Action::ScrollPageUp => self.scroll_by(-(self.rows as isize)),
            Action::ScrollPageDown => self.scroll_by(self.rows as isize),
            Action::ScrollLines(lines) => self.scroll_by(lines),
            Action::ScrollTop => self.scroll_to_top(),
            Action::ScrollBottom => self.scroll_to_bottom(),
            Action::IncreaseFontSize(step) => self.set_font_size(self.ui.font_size() + step),
            Action::DecreaseFontSize(step) => self.set_font_size(self.ui.font_size() - step),
            Action::ResetFontSize => self.set_font_size(self.config.font_size),
            Action::Quit => self.quit = true,
        }
    }

    fn paste_from_clipboard(&mut self) {
        let Some(text) = clipboard::read_text() else {
            eprintln!("tking: the clipboard holds no text");
            return;
        };
        match self.session.paste(&text, false) {
            Ok(PasteOutcome::Unsafe) => eprintln!("tking: paste refused, it could run commands"),
            Ok(_) => {}
            Err(err) => eprintln!("tking: {err}"),
        }
    }

    fn copy_selection(&mut self) {
        match self.session.selection_text() {
            Ok(text) if !text.is_empty() => clipboard::write_text(&text),
            Ok(_) => {}
            Err(err) => eprintln!("tking: {err}"),
        }
    }

    fn cell_at(&self, position: PhysicalPosition<f64>) -> (u16, u32) {
        let size = self.window.inner_size();
        self.ui
            .cell_at(position.x, position.y, size.width, size.height)
    }

    fn cursor_moved(&mut self, position: PhysicalPosition<f64>) {
        self.cursor = position;
        if !self.dragging {
            return;
        }
        let (x, y) = self.cell_at(position);
        if (x, y) != self.press_cell {
            self.drag_moved = true;
        }
        if let Err(err) = self.session.extend_selection(x, y) {
            eprintln!("tking: {err}");
            return;
        }
        self.dirty = true;
        self.window.request_redraw();
    }

    fn mouse_left(&mut self, press: ElementState) {
        match press {
            ElementState::Pressed => {
                let (x, y) = self.cell_at(self.cursor);
                let count = self.next_click_count();
                let result = match count {
                    2 => self.session.select_word_at(x, y),
                    3 => self.session.select_line_at(x, y),
                    _ => self.session.begin_selection(x, y),
                };
                if let Err(err) = result {
                    eprintln!("tking: {err}");
                }
                self.dragging = count == 1;
                self.drag_moved = false;
                self.press_cell = (x, y);
            }
            ElementState::Released => {
                let plain_click = self.dragging && !self.drag_moved;
                self.dragging = false;
                if plain_click {
                    if let Err(err) = self.session.clear_selection() {
                        eprintln!("tking: {err}");
                    }
                } else {
                    self.session.end_selection();
                }
            }
        }
        self.dirty = true;
        self.window.request_redraw();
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

    fn mouse_wheel(&mut self, delta: MouseScrollDelta) {
        let lines = match delta {
            MouseScrollDelta::LineDelta(_, y) => (y * 3.0) as isize,
            MouseScrollDelta::PixelDelta(position) => {
                (position.y / self.ui.cell_metrics().cell_height as f64) as isize
            }
        };
        if lines != 0 {
            self.scroll_by(-lines);
        }
    }

    fn scroll_by(&mut self, delta: isize) {
        if let Err(err) = self.session.scroll(delta) {
            eprintln!("tking: {err}");
            return;
        }
        self.dirty = true;
        self.window.request_redraw();
    }

    fn scroll_to_top(&mut self) {
        let offset = match self.session.scrollbar() {
            Ok(scrollbar) => scrollbar.offset as isize,
            Err(err) => {
                eprintln!("tking: {err}");
                return;
            }
        };
        self.scroll_by(-offset);
    }

    fn scroll_to_bottom(&mut self) {
        if let Err(err) = self.session.scroll_to_bottom() {
            eprintln!("tking: {err}");
            return;
        }
        self.dirty = true;
        self.window.request_redraw();
    }

    fn set_font_size(&mut self, font_size: f32) {
        if let Err(err) = self.ui.set_font_size(font_size.max(4.0)) {
            eprintln!("tking: {err}");
            return;
        }
        self.sync_grid();
        self.dirty = true;
        self.window.request_redraw();
    }

    fn ime_commit(&mut self, text: &str) {
        if text.is_empty() {
            return;
        }
        if let Err(err) = self.session.write(text.as_bytes()) {
            eprintln!("tking: {err}");
        }
    }

    fn resized(&mut self, size: PhysicalSize<u32>) {
        if let Err(err) = self.gpu.resize(size.width, size.height) {
            eprintln!("tking: {err}");
        }
        self.sync_grid();
        self.dirty = true;
        self.window.request_redraw();
    }

    fn scale_changed(&mut self, scale_factor: f64) {
        if let Err(err) = self.ui.set_scale(scale_factor as f32) {
            eprintln!("tking: {err}");
        }
        self.sync_grid();
        self.dirty = true;
        self.window.request_redraw();
    }

    fn sync_grid(&mut self) {
        let size = self.window.inner_size();
        let (cols, rows) = self.ui.grid_size(size.width, size.height);
        if (cols, rows) == (self.cols, self.rows) {
            return;
        }
        self.cols = cols;
        self.rows = rows;
        let cell = self.ui.cell_metrics();
        if let Err(err) = self
            .session
            .resize(cols, rows, cell.cell_width, cell.cell_height)
        {
            eprintln!("tking: {err}");
        }
        if let Err(err) = self.pty.resize(PtySize { cols, rows }) {
            eprintln!("tking: {err}");
        }
    }

    fn redraw(&mut self) {
        let render_dirty = self
            .session
            .render_mut()
            .map(|render| render.dirty().unwrap_or(true))
            .unwrap_or(true);
        if !self.dirty && !render_dirty {
            return;
        }
        self.dirty = false;
        let start = Instant::now();

        let size = self.window.inner_size();
        let scene = match self.ui.build(&mut self.session, size.width, size.height) {
            Ok(scene) => scene,
            Err(err) => {
                eprintln!("tking: {err}");
                return;
            }
        };
        let built = start.elapsed();
        if let Err(err) = self.gpu.draw(&self.ui, &scene) {
            eprintln!("tking: {err}");
            return;
        }
        let drawn = start.elapsed();
        if let Err(err) = self.gpu.present() {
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
        if let Ok(render) = self.session.render_mut() {
            let _ = render.clean();
        }
        self.update_title();
    }

    fn update_title(&mut self) {
        let base = if self.config.title_from_shell {
            self.session
                .title()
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

pub fn load_config() -> Config {
    let Some(path) = config_path() else {
        return Config::default();
    };
    let Ok(text) = std::fs::read_to_string(&path) else {
        return Config::default();
    };
    let (config, errors) = Config::parse(&text);
    for error in errors {
        eprintln!("tking: {}: {error}", path.display());
    }
    config
}

fn config_path() -> Option<PathBuf> {
    std::env::var_os("APPDATA").map(|dir| PathBuf::from(dir).join("tking").join("config"))
}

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
}
