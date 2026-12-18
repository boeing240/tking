//! Windows application layer: winit window, D3D11 renderer, PTY wiring.

pub mod agent_input;
pub mod app;
pub mod background;
pub mod bridge;
pub mod cli;
pub mod clipboard;
pub mod d3d11;
pub mod dialog;
pub mod extensions;
pub mod hotkey;
pub mod http;
pub mod icon;
pub mod input;
pub mod instance;
pub mod notify;
pub mod shell;
pub mod system_theme;
pub mod taskbar;
pub mod titlebar;
pub mod update;

pub use app::{config_path, load_config, load_config_at, run};
