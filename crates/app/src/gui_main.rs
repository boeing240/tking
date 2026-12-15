//! `tking-gui`: the terminal window.
//!
//! Kept separate from the console-subsystem `tking.exe` launcher so shells
//! wait for CLI commands and the window never has a console next to it.

#![cfg_attr(all(not(debug_assertions), windows), windows_subsystem = "windows")]

use std::process::ExitCode;

use tking_app::cli::{Cli, CliAction};

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let cli = match Cli::parse(&args) {
        Ok(cli) => cli,
        Err(message) => {
            eprintln!("tking: {message}");
            return ExitCode::from(2);
        }
    };
    if cli.action != CliAction::Run {
        eprintln!("tking: `tking-gui` only opens the window; use `tking` for command-line actions");
        return ExitCode::from(2);
    }
    if let Err(err) = tking_app::run(cli) {
        eprintln!("tking: {err}");
        message_box(&format!("tking could not start:\n{err}"));
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}

#[cfg(windows)]
fn message_box(text: &str) {
    tking_app::dialog::error(text);
}

#[cfg(not(windows))]
fn message_box(text: &str) {
    eprintln!("tking: {text}");
}
