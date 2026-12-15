use std::env;
use std::fs;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};
use std::time::{Duration, Instant};

use tking_dialog::{Dialog, Role, Theme};
use windows::Win32::Foundation::{CloseHandle, ERROR_SUCCESS, LPARAM, WPARAM};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, IPersistFile,
};
use windows::Win32::System::Console::{GetConsoleProcessList, GetConsoleWindow};
use windows::Win32::System::Registry::{
    HKEY, KEY_READ, KEY_WRITE, REG_EXPAND_SZ, REG_OPTION_NON_VOLATILE, REG_SZ, RegCloseKey,
    RegCreateKeyExW, RegDeleteTreeW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW,
};
use windows::Win32::System::Threading::{OpenProcess, PROCESS_SYNCHRONIZE, WaitForSingleObject};
use windows::Win32::UI::Shell::{IShellLinkW, ShellLink};
use windows::Win32::UI::WindowsAndMessaging::{
    HWND_BROADCAST, SMTO_ABORTIFHUNG, SW_HIDE, SendMessageTimeoutW, ShowWindow, WM_SETTINGCHANGE,
};
use windows::core::{HSTRING, Interface, PCWSTR};

mod payload {
    include!(concat!(env!("OUT_DIR"), "/payload.rs"));
}

const VERSION: &str = env!("CARGO_PKG_VERSION");
const APP: &str = "tking";
const UNINSTALL_KEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\tking";
const ENVIRONMENT_KEY: &str = "Environment";
const PATH_VALUE: &str = "Path";
const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const DETACHED_PROCESS: u32 = 0x0000_0008;

fn main() -> ExitCode {
    let owned_console = console_is_owned();
    if owned_console {
        hide_console();
    }
    let interactive = owned_console && env::args_os().len() == 1;
    match run() {
        Ok(Some(dir)) => {
            if interactive {
                ask_to_launch(&dir);
            }
            ExitCode::SUCCESS
        }
        Ok(None) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("tking-setup: {err}");
            if interactive {
                show_error(&err);
            }
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<Option<PathBuf>, String> {
    let mut args = env::args().skip(1);
    let first = args.next();
    if first.as_deref() == Some("--cleanup") {
        let dir = args
            .next()
            .ok_or_else(|| "`--cleanup` needs a path".to_owned())?;
        return cleanup(Path::new(&dir)).map(|()| None);
    }
    let Some(options) = Options::parse(first.into_iter().chain(args))? else {
        print_help();
        return Ok(None);
    };
    if options.uninstall {
        uninstall(&options).map(|()| None)
    } else {
        let dir = install(&options)?;
        if options.launch {
            Command::new(dir.join("tking-gui.exe"))
                .spawn()
                .map_err(|err| format!("cannot start tking: {err}"))?;
            Ok(None)
        } else {
            Ok(Some(dir))
        }
    }
}

struct Options {
    dir: Option<PathBuf>,
    silent: bool,
    uninstall: bool,
    shortcut: bool,
    wait_pid: Option<u32>,
    launch: bool,
}

impl Options {
    fn parse(args: impl Iterator<Item = String>) -> Result<Option<Options>, String> {
        let mut options = Options {
            dir: None,
            silent: false,
            uninstall: false,
            shortcut: true,
            wait_pid: None,
            launch: false,
        };
        let mut args = args.peekable();
        while let Some(arg) = args.next() {
            match arg.as_str() {
                "/S" | "--silent" => options.silent = true,
                "--uninstall" => options.uninstall = true,
                "--no-shortcut" => options.shortcut = false,
                "--launch" => options.launch = true,
                "--help" | "-h" => return Ok(None),
                "--dir" => {
                    let value = args
                        .next()
                        .ok_or_else(|| "`--dir` needs a path".to_owned())?;
                    options.dir = Some(PathBuf::from(value));
                }
                "--wait-pid" => {
                    let value = args
                        .next()
                        .ok_or_else(|| "`--wait-pid` needs a process id".to_owned())?;
                    options.wait_pid = Some(parse_pid(&value)?);
                }
                other => {
                    if let Some(value) = other.strip_prefix("--dir=") {
                        options.dir = Some(PathBuf::from(value));
                    } else if let Some(value) = other.strip_prefix("--wait-pid=") {
                        options.wait_pid = Some(parse_pid(value)?);
                    } else {
                        return Err(format!("unknown argument `{other}` (try --help)"));
                    }
                }
            }
        }
        Ok(Some(options))
    }
}

fn parse_pid(value: &str) -> Result<u32, String> {
    value
        .parse()
        .map_err(|_| format!("`{value}` is not a process id"))
}

fn wait_for_pid(pid: u32) {
    // SAFETY: the handle is checked and closed before returning.
    unsafe {
        if let Ok(handle) = OpenProcess(PROCESS_SYNCHRONIZE, false, pid) {
            let _ = WaitForSingleObject(handle, 30_000);
            let _ = CloseHandle(handle);
        }
    }
}

fn install(options: &Options) -> Result<PathBuf, String> {
    if let Some(pid) = options.wait_pid {
        wait_for_pid(pid);
    }
    if payload::FILES.is_empty() {
        return Err(
            "this installer was built without a payload; run `cargo xtask setup`".to_owned(),
        );
    }
    let dir = options.dir.clone().unwrap_or_else(default_dir);
    fs::create_dir_all(&dir).map_err(|err| format!("cannot create {}: {err}", dir.display()))?;
    for (name, bytes) in payload::FILES {
        let path = dir.join(name);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)
                .map_err(|err| format!("cannot create {}: {err}", parent.display()))?;
        }
        fs::write(&path, bytes).map_err(|err| format!("cannot write {}: {err}", path.display()))?;
    }

    let gui = dir.join("tking-gui.exe");
    let uninstaller = dir.join("uninstall.exe");
    fs::copy(
        env::current_exe().map_err(|err| err.to_string())?,
        &uninstaller,
    )
    .map_err(|err| format!("cannot write {}: {err}", uninstaller.display()))?;

    if options.shortcut {
        create_shortcut(&gui, &dir)?;
    }
    write_uninstall_entry(&dir, &gui, &uninstaller)?;
    add_to_user_path(&dir)?;

    if !options.silent {
        println!("tking {VERSION} installed to {}", dir.display());
        println!("path: {} is on the user PATH", dir.display());
        if options.shortcut {
            println!("shortcut: {}", shortcut_path().display());
        }
    }
    Ok(dir)
}

fn uninstall(options: &Options) -> Result<(), String> {
    let dir = match options.dir.clone().or_else(|| {
        env::current_exe().ok().and_then(|exe| {
            let dir = exe.parent()?.to_path_buf();
            dir.join("tking.exe").is_file().then_some(dir)
        })
    }) {
        Some(dir) => dir,
        None => default_dir(),
    };
    if !dir.join("tking.exe").is_file() {
        return Err(format!(
            "{} does not look like a tking installation; pass --dir",
            dir.display()
        ));
    }

    let _ = fs::remove_file(shortcut_path());
    remove_uninstall_entry();
    remove_from_user_path(&dir)?;

    let helper = env::temp_dir().join(format!("tking-uninstall-{}.exe", std::process::id()));
    fs::copy(env::current_exe().map_err(|err| err.to_string())?, &helper)
        .map_err(|err| format!("cannot write {}: {err}", helper.display()))?;

    let mut command = Command::new(&helper);
    command.arg("--cleanup").arg(&dir);
    command.creation_flags(CREATE_NO_WINDOW | DETACHED_PROCESS);
    command
        .spawn()
        .map_err(|err| format!("cannot start {}: {err}", helper.display()))?;

    if !options.silent {
        println!("tking removed from {}", dir.display());
    }
    Ok(())
}

fn cleanup(dir: &Path) -> Result<(), String> {
    let deadline = Instant::now() + Duration::from_secs(15);
    while dir.exists() {
        let _ = remove_contents(dir);
        if !dir.exists() {
            break;
        }
        if Instant::now() > deadline {
            return Err(format!(
                "cannot remove {}: the files stayed locked",
                dir.display()
            ));
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    remove_self();
    Ok(())
}

fn remove_contents(dir: &Path) -> std::io::Result<()> {
    for entry in fs::read_dir(dir)? {
        let path = entry?.path();
        if path.is_dir() {
            fs::remove_dir_all(&path)?;
        } else {
            fs::remove_file(&path)?;
        }
    }
    fs::remove_dir(dir)
}

fn remove_self() {
    let Ok(exe) = env::current_exe() else {
        return;
    };
    let mut command = Command::new("cmd");
    command.arg("/C");
    command.raw_arg(format!(
        "ping -n 3 127.0.0.1 >NUL & del /F /Q \"{}\"",
        exe.display()
    ));
    command.creation_flags(CREATE_NO_WINDOW | DETACHED_PROCESS);
    let _ = command.spawn();
}

fn ask_to_launch(dir: &Path) {
    let text = format!(
        "tking {VERSION} is installed to\n{}\n\nLaunch tking now?",
        dir.display()
    );
    let theme = Theme::dracula();
    let choice = Dialog::new("tking setup", &text, &theme)
        .button("Close", Role::Secondary)
        .button("Launch tking", Role::Primary)
        .default_button(1)
        .cancel_button(0)
        .show();
    if choice == 1
        && let Err(err) = Command::new(dir.join("tking-gui.exe")).spawn()
    {
        show_error(&format!("Cannot start tking: {err}"));
    }
}

fn show_error(text: &str) {
    let theme = Theme::dracula();
    Dialog::new("tking setup", text, &theme)
        .button("OK", Role::Primary)
        .default_button(0)
        .cancel_button(0)
        .show();
}

/// A console created for this process alone means a double-click; one shared
/// with a shell is left alone so CLI output stays visible.
fn console_is_owned() -> bool {
    let mut pids = [0u32; 2];
    unsafe { GetConsoleProcessList(&mut pids) == 1 }
}

fn hide_console() {
    unsafe {
        let console = GetConsoleWindow();
        if !console.is_invalid() {
            let _ = ShowWindow(console, SW_HIDE);
        }
    }
}

fn default_dir() -> PathBuf {
    env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."))
        .join("Programs")
        .join(APP)
}

fn shortcut_path() -> PathBuf {
    env::var_os("APPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."))
        .join("Microsoft")
        .join("Windows")
        .join("Start Menu")
        .join("Programs")
        .join("tking.lnk")
}

fn create_shortcut(exe: &Path, dir: &Path) -> Result<(), String> {
    let path = shortcut_path();
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|err| format!("cannot create {}: {err}", parent.display()))?;
    }
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)
            .map_err(|err| format!("cannot create the shortcut: {err}"))?;
        link.SetPath(&HSTRING::from(exe))
            .map_err(|err| err.to_string())?;
        link.SetWorkingDirectory(&HSTRING::from(dir))
            .map_err(|err| err.to_string())?;
        link.SetDescription(&HSTRING::from("tking terminal"))
            .map_err(|err| err.to_string())?;
        link.SetIconLocation(&HSTRING::from(exe), 0)
            .map_err(|err| err.to_string())?;
        let file: IPersistFile = link.cast().map_err(|err| err.to_string())?;
        file.Save(&HSTRING::from(path.as_path()), true)
            .map_err(|err| format!("cannot save {}: {err}", path.display()))?;
    }
    Ok(())
}

fn write_uninstall_entry(dir: &Path, exe: &Path, uninstaller: &Path) -> Result<(), String> {
    unsafe {
        let mut key = HKEY::default();
        let status = RegCreateKeyExW(
            windows::Win32::System::Registry::HKEY_CURRENT_USER,
            &HSTRING::from(UNINSTALL_KEY),
            0,
            PCWSTR::null(),
            REG_OPTION_NON_VOLATILE,
            KEY_WRITE,
            None,
            &mut key,
            None,
        );
        if status != ERROR_SUCCESS {
            return Err(format!("cannot create {UNINSTALL_KEY}: {status:?}"));
        }
        let result = (|| {
            set_string(key, "DisplayName", "tking")?;
            set_string(key, "DisplayVersion", VERSION)?;
            set_string(key, "Publisher", "tking")?;
            set_string(key, "InstallLocation", &dir.to_string_lossy())?;
            set_string(key, "DisplayIcon", &exe.to_string_lossy())?;
            set_string(
                key,
                "UninstallString",
                &format!("\"{}\" --uninstall", uninstaller.display()),
            )?;
            set_string(
                key,
                "QuietUninstallString",
                &format!("\"{}\" --uninstall /S", uninstaller.display()),
            )?;
            Ok(())
        })();
        let _ = RegCloseKey(key);
        result
    }
}

unsafe fn set_string(key: HKEY, name: &str, value: &str) -> Result<(), String> {
    let name_wide = wide(name);
    let value_wide = wide(value);
    let bytes = unsafe {
        std::slice::from_raw_parts(value_wide.as_ptr() as *const u8, value_wide.len() * 2)
    };
    let status = unsafe { RegSetValueExW(key, PCWSTR(name_wide.as_ptr()), 0, REG_SZ, Some(bytes)) };
    if status == ERROR_SUCCESS {
        Ok(())
    } else {
        Err(format!("cannot write `{name}`: {status:?}"))
    }
}

fn remove_uninstall_entry() {
    unsafe {
        let _ = RegDeleteTreeW(
            windows::Win32::System::Registry::HKEY_CURRENT_USER,
            &HSTRING::from(UNINSTALL_KEY),
        );
    }
}

fn add_to_user_path(dir: &Path) -> Result<(), String> {
    let dir = normalized(dir);
    let current = read_user_path()?.unwrap_or_default();
    if path_contains(&current, &dir) {
        return Ok(());
    }
    let updated = match current.trim().trim_end_matches(';') {
        "" => dir,
        rest => format!("{rest};{dir}"),
    };
    write_user_path(&updated)?;
    broadcast_environment_change();
    Ok(())
}

fn remove_from_user_path(dir: &Path) -> Result<(), String> {
    let dir = normalized(dir);
    let Some(current) = read_user_path()? else {
        return Ok(());
    };
    let mut kept = Vec::new();
    let mut removed = false;
    for entry in current.split(';') {
        if entry.trim().is_empty() {
            continue;
        }
        if same_path(entry, &dir) {
            removed = true;
        } else {
            kept.push(entry.trim());
        }
    }
    if !removed {
        return Ok(());
    }
    write_user_path(&kept.join(";"))?;
    broadcast_environment_change();
    Ok(())
}

fn normalized(dir: &Path) -> String {
    dir.to_string_lossy()
        .trim()
        .trim_matches('"')
        .trim_end_matches(['\\', '/'])
        .to_owned()
}

fn path_contains(path: &str, dir: &str) -> bool {
    path.split(';').any(|entry| same_path(entry, dir))
}

fn same_path(entry: &str, dir: &str) -> bool {
    let entry = entry.trim().trim_matches('"').trim_end_matches(['\\', '/']);
    entry.eq_ignore_ascii_case(dir)
}

fn read_user_path() -> Result<Option<String>, String> {
    unsafe {
        let mut key = HKEY::default();
        let status = RegOpenKeyExW(
            windows::Win32::System::Registry::HKEY_CURRENT_USER,
            &HSTRING::from(ENVIRONMENT_KEY),
            0,
            KEY_READ,
            &mut key,
        );
        if status != ERROR_SUCCESS {
            return Err(format!("cannot open {ENVIRONMENT_KEY}: {status:?}"));
        }
        let name = wide(PATH_VALUE);
        let mut size = 0u32;
        let status = RegQueryValueExW(
            key,
            PCWSTR(name.as_ptr()),
            None,
            None,
            None,
            Some(&mut size),
        );
        if status != ERROR_SUCCESS {
            let _ = RegCloseKey(key);
            return if status == windows::Win32::Foundation::ERROR_FILE_NOT_FOUND {
                Ok(None)
            } else {
                Err(format!("cannot read {PATH_VALUE}: {status:?}"))
            };
        }
        let mut buffer = vec![0u8; size as usize];
        let status = RegQueryValueExW(
            key,
            PCWSTR(name.as_ptr()),
            None,
            None,
            Some(buffer.as_mut_ptr()),
            Some(&mut size),
        );
        let _ = RegCloseKey(key);
        if status != ERROR_SUCCESS {
            return Err(format!("cannot read {PATH_VALUE}: {status:?}"));
        }
        buffer.truncate(size as usize);
        let units: Vec<u16> = buffer
            .chunks_exact(2)
            .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
            .collect();
        Ok(Some(
            String::from_utf16_lossy(&units)
                .trim_end_matches('\0')
                .to_owned(),
        ))
    }
}

fn write_user_path(path: &str) -> Result<(), String> {
    unsafe {
        let mut key = HKEY::default();
        let status = RegCreateKeyExW(
            windows::Win32::System::Registry::HKEY_CURRENT_USER,
            &HSTRING::from(ENVIRONMENT_KEY),
            0,
            PCWSTR::null(),
            REG_OPTION_NON_VOLATILE,
            KEY_WRITE,
            None,
            &mut key,
            None,
        );
        if status != ERROR_SUCCESS {
            return Err(format!("cannot open {ENVIRONMENT_KEY}: {status:?}"));
        }
        let name = wide(PATH_VALUE);
        let value = wide(path);
        let bytes = std::slice::from_raw_parts(value.as_ptr() as *const u8, value.len() * 2);
        let status = RegSetValueExW(key, PCWSTR(name.as_ptr()), 0, REG_EXPAND_SZ, Some(bytes));
        let _ = RegCloseKey(key);
        if status == ERROR_SUCCESS {
            Ok(())
        } else {
            Err(format!("cannot write {PATH_VALUE}: {status:?}"))
        }
    }
}

fn broadcast_environment_change() {
    let text = wide("Environment");
    unsafe {
        let _ = SendMessageTimeoutW(
            HWND_BROADCAST,
            WM_SETTINGCHANGE,
            WPARAM(0),
            LPARAM(text.as_ptr() as isize),
            SMTO_ABORTIFHUNG,
            5000,
            None,
        );
    }
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

fn print_help() {
    println!(
        "\
tking-setup — installs tking for the current user

Usage:
  tking-setup                  install to %LOCALAPPDATA%\\Programs\\tking
  tking-setup /S               install without output
  tking-setup --dir=PATH       install to PATH
  tking-setup --no-shortcut    skip the Start Menu shortcut
  tking-setup --wait-pid=N    wait for process N to exit before copying
  tking-setup --launch         start tking after installing
  tking-setup --uninstall      remove the installation
  tking-setup --help           print this help

Installation adds its directory to the user PATH (new shells pick it up);
uninstall removes that entry again. No administrator rights are needed: files,
the shortcut, the uninstall entry and the PATH entry all live in the current
user's profile."
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(args: &[&str]) -> Result<Option<Options>, String> {
        Options::parse(args.iter().map(|arg| arg.to_string()))
    }

    #[test]
    fn parses_the_update_flags() {
        let options = parse(&["/S", "--wait-pid=4321", "--launch"])
            .unwrap()
            .expect("options");
        assert!(options.silent);
        assert!(options.launch);
        assert_eq!(options.wait_pid, Some(4321));
        let options = parse(&["--wait-pid", "99"]).unwrap().expect("options");
        assert_eq!(options.wait_pid, Some(99));
        assert!(!options.launch);
    }

    #[test]
    fn rejects_bad_wait_pids() {
        assert!(parse(&["--wait-pid=abc"]).is_err());
        assert!(parse(&["--wait-pid"]).is_err());
        assert!(parse(&["--unknown"]).is_err());
        assert!(parse(&["--help"]).unwrap().is_none());
    }
}
