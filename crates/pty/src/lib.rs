//! Pseudo-terminal backends.
//!
//! The traits live in `tking_core::pty`; this crate supplies the platform
//! implementation: ConPTY on Windows (ADR 0006), a stub elsewhere.

#[cfg(windows)]
mod win;
#[cfg(windows)]
pub use win::WinPtySystem;

#[cfg(not(windows))]
mod unsupported;
#[cfg(not(windows))]
pub use unsupported::UnsupportedPtySystem;
