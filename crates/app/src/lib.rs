//! Windows application layer: winit window, D3D11 renderer, PTY wiring.

pub mod app;
pub mod clipboard;
pub mod d3d11;
pub mod dialog;
pub mod icon;
pub mod input;
pub mod titlebar;
pub mod update;

pub use app::{load_config, run};
