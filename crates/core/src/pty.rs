//! Pseudo-terminal traits.
//!
//! `tking-core` must stay free of OS APIs, so spawning and driving a pty goes
//! through these traits; `tking-pty` provides the platform implementation
//! (ConPTY on Windows).

use std::io::{self, Read, Write};
use std::path::PathBuf;

/// Grid size in character cells.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PtySize {
    pub cols: u16,
    pub rows: u16,
}

/// What to launch in the pty.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CommandSpec {
    pub program: String,
    pub args: Vec<String>,
    pub cwd: Option<PathBuf>,
    /// Extra environment variables. Empty inherits the parent environment.
    pub env: Vec<(String, String)>,
}

/// Creates ptys. One implementation per platform.
pub trait PtySystem {
    fn spawn(&self, command: &CommandSpec, size: PtySize) -> io::Result<Box<dyn Pty>>;
}

/// A spawned pty: the child process plus its two byte streams.
pub trait Pty: Send {
    /// The output side. The returned handle may be read from another thread.
    fn try_clone_reader(&self) -> io::Result<Box<dyn Read + Send>>;

    /// The input side. Taking it more than once fails.
    fn take_writer(&mut self) -> io::Result<Box<dyn Write + Send>>;

    /// Tell the child the grid changed.
    fn resize(&self, size: PtySize) -> io::Result<()>;

    /// The child's exit code, once it has exited.
    fn try_wait(&mut self) -> io::Result<Option<i32>>;

    /// Terminate the child (and, on Windows, the attached process tree).
    fn kill(&mut self) -> io::Result<()>;
}
