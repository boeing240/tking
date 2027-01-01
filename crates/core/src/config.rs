//! Ghostty-compatible configuration: font, padding, scrollback and key
//! bindings.

use std::path::{Path, PathBuf};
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
    /// The file the line came from; `None` for in-memory text.
    pub file: Option<PathBuf>,
    /// The 1-based line; `0` when the whole file could not be read.
    pub line: usize,
    pub message: String,
}

impl fmt::Display for ConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.file {
            Some(file) if self.line == 0 => write!(f, "{}: {}", file.display(), self.message),
            Some(file) => write!(f, "{}:{}: {}", file.display(), self.line, self.message),
            None => write!(f, "line {}: {}", self.line, self.message),
        }
    }
}

/// What a key binding does.
#[derive(Debug, Clone, PartialEq)]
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
    ToggleAgentMode,
    GotoTab(usize),
    LastTab,
    NextTab,
    PreviousTab,
    Search,
    NavigateSearch(SearchDirection),
    EndSearch,
    JumpToPrompt(isize),
    ReloadConfig,
    ToggleQuickTerminal,
    ShowExtensions,
    Extension(String),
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
#[derive(Debug, Clone, PartialEq)]
pub struct Binding {
    pub mods: GhosttyMods,
    pub key: GhosttyKey,
    pub action: Action,
    /// The chord is registered with Windows and fires while any app is focused.
    pub global: bool,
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
    padding_x: Option<u32>,
    padding_y: Option<u32>,
    pub scrollback_lines: usize,
    /// Show a scrollbar in panes with scrollback.
    pub scrollbar: bool,
    /// Alpha of the window background, 0.0..=1.0.
    pub background_opacity: f32,
    /// Blur what is behind the window.
    pub background_blur: bool,
    /// Animate hover, tab switch and scrollbar transitions.
    pub animations: bool,
    /// Picture drawn behind the terminal grid.
    pub background_image: Option<PathBuf>,
    /// Alpha of the background picture, 0.0..=1.0.
    pub background_image_opacity: f32,
    /// Save window geometry and the session layout on a clean exit.
    pub save_window_state: bool,
    /// Restore tabs, splits and working directories on start.
    pub session_restore: bool,
    /// Hide the quick terminal when it loses focus.
    pub quick_terminal_autohide: bool,
    pub update_check: bool,
    /// Download and install a newer release without asking on the site.
    pub auto_update: bool,
    pub update_url: String,
    /// Where the extension catalog (`index.json`) is fetched from.
    pub extension_catalog: String,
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
    /// The `theme` value as written, for [`Config::to_text`]; `None` when the
    /// default theme applies.
    pub theme_name: Option<String>,
    /// `light:X,dark:Y` from the config; the app resolves it against the
    /// Windows app theme.
    pub theme_pair: Option<(String, String)>,
    /// Color lines that override the theme, kept so a pair can be resolved
    /// again without re-reading the file.
    theme_overrides: ThemeOverrides,
}

/// The color and palette lines that override the theme.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct ThemeOverrides {
    background: Option<Rgb>,
    foreground: Option<Rgb>,
    cursor: Option<Rgb>,
    selection_background: Option<Rgb>,
    selection_foreground: Option<Rgb>,
    palette: Vec<(usize, Rgb)>,
}

impl ThemeOverrides {
    fn apply(&self, theme: &mut Theme) {
        if let Some(color) = self.background {
            theme.background = color;
        }
        if let Some(color) = self.foreground {
            theme.foreground = color;
        }
        if let Some(color) = self.cursor {
            theme.cursor = color;
        }
        if let Some(color) = self.selection_background {
            theme.selection_background = color;
        }
        if let Some(color) = self.selection_foreground {
            theme.selection_foreground = color;
        }
        for (index, color) in &self.palette {
            theme.set_ansi(*index, *color);
        }
    }

    fn set_palette(&mut self, index: usize, color: Rgb) {
        match self.palette.iter_mut().find(|(slot, _)| *slot == index) {
            Some((_, slot)) => *slot = color,
            None => self.palette.push((index, color)),
        }
    }
}

/// The window title when the config sets none.
pub const DEFAULT_TITLE: &str = "tking";

/// The GitHub release endpoint the update check queries by default.
pub const DEFAULT_UPDATE_URL: &str = "https://api.github.com/repos/boeing240/tking/releases/latest";

/// The catalog endpoint the extension manager reads by default.
pub const DEFAULT_EXTENSION_CATALOG: &str =
    "https://raw.githubusercontent.com/boeing240/tking/main/extensions/index.json";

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
            padding_x: None,
            padding_y: None,
            scrollback_lines: DEFAULT_SCROLLBACK_LINES,
            scrollbar: true,
            background_opacity: 0.94,
            background_blur: true,
            animations: true,
            background_image: None,
            background_image_opacity: 1.0,
            save_window_state: true,
            session_restore: true,
            quick_terminal_autohide: true,
            update_check: true,
            auto_update: false,
            update_url: DEFAULT_UPDATE_URL.to_owned(),
            extension_catalog: DEFAULT_EXTENSION_CATALOG.to_owned(),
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
            theme_name: None,
            theme_pair: None,
            theme_overrides: ThemeOverrides::default(),
        }
    }
}

impl Config {
    /// Apply one `name = value` setting, reporting why a line is unusable.
    pub fn set(&mut self, name: &str, value: &str) -> Result<(), String> {
        let config = self;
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
            "font-feature" => {
                parse_font_features(value).map(|features| config.font_features.extend(features))
            }
            "title" => parse_title(value).map(|title| config.title = title),
            "title-from-shell" => parse_bool(value).map(|follow| config.title_from_shell = follow),
            "command" => parse_command(value).map(|spec| config.command = Some(spec)),
            "window-padding-x" => {
                parse_padding(value).map(|padding| config.padding_x = Some(padding))
            }
            "window-padding-y" => {
                parse_padding(value).map(|padding| config.padding_y = Some(padding))
            }
            "scrollback-lines" => parse_count(value).map(|lines| config.scrollback_lines = lines),
            "scrollbar" => parse_bool(value).map(|show| config.scrollbar = show),
            "background-opacity" => {
                parse_opacity(value).map(|opacity| config.background_opacity = opacity)
            }
            "background-blur" => parse_bool(value).map(|blur| config.background_blur = blur),
            "animations" => parse_bool(value).map(|on| config.animations = on),
            "background-image" => {
                parse_background_image(value).map(|path| config.background_image = Some(path))
            }
            "background-image-opacity" => {
                parse_opacity(value).map(|opacity| config.background_image_opacity = opacity)
            }
            "window-save-state" => {
                parse_save_state(value).map(|save| config.save_window_state = save)
            }
            "session-restore" => parse_bool(value).map(|restore| config.session_restore = restore),
            "quick-terminal-autohide" => {
                parse_bool(value).map(|hide| config.quick_terminal_autohide = hide)
            }
            "update-check" => parse_bool(value).map(|check| config.update_check = check),
            "auto-update" => parse_bool(value).map(|update| config.auto_update = update),
            "update-url" => parse_url(value).map(|url| config.update_url = url),
            "extension-catalog" => parse_url(value).map(|url| config.extension_catalog = url),
            "theme" => config.set_theme(value),
            "background" => color(value).map(|c| {
                config.theme.background = c;
                config.theme_overrides.background = Some(c);
            }),
            "foreground" => color(value).map(|c| {
                config.theme.foreground = c;
                config.theme_overrides.foreground = Some(c);
            }),
            "cursor-color" => color(value).map(|c| {
                config.theme.cursor = c;
                config.theme_overrides.cursor = Some(c);
            }),
            "selection-background" => color(value).map(|c| {
                config.theme.selection_background = c;
                config.theme_overrides.selection_background = Some(c);
            }),
            "selection-foreground" => color(value).map(|c| {
                config.theme.selection_foreground = c;
                config.theme_overrides.selection_foreground = Some(c);
            }),
            "palette" => parse_palette_entry(value).map(|(index, color)| {
                config.theme.set_ansi(index, color);
                config.theme_overrides.set_palette(index, color);
            }),
            "cursor-style" => parse_cursor_style(value).map(|style| config.cursor_style = style),
            "cursor-blink" => parse_bool(value).map(|blink| config.cursor_blink = blink),
            "confirm-close-surface" => {
                parse_bool(value).map(|confirm| config.confirm_close_surface = confirm)
            }
            "clipboard-read" => parse_access(value).map(|access| config.clipboard_read = access),
            "clipboard-write" => parse_access(value).map(|access| config.clipboard_write = access),
            "kitty-image-protocol" => {
                parse_kitty_image_protocol(value).map(|on| config.kitty_graphics = on)
            }
            "shell-integration" => {
                parse_bool(value).map(|enabled| config.shell_integration = enabled)
            }
            "desktop-notifications" => {
                parse_bool(value).map(|enabled| config.desktop_notifications = enabled)
            }
            "progress-style" => parse_bool(value).map(|enabled| config.progress_style = enabled),
            "bell" => parse_bell(value).map(|audible| config.bell = audible),
            "notify-on-command-finish" => {
                parse_notify_policy(value).map(|policy| config.notify_on_command_finish = policy)
            }
            "notify-on-command-finish-after" => {
                parse_duration(value).map(|after| config.notify_on_command_finish_after = after)
            }
            "keybind" => apply_keybind(config, value),
            "config-file" => Err("`config-file` is only valid inside a config file".to_owned()),
            _ => Err(format!("unknown setting `{name}`")),
        }
    }

    /// Horizontal and vertical padding in logical pixels.
    pub fn padding(&self) -> (u32, u32) {
        // Old configs could use either key to set both axes.
        (
            self.padding_x.or(self.padding_y).unwrap_or(26),
            self.padding_y.or(self.padding_x).unwrap_or(4),
        )
    }

    /// Parse config text, collecting one error per unusable line.
    pub fn parse(text: &str) -> (Config, Vec<ConfigError>) {
        let mut load = ConfigLoad::default();
        load.feed(text, None, 0, &mut Vec::new());
        (load.config, load.errors)
    }

    /// Resolve a `light:X,dark:Y` theme for the current system setting.
    pub fn resolve_system_theme(&mut self, dark: bool) {
        let Some((light, dark_name)) = self.theme_pair.clone() else {
            return;
        };
        let name = if dark { dark_name } else { light };
        let Some(mut theme) = theme::lookup(&name) else {
            return;
        };
        self.theme_overrides.apply(&mut theme);
        self.theme = theme;
    }

    /// The effective settings as `key = value` lines the parser reads back.
    pub fn to_text(&self) -> String {
        let mut text = String::new();
        if let Some(name) = &self.theme_name {
            push_line(&mut text, "theme", name);
        }
        let overrides = &self.theme_overrides;
        if let Some(color) = overrides.background {
            push_line(&mut text, "background", &hex(color));
        }
        if let Some(color) = overrides.foreground {
            push_line(&mut text, "foreground", &hex(color));
        }
        if let Some(color) = overrides.cursor {
            push_line(&mut text, "cursor-color", &hex(color));
        }
        if let Some(color) = overrides.selection_background {
            push_line(&mut text, "selection-background", &hex(color));
        }
        if let Some(color) = overrides.selection_foreground {
            push_line(&mut text, "selection-foreground", &hex(color));
        }
        for (index, color) in &overrides.palette {
            push_line(&mut text, "palette", &format!("{index} = {}", hex(*color)));
        }
        if !self.font_families.is_empty() {
            push_line(&mut text, "font-family", &self.font_families.join(", "));
        }
        if let Some(name) = &self.font_family_bold {
            push_line(&mut text, "font-family-bold", name);
        }
        if let Some(name) = &self.font_family_italic {
            push_line(&mut text, "font-family-italic", name);
        }
        if let Some(name) = &self.font_family_bold_italic {
            push_line(&mut text, "font-family-bold-italic", name);
        }
        if !self.font_features.is_empty() {
            let features: Vec<String> = self.font_features.iter().map(feature_text).collect();
            push_line(&mut text, "font-feature", &features.join(", "));
        }
        push_line(&mut text, "font-size", &format!("{}", self.font_size));
        push_line(&mut text, "title", &self.title);
        push_line(
            &mut text,
            "title-from-shell",
            bool_text(self.title_from_shell),
        );
        if let Some(spec) = &self.command {
            push_line(&mut text, "command", &command_text(spec));
        }
        if let Some(padding) = self.padding_x {
            push_line(&mut text, "window-padding-x", &padding.to_string());
        }
        if let Some(padding) = self.padding_y {
            push_line(&mut text, "window-padding-y", &padding.to_string());
        }
        push_line(
            &mut text,
            "scrollback-lines",
            &self.scrollback_lines.to_string(),
        );
        push_line(&mut text, "scrollbar", bool_text(self.scrollbar));
        push_line(
            &mut text,
            "background-opacity",
            &format!("{}", self.background_opacity),
        );
        push_line(
            &mut text,
            "background-blur",
            bool_text(self.background_blur),
        );
        push_line(&mut text, "animations", bool_text(self.animations));
        if let Some(path) = &self.background_image {
            push_line(&mut text, "background-image", &path.display().to_string());
        }
        push_line(
            &mut text,
            "background-image-opacity",
            &format!("{}", self.background_image_opacity),
        );
        push_line(
            &mut text,
            "window-save-state",
            if self.save_window_state {
                "always"
            } else {
                "never"
            },
        );
        push_line(
            &mut text,
            "session-restore",
            bool_text(self.session_restore),
        );
        push_line(
            &mut text,
            "quick-terminal-autohide",
            bool_text(self.quick_terminal_autohide),
        );
        push_line(&mut text, "update-check", bool_text(self.update_check));
        push_line(&mut text, "auto-update", bool_text(self.auto_update));
        push_line(&mut text, "update-url", &self.update_url);
        push_line(&mut text, "extension-catalog", &self.extension_catalog);
        push_line(
            &mut text,
            "cursor-style",
            cursor_style_text(self.cursor_style),
        );
        push_line(&mut text, "cursor-blink", bool_text(self.cursor_blink));
        push_line(
            &mut text,
            "confirm-close-surface",
            bool_text(self.confirm_close_surface),
        );
        push_line(
            &mut text,
            "clipboard-read",
            access_text(self.clipboard_read),
        );
        push_line(
            &mut text,
            "clipboard-write",
            access_text(self.clipboard_write),
        );
        push_line(
            &mut text,
            "kitty-image-protocol",
            if self.kitty_graphics {
                "detect"
            } else {
                "disabled"
            },
        );
        push_line(
            &mut text,
            "shell-integration",
            bool_text(self.shell_integration),
        );
        push_line(
            &mut text,
            "desktop-notifications",
            bool_text(self.desktop_notifications),
        );
        push_line(&mut text, "progress-style", bool_text(self.progress_style));
        push_line(
            &mut text,
            "bell",
            if self.bell { "audible" } else { "none" },
        );
        push_line(
            &mut text,
            "notify-on-command-finish",
            notify_policy_text(self.notify_on_command_finish),
        );
        push_line(
            &mut text,
            "notify-on-command-finish-after",
            &format!("{}ms", self.notify_on_command_finish_after.as_millis()),
        );
        for binding in &self.bindings {
            push_line(&mut text, "keybind", &binding_text(binding));
        }
        text
    }

    fn set_theme(&mut self, value: &str) -> Result<(), String> {
        self.theme_overrides = ThemeOverrides::default();
        let value = value.trim();
        if let Some((light, dark)) = parse_theme_pair(value)? {
            let resolved = theme::resolve(&light)?;
            theme::resolve(&dark)?;
            self.theme = resolved;
            self.theme_name = Some(value.to_owned());
            self.theme_pair = Some((light, dark));
            return Ok(());
        }
        let resolved = theme::resolve(value)?;
        self.theme = resolved;
        self.theme_name = Some(value.to_owned());
        self.theme_pair = None;
        Ok(())
    }

    /// The action bound to a key press, if any.
    pub fn action_for(&self, key: GhosttyKey, mods: GhosttyMods) -> Option<Action> {
        let mods =
            mods & (GHOSTTY_MODS_SHIFT | GHOSTTY_MODS_CTRL | GHOSTTY_MODS_ALT | GHOSTTY_MODS_SUPER);
        self.bindings
            .iter()
            .find(|binding| !binding.global && binding.key == key && binding.mods == mods)
            .map(|binding| binding.action.clone())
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

/// A config file read, with every file it included.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ConfigLoad {
    pub config: Config,
    pub errors: Vec<ConfigError>,
    /// Every file the load read, in read order; empty for in-memory text.
    pub files: Vec<PathBuf>,
    /// Every path the load depends on, read or not: the root and each
    /// `config-file` target, including missing optional includes and files
    /// that failed to read or parse.
    pub watched: Vec<PathBuf>,
}

/// How deep `config-file` may nest before it is an error.
pub const MAX_INCLUDE_DEPTH: usize = 16;

impl ConfigLoad {
    /// Read `path` and the files it includes.
    pub fn load(path: &Path) -> ConfigLoad {
        let mut load = ConfigLoad::default();
        load.watch(path);
        let mut stack = Vec::new();
        if let Err(message) = load.read_file(path, 0, &mut stack) {
            load.errors.push(ConfigError {
                file: Some(path.to_path_buf()),
                line: 0,
                message,
            });
        }
        load
    }

    /// Remember a path the load depends on, read or not.
    fn watch(&mut self, path: &Path) {
        if !self.watched.iter().any(|watched| watched == path) {
            self.watched.push(path.to_path_buf());
        }
    }

    fn read_file(
        &mut self,
        path: &Path,
        depth: usize,
        stack: &mut Vec<PathBuf>,
    ) -> Result<(), String> {
        if depth > MAX_INCLUDE_DEPTH {
            return Err(format!("config files nest deeper than {MAX_INCLUDE_DEPTH}"));
        }
        let canonical = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
        if stack.contains(&canonical) {
            return Err(format!("`config-file` cycle through {}", path.display()));
        }
        let text = std::fs::read_to_string(path)
            .map_err(|err| format!("cannot read {}: {err}", path.display()))?;
        self.files.push(path.to_path_buf());
        stack.push(canonical);
        self.feed(&text, Some(path), depth, stack);
        stack.pop();
        Ok(())
    }

    fn feed(&mut self, text: &str, file: Option<&Path>, depth: usize, stack: &mut Vec<PathBuf>) {
        let text = text.strip_prefix('\u{feff}').unwrap_or(text);
        for (index, raw) in text.lines().enumerate() {
            let line = index + 1;
            let raw = raw.trim();
            if raw.is_empty() || raw.starts_with('#') {
                continue;
            }
            let Some((name, value)) = raw.split_once('=') else {
                self.push(file, line, "expected key = value".to_owned());
                continue;
            };
            let name = name.trim();
            let value = value.trim();
            if name == "config-file" {
                self.include(value, file, line, depth, stack);
                continue;
            }
            if let Err(message) = self.config.set(name, value) {
                self.push(file, line, message);
            }
        }
    }

    fn include(
        &mut self,
        value: &str,
        file: Option<&Path>,
        line: usize,
        depth: usize,
        stack: &mut Vec<PathBuf>,
    ) {
        let (path, optional) = match expand_config_path(value, file) {
            Ok(result) => result,
            Err(message) => {
                self.push(file, line, message);
                return;
            }
        };
        self.watch(&path);
        if optional && !path.exists() {
            return;
        }
        if let Err(message) = self.read_file(&path, depth + 1, stack) {
            self.push(file, line, message);
        }
    }

    fn push(&mut self, file: Option<&Path>, line: usize, message: String) {
        self.errors.push(ConfigError {
            file: file.map(Path::to_path_buf),
            line,
            message,
        });
    }
}

fn push_line(text: &mut String, name: &str, value: &str) {
    text.push_str(name);
    text.push_str(" = ");
    text.push_str(value);
    text.push('\n');
}

fn hex(color: Rgb) -> String {
    format!("#{:02x}{:02x}{:02x}", color.r, color.g, color.b)
}

fn bool_text(value: bool) -> &'static str {
    if value { "true" } else { "false" }
}

fn feature_text(feature: &FontFeature) -> String {
    let tag = String::from_utf8_lossy(&feature.tag);
    match feature.value {
        0 => format!("-{tag}"),
        1 => format!("+{tag}"),
        value => format!("{tag}={value}"),
    }
}

fn cursor_style_text(style: CursorStyle) -> &'static str {
    match style {
        CursorStyle::Block => "block",
        CursorStyle::Bar => "bar",
        CursorStyle::Underline => "underline",
        CursorStyle::BlockHollow => "block_hollow",
    }
}

fn access_text(access: Access) -> &'static str {
    if access.is_allowed() { "allow" } else { "deny" }
}

fn notify_policy_text(policy: NotifyPolicy) -> &'static str {
    match policy {
        NotifyPolicy::Never => "never",
        NotifyPolicy::Unfocused => "unfocused",
        NotifyPolicy::Always => "always",
    }
}

fn command_text(spec: &CommandSpec) -> String {
    let mut text = quote_arg(&spec.program);
    for arg in &spec.args {
        text.push(' ');
        text.push_str(&quote_arg(arg));
    }
    text
}

fn quote_arg(arg: &str) -> String {
    if arg.is_empty() || arg.chars().any(|ch| ch.is_whitespace() || ch == '"') {
        format!("\"{}\"", arg.replace('"', ""))
    } else {
        arg.to_owned()
    }
}

fn binding_text(binding: &Binding) -> String {
    let mut text = String::new();
    if binding.global {
        text.push_str("global:");
    }
    for (mods, name) in [
        (GHOSTTY_MODS_CTRL, "ctrl"),
        (GHOSTTY_MODS_SHIFT, "shift"),
        (GHOSTTY_MODS_ALT, "alt"),
        (GHOSTTY_MODS_SUPER, "super"),
    ] {
        if binding.mods & mods != 0 {
            text.push_str(name);
            text.push('+');
        }
    }
    text.push_str(key_name(binding.key));
    text.push('=');
    text.push_str(&action_text(binding.action.clone()));
    text
}

fn action_text(action: Action) -> String {
    match action {
        Action::Paste => "paste_from_clipboard".to_owned(),
        Action::Copy => "copy_to_clipboard".to_owned(),
        Action::ScrollPageUp => "scroll_page_up".to_owned(),
        Action::ScrollPageDown => "scroll_page_down".to_owned(),
        Action::ScrollLines(lines) => format!("scroll_lines:{lines}"),
        Action::ScrollTop => "scroll_to_top".to_owned(),
        Action::ScrollBottom => "scroll_to_bottom".to_owned(),
        Action::IncreaseFontSize(step) => step_action("increase_font_size", step),
        Action::DecreaseFontSize(step) => step_action("decrease_font_size", step),
        Action::ResetFontSize => "reset_font_size".to_owned(),
        Action::NewTab => "new_tab".to_owned(),
        Action::CloseSurface => "close_surface".to_owned(),
        Action::NewSplit(axis) => format!(
            "new_split:{}",
            match axis {
                SplitAxis::Horizontal => "right",
                SplitAxis::Vertical => "down",
            }
        ),
        Action::GotoSplit(direction) => format!("goto_split:{}", split_direction_text(direction)),
        Action::ResizeSplit(direction, cells) => {
            format!("resize_split:{},{cells}", split_direction_text(direction))
        }
        Action::ToggleSplitZoom => "toggle_split_zoom".to_owned(),
        Action::ToggleAgentMode => "toggle_agent_mode".to_owned(),
        Action::GotoTab(number) => format!("goto_tab:{number}"),
        Action::LastTab => "last_tab".to_owned(),
        Action::NextTab => "next_tab".to_owned(),
        Action::PreviousTab => "previous_tab".to_owned(),
        Action::Search => "search".to_owned(),
        Action::NavigateSearch(direction) => format!(
            "navigate_search:{}",
            match direction {
                SearchDirection::Next => "next",
                SearchDirection::Previous => "previous",
            }
        ),
        Action::EndSearch => "end_search".to_owned(),
        Action::JumpToPrompt(delta) => format!("jump_to_prompt:{delta}"),
        Action::ReloadConfig => "reload_config".to_owned(),
        Action::ToggleQuickTerminal => "toggle_quick_terminal".to_owned(),
        Action::ShowExtensions => "show_extensions".to_owned(),
        Action::Extension(name) => format!("extension:{name}"),
        Action::Quit => "quit".to_owned(),
    }
}

fn step_action(name: &str, step: f32) -> String {
    if (step - 1.0).abs() < f32::EPSILON {
        name.to_owned()
    } else {
        format!("{name}:{step}")
    }
}

fn split_direction_text(direction: SplitDirection) -> &'static str {
    match direction {
        SplitDirection::Left => "left",
        SplitDirection::Right => "right",
        SplitDirection::Up => "up",
        SplitDirection::Down => "down",
        SplitDirection::Previous => "previous",
        SplitDirection::Next => "next",
    }
}

/// The config spelling of a key; only keys `parse_key` accepts are bound.
fn key_name(key: GhosttyKey) -> &'static str {
    use GhosttyKey::*;
    match key {
        A => "a",
        B => "b",
        C => "c",
        D => "d",
        E => "e",
        F => "f",
        G => "g",
        H => "h",
        I => "i",
        J => "j",
        K => "k",
        L => "l",
        M => "m",
        N => "n",
        O => "o",
        P => "p",
        Q => "q",
        R => "r",
        S => "s",
        T => "t",
        U => "u",
        V => "v",
        W => "w",
        X => "x",
        Y => "y",
        Z => "z",
        Digit0 => "0",
        Digit1 => "1",
        Digit2 => "2",
        Digit3 => "3",
        Digit4 => "4",
        Digit5 => "5",
        Digit6 => "6",
        Digit7 => "7",
        Digit8 => "8",
        Digit9 => "9",
        Backquote => "backquote",
        Backslash => "backslash",
        BracketLeft => "bracket_left",
        BracketRight => "bracket_right",
        Comma => "comma",
        Equal => "equal",
        Minus => "minus",
        Period => "period",
        Quote => "quote",
        Semicolon => "semicolon",
        Slash => "slash",
        Enter => "enter",
        Tab => "tab",
        Space => "space",
        Backspace => "backspace",
        Delete => "delete",
        Insert => "insert",
        Home => "home",
        End => "end",
        PageUp => "page_up",
        PageDown => "page_down",
        ArrowUp => "arrow_up",
        ArrowDown => "arrow_down",
        ArrowLeft => "arrow_left",
        ArrowRight => "arrow_right",
        Escape => "escape",
        F1 => "f1",
        F2 => "f2",
        F3 => "f3",
        F4 => "f4",
        F5 => "f5",
        F6 => "f6",
        F7 => "f7",
        F8 => "f8",
        F9 => "f9",
        F10 => "f10",
        F11 => "f11",
        F12 => "f12",
        _ => "?",
    }
}

fn color(value: &str) -> Result<Rgb, String> {
    theme::parse_color(value).ok_or_else(|| format!("`{value}` is not a color"))
}

/// Expand `?optional`, `~` and `%VAR%` in a `config-file` value, resolving a
/// relative path against the including file.
fn expand_config_path(value: &str, base: Option<&Path>) -> Result<(PathBuf, bool), String> {
    let (value, optional) = match value.strip_prefix('?') {
        Some(rest) => (rest.trim(), true),
        None => (value.trim(), false),
    };
    if value.is_empty() {
        return Err("`config-file` needs a path".to_owned());
    }
    let expanded = expand_vars(value)?;
    let path = if expanded == "~" {
        home_dir().ok_or_else(|| "`~` needs a home directory".to_owned())?
    } else if let Some(rest) = expanded
        .strip_prefix("~/")
        .or_else(|| expanded.strip_prefix("~\\"))
    {
        home_dir()
            .ok_or_else(|| "`~` needs a home directory".to_owned())?
            .join(rest)
    } else {
        PathBuf::from(&expanded)
    };
    let path = if path.is_absolute() {
        path
    } else {
        match base.and_then(Path::parent) {
            Some(dir) => dir.join(path),
            None => path,
        }
    };
    Ok((path, optional))
}

fn expand_vars(value: &str) -> Result<String, String> {
    let mut out = String::new();
    let mut rest = value;
    while let Some(start) = rest.find('%') {
        out.push_str(&rest[..start]);
        let after = &rest[start + 1..];
        let Some(end) = after.find('%') else {
            out.push_str(&rest[start..]);
            return Ok(out);
        };
        let name = &after[..end];
        if name.is_empty() {
            out.push_str("%%");
        } else {
            let var =
                std::env::var_os(name).ok_or_else(|| format!("unknown variable `%{name}%`"))?;
            out.push_str(&var.to_string_lossy());
        }
        rest = &after[end + 1..];
    }
    out.push_str(rest);
    Ok(out)
}

fn home_dir() -> Option<PathBuf> {
    std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(PathBuf::from)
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

/// `light:X,dark:Y`; `None` when the value names one theme.
fn parse_theme_pair(value: &str) -> Result<Option<(String, String)>, String> {
    let mut light = None;
    let mut dark = None;
    let mut seen = false;
    for part in value.split(',') {
        let part = part.trim();
        if let Some(name) = part.strip_prefix("light:") {
            light = Some(name.trim().to_owned());
            seen = true;
        } else if let Some(name) = part.strip_prefix("dark:") {
            dark = Some(name.trim().to_owned());
            seen = true;
        } else if seen || value.contains(':') {
            return Err(format!("`{value}` is not light:NAME,dark:NAME"));
        }
    }
    if !seen {
        return Ok(None);
    }
    match (light, dark) {
        (Some(light), Some(dark)) if !light.is_empty() && !dark.is_empty() => {
            Ok(Some((light, dark)))
        }
        _ => Err(format!("`{value}` needs both light:NAME and dark:NAME")),
    }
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

fn parse_save_state(value: &str) -> Result<bool, String> {
    match value {
        "always" => Ok(true),
        "never" => Ok(false),
        _ => Err(format!("`{value}` is not `always` or `never`")),
    }
}

fn parse_opacity(value: &str) -> Result<f32, String> {
    let number: f32 = value
        .parse()
        .map_err(|_| format!("`{value}` is not a number"))?;
    if number.is_finite() && (0.0..=1.0).contains(&number) {
        Ok(number)
    } else {
        Err(format!("`{value}` is not between 0 and 1"))
    }
}

fn parse_background_image(value: &str) -> Result<PathBuf, String> {
    let trimmed = value.trim();
    let unquoted = trimmed
        .strip_prefix('"')
        .and_then(|rest| rest.strip_suffix('"'))
        .unwrap_or(trimmed);
    if unquoted.is_empty() {
        return Err("`background-image` needs a path".to_owned());
    }
    Ok(PathBuf::from(unquoted))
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
    let (global, trigger) = match trigger.trim().strip_prefix("global:") {
        Some(rest) => (true, rest.trim()),
        None => (false, trigger.trim()),
    };
    let (mods, key) = parse_trigger(trigger)?;
    if action.trim() == "unbind" {
        config.bindings.retain(|binding| {
            binding.key != key || binding.mods != mods || binding.global != global
        });
        return Ok(());
    }
    let action = parse_action(action.trim())?;
    if global && action != Action::ToggleQuickTerminal {
        return Err("only `toggle_quick_terminal` can be bound globally".to_owned());
    }
    config
        .bindings
        .retain(|binding| binding.key != key || binding.mods != mods || binding.global != global);
    if global {
        config
            .bindings
            .retain(|binding| binding.action != Action::ToggleQuickTerminal);
    }
    config.bindings.push(Binding {
        mods,
        key,
        action,
        global,
    });
    Ok(())
}

/// Parse a trigger such as `ctrl+shift+a` into modifiers and key.
pub fn parse_trigger(trigger: &str) -> Result<(GhosttyMods, GhosttyKey), String> {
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
        ("toggle_agent_mode", None) => Ok(Action::ToggleAgentMode),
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
        ("reload_config", None) => Ok(Action::ReloadConfig),
        ("toggle_quick_terminal", None) => Ok(Action::ToggleQuickTerminal),
        ("show_extensions", None) => Ok(Action::ShowExtensions),
        ("extension", Some(name)) => {
            crate::extension::parse_surface_name(name)?;
            Ok(Action::Extension(name.to_owned()))
        }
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
        "backquote" | "grave" => GhosttyKey::Backquote,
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
        bind(ctrl, C, Action::Copy),
        bind(ctrl | shift, C, Action::Copy),
        bind(ctrl, Insert, Action::Copy),
        bind(ctrl | shift, V, Action::Paste),
        bind(ctrl, V, Action::Paste),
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
        bind(ctrl | shift, A, Action::ToggleAgentMode),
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
        bind(ctrl | shift, X, Action::ShowExtensions),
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
        bind(ctrl | shift, Comma, Action::ReloadConfig),
        Binding {
            mods: ctrl,
            key: Backquote,
            action: Action::ToggleQuickTerminal,
            global: true,
        },
    ]
}

fn bind(mods: GhosttyMods, key: GhosttyKey, action: Action) -> Binding {
    Binding {
        mods,
        key,
        action,
        global: false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn update_check_defaults_and_overrides() {
        let config = Config::default();
        assert!(config.update_check);
        assert!(!config.auto_update);
        assert_eq!(config.update_url, DEFAULT_UPDATE_URL);

        let (config, errors) = Config::parse(
            "update-check = false\nauto-update = true\nupdate-url = https://example.com/latest\n",
        );
        assert!(errors.is_empty(), "{errors:?}");
        assert!(!config.update_check);
        assert!(config.auto_update);
        assert_eq!(config.update_url, "https://example.com/latest");
    }

    #[test]
    fn bad_update_settings_are_reported() {
        let (config, errors) =
            Config::parse("update-check = sometimes\nauto-update = maybe\nupdate-url = ftp://x\n");
        assert!(config.update_check);
        assert!(!config.auto_update);
        assert_eq!(config.update_url, DEFAULT_UPDATE_URL);
        assert_eq!(errors.len(), 3, "{errors:?}");
    }

    #[test]
    fn defaults_cover_paste_and_copy() {
        let config = Config::default();
        assert_eq!(
            config.action_for(GhosttyKey::V, GHOSTTY_MODS_CTRL | GHOSTTY_MODS_SHIFT),
            Some(Action::Paste)
        );
        assert_eq!(
            config.action_for(GhosttyKey::V, GHOSTTY_MODS_CTRL),
            Some(Action::Paste)
        );
        assert_eq!(
            config.action_for(GhosttyKey::C, GHOSTTY_MODS_CTRL),
            Some(Action::Copy)
        );
        assert_eq!(
            config.action_for(GhosttyKey::C, GHOSTTY_MODS_CTRL | GHOSTTY_MODS_SHIFT),
            Some(Action::Copy)
        );
        assert_eq!(
            config.action_for(GhosttyKey::Insert, GHOSTTY_MODS_CTRL),
            Some(Action::Copy)
        );
    }

    #[test]
    fn ctrl_c_can_be_unbound_or_rebound() {
        let (config, errors) = Config::parse("keybind = ctrl+c=unbind");
        assert!(errors.is_empty(), "{errors:?}");
        assert_eq!(config.action_for(GhosttyKey::C, GHOSTTY_MODS_CTRL), None);
        assert_eq!(
            config.action_for(GhosttyKey::C, GHOSTTY_MODS_CTRL | GHOSTTY_MODS_SHIFT),
            Some(Action::Copy)
        );

        let (config, errors) = Config::parse("keybind = ctrl+c=paste_from_clipboard");
        assert!(errors.is_empty(), "{errors:?}");
        assert_eq!(
            config.action_for(GhosttyKey::C, GHOSTTY_MODS_CTRL),
            Some(Action::Paste)
        );
    }

    #[test]
    fn a_keybind_can_unbind_a_default() {
        let (config, errors) = Config::parse("keybind = ctrl+v=unbind");
        assert!(errors.is_empty(), "{errors:?}");
        assert_eq!(config.action_for(GhosttyKey::V, GHOSTTY_MODS_CTRL), None);
        assert_eq!(
            config.action_for(GhosttyKey::V, GHOSTTY_MODS_CTRL | GHOSTTY_MODS_SHIFT),
            Some(Action::Paste)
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
        assert_eq!(config.padding(), (4, 4));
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
    fn theme_then_color_lines_override_the_theme() {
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
        assert_eq!(config.padding(), (3, 3));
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
            config.action_for(GhosttyKey::A, ctrl_shift),
            Some(Action::ToggleAgentMode)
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

    #[test]
    fn reload_config_is_bound_to_ctrl_shift_comma() {
        let config = Config::default();
        assert_eq!(
            config.action_for(GhosttyKey::Comma, GHOSTTY_MODS_CTRL | GHOSTTY_MODS_SHIFT),
            Some(Action::ReloadConfig)
        );
        let (config, errors) = Config::parse("keybind = ctrl+shift+comma=reload_config\n");
        assert!(errors.is_empty(), "{errors:?}");
        assert_eq!(
            config.action_for(GhosttyKey::Comma, GHOSTTY_MODS_CTRL | GHOSTTY_MODS_SHIFT),
            Some(Action::ReloadConfig)
        );
    }

    /// A unique temp directory for the include tests.
    struct TempDir(PathBuf);

    impl TempDir {
        fn new(name: &str) -> TempDir {
            let dir =
                std::env::temp_dir().join(format!("tking-config-{}-{name}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).expect("temp dir");
            TempDir(dir)
        }

        fn write(&self, name: &str, text: &str) -> PathBuf {
            let path = self.0.join(name);
            std::fs::write(&path, text).expect("write config");
            path
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn a_config_file_includes_another_relative_to_itself() {
        let dir = TempDir::new("chain");
        let child = dir.write("child.conf", "font-size = 21\ntheme = nord\n");
        let root = dir.write(
            "config",
            "font-family = Consolas\nconfig-file = child.conf\n",
        );

        let load = ConfigLoad::load(&root);
        assert!(load.errors.is_empty(), "{:?}", load.errors);
        assert_eq!(load.config.font_size, 21.0);
        assert_eq!(load.config.theme.name, "nord");
        assert_eq!(load.config.font_families, ["Consolas"]);
        assert_eq!(load.files.len(), 2);
        assert_eq!(load.files[1], child);
        assert_eq!(load.watched, [root, child]);
    }

    #[test]
    fn an_optional_include_may_be_missing() {
        let dir = TempDir::new("optional");
        let root = dir.write("config", "config-file = ?missing.conf\nfont-size = 12\n");
        let load = ConfigLoad::load(&root);
        assert!(load.errors.is_empty(), "{:?}", load.errors);
        assert_eq!(load.config.font_size, 12.0);
        assert_eq!(load.files.len(), 1);
        assert_eq!(load.watched, [root, dir.0.join("missing.conf")]);
    }

    #[test]
    fn a_missing_include_is_an_error_at_its_line() {
        let dir = TempDir::new("missing");
        let root = dir.write("config", "font-size = 12\nconfig-file = missing.conf\n");
        let load = ConfigLoad::load(&root);
        assert_eq!(load.errors.len(), 1);
        assert_eq!(load.errors[0].line, 2);
        assert_eq!(load.errors[0].file.as_deref(), Some(root.as_path()));
        assert_eq!(load.watched, [root, dir.0.join("missing.conf")]);
    }

    #[test]
    fn a_missing_root_is_still_watched() {
        let dir = TempDir::new("absent");
        let root = dir.0.join("config");
        let load = ConfigLoad::load(&root);
        assert_eq!(load.errors.len(), 1);
        assert!(load.files.is_empty());
        assert_eq!(load.watched, [root]);
    }

    #[test]
    fn a_cycle_is_reported_and_does_not_hang() {
        let dir = TempDir::new("cycle");
        let a = dir.write("a.conf", "config-file = b.conf\nfont-size = 13\n");
        let b = dir.write("b.conf", "config-file = a.conf\n");
        let load = ConfigLoad::load(&a);
        assert_eq!(load.errors.len(), 1, "{:?}", load.errors);
        assert!(
            load.errors[0].message.contains("cycle"),
            "{:?}",
            load.errors
        );
        assert_eq!(load.config.font_size, 13.0);
        assert_eq!(load.files.len(), 2);
        assert_eq!(load.watched, [a, b]);
    }

    #[test]
    fn an_error_in_an_include_names_its_file() {
        let dir = TempDir::new("named");
        let child = dir.write("child.conf", "# ok\nwhat = 1\n");
        let root = dir.write("config", "config-file = child.conf\n");
        let load = ConfigLoad::load(&root);
        assert_eq!(load.errors.len(), 1);
        assert_eq!(load.errors[0].file.as_deref(), Some(child.as_path()));
        assert_eq!(load.errors[0].line, 2);
        let text = load.errors[0].to_string();
        assert!(text.starts_with(&child.display().to_string()), "{text}");
        assert_eq!(load.watched, [root, child]);
    }

    #[test]
    fn a_config_file_line_is_rejected_in_memory() {
        let (_, errors) = Config::parse("config-file = other.conf\n");
        assert_eq!(errors.len(), 1);
    }

    #[test]
    fn a_theme_line_wins_over_colors_before_it() {
        let (config, errors) = Config::parse("background = #000000\ntheme = nord\n");
        assert!(errors.is_empty(), "{errors:?}");
        assert_eq!(
            config.theme.background,
            theme::builtin("nord").unwrap().background
        );
    }

    #[test]
    fn a_color_line_wins_over_a_theme_before_it() {
        let (config, errors) = Config::parse("theme = nord\nbackground = #000000\n");
        assert!(errors.is_empty(), "{errors:?}");
        assert_eq!(
            config.theme.background,
            theme::parse_color("#000000").unwrap()
        );
        assert_eq!(
            config.theme.foreground,
            theme::builtin("nord").unwrap().foreground
        );
    }

    #[test]
    fn a_theme_pair_resolves_by_system_theme() {
        let (mut config, errors) =
            Config::parse("theme = light:catppuccin-latte,dark:catppuccin-mocha\n");
        assert!(errors.is_empty(), "{errors:?}");
        assert_eq!(config.theme.name, "catppuccin-latte");
        assert_eq!(
            config
                .theme_pair
                .as_ref()
                .map(|(light, dark)| (light.as_str(), dark.as_str())),
            Some(("catppuccin-latte", "catppuccin-mocha"))
        );
        config.resolve_system_theme(true);
        assert_eq!(config.theme.name, "catppuccin-mocha");
        config.resolve_system_theme(false);
        assert_eq!(config.theme.name, "catppuccin-latte");
    }

    #[test]
    fn a_pair_keeps_the_color_lines_after_it() {
        let (mut config, errors) = Config::parse(
            "theme = light:catppuccin-latte,dark:catppuccin-mocha\nbackground = #010203\n",
        );
        assert!(errors.is_empty(), "{errors:?}");
        config.resolve_system_theme(true);
        assert_eq!(
            config.theme.background,
            theme::parse_color("#010203").unwrap()
        );
    }

    #[test]
    fn a_bad_theme_pair_is_reported() {
        let (config, errors) = Config::parse("theme = light:nord\n");
        assert_eq!(errors.len(), 1, "{errors:?}");
        assert!(config.theme_pair.is_none());
        let (_, errors) = Config::parse("theme = light:nord,dark:neon\n");
        assert_eq!(errors.len(), 1, "{errors:?}");
    }

    #[test]
    fn window_state_and_session_restore_default_on_and_parse() {
        let config = Config::default();
        assert!(config.save_window_state);
        assert!(config.session_restore);
        let (config, errors) =
            Config::parse("window-save-state = never\nsession-restore = false\n");
        assert!(errors.is_empty(), "{errors:?}");
        assert!(!config.save_window_state);
        assert!(!config.session_restore);
        assert!(config.scrollbar);
        let (config, errors) = Config::parse("scrollbar = false\n");
        assert!(errors.is_empty(), "{errors:?}");
        assert!(!config.scrollbar);
        let (_, errors) = Config::parse("window-save-state = sometimes\nsession-restore = maybe\n");
        assert_eq!(errors.len(), 2, "{errors:?}");
    }

    #[test]
    fn global_quick_terminal_binding_defaults_and_parses() {
        let config = Config::default();
        assert!(config.quick_terminal_autohide);
        assert!(
            config
                .bindings
                .iter()
                .any(|binding| binding.global && binding.action == Action::ToggleQuickTerminal)
        );
        assert_eq!(
            config.action_for(GhosttyKey::Backquote, GHOSTTY_MODS_CTRL),
            None
        );
        let (config, errors) = Config::parse(
            "quick-terminal-autohide = false\nkeybind = global:alt+grave=toggle_quick_terminal\n",
        );
        assert!(errors.is_empty(), "{errors:?}");
        assert!(!config.quick_terminal_autohide);
        let global: Vec<_> = config
            .bindings
            .iter()
            .filter(|binding| binding.global)
            .collect();
        assert_eq!(global.len(), 1);
        assert_eq!(global[0].key, GhosttyKey::Backquote);
        assert_eq!(global[0].mods, GHOSTTY_MODS_ALT);
        assert_eq!(
            config.action_for(GhosttyKey::Backquote, GHOSTTY_MODS_ALT),
            None
        );
        let text = config.to_text();
        assert!(
            text.contains("keybind = global:alt+backquote=toggle_quick_terminal"),
            "{text}"
        );
        assert!(text.contains("quick-terminal-autohide = false"), "{text}");
        let (_, errors) = Config::parse("keybind = global:ctrl+t=new_tab\n");
        assert_eq!(errors.len(), 1, "{errors:?}");
    }

    #[test]
    fn background_settings_parse_and_reject_bad_values() {
        let config = Config::default();
        assert_eq!(config.background_opacity, 0.94);
        assert!(config.background_blur);
        assert!(config.background_image.is_none());
        assert_eq!(config.background_image_opacity, 1.0);

        let (config, errors) = Config::parse(
            "background-opacity = 0.75\nbackground-blur = false\nbackground-image = \"C:\\Pictures\\bg.png\"\nbackground-image-opacity = 0.4\n",
        );
        assert!(errors.is_empty(), "{errors:?}");
        assert_eq!(config.background_opacity, 0.75);
        assert!(!config.background_blur);
        assert_eq!(
            config.background_image.as_deref(),
            Some(std::path::Path::new("C:\\Pictures\\bg.png"))
        );
        assert_eq!(config.background_image_opacity, 0.4);

        let (_, errors) = Config::parse(
            "background-opacity = 1.5\nbackground-blur = maybe\nbackground-image = \"\"\nbackground-image-opacity = -0.1\n",
        );
        assert_eq!(errors.len(), 4, "{errors:?}");
    }

    #[test]
    fn to_text_round_trips_through_parse() {
        let text = "\
theme = light:catppuccin-latte,dark:catppuccin-mocha
background = #010203
palette = 3 = #aabbcc
font-family = Cascadia Mono, Consolas
font-family-bold = Cascadia Code
font-feature = -calt, +ss01
font-size = 17.5
title = my shell
title-from-shell = true
command = pwsh -NoLogo -WorkingDirectory \"C:\\Program Files\\x\"
window-padding-x = 3
window-padding-y = 7
scrollback-lines = 4000
scrollbar = false
background-opacity = 0.5
background-blur = true
animations = false
background-image = C:\\bg.png
background-image-opacity = 0.3
window-save-state = never
session-restore = false
update-check = false
auto-update = true
update-url = https://example.com/latest
extension-catalog = https://example.com/index.json
cursor-style = underline
cursor-blink = true
confirm-close-surface = false
clipboard-read = allow
clipboard-write = deny
kitty-image-protocol = disabled
shell-integration = false
desktop-notifications = false
progress-style = false
bell = none
notify-on-command-finish = always
notify-on-command-finish-after = 250ms
keybind = ctrl+shift+t=new_tab
keybind = ctrl+shift+o=new_split:down
keybind = alt+shift+right=resize_split:right,4
keybind = ctrl+shift+up=jump_to_prompt:-2
keybind = ctrl+shift+x=show_extensions
keybind = ctrl+alt+a=extension:agent.chat
";
        let (config, errors) = Config::parse(text);
        assert!(errors.is_empty(), "{errors:?}");
        assert_eq!(config.padding(), (3, 7));
        assert!(!config.animations);
        let printed = config.to_text();
        let (again, errors) = Config::parse(&printed);
        assert!(errors.is_empty(), "{errors:?}\n{printed}");
        assert_eq!(again, config, "{printed}");
    }

    #[test]
    fn to_text_round_trips_the_defaults() {
        let config = Config::default();
        assert_eq!(config.padding(), (26, 4));
        let printed = config.to_text();
        let (again, errors) = Config::parse(&printed);
        assert!(errors.is_empty(), "{errors:?}\n{printed}");
        assert_eq!(again, config, "{printed}");
    }

    #[test]
    fn extension_catalog_and_actions_parse() {
        let config = Config::default();
        assert_eq!(config.extension_catalog, DEFAULT_EXTENSION_CATALOG);
        let show_extensions =
            config.action_for(GhosttyKey::X, GHOSTTY_MODS_CTRL | GHOSTTY_MODS_SHIFT);
        assert_eq!(show_extensions, Some(Action::ShowExtensions));

        let (config, errors) = Config::parse(
            "keybind = ctrl+alt+a=extension:agent\nkeybind = ctrl+alt+b=extension:agent.chat\nkeybind = ctrl+alt+c=extension:Bad\n",
        );
        assert_eq!(errors.len(), 1, "{errors:?}");
        assert_eq!(
            config.action_for(GhosttyKey::A, GHOSTTY_MODS_CTRL | GHOSTTY_MODS_ALT),
            Some(Action::Extension("agent".to_owned()))
        );
        assert_eq!(
            config.action_for(GhosttyKey::B, GHOSTTY_MODS_CTRL | GHOSTTY_MODS_ALT),
            Some(Action::Extension("agent.chat".to_owned()))
        );
        assert_eq!(
            config.action_for(GhosttyKey::C, GHOSTTY_MODS_CTRL | GHOSTTY_MODS_ALT),
            None
        );

        let (_, errors) = Config::parse("extension-catalog = ftp://example.com/index.json\n");
        assert_eq!(errors.len(), 1, "{errors:?}");
    }
}
