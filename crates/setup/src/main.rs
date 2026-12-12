use std::env;
use std::fs;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{ERROR_SUCCESS, HWND};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, IPersistFile,
};
use windows::Win32::System::Console::{GetConsoleProcessList, GetConsoleWindow};
use windows::Win32::System::Registry::{
    HKEY, KEY_WRITE, REG_OPTION_NON_VOLATILE, REG_SZ, RegCloseKey, RegCreateKeyExW, RegDeleteTreeW,
    RegSetValueExW,
};
use windows::Win32::UI::Shell::{IShellLinkW, ShellLink};
use windows::Win32::UI::WindowsAndMessaging::{
    IDYES, MB_ICONERROR, MB_ICONQUESTION, MB_SETFOREGROUND, MB_YESNO, MESSAGEBOX_RESULT,
    MESSAGEBOX_STYLE, MessageBoxW, SW_HIDE, ShowWindow,
};
use windows::core::{HSTRING, Interface, PCWSTR};

mod payload {
    include!(concat!(env!("OUT_DIR"), "/payload.rs"));
}

const VERSION: &str = env!("CARGO_PKG_VERSION");
const APP: &str = "tking";
const UNINSTALL_KEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\tking";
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
                message_box(&err, MB_ICONERROR);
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
        install(&options).map(Some)
    }
}

struct Options {
    dir: Option<PathBuf>,
    silent: bool,
    uninstall: bool,
    shortcut: bool,
}

impl Options {
    fn parse(args: impl Iterator<Item = String>) -> Result<Option<Options>, String> {
        let mut options = Options {
            dir: None,
            silent: false,
            uninstall: false,
            shortcut: true,
        };
        let mut args = args.peekable();
        while let Some(arg) = args.next() {
            match arg.as_str() {
                "/S" | "--silent" => options.silent = true,
                "--uninstall" => options.uninstall = true,
                "--no-shortcut" => options.shortcut = false,
                "--help" | "-h" => return Ok(None),
                "--dir" => {
                    let value = args
                        .next()
                        .ok_or_else(|| "`--dir` needs a path".to_owned())?;
                    options.dir = Some(PathBuf::from(value));
                }
                other => {
                    if let Some(value) = other.strip_prefix("--dir=") {
                        options.dir = Some(PathBuf::from(value));
                    } else {
                        return Err(format!("unknown argument `{other}` (try --help)"));
                    }
                }
            }
        }
        Ok(Some(options))
    }
}

fn install(options: &Options) -> Result<PathBuf, String> {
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

    let exe = dir.join("tking.exe");
    let uninstaller = dir.join("uninstall.exe");
    fs::copy(
        env::current_exe().map_err(|err| err.to_string())?,
        &uninstaller,
    )
    .map_err(|err| format!("cannot write {}: {err}", uninstaller.display()))?;

    if options.shortcut {
        create_shortcut(&exe, &dir)?;
    }
    write_uninstall_entry(&dir, &exe, &uninstaller)?;

    if !options.silent {
        println!("tking {VERSION} installed to {}", dir.display());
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
    if message_box(&text, MB_YESNO | MB_ICONQUESTION) == IDYES {
        if let Err(err) = Command::new(dir.join("tking.exe")).spawn() {
            message_box(&format!("Cannot start tking: {err}"), MB_ICONERROR);
        }
    }
}

fn message_box(text: &str, flags: MESSAGEBOX_STYLE) -> MESSAGEBOX_RESULT {
    let text = HSTRING::from(text);
    let caption = HSTRING::from("tking setup");
    unsafe { MessageBoxW(HWND::default(), &text, &caption, flags | MB_SETFOREGROUND) }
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
  tking-setup --uninstall      remove the installation
  tking-setup --help           print this help

No administrator rights are needed: files, the shortcut and the uninstall
entry all live in the current user's profile."
    );
}
