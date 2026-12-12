//! Platform-independent session logic for tking.
//!
//! This crate must not import OS APIs; platform behaviour enters through
//! traits defined here (see `docs/architecture.md`).
//!
//! It owns a [`vt::Terminal`](tking_vt_sys::Terminal) and drives it from
//! pty output, and will later own input encoding, selection and scrollback.

pub mod pty;
pub mod session;

pub use pty::{CommandSpec, Pty, PtySize, PtySystem};
pub use session::Session;
