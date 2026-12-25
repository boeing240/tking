//! One running tking per Windows session.
//!
//! The first instance owns a named mutex and listens on a named pipe; later
//! launches connect to the pipe, send one command and exit.

use std::thread;

use windows::Win32::Foundation::{
    CloseHandle, ERROR_ALREADY_EXISTS, ERROR_PIPE_CONNECTED, GENERIC_WRITE, GetLastError, HANDLE,
};
use windows::Win32::Storage::FileSystem::{
    CreateFileW, FILE_FLAGS_AND_ATTRIBUTES, OPEN_EXISTING, PIPE_ACCESS_INBOUND, ReadFile, WriteFile,
};
use windows::Win32::System::Pipes::{
    ConnectNamedPipe, CreateNamedPipeW, DisconnectNamedPipe, PIPE_READMODE_BYTE, PIPE_TYPE_BYTE,
    PIPE_WAIT,
};
use windows::Win32::System::Threading::CreateMutexW;
use windows::core::PCWSTR;

const MUTEX_NAME: &str = "Local\\boeing240-tking";
const PIPE_NAME: &str = r"\\.\pipe\boeing240-tking";

/// The mutex and pipe names; `TKING_INSTANCE_NAME` moves both aside so a
/// test window does not collide with the user's running instance.
fn names(override_name: Option<&str>) -> (String, String) {
    match override_name.filter(|name| !name.is_empty()) {
        Some(name) => (
            format!("Local\\{name}-mutex"),
            format!(r"\\.\pipe\{name}-pipe"),
        ),
        None => (MUTEX_NAME.to_owned(), PIPE_NAME.to_owned()),
    }
}

fn instance_names() -> (String, String) {
    names(std::env::var("TKING_INSTANCE_NAME").ok().as_deref())
}

/// What a second launch asks the running window to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InstanceCommand {
    /// Bring the running window to the front.
    Activate,
    /// Open another tab in the running window.
    NewTab,
}

impl InstanceCommand {
    /// The wire form written to the pipe.
    pub fn as_str(self) -> &'static str {
        match self {
            InstanceCommand::Activate => "activate",
            InstanceCommand::NewTab => "new-tab",
        }
    }

    /// Parse one line received from the pipe.
    pub fn parse(line: &str) -> Option<InstanceCommand> {
        match line.trim() {
            "activate" => Some(InstanceCommand::Activate),
            "new-tab" => Some(InstanceCommand::NewTab),
            _ => None,
        }
    }
}

/// Keeps the first-instance mutex alive for the process lifetime.
pub struct Guard(HANDLE);

// SAFETY: the handle is only passed to `CloseHandle` when the guard drops.
unsafe impl Send for Guard {}

impl Drop for Guard {
    fn drop(&mut self) {
        // SAFETY: the guard owns the mutex handle and drops once.
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

/// Claim the single-instance mutex; `None` when another instance owns it.
pub fn claim() -> Option<Guard> {
    let name = wide(&instance_names().0);
    // SAFETY: `name` is a valid NUL-terminated string.
    let handle = unsafe { CreateMutexW(None, true, PCWSTR(name.as_ptr())) }.ok()?;
    // SAFETY: the call has no preconditions and reports the last call's error.
    let already = unsafe { GetLastError() } == ERROR_ALREADY_EXISTS;
    if already {
        // SAFETY: the handle is valid and not owned by this process.
        unsafe {
            let _ = CloseHandle(handle);
        }
        None
    } else {
        Some(Guard(handle))
    }
}

/// Send one command to the running instance.
pub fn send(command: InstanceCommand) -> Result<(), String> {
    let name = wide(&instance_names().1);
    // SAFETY: `name` is a valid NUL-terminated string.
    let pipe = unsafe {
        CreateFileW(
            PCWSTR(name.as_ptr()),
            GENERIC_WRITE.0,
            Default::default(),
            None,
            OPEN_EXISTING,
            FILE_FLAGS_AND_ATTRIBUTES(0),
            None,
        )
    }
    .map_err(|err| format!("cannot reach the running tking: {err}"))?;
    let message = format!("{}\n", command.as_str());
    let mut written = 0u32;
    // SAFETY: the pipe handle is open and the message buffer outlives the call.
    let result = unsafe { WriteFile(pipe, Some(message.as_bytes()), Some(&mut written), None) };
    // SAFETY: the handle is valid and not used afterwards.
    unsafe {
        let _ = CloseHandle(pipe);
    }
    result.map_err(|err| format!("cannot message the running tking: {err}"))
}

/// Listen for commands from later launches on a background thread.
pub fn listen(mut on_command: impl FnMut(InstanceCommand) + Send + 'static) {
    thread::spawn(move || {
        let name = wide(&instance_names().1);
        loop {
            // SAFETY: `name` is valid and the buffer sizes are plain numbers.
            let pipe = unsafe {
                CreateNamedPipeW(
                    PCWSTR(name.as_ptr()),
                    PIPE_ACCESS_INBOUND,
                    PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT,
                    1,
                    0,
                    256,
                    0,
                    None,
                )
            };
            if pipe.is_invalid() {
                break;
            }
            // SAFETY: the pipe handle was just created.
            let connected = unsafe { ConnectNamedPipe(pipe, None) }.is_ok()
                // SAFETY: reports why the connect call failed.
                || unsafe { GetLastError() } == ERROR_PIPE_CONNECTED;
            if connected {
                let mut buffer = [0u8; 64];
                let mut read = 0u32;
                // SAFETY: the buffer is valid for its length.
                if unsafe { ReadFile(pipe, Some(&mut buffer), Some(&mut read), None) }.is_ok() {
                    let text = String::from_utf8_lossy(&buffer[..read as usize]);
                    if let Some(command) = InstanceCommand::parse(&text) {
                        on_command(command);
                    }
                }
                // SAFETY: the pipe handle is connected.
                let _ = unsafe { DisconnectNamedPipe(pipe) };
            }
            // SAFETY: the handle is valid and not used afterwards.
            unsafe {
                let _ = CloseHandle(pipe);
            }
        }
    });
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn commands_round_trip_through_their_wire_form() {
        for command in [InstanceCommand::Activate, InstanceCommand::NewTab] {
            assert_eq!(InstanceCommand::parse(command.as_str()), Some(command));
            assert_eq!(
                InstanceCommand::parse(&format!("{}\n", command.as_str())),
                Some(command)
            );
        }
        assert_eq!(InstanceCommand::parse(""), None);
        assert_eq!(InstanceCommand::parse("close"), None);
    }

    #[test]
    fn instance_names_follow_the_override() {
        assert_eq!(names(None), (MUTEX_NAME.to_owned(), PIPE_NAME.to_owned()));
        assert_eq!(
            names(Some("tking-test")),
            (
                "Local\\tking-test-mutex".to_owned(),
                r"\\.\pipe\tking-test-pipe".to_owned()
            )
        );
        assert_eq!(
            names(Some("")),
            (MUTEX_NAME.to_owned(), PIPE_NAME.to_owned())
        );
    }
}
