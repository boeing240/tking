//! `tking`: the console CLI and window launcher.
//!
//! Release builds are a console-subsystem executable, so shells wait for
//! commands and `extension install` can read its `[y/N]` answer. Opening the
//! window hands off to `tking-gui.exe` detached, so no console is attached to
//! it.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};

use tking_app::cli::{Cli, CliAction, ExtensionCommand};
use tking_app::extensions::{self, Installed, Status};
use tking_core::{Entry, Version};

const GUI_EXE: &str = "tking-gui.exe";
const DETACHED_PROCESS: u32 = 0x0000_0008;

fn main() -> ExitCode {
    hide_owned_console();
    let args: Vec<String> = std::env::args().skip(1).collect();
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
        CliAction::Extension => extension_command(&cli),
        CliAction::Run => launch_gui(&args),
    }
}

/// Start `tking-gui.exe` next to this executable, detached from the shell's
/// console, and return at once so the shell prompt comes back.
fn launch_gui(args: &[String]) -> ExitCode {
    let Ok(current) = std::env::current_exe() else {
        eprintln!("tking: cannot locate the executable");
        return ExitCode::FAILURE;
    };
    let Some(dir) = current.parent() else {
        eprintln!("tking: cannot locate the executable directory");
        return ExitCode::FAILURE;
    };
    let gui = dir.join(GUI_EXE);
    if let Err(err) = spawn_gui(&gui, args) {
        eprintln!("tking: cannot start {}: {err}", gui.display());
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}

fn spawn_gui(gui: &Path, args: &[String]) -> std::io::Result<()> {
    let mut command = Command::new(gui);
    command
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(DETACHED_PROCESS);
    }
    command.spawn().map(|_| ())
}

/// A console created for this process alone means a double-click; hide it so
/// only the terminal window shows. A console shared with a shell is left
/// alone so CLI output stays visible.
#[cfg(windows)]
fn hide_owned_console() {
    use windows::Win32::System::Console::{GetConsoleProcessList, GetConsoleWindow};
    use windows::Win32::UI::WindowsAndMessaging::{SW_HIDE, ShowWindow};

    let mut pids = [0u32; 2];
    // SAFETY: `pids` is a valid out slice for the call.
    if unsafe { GetConsoleProcessList(&mut pids) } != 1 {
        return;
    }
    // SAFETY: the returned window handle belongs to this process's console.
    unsafe {
        let console = GetConsoleWindow();
        if !console.is_invalid() {
            let _ = ShowWindow(console, SW_HIDE);
        }
    }
}

#[cfg(not(windows))]
fn hide_owned_console() {}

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

fn extension_command(cli: &Cli) -> ExitCode {
    match run_extension_command(cli) {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => fail(message),
    }
}

fn run_extension_command(cli: &Cli) -> Result<(), String> {
    let Some(command) = cli.extension.as_ref() else {
        return Err("`extension` needs a command".to_owned());
    };
    let config = tking_app::load_config_at(cli.config_file.as_deref(), &cli.overrides).config;
    let root = extensions::extensions_dir().unwrap_or_else(|| PathBuf::from("extensions"));
    let temp = extensions::temp_dir().unwrap_or_else(std::env::temp_dir);
    match command {
        ExtensionCommand::List { installed } => {
            let local = extensions::scan(&root);
            if *installed {
                if local.is_empty() {
                    println!("no extensions installed");
                } else {
                    for item in &local {
                        let manifest = &item.manifest;
                        println!(
                            "{} (id: {}) {} — {}",
                            manifest.name, manifest.id, manifest.version, manifest.summary
                        );
                    }
                }
                Ok(())
            } else {
                let catalog = extensions::fetch_catalog(&config.extension_catalog)?;
                if catalog.extensions.is_empty() {
                    println!("the catalog is empty");
                } else {
                    let tking = Version::current();
                    for entry in &catalog.extensions {
                        print_entry(entry, &local, tking);
                    }
                }
                Ok(())
            }
        }
        ExtensionCommand::Search(text) => {
            let installed = extensions::scan(&root);
            let catalog = extensions::fetch_catalog(&config.extension_catalog)?;
            let matches = catalog.search(text);
            if matches.is_empty() {
                println!("no extensions match `{text}`");
            } else {
                let tking = Version::current();
                for entry in matches {
                    print_entry(entry, &installed, tking);
                }
            }
            Ok(())
        }
        ExtensionCommand::Install { id, yes } => {
            let catalog = extensions::fetch_catalog(&config.extension_catalog)?;
            let entry = catalog
                .entry(id)
                .ok_or_else(|| format!("extension `{id}` is not in the catalog"))?;
            let installed = extensions::scan(&root);
            match extensions::status(entry, &installed, Version::current()) {
                Status::Incompatible => Err(format!(
                    "{} {} needs tking {} (API {})",
                    entry.name, entry.version, entry.min_tking, entry.api
                )),
                Status::Installed(version) if version >= entry.version => {
                    println!("{} {version} is already installed", entry.id);
                    Ok(())
                }
                _ => {
                    if !confirm_extension(entry, "Install", *yes) {
                        println!("cancelled");
                        return Ok(());
                    }
                    let manifest = install_entry(entry, &root, &temp)?;
                    println!("installed {} {}", manifest.id, manifest.version);
                    Ok(())
                }
            }
        }
        ExtensionCommand::Remove(id) => {
            extensions::remove(id, &root)?;
            println!("removed {id}");
            Ok(())
        }
        ExtensionCommand::Update { id, yes } => {
            let catalog = extensions::fetch_catalog(&config.extension_catalog)?;
            let installed = extensions::scan(&root);
            let mut targets: Vec<&Entry> = Vec::new();
            match id {
                Some(id) => {
                    let entry = catalog
                        .entry(id)
                        .ok_or_else(|| format!("extension `{id}` is not in the catalog"))?;
                    if !installed.iter().any(|item| item.manifest.id == *id) {
                        return Err(format!("extension `{id}` is not installed"));
                    }
                    if matches!(
                        extensions::status(entry, &installed, Version::current()),
                        Status::UpdateAvailable(_, _)
                    ) {
                        targets.push(entry);
                    } else {
                        println!("{} {} is up to date", entry.id, entry.version);
                        return Ok(());
                    }
                }
                None => {
                    for item in &installed {
                        if let Some(entry) = catalog.entry(&item.manifest.id)
                            && matches!(
                                extensions::status(entry, &installed, Version::current()),
                                Status::UpdateAvailable(_, _)
                            )
                        {
                            targets.push(entry);
                        }
                    }
                    if targets.is_empty() {
                        println!("all installed extensions are up to date");
                        return Ok(());
                    }
                }
            }
            for entry in targets {
                if !confirm_extension(entry, "Update to", *yes) {
                    println!("cancelled");
                    return Ok(());
                }
                let manifest = install_entry(entry, &root, &temp)?;
                println!("updated {} to {}", manifest.id, manifest.version);
            }
            Ok(())
        }
    }
}

fn fail(message: String) -> ExitCode {
    eprintln!("tking: {message}");
    ExitCode::FAILURE
}

fn print_entry(entry: &Entry, installed: &[Installed], tking: Version) {
    let status = match extensions::status(entry, installed, tking) {
        Status::NotInstalled => "not installed".to_owned(),
        Status::Installed(version) => format!("installed {version}"),
        Status::UpdateAvailable(old, new) => format!("installed {old}, update {new}"),
        Status::Incompatible => format!(
            "incompatible (needs tking {}, API {})",
            entry.min_tking, entry.api
        ),
    };
    println!(
        "{} (id: {}) {} — {} [{}]",
        entry.name, entry.id, entry.version, entry.summary, status
    );
}

fn confirm_extension(entry: &Entry, verb: &str, yes: bool) -> bool {
    if yes {
        return true;
    }
    println!(
        "{} {} {} (`{}`)?",
        verb, entry.name, entry.version, entry.id
    );
    if entry.permissions.is_empty() {
        println!("  It requests no permissions.");
    } else {
        println!("  Permissions:");
        for permission in &entry.permissions {
            println!("    {} — {}", permission, permission.description());
        }
    }
    print!("Proceed? [y/N] ");
    let _ = std::io::stdout().flush();
    let mut line = String::new();
    if std::io::stdin().read_line(&mut line).is_err() {
        return false;
    }
    matches!(line.trim().to_ascii_lowercase().as_str(), "y" | "yes")
}

fn install_entry(
    entry: &Entry,
    root: &std::path::Path,
    temp: &std::path::Path,
) -> Result<tking_core::Manifest, String> {
    let zip = extensions::download_zip(entry, temp)?;
    let result = extensions::install_zip(&zip, entry, root, temp);
    let _ = std::fs::remove_file(&zip);
    result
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

fn print_help() {
    println!(
        "\
tking — terminal emulator

Usage:
  tking [--config-file=PATH] [--KEY=VALUE ...]
  tking --new-tab
  tking --check-update
  tking --show-config
  tking --list-themes
  tking extension list [--installed]
  tking extension search <text>
  tking extension install <id> [--yes]
  tking extension remove <id>
  tking extension update [<id>] [--yes]
  tking --version
  tking --help

Every config key is a flag: `tking --font-size=18 --theme=nord`.

  --config-file=PATH  read PATH instead of %APPDATA%\\tking\\config
  --new-tab           open a tab in the running window
  --check-update      ask the update endpoint for a newer release
  --show-config       print the effective configuration
  --list-themes       print the theme names a config may use
  --version           print the version
  --help              print this help

Extensions are installed into %APPDATA%\\tking\\extensions and listed in
the catalog at `extension-catalog` (default: the tking repository).

Config: %APPDATA%\\tking\\config"
    );
}
