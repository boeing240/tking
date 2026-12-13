#![cfg_attr(all(not(debug_assertions), windows), windows_subsystem = "windows")]

use std::process::ExitCode;

use tking_app::cli::{Cli, CliAction};
use tking_core::Version;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let console = !args.is_empty() && attach_console();
    let cli = match Cli::parse(&args) {
        Ok(cli) => cli,
        Err(message) => {
            eprintln!("tking: {message}");
            return ExitCode::from(2);
        }
    };
    match cli.action {
        CliAction::Version => {
            println!("tking {}", Version::current());
            ExitCode::SUCCESS
        }
        CliAction::Help => {
            print_help();
            ExitCode::SUCCESS
        }
        CliAction::CheckUpdate => check_update(&cli),
        CliAction::ShowConfig => show_config(&cli),
        CliAction::ListThemes => list_themes(),
        CliAction::Run => open(cli, console),
    }
}

fn open(cli: Cli, console: bool) -> ExitCode {
    if let Err(err) = tking_app::run(cli) {
        eprintln!("tking: {err}");
        if !console {
            message_box(&format!("tking could not start:\n{err}"));
        }
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}

fn show_config(cli: &Cli) -> ExitCode {
    let load = tking_app::load_config_at(cli.config_file.as_deref(), &cli.overrides);
    print!("{}", load.config.to_text());
    ExitCode::SUCCESS
}

fn list_themes() -> ExitCode {
    for name in tking_core::theme_names() {
        println!("{name}");
    }
    for name in tking_core::user_theme_names() {
        println!("{name} (user)");
    }
    ExitCode::SUCCESS
}

fn check_update(cli: &Cli) -> ExitCode {
    let config = tking_app::load_config_at(cli.config_file.as_deref(), &cli.overrides).config;
    if !config.update_check {
        println!("tking: update check is disabled in the config");
        return ExitCode::SUCCESS;
    }
    match tking_app::update::check(&config.update_url) {
        Ok(Some(update)) => {
            println!("tking {} — {} is available", update.current, update.latest);
            ExitCode::SUCCESS
        }
        Ok(None) => {
            println!(
                "tking {}: no newer release at {}",
                Version::current(),
                config.update_url
            );
            ExitCode::SUCCESS
        }
        Err(err) => {
            eprintln!("tking: update check failed: {err}");
            ExitCode::FAILURE
        }
    }
}

/// A window-subsystem process starts without std handles when launched from a
/// console, so the CLI flags attach to the parent console (or fall back to
/// NUL, keeping `println!` from failing) before printing anything.
#[cfg(windows)]
fn attach_console() -> bool {
    use windows::Win32::Foundation::HANDLE;
    use windows::Win32::Storage::FileSystem::{
        CreateFileW, FILE_FLAGS_AND_ATTRIBUTES, FILE_GENERIC_READ, FILE_GENERIC_WRITE,
        FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
    };
    use windows::Win32::System::Console::{
        ATTACH_PARENT_PROCESS, AttachConsole, GetStdHandle, STD_ERROR_HANDLE, STD_OUTPUT_HANDLE,
        SetStdHandle,
    };
    use windows::core::w;

    let current = unsafe { GetStdHandle(STD_OUTPUT_HANDLE) }.ok();
    if let Some(handle) = current {
        if !handle.is_invalid() && !handle.0.is_null() {
            return true;
        }
    }
    let attached = unsafe { AttachConsole(ATTACH_PARENT_PROCESS) }.is_ok();
    let target = if attached { w!("CONOUT$") } else { w!("NUL") };
    let opened = unsafe {
        CreateFileW(
            target,
            (FILE_GENERIC_READ | FILE_GENERIC_WRITE).0,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            None,
            OPEN_EXISTING,
            FILE_FLAGS_AND_ATTRIBUTES(0),
            None,
        )
    };
    if let Ok(handle) = opened {
        unsafe {
            let _ = SetStdHandle(STD_OUTPUT_HANDLE, handle);
            let _ = SetStdHandle(STD_ERROR_HANDLE, handle);
        }
    } else if !attached {
        // No console and no NUL: keep the process from panicking on `println!`.
        unsafe {
            let _ = SetStdHandle(STD_OUTPUT_HANDLE, HANDLE::default());
            let _ = SetStdHandle(STD_ERROR_HANDLE, HANDLE::default());
        }
    }
    attached && !opened.is_err()
}

#[cfg(not(windows))]
fn attach_console() -> bool {
    true
}

#[cfg(windows)]
fn message_box(text: &str) {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MessageBoxW};
    use windows::core::HSTRING;

    let text = HSTRING::from(text);
    let caption = HSTRING::from("tking");
    unsafe {
        MessageBoxW(HWND::default(), &text, &caption, MB_ICONERROR);
    }
}

#[cfg(not(windows))]
fn message_box(text: &str) {
    eprintln!("tking: {text}");
}

fn print_help() {
    println!(
        "\
tking — terminal emulator

Usage:
  tking [--config-file=PATH] [--KEY=VALUE ...]
  tking --check-update
  tking --show-config
  tking --list-themes
  tking --version
  tking --help

Every config key is a flag: `tking --font-size=18 --theme=nord`.

  --config-file=PATH  read PATH instead of %APPDATA%\\tking\\config
  --check-update      ask the update endpoint for a newer release
  --show-config       print the effective configuration
  --list-themes       print the theme names a config may use
  --version           print the version
  --help              print this help

Config: %APPDATA%\\tking\\config"
    );
}
