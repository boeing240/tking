//! Command-line parsing.
//!
//! Every config key is a flag: `--name=value` goes through [`Config::set`], so
//! a new key needs no CLI code.

use std::path::PathBuf;

use tking_core::Config;

/// What the process should do after parsing the arguments.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum CliAction {
    /// Open the terminal window.
    #[default]
    Run,
    Version,
    Help,
    CheckUpdate,
    ShowConfig,
    ListThemes,
}

/// The parsed command line.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Cli {
    /// `--config-file=PATH`: read this file instead of the default one.
    pub config_file: Option<PathBuf>,
    /// `--name=value` settings in argv order; they win over the file.
    pub overrides: Vec<(String, String)>,
    /// `--new-tab`: open a tab in the running window instead of focusing it.
    pub new_tab: bool,
    pub action: CliAction,
}

impl Cli {
    /// Parse arguments (without the program name).
    pub fn parse(args: &[String]) -> Result<Cli, String> {
        let mut cli = Cli::default();
        for arg in args {
            if let Some(action) = action_flag(arg) {
                if cli.action != CliAction::Run && cli.action != action {
                    return Err(format!("`{arg}` cannot be combined with another action"));
                }
                cli.action = action;
                continue;
            }
            if arg == "--new-tab" {
                cli.new_tab = true;
                continue;
            }
            if let Some(path) = arg.strip_prefix("--config-file=") {
                let path = path.trim();
                if path.is_empty() {
                    return Err("`--config-file` needs a path".to_owned());
                }
                cli.config_file = Some(PathBuf::from(path));
                continue;
            }
            let Some(flag) = arg.strip_prefix("--") else {
                return Err(format!("unknown argument `{arg}` (try --help)"));
            };
            let Some((name, value)) = flag.split_once('=') else {
                return Err(format!("unknown argument `{arg}` (try --help)"));
            };
            let name = name.trim();
            let value = value.trim();
            // A scratch config validates the name and the value through the
            // same parser the file uses.
            Config::default()
                .set(name, value)
                .map_err(|message| format!("--{name}: {message}"))?;
            cli.overrides.push((name.to_owned(), value.to_owned()));
        }
        if cli.new_tab && cli.action != CliAction::Run {
            return Err("`--new-tab` only applies when opening a window".to_owned());
        }
        Ok(cli)
    }
}

fn action_flag(arg: &str) -> Option<CliAction> {
    Some(match arg {
        "--version" | "-V" => CliAction::Version,
        "--help" | "-h" => CliAction::Help,
        "--check-update" => CliAction::CheckUpdate,
        "--show-config" => CliAction::ShowConfig,
        "--list-themes" => CliAction::ListThemes,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(args: &[&str]) -> Result<Cli, String> {
        Cli::parse(&args.iter().map(|arg| (*arg).to_owned()).collect::<Vec<_>>())
    }

    #[test]
    fn every_config_key_is_a_flag() {
        let cli = parse(&[
            "--font-size=18",
            "--theme=nord",
            "--keybind=ctrl+shift+t=new_tab",
        ])
        .expect("flags parse");
        assert_eq!(cli.action, CliAction::Run);
        assert_eq!(
            cli.overrides,
            [
                ("font-size".to_owned(), "18".to_owned()),
                ("theme".to_owned(), "nord".to_owned()),
                ("keybind".to_owned(), "ctrl+shift+t=new_tab".to_owned()),
            ]
        );
    }

    #[test]
    fn an_unknown_flag_is_refused() {
        let message = parse(&["--nope=1"]).expect_err("unknown setting");
        assert!(message.contains("unknown setting"), "{message}");
    }

    #[test]
    fn a_bad_value_names_the_flag() {
        let message = parse(&["--font-size=big"]).expect_err("bad value");
        assert!(message.starts_with("--font-size:"), "{message}");
    }

    #[test]
    fn a_bare_word_is_refused() {
        assert!(parse(&["start"]).is_err());
    }

    #[test]
    fn config_file_is_a_path_flag() {
        let cli = parse(&["--config-file=C:\\work\\config"]).expect("path");
        assert_eq!(
            cli.config_file.as_deref(),
            Some(std::path::Path::new("C:\\work\\config"))
        );
        assert!(parse(&["--config-file="]).is_err());
    }

    #[test]
    fn actions_are_flags() {
        assert_eq!(parse(&["--version"]).unwrap().action, CliAction::Version);
        assert_eq!(parse(&["-V"]).unwrap().action, CliAction::Version);
        assert_eq!(parse(&["--help"]).unwrap().action, CliAction::Help);
        assert_eq!(
            parse(&["--check-update"]).unwrap().action,
            CliAction::CheckUpdate
        );
        assert_eq!(
            parse(&["--show-config"]).unwrap().action,
            CliAction::ShowConfig
        );
        assert_eq!(
            parse(&["--list-themes"]).unwrap().action,
            CliAction::ListThemes
        );
    }

    #[test]
    fn two_actions_cannot_be_combined() {
        assert!(parse(&["--version", "--show-config"]).is_err());
        assert!(parse(&["--version", "--new-tab"]).is_err());
    }

    #[test]
    fn new_tab_is_a_flag() {
        let cli = parse(&["--new-tab"]).expect("flag");
        assert!(cli.new_tab);
        assert_eq!(cli.action, CliAction::Run);
        assert!(!parse(&[]).expect("empty").new_tab);
    }

    #[test]
    fn overrides_keep_their_order() {
        let cli = parse(&["--theme=nord", "--background=#000000"]).expect("flags");
        assert_eq!(
            cli.overrides,
            [
                ("theme".to_owned(), "nord".to_owned()),
                ("background".to_owned(), "#000000".to_owned()),
            ]
        );
    }
}
