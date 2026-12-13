//! ConPTY-backed pseudo terminal (Windows 10 1809+).
//!
//! Follows "Creating a Pseudoconsole session" from the Windows Console docs:
//! two synchronous pipes, `CreatePseudoConsole` with flags `0`, the child
//! started with `PROC_THREAD_ATTRIBUTE_PSEUDOCONSOLE`, and the two pipe ends
//! handed to the console closed right after `CreateProcessW`.

use std::ffi::{OsStr, c_void};
use std::fs::File;
use std::io::{self, Read, Write};
use std::mem::{self, size_of};
use std::os::windows::ffi::OsStrExt;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle, RawHandle};
use std::path::Path;
use std::ptr;

use tking_core::pty::{CommandSpec, Pty, PtySize, PtySystem};
use windows_sys::Win32::Foundation::{HANDLE, INVALID_HANDLE_VALUE};
use windows_sys::Win32::System::Console::{
    COORD, ClosePseudoConsole, CreatePseudoConsole, HPCON, ResizePseudoConsole,
};
use windows_sys::Win32::System::Pipes::CreatePipe;
use windows_sys::Win32::System::Threading::{
    CREATE_UNICODE_ENVIRONMENT, CreateProcessW, DeleteProcThreadAttributeList,
    EXTENDED_STARTUPINFO_PRESENT, GetExitCodeProcess, InitializeProcThreadAttributeList,
    PROC_THREAD_ATTRIBUTE_PSEUDOCONSOLE, PROCESS_INFORMATION, STARTF_USESTDHANDLES, STARTUPINFOEXW,
    TerminateProcess, UpdateProcThreadAttribute,
};

/// `STILL_ACTIVE`, the exit code `GetExitCodeProcess` reports while running.
const STILL_ACTIVE: u32 = 259;

/// The ConPTY implementation of [`PtySystem`].
#[derive(Debug, Clone, Copy, Default)]
pub struct WinPtySystem;

impl PtySystem for WinPtySystem {
    fn spawn(&self, command: &CommandSpec, size: PtySize) -> io::Result<Box<dyn Pty>> {
        let (input_read, input_write) = pipe()?;
        let (output_read, output_write) = pipe()?;

        let console = ConPty::new(size, &input_read, &output_write)?;
        let mut attributes = AttributeList::new(console.0)?;

        let mut command_line = command_line(command);
        let cwd = command.cwd.as_deref().map(wide_path);
        let environment = environment_block(&command.env)?;

        let mut startup: STARTUPINFOEXW = unsafe { mem::zeroed() };
        startup.StartupInfo.cb = size_of::<STARTUPINFOEXW>() as u32;
        // Without these, the child inherits our std handles and writes to the
        // parent console instead of the pseudoconsole's screen buffer.
        startup.StartupInfo.dwFlags = STARTF_USESTDHANDLES;
        startup.StartupInfo.hStdInput = INVALID_HANDLE_VALUE;
        startup.StartupInfo.hStdOutput = INVALID_HANDLE_VALUE;
        startup.StartupInfo.hStdError = INVALID_HANDLE_VALUE;
        startup.lpAttributeList = attributes.as_mut_ptr();

        let mut process: PROCESS_INFORMATION = unsafe { mem::zeroed() };
        let created = unsafe {
            CreateProcessW(
                // A null application name makes Windows resolve the first
                // token of the command line through its normal search order,
                // which is what a shell launcher wants (`cmd`, `pwsh`).
                ptr::null(),
                command_line.as_mut_ptr(),
                ptr::null(),
                ptr::null(),
                0,
                EXTENDED_STARTUPINFO_PRESENT | CREATE_UNICODE_ENVIRONMENT,
                environment
                    .as_ref()
                    .map_or(ptr::null(), |block| block.as_ptr().cast()),
                cwd.as_ref().map_or(ptr::null(), |path| path.as_ptr()),
                &startup.StartupInfo,
                &mut process,
            )
        };
        if created == 0 {
            return Err(io::Error::last_os_error());
        }

        // The child holds the pseudoconsole reference now; the ends given to
        // CreatePseudoConsole belong to the console, so drop our copies.
        drop(input_read);
        drop(output_write);

        // SAFETY: CreateProcessW returned fresh handles that we own.
        let thread = unsafe { OwnedHandle::from_raw_handle(process.hThread as RawHandle) };
        drop(thread);
        let child = unsafe { OwnedHandle::from_raw_handle(process.hProcess as RawHandle) };

        Ok(Box::new(WinPty {
            console,
            reader: File::from(output_read),
            writer: Some(File::from(input_write)),
            child,
        }))
    }
}

struct WinPty {
    console: ConPty,
    reader: File,
    writer: Option<File>,
    child: OwnedHandle,
}

impl Pty for WinPty {
    fn try_clone_reader(&self) -> io::Result<Box<dyn Read + Send>> {
        Ok(Box::new(self.reader.try_clone()?))
    }

    fn take_writer(&mut self) -> io::Result<Box<dyn Write + Send>> {
        let writer = self.writer.take().ok_or_else(|| {
            io::Error::new(io::ErrorKind::AlreadyExists, "pty writer already taken")
        })?;
        Ok(Box::new(writer))
    }

    fn resize(&self, size: PtySize) -> io::Result<()> {
        let hr = unsafe { ResizePseudoConsole(self.console.0, coord(size)?) };
        if hr < 0 {
            return Err(io::Error::other(format!(
                "ResizePseudoConsole failed: HRESULT {hr:#010x}"
            )));
        }
        Ok(())
    }

    fn try_wait(&mut self) -> io::Result<Option<i32>> {
        let mut code: u32 = 0;
        if unsafe { GetExitCodeProcess(self.child.as_raw_handle(), &mut code) } == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok((code != STILL_ACTIVE).then_some(code as i32))
    }

    fn kill(&mut self) -> io::Result<()> {
        if unsafe { TerminateProcess(self.child.as_raw_handle(), 1) } == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }
}

struct ConPty(HPCON);

/// `PSEUDOCONSOLE_PASSTHROUGH_MODE`: hand the client control strings the
/// console itself does not understand (kitty graphics among them). The
/// bindings in use predate the constant; Windows 11 24H2 and later honour
/// it and older builds reject or ignore it.
const PASSTHROUGH_MODE: u32 = 0x8;

impl ConPty {
    fn new(size: PtySize, input: &OwnedHandle, output: &OwnedHandle) -> io::Result<ConPty> {
        let mut console: HPCON = 0;
        let mut hr = unsafe {
            CreatePseudoConsole(
                coord(size)?,
                input.as_raw_handle(),
                output.as_raw_handle(),
                PASSTHROUGH_MODE,
                &mut console,
            )
        };
        if hr < 0 {
            // Older conhosts reject the flag; they also drop the control
            // strings it exists to forward, so fall back rather than fail.
            console = 0;
            hr = unsafe {
                CreatePseudoConsole(
                    coord(size)?,
                    input.as_raw_handle(),
                    output.as_raw_handle(),
                    0,
                    &mut console,
                )
            };
        }
        if hr < 0 {
            return Err(io::Error::other(format!(
                "CreatePseudoConsole failed: HRESULT {hr:#010x}"
            )));
        }
        Ok(ConPty(console))
    }
}

impl Drop for ConPty {
    fn drop(&mut self) {
        // Closing terminates the attached process tree; the output side keeps
        // its final frame for whoever still reads the pipe.
        unsafe { ClosePseudoConsole(self.0) };
    }
}

// SAFETY: `HPCON` is a process-wide console resource, not thread-affine; the
// Win32 console API may be used from any thread.
unsafe impl Send for ConPty {}

struct AttributeList {
    storage: Vec<usize>,
}

impl AttributeList {
    fn new(console: HPCON) -> io::Result<AttributeList> {
        let mut bytes = 0usize;
        unsafe { InitializeProcThreadAttributeList(ptr::null_mut(), 1, 0, &mut bytes) };
        if bytes == 0 {
            return Err(io::Error::last_os_error());
        }

        let mut storage = vec![0usize; bytes.div_ceil(size_of::<usize>())];
        let list = storage.as_mut_ptr().cast::<c_void>();
        if unsafe { InitializeProcThreadAttributeList(list, 1, 0, &mut bytes) } == 0 {
            return Err(io::Error::last_os_error());
        }

        let updated = unsafe {
            UpdateProcThreadAttribute(
                list,
                0,
                PROC_THREAD_ATTRIBUTE_PSEUDOCONSOLE as usize,
                // The attribute value is the HPCON itself, not its address:
                // a pointer to the local would be handed to the kernel as a
                // bogus console handle (child dies with 0xC0000142).
                console as usize as *const c_void,
                size_of::<HPCON>(),
                ptr::null_mut(),
                ptr::null(),
            )
        };
        if updated == 0 {
            let error = io::Error::last_os_error();
            unsafe { DeleteProcThreadAttributeList(list) };
            return Err(error);
        }

        Ok(AttributeList { storage })
    }

    fn as_mut_ptr(&mut self) -> *mut c_void {
        self.storage.as_mut_ptr().cast()
    }
}

impl Drop for AttributeList {
    fn drop(&mut self) {
        unsafe { DeleteProcThreadAttributeList(self.storage.as_mut_ptr().cast()) };
    }
}

fn pipe() -> io::Result<(OwnedHandle, OwnedHandle)> {
    let mut read: HANDLE = ptr::null_mut();
    let mut write: HANDLE = ptr::null_mut();
    if unsafe { CreatePipe(&mut read, &mut write, ptr::null(), 0) } == 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: CreatePipe returned fresh handles that we own.
    unsafe {
        Ok((
            OwnedHandle::from_raw_handle(read as RawHandle),
            OwnedHandle::from_raw_handle(write as RawHandle),
        ))
    }
}

fn coord(size: PtySize) -> io::Result<COORD> {
    if size.cols == 0
        || size.rows == 0
        || size.cols > i16::MAX as u16
        || size.rows > i16::MAX as u16
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("invalid pty size {}x{}", size.cols, size.rows),
        ));
    }
    Ok(COORD {
        X: size.cols as i16,
        Y: size.rows as i16,
    })
}

fn wide(text: &str) -> Vec<u16> {
    OsStr::new(text)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect()
}

fn wide_path(path: &Path) -> Vec<u16> {
    path.as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect()
}

fn command_line(command: &CommandSpec) -> Vec<u16> {
    let mut line = quote_arg(&command.program);
    for arg in &command.args {
        line.push(' ');
        line.push_str(&quote_arg(arg));
    }
    wide(&line)
}

/// Quote one argument for `CreateProcessW` using the CommandLineToArgvW rules.
fn quote_arg(arg: &str) -> String {
    if !arg.is_empty() && !arg.chars().any(|c| c == ' ' || c == '\t' || c == '"') {
        return arg.to_string();
    }

    let mut quoted = String::with_capacity(arg.len() + 2);
    quoted.push('"');
    let mut backslashes = 0usize;
    for c in arg.chars() {
        match c {
            '\\' => backslashes += 1,
            '"' => {
                quoted.extend(std::iter::repeat_n('\\', backslashes * 2 + 1));
                quoted.push('"');
                backslashes = 0;
            }
            _ => {
                quoted.extend(std::iter::repeat_n('\\', backslashes));
                quoted.push(c);
                backslashes = 0;
            }
        }
    }
    quoted.extend(std::iter::repeat_n('\\', backslashes * 2));
    quoted.push('"');
    quoted
}

/// A sorted UTF-16 environment block, or `None` to inherit the parent's.
fn environment_block(env: &[(String, String)]) -> io::Result<Option<Vec<u16>>> {
    if env.is_empty() {
        return Ok(None);
    }

    let mut pairs: Vec<_> = env.iter().collect();
    pairs.sort_by_key(|(key, _)| key.to_ascii_uppercase());

    let mut block = Vec::new();
    for (key, value) in pairs {
        if key.is_empty() || key.contains('=') || value.contains('\0') {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                format!("invalid environment entry `{key}`"),
            ));
        }
        block.extend(key.encode_utf16());
        block.push('=' as u16);
        block.extend(value.encode_utf16());
        block.push(0);
    }
    block.push(0);
    Ok(Some(block))
}
