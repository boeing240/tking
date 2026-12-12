//! Stub backend for platforms that do not have a pty implementation yet.

use std::io;

use tking_core::pty::{CommandSpec, Pty, PtySize, PtySystem};

/// Always fails: macOS and Linux backends arrive with M7 and M8.
#[derive(Debug, Clone, Copy, Default)]
pub struct UnsupportedPtySystem;

impl PtySystem for UnsupportedPtySystem {
    fn spawn(&self, _command: &CommandSpec, _size: PtySize) -> io::Result<Box<dyn Pty>> {
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "no pty backend for this platform yet",
        ))
    }
}
