//! Ghostty-compatible configuration: font, padding, scrollback and key
//! bindings.

use std::time::Duration;

use std::fmt;

use tking_vt_sys::{
    CursorStyle, GHOSTTY_MODS_ALT, GHOSTTY_MODS_CTRL, GHOSTTY_MODS_SHIFT, GHOSTTY_MODS_SUPER,
    GhosttyKey, GhosttyMods, Rgb,
};

use crate::clipboard::{Access, ClipboardPolicy};
use crate::layout::{SplitAxis, SplitDirection};
use crate::pty::CommandSpec;
use crate::session::DEFAULT_SCROLLBACK_LINES;
use crate::theme::{self, Theme};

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
    NewTab,
    CloseSurface,
    NewSplit(SplitAxis),
    GotoSplit(SplitDirection),
    ResizeSplit(SplitDirection, u16),
    ToggleSplitZoom,
    GotoTab(usize),
    LastTab,
    NextTab,
    PreviousTab,
    Search,
    NavigateSearch(SearchDirection),
    EndSearch,
    JumpToPrompt(isize),
    Quit,
}

/// Which way a search moves.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SearchDirection {
    /// Toward older content.
    Next,
    /// Toward newer content.
    Previous,
}

/// When a finished command raises a notification.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NotifyPolicy {
    Never,
    /// Only while the window is not focused.
    Unfocused,
    Always,
}

impl NotifyPolicy {
    /// Whether a finished command should notify with the window focused or not.
    pub fn wants(self, focused: bool) -> bool {
        match self {
            NotifyPolicy::Never => false,
            NotifyPolicy::Unfocused => !focused,
            NotifyPolicy::Always => true,
        }
    }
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
    /// Families tried in order; the built-in list applies when empty.
    pub font_families: Vec<String>,
    /// Family for bold cells; `None` keeps `font_families`.
    pub font_family_bold: Option<String>,
    /// Family for italic cells; `None` keeps `font_families`.
    pub font_family_italic: Option<String>,
    /// Family for bold-italic cells; `None` keeps `font_families`.
    pub font_family_bold_italic: Option<String>,
    /// OpenType features applied on top of the built-in defaults.
    pub font_features: Vec<FontFeature>,
    /// The window title; the running program replaces it only when
    /// `title_from_shell` is set.
    pub title: String,
    /// Follow OSC 0/2 titles from the running program instead of `title`.
    pub title_from_shell: bool,
    /// Shell to launch; `None` means the platform default.
    pub command: Option<CommandSpec>,
    pub padding: u32,
    pub scrollback_lines: usize,
    pub update_check: bool,
    pub update_url: String,
    pub theme: Theme,
    pub cursor_style: CursorStyle,
    pub cursor_blink: bool,
    /// Ask before closing a surface whose child is still running.
    pub confirm_close_surface: bool,
    /// Whether programs may read the clipboard with OSC 52.
    pub clipboard_read: Access,
    /// Whether programs may write the clipboard with OSC 52.
    pub clipboard_write: Access,
    /// Whether Kitty graphics images are stored and drawn.
    pub kitty_graphics: bool,
    /// Load the PowerShell shell integration on start.
    pub shell_integration: bool,
    /// Show OSC 9/777 desktop notifications.
    pub desktop_notifications: bool,
    /// Mirror OSC 9;4 progress reports to the taskbar.
    pub progress_style: bool,
    /// Play the system sound on BEL.
    pub bell: bool,
    /// When a finished command notifies.
    pub notify_on_command_finish: NotifyPolicy,
    /// The shortest command worth a notification.
    pub notify_on_command_finish_after: Duration,
    pub bindings: Vec<Binding>,
}

/// The window title when the config sets none.
pub const DEFAULT_TITLE: &str = "tking";

/// The GitHub release endpoint the update check queries by default.
pub const DEFAULT_UPDATE_URL: &str = "https://api.github.com/repos/boeing240/tking/releases/latest";

impl Default for Config {
    fn default() -> Config {
        Config {
            font_size: 16.0,
            font_families: Vec::new(),
            font_family_bold: None,
            font_family_italic: None,
            font_family_bold_italic: None,
            font_features: Vec::new(),
            title: DEFAULT_TITLE.to_owned(),
            title_from_shell: false,
            command: None,
            padding: 8,
            scrollback_lines: DEFAULT_SCROLLBACK_LINES,
            update_check: true,
            update_url: DEFAULT_UPDATE_URL.to_owned(),
            theme: theme::builtin(theme::DEFAULT_THEME).expect("the default theme exists"),
            cursor_style: CursorStyle::Bar,
            cursor_blink: false,
            confirm_close_surface: true,
            clipboard_read: ClipboardPolicy::default().read,
            clipboard_write: ClipboardPolicy::default().write,
            kitty_graphics: true,
            shell_integration: true,
            desktop_notifications: true,
            progress_style: true,
            bell: true,
            notify_on_command_finish: NotifyPolicy::Unfocused,
            notify_on_command_finish_after: Duration::from_secs(5),
            bindings: default_bindings(),
        }
    }
}

impl Config {
    /// Parse config text, collecting one error per unusable line.
    pub fn parse(text: &str) -> (Config, Vec<ConfigError>) {
        let text = text.strip_prefix('\u{feff}').unwrap_or(text);
        let mut config = Config::default();
        let mut errors = Vec::new();
        let mut theme_name: Option<String> = None;
        let mut colors: Vec<ColorOverride> = Vec::new();
        let mut palette: Vec<(usize, Rgb)> = Vec::new();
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
            let result =
                match name {
                    "font-size" => parse_font_size(value).map(|size| config.font_size = size),
                    "font-family" => {
                        parse_font_families(value).map(|names| config.font_families.extend(names))
                    }
                    "font-family-bold" => {
                        parse_family(value).map(|name| config.font_family_bold = Some(name))
                    }
                    "font-family-italic" => {
                        parse_family(value).map(|name| config.font_family_italic = Some(name))
                    }
                    "font-family-bold-italic" => {
                        parse_family(value).map(|name| config.font_family_bold_italic = Some(name))
                    }
                    "font-feature" => parse_font_features(value)
                        .map(|features| config.font_features.extend(features)),
                    "title" => parse_title(value).map(|title| config.title = title),
                    "title-from-shell" => {
                        parse_bool(value).map(|follow| config.title_from_shell = follow)
                    }
                    "command" => parse_command(value).map(|spec| config.command = Some(spec)),
                    "window-padding-x" | "window-padding-y" => {
                        parse_padding(value).map(|padding| config.padding = padding)
                    }
                    "scrollback-lines" => {
                        parse_count(value).map(|lines| config.scrollback_lines = lines)
                    }
                    "update-check" => parse_bool(value).map(|check| config.update_check = check),
                    "update-url" => parse_url(value).map(|url| config.update_url = url),
                    "theme" => {
                        if theme::builtin(value).is_some() {
                            theme_name = Some(value.to_owned());
                            Ok(())
                        } else {
                            Err(format!(
                                "unknown theme `{value}`; one of {}",
                                theme::THEME_NAMES.join(", ")
                            ))
                        }
                    }
                    "background" => color(value).map(|c| colors.push(ColorOverride::Background(c))),
                    "foreground" => color(value).map(|c| colors.push(ColorOverride::Foreground(c))),
                    "cursor-color" => color(value).map(|c| colors.push(ColorOverride::Cursor(c))),
                    "selection-background" => {
                        color(value).map(|c| colors.push(ColorOverride::SelectionBackground(c)))
                    }
                    "selection-foreground" => {
                        color(value).map(|c| colors.push(ColorOverride::SelectionForeground(c)))
                    }
                    "palette" => parse_palette_entry(value).map(|entry| palette.push(entry)),
                    "cursor-style" => {
                        parse_cursor_style(value).map(|style| config.cursor_style = style)
                    }
                    "cursor-blink" => parse_bool(value).map(|blink| config.cursor_blink = blink),
                    "confirm-close-surface" => {
                        parse_bool(value).map(|confirm| config.confirm_close_surface = confirm)
                    }
                    "clipboard-read" => {
                        parse_access(value).map(|access| config.clipboard_read = access)
                    }
                    "clipboard-write" => {
                        parse_access(value).map(|access| config.clipboard_write = access)
                    }
                    "kitty-image-protocol" => {
                        parse_kitty_image_protocol(value).map(|on| config.kitty_graphics = on)
                    }
                    "shell-integration" => {
                        parse_bool(value).map(|enabled| config.shell_integration = enabled)
                    }
                    "desktop-notifications" => {
                        parse_bool(value).map(|enabled| config.desktop_notifications = enabled)
                    }
                    "progress-style" => {
                        parse_bool(value).map(|enabled| config.progress_style = enabled)
                    }
                    "bell" => parse_bell(value).map(|audible| config.bell = audible),
                    "notify-on-command-finish" => parse_notify_policy(value)
                        .map(|policy| config.notify_on_command_finish = policy),
                    "notify-on-command-finish-after" => parse_duration(value)
                        .map(|after| config.notify_on_command_finish_after = after),
                    "keybind" => apply_keybind(&mut config, value),
                    _ => Err(format!("unknown setting `{name}`")),
                };
            if let Err(message) = result {
                errors.push(ConfigError { line, message });
            }
        }
        if let Some(name) = theme_name {
            config.theme = theme::builtin(&name).expect("the name was validated");
        }
        for color in colors {
            match color {
                ColorOverride::Background(c) => config.theme.background = c,
                ColorOverride::Foreground(c) => config.theme.foreground = c,
                ColorOverride::Cursor(c) => config.theme.cursor = c,
                ColorOverride::SelectionBackground(c) => config.theme.selection_background = c,
                ColorOverride::SelectionForeground(c) => config.theme.selection_foreground = c,
            }
        }
        for (index, color) in palette {
            config.theme.set_ansi(index, color);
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

fn parse_title(value: &str) -> Result<String, String> {
    if value.is_empty() {
        Err("`title` needs a string".to_owned())
    } else {
        Ok(value.to_owned())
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

fn parse_font_families(value: &str) -> Result<Vec<String>, String> {
    let names: Vec<String> = value
        .split(',')
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .map(str::to_owned)
        .collect();
    if names.is_empty() {
        Err("`font-family` needs a family name".to_owned())
    } else {
        Ok(names)
    }
}

fn parse_family(value: &str) -> Result<String, String> {
    let name = value.trim();
    if name.is_empty() {
        Err("a font family key needs a family name".to_owned())
    } else {
        Ok(name.to_owned())
    }
}

/// One OpenType feature setting: a four-byte tag and its value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FontFeature {
    /// The feature tag, for example `b"calt"`.
    pub tag: [u8; 4],
    /// `1` turns the feature on, `0` off; other values are feature-specific.
    pub value: u16,
}

fn parse_font_features(value: &str) -> Result<Vec<FontFeature>, String> {
    let mut features = Vec::new();
    for part in value.split(',') {
        let part = part.trim();
        if part.is_empty() {
            continue;
        }
        let (name, value) = match part.strip_prefix('-') {
            Some(name) => (name, 0),
            None => {
                let name = part.strip_prefix('+').unwrap_or(part);
                match name.split_once('=') {
                    Some((name, raw)) => (
                        name,
                        raw.parse::<u16>()
                            .map_err(|_| format!("`{raw}` is not a feature value"))?,
                    ),
                    None => (name, 1),
                }
            }
        };
        let bytes = name.as_bytes();
        if bytes.len() != 4 || !name.is_ascii() {
            return Err(format!("`{name}` is not a four-letter feature tag"));
        }
        features.push(FontFeature {
            tag: [bytes[0], bytes[1], bytes[2], bytes[3]],
            value,
        });
    }
    if features.is_empty() {
        Err("`font-feature` needs a feature tag".to_owned())
    } else {
        Ok(features)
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

enum ColorOverride {
    Background(Rgb),
    Foreground(Rgb),
    Cursor(Rgb),
    SelectionBackground(Rgb),
    SelectionForeground(Rgb),
}

fn color(value: &str) -> Result<Rgb, String> {
    theme::parse_color(value).ok_or_else(|| format!("`{value}` is not a color"))
}

fn parse_palette_entry(value: &str) -> Result<(usize, Rgb), String> {
    let (index, color) = value
        .split_once('=')
        .ok_or_else(|| format!("`{value}` is not index=color"))?;
    let index: usize = index
        .trim()
        .parse()
        .map_err(|_| format!("`{index}` is not a palette index"))?;
    if index >= 16 {
        return Err(format!("palette index {index} is outside 0-15"));
    }
    Ok((index, self::color(color.trim())?))
}

fn parse_cursor_style(value: &str) -> Result<CursorStyle, String> {
    match value {
        "block" => Ok(CursorStyle::Block),
        "bar" => Ok(CursorStyle::Bar),
        "underline" => Ok(CursorStyle::Underline),
        "block_hollow" | "block-hollow" => Ok(CursorStyle::BlockHollow),
        _ => Err(format!(
            "`{value}` is not block, bar, underline or block_hollow"
        )),
    }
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

fn parse_command(value: &str) -> Result<CommandSpec, String> {
    let parts = split_command_line(value)?;
    let Some((program, args)) = parts.split_first() else {
        return Err("`command` needs a program".to_owned());
    };
    if program.is_empty() {
        return Err("`command` needs a program".to_owned());
    }
    Ok(CommandSpec {
        program: program.clone(),
        args: args.to_vec(),
        ..Default::default()
    })
}

/// Split a command line on whitespace, keeping double-quoted segments whole.
fn split_command_line(value: &str) -> Result<Vec<String>, String> {
    let mut parts = Vec::new();
    let mut current = String::new();
    let mut quoted = false;
    let mut started = false;
    for ch in value.chars() {
        match ch {
            '"' => {
                quoted = !quoted;
                started = true;
            }
            ch if ch.is_whitespace() && !quoted => {
                if started {
                    parts.push(std::mem::take(&mut current));
                    started = false;
                }
            }
            ch => {
                current.push(ch);
                started = true;
            }
        }
    }
    if quoted {
        return Err("`command` has an unterminated quote".to_owned());
    }
    if started {
        parts.push(current);
    }
    Ok(parts)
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
        ("new_tab", None) => Ok(Action::NewTab),
        ("close_surface", None) => Ok(Action::CloseSurface),
        ("new_split", argument) => parse_split_axis(argument).map(Action::NewSplit),
        ("goto_split", Some(direction)) => parse_split_direction(direction).map(Action::GotoSplit),
        ("resize_split", Some(argument)) => parse_resize(argument),
        ("toggle_split_zoom", None) => Ok(Action::ToggleSplitZoom),
        ("goto_tab", Some(number)) => number
            .parse()
            .map(Action::GotoTab)
            .map_err(|_| format!("`{number}` is not a tab number")),
        ("last_tab", None) => Ok(Action::LastTab),
        ("next_tab", None) => Ok(Action::NextTab),
        ("previous_tab", None) => Ok(Action::PreviousTab),
        ("search", None) => Ok(Action::Search),
        ("navigate_search", Some(direction)) => {
            parse_search_direction(direction).map(Action::NavigateSearch)
        }
        ("end_search", None) => Ok(Action::EndSearch),
        ("jump_to_prompt", Some(delta)) => delta
            .parse()
            .map(Action::JumpToPrompt)
            .map_err(|_| format!("`{delta}` is not a prompt count")),
        ("quit", None) => Ok(Action::Quit),
        (other, _) => Err(format!("unknown action `{other}`")),
    }
}

fn parse_split_axis(argument: Option<&str>) -> Result<SplitAxis, String> {
    match argument {
        None | Some("right") => Ok(SplitAxis::Horizontal),
        Some("down") => Ok(SplitAxis::Vertical),
        Some(other) => Err(format!("`{other}` is not right or down")),
    }
}

fn parse_split_direction(value: &str) -> Result<SplitDirection, String> {
    match value {
        "left" => Ok(SplitDirection::Left),
        "right" => Ok(SplitDirection::Right),
        "up" => Ok(SplitDirection::Up),
        "down" => Ok(SplitDirection::Down),
        "previous" => Ok(SplitDirection::Previous),
        "next" => Ok(SplitDirection::Next),
        other => Err(format!(
            "`{other}` is not left, right, up, down, previous or next"
        )),
    }
}

fn parse_search_direction(value: &str) -> Result<SearchDirection, String> {
    match value {
        "next" => Ok(SearchDirection::Next),
        "previous" => Ok(SearchDirection::Previous),
        other => Err(format!("`{other}` is not next or previous")),
    }
}

fn parse_access(value: &str) -> Result<Access, String> {
    match value {
        "allow" => Ok(Access::Allow),
        "deny" => Ok(Access::Deny),
        other => Err(format!("`{other}` is not allow or deny")),
    }
}

fn parse_kitty_image_protocol(value: &str) -> Result<bool, String> {
    match value {
        "detect" | "enabled" => Ok(true),
        "disabled" => Ok(false),
        other => Err(format!("`{other}` is not detect, enabled or disabled")),
    }
}

fn parse_bell(value: &str) -> Result<bool, String> {
    match value {
        "audible" => Ok(true),
        "none" => Ok(false),
        other => Err(format!("`{other}` is not audible or none")),
    }
}

fn parse_notify_policy(value: &str) -> Result<NotifyPolicy, String> {
    match value {
        "never" => Ok(NotifyPolicy::Never),
        "unfocused" => Ok(NotifyPolicy::Unfocused),
        "always" => Ok(NotifyPolicy::Always),
        other => Err(format!("`{other}` is not never, unfocused or always")),
    }
}

/// Parse `500ms`, `5s`, `2m` or a bare number of seconds.
fn parse_duration(value: &str) -> Result<Duration, String> {
    let value = value.trim();
    if value.is_empty() {
        return Err("`notify-on-command-finish-after` needs a duration".to_owned());
    }
    let (number, unit) = if let Some(number) = value.strip_suffix("ms") {
        (number, 0.001)
    } else if let Some(number) = value.strip_suffix('s') {
        (number, 1.0)
    } else if let Some(number) = value.strip_suffix('m') {
        (number, 60.0)
    } else {
        (value, 1.0)
    };
    let number: f64 = number
        .trim()
        .parse()
        .map_err(|_| format!("`{value}` is not a duration"))?;
    if !number.is_finite() || number < 0.0 {
        return Err(format!("`{value}` is not a duration"));
    }
    Ok(Duration::from_secs_f64(number * unit))
}

fn parse_resize(value: &str) -> Result<Action, String> {
    let (direction, cells) = value
        .split_once(',')
        .ok_or_else(|| format!("`{value}` is not direction,cells"))?;
    let direction = parse_split_direction(direction.trim())?;
    if matches!(direction, SplitDirection::Previous | SplitDirection::Next) {
        return Err(format!("`{value}` has no direction to resize"));
    }
    let cells: u16 = cells
        .trim()
        .parse()
        .map_err(|_| format!("`{cells}` is not a cell count"))?;
    if cells == 0 {
        return Err(format!("`{value}` needs at least one cell"));
    }
    Ok(Action::ResizeSplit(direction, cells))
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
    let ctrl = GHOSTTY_MODS_CTRL;
    let shift = GHOSTTY_MODS_SHIFT;
    let alt = GHOSTTY_MODS_ALT;
    vec![
        bind(ctrl | shift, C, Action::Copy),
        bind(ctrl, Insert, Action::Copy),
        bind(ctrl | shift, V, Action::Paste),
        bind(shift, Insert, Action::Paste),
        bind(shift, PageUp, Action::ScrollPageUp),
        bind(shift, PageDown, Action::ScrollPageDown),
        bind(ctrl | shift, Home, Action::ScrollTop),
        bind(ctrl | shift, End, Action::ScrollBottom),
        bind(ctrl | shift, T, Action::NewTab),
        bind(ctrl | shift, W, Action::CloseSurface),
        bind(ctrl | shift, O, Action::NewSplit(SplitAxis::Horizontal)),
        bind(ctrl | shift, E, Action::NewSplit(SplitAxis::Vertical)),
        bind(
            ctrl | alt,
            ArrowLeft,
            Action::GotoSplit(SplitDirection::Left),
        ),
        bind(
            ctrl | alt,
            ArrowRight,
            Action::GotoSplit(SplitDirection::Right),
        ),
        bind(ctrl | alt, ArrowUp, Action::GotoSplit(SplitDirection::Up)),
        bind(
            ctrl | alt,
            ArrowDown,
            Action::GotoSplit(SplitDirection::Down),
        ),
        bind(ctrl, Tab, Action::NextTab),
        bind(ctrl | shift, Tab, Action::PreviousTab),
        bind(ctrl | shift, ArrowLeft, Action::PreviousTab),
        bind(ctrl | shift, ArrowRight, Action::NextTab),
        bind(
            alt | shift,
            ArrowLeft,
            Action::ResizeSplit(SplitDirection::Left, 10),
        ),
        bind(
            alt | shift,
            ArrowRight,
            Action::ResizeSplit(SplitDirection::Right, 10),
        ),
        bind(
            alt | shift,
            ArrowUp,
            Action::ResizeSplit(SplitDirection::Up, 10),
        ),
        bind(
            alt | shift,
            ArrowDown,
            Action::ResizeSplit(SplitDirection::Down, 10),
        ),
        bind(ctrl | shift, Enter, Action::ToggleSplitZoom),
        bind(alt, Digit1, Action::GotoTab(1)),
        bind(alt, Digit2, Action::GotoTab(2)),
        bind(alt, Digit3, Action::GotoTab(3)),
        bind(alt, Digit4, Action::GotoTab(4)),
        bind(alt, Digit5, Action::GotoTab(5)),
        bind(alt, Digit6, Action::GotoTab(6)),
        bind(alt, Digit7, Action::GotoTab(7)),
        bind(alt, Digit8, Action::GotoTab(8)),
        bind(alt, Digit9, Action::LastTab),
        bind(ctrl | shift, Q, Action::Quit),
        bind(ctrl | shift, F, Action::Search),
        bind(
            ctrl | shift,
            G,
            Action::NavigateSearch(SearchDirection::Next),
        ),
        bind(
            ctrl | shift,
            P,
            Action::NavigateSearch(SearchDirection::Previous),
        ),
        bind(ctrl | shift, ArrowUp, Action::JumpToPrompt(-1)),
        bind(ctrl | shift, ArrowDown, Action::JumpToPrompt(1)),
    ]
}

fn bind(mods: GhosttyMods, key: GhosttyKey, action: Action) -> Binding {
    Binding { mods, key, action }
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
    fn search_actions_parse_and_have_defaults() {
        let config = Config::default();
        assert_eq!(
            config.action_for(GhosttyKey::F, GHOSTTY_MODS_CTRL | GHOSTTY_MODS_SHIFT),
            Some(Action::Search)
        );

        let (config, errors) = Config::parse(
            "keybind = ctrl+shift+g=navigate_search:next\nkeybind = ctrl+shift+p=navigate_search:previous\nkeybind = escape=end_search\n",
        );
        assert!(errors.is_empty(), "{errors:?}");
        assert_eq!(
            config.action_for(GhosttyKey::G, GHOSTTY_MODS_CTRL | GHOSTTY_MODS_SHIFT),
            Some(Action::NavigateSearch(SearchDirection::Next))
        );
        assert_eq!(
            config.action_for(GhosttyKey::P, GHOSTTY_MODS_CTRL | GHOSTTY_MODS_SHIFT),
            Some(Action::NavigateSearch(SearchDirection::Previous))
        );
        assert_eq!(
            config.action_for(GhosttyKey::Escape, 0),
            Some(Action::EndSearch)
        );

        let (_, errors) = Config::parse("keybind = ctrl+f=navigate_search:sideways\n");
        assert_eq!(errors.len(), 1, "{errors:?}");
    }

    #[test]
    fn clipboard_policy_defaults_and_parses() {
        let config = Config::default();
        assert!(config.clipboard_write.is_allowed());
        assert!(!config.clipboard_read.is_allowed());

        let (config, errors) = Config::parse("clipboard-read = allow\nclipboard-write = deny\n");
        assert!(errors.is_empty(), "{errors:?}");
        assert!(config.clipboard_read.is_allowed());
        assert!(!config.clipboard_write.is_allowed());

        let (_, errors) = Config::parse("clipboard-read = ask\n");
        assert_eq!(errors.len(), 1, "{errors:?}");
    }

    #[test]
    fn kitty_image_protocol_parses_and_can_be_disabled() {
        let config = Config::default();
        assert!(config.kitty_graphics);

        let (config, errors) = Config::parse("kitty-image-protocol = disabled\n");
        assert!(errors.is_empty(), "{errors:?}");
        assert!(!config.kitty_graphics);

        let (config, errors) = Config::parse("kitty-image-protocol = detect\n");
        assert!(errors.is_empty(), "{errors:?}");
        assert!(config.kitty_graphics);

        let (_, errors) = Config::parse("kitty-image-protocol = sometimes\n");
        assert_eq!(errors.len(), 1, "{errors:?}");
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
    fn font_features_parse_tags_and_values() {
        let text = "\
font-feature = -calt, +ss01\nfont-feature = zero=2\n";
        let (config, errors) = Config::parse(text);
        assert!(errors.is_empty(), "{errors:?}");
        assert_eq!(
            config.font_features,
            [
                FontFeature {
                    tag: *b"calt",
                    value: 0
                },
                FontFeature {
                    tag: *b"ss01",
                    value: 1
                },
                FontFeature {
                    tag: *b"zero",
                    value: 2
                },
            ]
        );
    }

    #[test]
    fn a_bad_font_feature_is_reported() {
        let (config, errors) = Config::parse("font-feature = toolong\nfont-feature = ,\n");
        assert_eq!(errors.len(), 2, "{errors:?}");
        assert!(config.font_features.is_empty());
    }

    #[test]
    fn font_families_form_a_list_and_repeated_lines_append() {
        let text = "\
font-family = Cascadia Mono, Consolas\nfont-family = Courier New\nfont-family-bold = Cascadia Code\nfont-family-italic = Consolas\nfont-family-bold-italic = Cascadia Code\n";
        let (config, errors) = Config::parse(text);
        assert!(errors.is_empty(), "{errors:?}");
        assert_eq!(
            config.font_families,
            ["Cascadia Mono", "Consolas", "Courier New"]
        );
        assert_eq!(config.font_family_bold.as_deref(), Some("Cascadia Code"));
        assert_eq!(config.font_family_italic.as_deref(), Some("Consolas"));
        assert_eq!(
            config.font_family_bold_italic.as_deref(),
            Some("Cascadia Code")
        );
    }

    #[test]
    fn an_empty_font_family_list_is_reported() {
        let (config, errors) = Config::parse("font-family = ,\nfont-family-bold =  \n");
        assert_eq!(errors.len(), 2, "{errors:?}");
        assert!(config.font_families.is_empty());
        assert!(config.font_family_bold.is_none());
    }

    #[test]
    fn theme_and_color_keys_resolve_after_the_file_is_read() {
        let text = "\
theme = Nord
background = #000000
foreground = fff
cursor-color = #123456
selection-background = #654321
selection-foreground = #abcdef
palette = 1 = #010203
palette = 15 = #0f0f0f
cursor-style = bar
cursor-blink = true
font-family = Consolas
window-padding-y = 3
";
        let (config, errors) = Config::parse(text);
        assert!(errors.is_empty(), "{errors:?}");

        let nord = theme::builtin("nord").expect("nord");
        assert_eq!(config.theme.name, "nord");
        assert_eq!(
            config.theme.background,
            theme::parse_color("#000000").unwrap()
        );
        assert_eq!(
            config.theme.foreground,
            theme::parse_color("#ffffff").unwrap()
        );
        assert_eq!(config.theme.cursor, theme::parse_color("#123456").unwrap());
        assert_eq!(
            config.theme.selection_background,
            theme::parse_color("#654321").unwrap()
        );
        assert_eq!(
            config.theme.selection_foreground,
            theme::parse_color("#abcdef").unwrap()
        );
        assert_eq!(config.theme.ansi[1], theme::parse_color("#010203").unwrap());
        assert_eq!(
            config.theme.ansi[15],
            theme::parse_color("#0f0f0f").unwrap()
        );
        assert_eq!(config.theme.ansi[0], nord.ansi[0], "untouched slots stay");
        assert_eq!(config.cursor_style, CursorStyle::Bar);
        assert!(config.cursor_blink);
        assert_eq!(config.font_families, ["Consolas"]);
        assert_eq!(config.padding, 3);
    }

    #[test]
    fn bad_theme_and_color_lines_are_reported() {
        let text = "theme = neon\nbackground = #zzzzzz\npalette = 16 = #000000\npalette = x = #000000\ncursor-style = wide\n";
        let (config, errors) = Config::parse(text);
        assert_eq!(errors.len(), 5, "{errors:?}");
        assert_eq!(config.theme.name, theme::DEFAULT_THEME);
        assert_eq!(config.cursor_style, CursorStyle::Bar);
    }

    #[test]
    fn a_utf8_bom_does_not_break_the_first_line() {
        let (config, errors) = Config::parse("\u{feff}theme = dracula\nfont-size = 15\n");
        assert!(errors.is_empty(), "{errors:?}");
        assert_eq!(config.theme.name, "dracula");
        assert_eq!(config.font_size, 15.0);
    }

    #[test]
    fn the_title_defaults_to_tking_and_follows_the_shell_on_request() {
        let config = Config::default();
        assert_eq!(config.title, "tking");
        assert!(!config.title_from_shell);

        let (config, errors) = Config::parse("title = my shell\ntitle-from-shell = true\n");
        assert!(errors.is_empty(), "{errors:?}");
        assert_eq!(config.title, "my shell");
        assert!(config.title_from_shell);
    }

    #[test]
    fn an_empty_title_is_reported() {
        let (config, errors) = Config::parse("title =\ntitle-from-shell = maybe\n");
        assert_eq!(errors.len(), 2, "{errors:?}");
        assert_eq!(config.title, "tking");
        assert!(!config.title_from_shell);
    }

    #[test]
    fn command_sets_the_shell_and_keeps_quoted_paths() {
        let (config, errors) =
            Config::parse("command = pwsh -NoLogo -WorkingDirectory \"C:\\Program Files\\x\"\n");
        assert!(errors.is_empty(), "{errors:?}");
        let spec = config.command.expect("command");
        assert_eq!(spec.program, "pwsh");
        assert_eq!(
            spec.args,
            ["-NoLogo", "-WorkingDirectory", "C:\\Program Files\\x"]
        );
        assert!(Config::default().command.is_none());
    }

    #[test]
    fn bad_command_lines_are_reported() {
        let (config, errors) = Config::parse("command =\n");
        assert_eq!(errors.len(), 1, "{errors:?}");
        assert!(config.command.is_none());

        let (config, errors) = Config::parse("command = \"pwsh\n");
        assert_eq!(errors.len(), 1, "{errors:?}");
        assert!(config.command.is_none());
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
    fn tab_and_split_actions_parse_with_ghostty_spellings() {
        let text = "\
keybind = ctrl+shift+t=new_tab
keybind = ctrl+shift+w=close_surface
keybind = ctrl+shift+o=new_split:right
keybind = ctrl+shift+e=new_split:down
keybind = ctrl+alt+left=goto_split:left
keybind = ctrl+alt+right=goto_split:right
keybind = ctrl+alt+up=goto_split:up
keybind = ctrl+alt+down=goto_split:down
keybind = ctrl+shift+enter=toggle_split_zoom
keybind = alt+shift+right=resize_split:right,10
keybind = alt+1=goto_tab:1
keybind = alt+9=last_tab
keybind = ctrl+tab=next_tab
keybind = ctrl+shift+tab=previous_tab
";
        let (config, errors) = Config::parse(text);
        assert!(errors.is_empty(), "{errors:?}");

        let ctrl_shift = GHOSTTY_MODS_CTRL | GHOSTTY_MODS_SHIFT;
        let ctrl_alt = GHOSTTY_MODS_CTRL | GHOSTTY_MODS_ALT;
        assert_eq!(
            config.action_for(GhosttyKey::T, ctrl_shift),
            Some(Action::NewTab)
        );
        assert_eq!(
            config.action_for(GhosttyKey::W, ctrl_shift),
            Some(Action::CloseSurface)
        );
        assert_eq!(
            config.action_for(GhosttyKey::O, ctrl_shift),
            Some(Action::NewSplit(SplitAxis::Horizontal))
        );
        assert_eq!(
            config.action_for(GhosttyKey::E, ctrl_shift),
            Some(Action::NewSplit(SplitAxis::Vertical))
        );
        assert_eq!(
            config.action_for(GhosttyKey::ArrowLeft, ctrl_alt),
            Some(Action::GotoSplit(SplitDirection::Left))
        );
        assert_eq!(
            config.action_for(GhosttyKey::ArrowDown, ctrl_alt),
            Some(Action::GotoSplit(SplitDirection::Down))
        );
        assert_eq!(
            config.action_for(GhosttyKey::Enter, ctrl_shift),
            Some(Action::ToggleSplitZoom)
        );
        assert_eq!(
            config.action_for(
                GhosttyKey::ArrowRight,
                GHOSTTY_MODS_ALT | GHOSTTY_MODS_SHIFT
            ),
            Some(Action::ResizeSplit(SplitDirection::Right, 10))
        );
        assert_eq!(
            config.action_for(GhosttyKey::Digit1, GHOSTTY_MODS_ALT),
            Some(Action::GotoTab(1))
        );
        assert_eq!(
            config.action_for(GhosttyKey::Digit9, GHOSTTY_MODS_ALT),
            Some(Action::LastTab)
        );
        assert_eq!(
            config.action_for(GhosttyKey::Tab, GHOSTTY_MODS_CTRL),
            Some(Action::NextTab)
        );
        assert_eq!(
            config.action_for(GhosttyKey::Tab, ctrl_shift),
            Some(Action::PreviousTab)
        );
    }

    #[test]
    fn the_tab_and_split_defaults_are_bound() {
        let config = Config::default();
        let ctrl_shift = GHOSTTY_MODS_CTRL | GHOSTTY_MODS_SHIFT;
        let ctrl_alt = GHOSTTY_MODS_CTRL | GHOSTTY_MODS_ALT;
        assert_eq!(
            config.action_for(GhosttyKey::T, ctrl_shift),
            Some(Action::NewTab)
        );
        assert_eq!(
            config.action_for(GhosttyKey::W, ctrl_shift),
            Some(Action::CloseSurface)
        );
        assert_eq!(
            config.action_for(GhosttyKey::ArrowRight, ctrl_alt),
            Some(Action::GotoSplit(SplitDirection::Right))
        );
        assert_eq!(
            config.action_for(GhosttyKey::Digit3, GHOSTTY_MODS_ALT),
            Some(Action::GotoTab(3))
        );
        assert_eq!(
            config.action_for(GhosttyKey::ArrowLeft, GHOSTTY_MODS_ALT | GHOSTTY_MODS_SHIFT),
            Some(Action::ResizeSplit(SplitDirection::Left, 10))
        );
    }

    #[test]
    fn bad_tab_and_split_actions_are_reported() {
        let text = "\
keybind = ctrl+shift+o=new_split:sideways
keybind = ctrl+shift+e=resize_split:right
keybind = ctrl+shift+t=resize_split:previous,10
keybind = ctrl+shift+t=goto_tab:many
keybind = ctrl+shift+w=close_surface:all
";
        let (config, errors) = Config::parse(text);
        assert_eq!(errors.len(), 5, "{errors:?}");
        assert_eq!(
            config.action_for(GhosttyKey::O, GHOSTTY_MODS_CTRL | GHOSTTY_MODS_SHIFT),
            Some(Action::NewSplit(SplitAxis::Horizontal)),
            "a rejected line leaves the default binding in place"
        );
    }

    #[test]
    fn closing_a_surface_confirms_by_default() {
        let config = Config::default();
        assert!(config.confirm_close_surface);

        let (config, errors) = Config::parse("confirm-close-surface = false\n");
        assert!(errors.is_empty(), "{errors:?}");
        assert!(!config.confirm_close_surface);
    }

    #[test]
    fn bad_lines_are_reported_and_skipped() {
        let text = "font-size = big\nwhat = 1\nkeybind = ctrl+nope=paste_from_clipboard\n";
        let (config, errors) = Config::parse(text);
        assert_eq!(config.font_size, 16.0);
        assert_eq!(errors.len(), 3, "{errors:?}");
        assert_eq!(errors[0].line, 1);
    }

    #[test]
    fn shell_integration_settings_have_defaults_and_overrides() {
        let config = Config::default();
        assert!(config.shell_integration);
        assert!(config.desktop_notifications);
        assert!(config.progress_style);
        assert!(config.bell);
        assert_eq!(config.notify_on_command_finish, NotifyPolicy::Unfocused);
        assert_eq!(
            config.notify_on_command_finish_after,
            Duration::from_secs(5)
        );

        let (config, errors) = Config::parse(
            "\
shell-integration = false
desktop-notifications = false
progress-style = false
bell = none
notify-on-command-finish = always
notify-on-command-finish-after = 250ms
",
        );
        assert!(errors.is_empty(), "{errors:?}");
        assert!(!config.shell_integration);
        assert!(!config.desktop_notifications);
        assert!(!config.progress_style);
        assert!(!config.bell);
        assert_eq!(config.notify_on_command_finish, NotifyPolicy::Always);
        assert_eq!(
            config.notify_on_command_finish_after,
            Duration::from_millis(250)
        );
    }

    #[test]
    fn bad_shell_integration_settings_are_reported() {
        let (_, errors) = Config::parse(
            "\
bell = loud
notify-on-command-finish = sometimes
notify-on-command-finish-after = soon
",
        );
        assert_eq!(errors.len(), 3, "{errors:?}");
    }

    #[test]
    fn notify_policy_follows_the_focus() {
        assert!(!NotifyPolicy::Never.wants(false));
        assert!(NotifyPolicy::Unfocused.wants(false));
        assert!(!NotifyPolicy::Unfocused.wants(true));
        assert!(NotifyPolicy::Always.wants(true));
    }

    #[test]
    fn durations_accept_units_and_bare_seconds() {
        assert_eq!(parse_duration("5").unwrap(), Duration::from_secs(5));
        assert_eq!(parse_duration("5s").unwrap(), Duration::from_secs(5));
        assert_eq!(parse_duration("1m").unwrap(), Duration::from_secs(60));
        assert_eq!(parse_duration("500ms").unwrap(), Duration::from_millis(500));
        assert!(parse_duration("").is_err());
        assert!(parse_duration("-1").is_err());
    }

    #[test]
    fn jump_to_prompt_is_bound_and_parsable() {
        let config = Config::default();
        assert_eq!(
            config.action_for(GhosttyKey::ArrowUp, GHOSTTY_MODS_CTRL | GHOSTTY_MODS_SHIFT),
            Some(Action::JumpToPrompt(-1))
        );
        assert_eq!(
            config.action_for(
                GhosttyKey::ArrowDown,
                GHOSTTY_MODS_CTRL | GHOSTTY_MODS_SHIFT
            ),
            Some(Action::JumpToPrompt(1))
        );

        let (config, errors) = Config::parse("keybind = ctrl+shift+up=jump_to_prompt:2\n");
        assert!(errors.is_empty(), "{errors:?}");
        assert_eq!(
            config.action_for(GhosttyKey::ArrowUp, GHOSTTY_MODS_CTRL | GHOSTTY_MODS_SHIFT),
            Some(Action::JumpToPrompt(2))
        );
    }
}
