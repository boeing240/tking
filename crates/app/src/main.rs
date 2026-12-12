use std::process::ExitCode;

use tking_core::Version;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if let Some(code) = handle_args(&args) {
        return code;
    }
    if let Err(err) = tking_app::run() {
        eprintln!("tking: {err}");
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}

/// Handle the flags that do not open a window. `None` starts the terminal.
fn handle_args(args: &[String]) -> Option<ExitCode> {
    let arg = args.first()?;
    match arg.as_str() {
        "--version" | "-V" => {
            println!("tking {}", Version::current());
            Some(ExitCode::SUCCESS)
        }
        "--help" | "-h" => {
            print_help();
            Some(ExitCode::SUCCESS)
        }
        "--check-update" => Some(check_update()),
        other => {
            eprintln!("tking: unknown argument `{other}` (try --help)");
            Some(ExitCode::from(2))
        }
    }
}

fn check_update() -> ExitCode {
    let config = tking_app::load_config();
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

fn print_help() {
    println!(
        "\
tking — terminal emulator

Usage:
  tking                 open the terminal
  tking --check-update  ask the update endpoint for a newer release
  tking --version       print the version
  tking --help          print this help

Config: %APPDATA%\\tking\\config"
    );
}
