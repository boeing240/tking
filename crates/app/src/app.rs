//! The window, the event loop and the PTY wiring.

use std::error::Error;
use std::io::Read;
use std::sync::Arc;

use tking_core::{CommandSpec, Pty, PtySize, PtySystem, Session};
use tking_pty::WinPtySystem;
use tking_ui::{Ui, UiConfig};
use winit::application::ApplicationHandler;
use winit::dpi::PhysicalSize;
use winit::event::WindowEvent;
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop, EventLoopProxy};
use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
use winit::window::{Window, WindowId};

use crate::d3d11::SwapChain;

const INITIAL_COLS: u16 = 80;
const INITIAL_ROWS: u16 = 24;

/// What the PTY reader thread sends to the UI thread.
enum UserEvent {
    /// Bytes produced by the child.
    Output(Vec<u8>),
    /// The child's output stream closed.
    Exited,
}

/// Run the terminal until the window closes.
pub fn run() -> Result<(), Box<dyn Error>> {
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
            WindowEvent::RedrawRequested => state.redraw(),
            _ => {}
        }
    }
}

struct State {
    window: Arc<Window>,
    gpu: SwapChain,
    ui: Ui,
    session: Session,
    pty: Box<dyn Pty>,
    cols: u16,
    rows: u16,
    title: Option<String>,
    dirty: bool,
}

impl State {
    fn new(
        event_loop: &ActiveEventLoop,
        proxy: EventLoopProxy<UserEvent>,
    ) -> Result<State, Box<dyn Error>> {
        let window =
            Arc::new(event_loop.create_window(Window::default_attributes().with_title("tking"))?);
        let scale = window.scale_factor() as f32;
        let ui = Ui::new(UiConfig {
            scale,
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
        let gpu = SwapChain::new(hwnd, width, height)?;

        let mut session = Session::new(INITIAL_COLS, INITIAL_ROWS)?;
        let system = WinPtySystem;
        let mut pty = system.spawn(
            &CommandSpec {
                program: "cmd.exe".to_owned(),
                ..Default::default()
            },
            PtySize {
                cols: INITIAL_COLS,
                rows: INITIAL_ROWS,
            },
        )?;
        let writer = pty.take_writer()?;
        session.attach_writer(writer)?;

        let mut reader = pty.try_clone_reader()?;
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

        Ok(State {
            window,
            gpu,
            ui,
            session,
            pty,
            cols: INITIAL_COLS,
            rows: INITIAL_ROWS,
            title: None,
            dirty: true,
        })
    }

    fn user_event(&mut self, event: UserEvent) {
        match event {
            UserEvent::Output(bytes) => self.session.feed(&bytes),
            UserEvent::Exited => {}
        }
        self.dirty = true;
        self.window.request_redraw();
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

        let size = self.window.inner_size();
        let scene = match self.ui.build(&mut self.session, size.width, size.height) {
            Ok(scene) => scene,
            Err(err) => {
                eprintln!("tking: {err}");
                return;
            }
        };
        if let Err(err) = self.gpu.draw(&self.ui, &scene) {
            eprintln!("tking: {err}");
            return;
        }
        if let Err(err) = self.gpu.present() {
            eprintln!("tking: {err}");
        }
        if let Ok(render) = self.session.render_mut() {
            let _ = render.clean();
        }
        self.update_title();
    }

    fn update_title(&mut self) {
        let Some(title) = self.session.title() else {
            return;
        };
        if self.title.as_deref() == Some(title.as_str()) {
            return;
        }
        self.window.set_title(&title);
        self.title = Some(title);
    }
}
