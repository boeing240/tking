//! Ghostty-compatible configuration: font, padding, scrollback and key
//! bindings.

use std::fmt;

use tking_vt_sys::{
    GHOSTTY_MODS_ALT, GHOSTTY_MODS_CTRL, GHOSTTY_MODS_SHIFT, GHOSTTY_MODS_SUPER, GhosttyKey,
    GhosttyMods,
};

use crate::session::DEFAULT_SCROLLBACK_LINES;

/// A configuration line that could not be understood.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfigError {
    pub line: usize,
    pub message: String,
}

impl fmt::Display for ConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "line {}: {}", self.line, self.message)
    }
}

/// What a key binding does.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Action {
    Paste,
    Copy,
    ScrollPageUp,
    ScrollPageDown,
    ScrollLines(isize),
    ScrollTop,
    ScrollBottom,
    IncreaseFontSize(f32),
    DecreaseFontSize(f32),
    ResetFontSize,
    Quit,
}

/// One key binding.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Binding {
    pub mods: GhosttyMods,
    pub key: GhosttyKey,
    pub action: Action,
}

/// Settings read from the config file.
#[derive(Debug, Clone, PartialEq)]
pub struct Config {
    pub font_size: f32,
    pub padding: u32,
    pub scrollback_lines: usize,
    pub update_check: bool,
    pub update_url: String,
    pub bindings: Vec<Binding>,
}

/// The GitHub release endpoint the update check queries by default.
pub const DEFAULT_UPDATE_URL: &str = "https://api.github.com/repos/boeing240/tking/releases/latest";

impl Default for Config {
    fn default() -> Config {
        Config {
            font_size: 14.0,
            padding: 0,
            scrollback_lines: DEFAULT_SCROLLBACK_LINES,
            update_check: true,
            update_url: DEFAULT_UPDATE_URL.to_owned(),
            bindings: default_bindings(),
        }
    }
}

impl Config {
    /// Parse config text, collecting one error per unusable line.
    pub fn parse(text: &str) -> (Config, Vec<ConfigError>) {
        let mut config = Config::default();
        let mut errors = Vec::new();
        for (index, raw) in text.lines().enumerate() {
            let line = index + 1;
            let raw = raw.trim();
            if raw.is_empty() || raw.starts_with('#') {
                continue;
            }
            let Some((name, value)) = raw.split_once('=') else {
                errors.push(ConfigError {
                    line,
                    message: "expected key = value".to_owned(),
                });
                continue;
            };
            let name = name.trim();
            let value = value.trim();
            let result = match name {
                "font-size" => parse_font_size(value).map(|size| config.font_size = size),
                "window-padding-x" | "window-padding-y" => {
                    parse_padding(value).map(|padding| config.padding = padding)
                }
                "scrollback-lines" => {
                    parse_count(value).map(|lines| config.scrollback_lines = lines)
                }
                "update-check" => parse_bool(value).map(|check| config.update_check = check),
                "update-url" => parse_url(value).map(|url| config.update_url = url),
                "keybind" => apply_keybind(&mut config, value),
                _ => Err(format!("unknown setting `{name}`")),
            };
            if let Err(message) = result {
                errors.push(ConfigError { line, message });
            }
        }
        (config, errors)
    }

    /// The action bound to a key press, if any.
    pub fn action_for(&self, key: GhosttyKey, mods: GhosttyMods) -> Option<Action> {
        let mods =
            mods & (GHOSTTY_MODS_SHIFT | GHOSTTY_MODS_CTRL | GHOSTTY_MODS_ALT | GHOSTTY_MODS_SUPER);
        self.bindings
            .iter()
            .find(|binding| binding.key == key && binding.mods == mods)
            .map(|binding| binding.action)
    }
}

fn parse_font_size(value: &str) -> Result<f32, String> {
    let size: f32 = value
        .parse()
        .map_err(|_| format!("`{value}` is not a font size"))?;
    if size.is_finite() && size > 0.0 {
        Ok(size)
    } else {
        Err(format!("`{value}` is not a positive font size"))
    }
}

fn parse_padding(value: &str) -> Result<u32, String> {
    value
        .parse()
        .map_err(|_| format!("`{value}` is not a pixel count"))
}

fn parse_count(value: &str) -> Result<usize, String> {
    value
        .parse()
        .map_err(|_| format!("`{value}` is not a number"))
}

fn parse_bool(value: &str) -> Result<bool, String> {
    match value {
        "true" => Ok(true),
        "false" => Ok(false),
        _ => Err(format!("`{value}` is not `true` or `false`")),
    }
}

fn parse_url(value: &str) -> Result<String, String> {
    if value.starts_with("https://") || value.starts_with("http://") {
        Ok(value.to_owned())
    } else {
        Err(format!("`{value}` is not an http or https URL"))
    }
}

fn apply_keybind(config: &mut Config, value: &str) -> Result<(), String> {
    if value == "clear" {
        config.bindings.clear();
        return Ok(());
    }
    let (trigger, action) = value
        .split_once('=')
        .ok_or_else(|| format!("`{value}` is not trigger=action"))?;
    let (mods, key) = parse_trigger(trigger.trim())?;
    let action = parse_action(action.trim())?;
    config
        .bindings
        .retain(|binding| binding.key != key || binding.mods != mods);
    config.bindings.push(Binding { mods, key, action });
    Ok(())
}

fn parse_trigger(trigger: &str) -> Result<(GhosttyMods, GhosttyKey), String> {
    let mut parts: Vec<&str> = trigger.split('+').map(str::trim).collect();
    let Some(key) = parts.pop() else {
        return Err(format!("`{trigger}` has no key"));
    };
    let mut mods = 0;
    for part in parts {
        mods |= match part {
            "ctrl" | "control" => GHOSTTY_MODS_CTRL,
            "shift" => GHOSTTY_MODS_SHIFT,
            "alt" | "opt" | "option" => GHOSTTY_MODS_ALT,
            "super" | "cmd" | "command" => GHOSTTY_MODS_SUPER,
            other => return Err(format!("unknown modifier `{other}`")),
        };
    }
    let key = parse_key(key).ok_or_else(|| format!("unknown key `{key}`"))?;
    Ok((mods, key))
}

fn parse_action(action: &str) -> Result<Action, String> {
    let (name, argument) = match action.split_once(':') {
        Some((name, argument)) => (name, Some(argument)),
        None => (action, None),
    };
    match (name, argument) {
        ("paste_from_clipboard", None) => Ok(Action::Paste),
        ("copy_to_clipboard", None) => Ok(Action::Copy),
        ("scroll_page_up", None) => Ok(Action::ScrollPageUp),
        ("scroll_page_down", None) => Ok(Action::ScrollPageDown),
        ("scroll_to_top", None) => Ok(Action::ScrollTop),
        ("scroll_to_bottom", None) => Ok(Action::ScrollBottom),
        ("scroll_lines", Some(lines)) => lines
            .parse()
            .map(Action::ScrollLines)
            .map_err(|_| format!("`{lines}` is not a line count")),
        ("increase_font_size", argument) => Ok(Action::IncreaseFontSize(parse_step(argument)?)),
        ("decrease_font_size", argument) => Ok(Action::DecreaseFontSize(parse_step(argument)?)),
        ("reset_font_size", None) => Ok(Action::ResetFontSize),
        ("quit", None) => Ok(Action::Quit),
        (other, _) => Err(format!("unknown action `{other}`")),
    }
}

fn parse_step(argument: Option<&str>) -> Result<f32, String> {
    match argument {
        Some(step) => step
            .parse()
            .map_err(|_| format!("`{step}` is not a font size step")),
        None => Ok(1.0),
    }
}

fn parse_key(name: &str) -> Option<GhosttyKey> {
    let key = match name {
        "a" => GhosttyKey::A,
        "b" => GhosttyKey::B,
        "c" => GhosttyKey::C,
        "d" => GhosttyKey::D,
        "e" => GhosttyKey::E,
        "f" => GhosttyKey::F,
        "g" => GhosttyKey::G,
        "h" => GhosttyKey::H,
        "i" => GhosttyKey::I,
        "j" => GhosttyKey::J,
        "k" => GhosttyKey::K,
        "l" => GhosttyKey::L,
        "m" => GhosttyKey::M,
        "n" => GhosttyKey::N,
        "o" => GhosttyKey::O,
        "p" => GhosttyKey::P,
        "q" => GhosttyKey::Q,
        "r" => GhosttyKey::R,
        "s" => GhosttyKey::S,
        "t" => GhosttyKey::T,
        "u" => GhosttyKey::U,
        "v" => GhosttyKey::V,
        "w" => GhosttyKey::W,
        "x" => GhosttyKey::X,
        "y" => GhosttyKey::Y,
        "z" => GhosttyKey::Z,
        "0" => GhosttyKey::Digit0,
        "1" => GhosttyKey::Digit1,
        "2" => GhosttyKey::Digit2,
        "3" => GhosttyKey::Digit3,
        "4" => GhosttyKey::Digit4,
        "5" => GhosttyKey::Digit5,
        "6" => GhosttyKey::Digit6,
        "7" => GhosttyKey::Digit7,
        "8" => GhosttyKey::Digit8,
        "9" => GhosttyKey::Digit9,
        "backquote" => GhosttyKey::Backquote,
        "backslash" => GhosttyKey::Backslash,
        "bracket_left" => GhosttyKey::BracketLeft,
        "bracket_right" => GhosttyKey::BracketRight,
        "comma" => GhosttyKey::Comma,
        "equal" => GhosttyKey::Equal,
        "minus" => GhosttyKey::Minus,
        "period" => GhosttyKey::Period,
        "quote" => GhosttyKey::Quote,
        "semicolon" => GhosttyKey::Semicolon,
        "slash" => GhosttyKey::Slash,
        "enter" | "return" => GhosttyKey::Enter,
        "tab" => GhosttyKey::Tab,
        "space" => GhosttyKey::Space,
        "backspace" => GhosttyKey::Backspace,
        "delete" | "del" => GhosttyKey::Delete,
        "insert" | "ins" => GhosttyKey::Insert,
        "home" => GhosttyKey::Home,
        "end" => GhosttyKey::End,
        "page_up" | "pageup" => GhosttyKey::PageUp,
        "page_down" | "pagedown" => GhosttyKey::PageDown,
        "arrow_up" | "up" => GhosttyKey::ArrowUp,
        "arrow_down" | "down" => GhosttyKey::ArrowDown,
        "arrow_left" | "left" => GhosttyKey::ArrowLeft,
        "arrow_right" | "right" => GhosttyKey::ArrowRight,
        "escape" | "esc" => GhosttyKey::Escape,
        "f1" => GhosttyKey::F1,
        "f2" => GhosttyKey::F2,
        "f3" => GhosttyKey::F3,
        "f4" => GhosttyKey::F4,
        "f5" => GhosttyKey::F5,
        "f6" => GhosttyKey::F6,
        "f7" => GhosttyKey::F7,
        "f8" => GhosttyKey::F8,
        "f9" => GhosttyKey::F9,
        "f10" => GhosttyKey::F10,
        "f11" => GhosttyKey::F11,
        "f12" => GhosttyKey::F12,
        _ => return None,
    };
    Some(key)
}

/// The bindings tking ships with; they mirror Ghostty's terminal defaults for
/// the actions tking implements.
pub fn default_bindings() -> Vec<Binding> {
    use GhosttyKey::*;
    vec![
        Binding {
            mods: GHOSTTY_MODS_CTRL | GHOSTTY_MODS_SHIFT,
            key: C,
            action: Action::Copy,
        },
        Binding {
            mods: GHOSTTY_MODS_CTRL,
            key: Insert,
            action: Action::Copy,
        },
        Binding {
            mods: GHOSTTY_MODS_CTRL | GHOSTTY_MODS_SHIFT,
            key: V,
            action: Action::Paste,
        },
        Binding {
            mods: GHOSTTY_MODS_SHIFT,
            key: Insert,
            action: Action::Paste,
        },
        Binding {
            mods: GHOSTTY_MODS_SHIFT,
            key: PageUp,
            action: Action::ScrollPageUp,
        },
        Binding {
            mods: GHOSTTY_MODS_SHIFT,
            key: PageDown,
            action: Action::ScrollPageDown,
        },
        Binding {
            mods: GHOSTTY_MODS_CTRL | GHOSTTY_MODS_SHIFT,
            key: Home,
            action: Action::ScrollTop,
        },
        Binding {
            mods: GHOSTTY_MODS_CTRL | GHOSTTY_MODS_SHIFT,
            key: End,
            action: Action::ScrollBottom,
        },
        Binding {
            mods: GHOSTTY_MODS_CTRL | GHOSTTY_MODS_SHIFT,
            key: Q,
            action: Action::Quit,
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn update_check_defaults_and_overrides() {
        let config = Config::default();
        assert!(config.update_check);
        assert_eq!(config.update_url, DEFAULT_UPDATE_URL);

        let (config, errors) =
            Config::parse("update-check = false\nupdate-url = https://example.com/latest\n");
        assert!(errors.is_empty(), "{errors:?}");
        assert!(!config.update_check);
        assert_eq!(config.update_url, "https://example.com/latest");
    }

    #[test]
    fn bad_update_settings_are_reported() {
        let (config, errors) = Config::parse("update-check = sometimes\nupdate-url = ftp://x\n");
        assert!(config.update_check);
        assert_eq!(config.update_url, DEFAULT_UPDATE_URL);
        assert_eq!(errors.len(), 2, "{errors:?}");
    }

    #[test]
    fn defaults_cover_paste_and_copy() {
        let config = Config::default();
        assert_eq!(
            config.action_for(GhosttyKey::V, GHOSTTY_MODS_CTRL | GHOSTTY_MODS_SHIFT),
            Some(Action::Paste)
        );
        assert_eq!(
            config.action_for(GhosttyKey::Insert, GHOSTTY_MODS_CTRL),
            Some(Action::Copy)
        );
    }

    #[test]
    fn parsing_overrides_settings_and_bindings() {
        let text = "\
# a comment
font-size = 16
window-padding-x = 4
scrollback-lines = 5000
keybind = ctrl+shift+v=paste_from_clipboard
keybind = ctrl+shift+c=copy_to_clipboard
keybind = shift+page_up=scroll_lines:-10
";
        let (config, errors) = Config::parse(text);
        assert!(errors.is_empty(), "{errors:?}");
        assert_eq!(config.font_size, 16.0);
        assert_eq!(config.padding, 4);
        assert_eq!(config.scrollback_lines, 5000);
        assert_eq!(
            config.action_for(GhosttyKey::PageUp, GHOSTTY_MODS_SHIFT),
            Some(Action::ScrollLines(-10))
        );
    }

    #[test]
    fn a_binding_replaces_the_previous_one_for_the_same_chord() {
        let (config, errors) = Config::parse("keybind = ctrl+shift+v=copy_to_clipboard");
        assert!(errors.is_empty(), "{errors:?}");
        assert_eq!(
            config.action_for(GhosttyKey::V, GHOSTTY_MODS_CTRL | GHOSTTY_MODS_SHIFT),
            Some(Action::Copy)
        );
    }

    #[test]
    fn bad_lines_are_reported_and_skipped() {
        let text = "font-size = big\nwhat = 1\nkeybind = ctrl+nope=paste_from_clipboard\n";
        let (config, errors) = Config::parse(text);
        assert_eq!(config.font_size, 14.0);
        assert_eq!(errors.len(), 3, "{errors:?}");
        assert_eq!(errors[0].line, 1);
    }
}
