//! Color themes: the built-in catalog, user theme files and hex parsing.

use std::fmt;
use std::path::PathBuf;

use tking_vt_sys::Rgb;

/// The theme used when the config does not name one.
pub const DEFAULT_THEME: &str = "tking-glass";

include!(concat!(env!("OUT_DIR"), "/builtin_themes.rs"));

/// One complete look: base colors, selection colors and the 16 ANSI colors.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Theme {
    pub name: String,
    pub background: Rgb,
    pub foreground: Rgb,
    pub cursor: Rgb,
    pub cursor_text: Rgb,
    pub selection_background: Rgb,
    pub selection_foreground: Rgb,
    pub ansi: [Rgb; 16],
}

impl Theme {
    /// Override one of the 16 ANSI colors; `None` for an index outside 0-15.
    pub fn set_ansi(&mut self, index: usize, color: Rgb) -> Option<()> {
        *self.ansi.get_mut(index)? = color;
        Some(())
    }

    /// Whether the background is dark enough for a dark title bar.
    pub fn is_dark(&self) -> bool {
        let background = self.background;
        let luminance = 0.2126 * background.r as f32
            + 0.7152 * background.g as f32
            + 0.0722 * background.b as f32;
        luminance < 128.0
    }
}

impl fmt::Display for Theme {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.name)
    }
}

const fn rgb(hex: u32) -> Rgb {
    Rgb {
        r: (hex >> 16) as u8,
        g: (hex >> 8) as u8,
        b: hex as u8,
    }
}

/// The Dracula colors used for keys a theme file does not set.
fn base(name: &str) -> Theme {
    Theme {
        name: name.to_owned(),
        background: rgb(0x282a36),
        foreground: rgb(0xf8f8f2),
        cursor: rgb(0xf8f8f2),
        cursor_text: rgb(0x282a36),
        selection_background: rgb(0x44475a),
        selection_foreground: rgb(0xffffff),
        ansi: [
            0x21222c, 0xff5555, 0x50fa7b, 0xf1fa8c, 0xbd93f9, 0xff79c6, 0x8be9fd, 0xf8f8f2,
            0x6272a4, 0xff6e6e, 0x69ff94, 0xffffa5, 0xd6acff, 0xff92df, 0xa4ffff, 0xffffff,
        ]
        .map(rgb),
    }
}

/// Every built-in theme name, sorted.
pub fn builtin_names() -> Vec<String> {
    FILES.iter().map(|(name, _)| (*name).to_owned()).collect()
}

/// Look up a built-in theme by name (case-insensitive, `_` and ` ` equal `-`).
pub fn builtin(name: &str) -> Option<Theme> {
    let key = normalize(name);
    let (name, text) = FILES.iter().find(|(name, _)| *name == key)?;
    parse_theme(name, text).ok()
}

/// Parse a Ghostty theme file; keys it omits keep the Dracula values.
pub fn parse_theme(name: &str, text: &str) -> Result<Theme, String> {
    let mut theme = base(name);
    for (index, raw) in text.lines().enumerate() {
        let line = index + 1;
        let raw = raw.trim();
        if raw.is_empty() || raw.starts_with('#') {
            continue;
        }
        let Some((key, value)) = raw.split_once('=') else {
            return Err(format!("line {line}: expected key = value"));
        };
        let key = key.trim();
        let value = value.trim();
        let color =
            || parse_color(value).ok_or_else(|| format!("line {line}: `{value}` is not a color"));
        match key {
            "background" => theme.background = color()?,
            "foreground" => theme.foreground = color()?,
            "cursor-color" => theme.cursor = color()?,
            "cursor-text" => theme.cursor_text = color()?,
            "selection-background" => theme.selection_background = color()?,
            "selection-foreground" => theme.selection_foreground = color()?,
            "palette" => {
                let (index, value) = value
                    .split_once('=')
                    .ok_or_else(|| format!("line {line}: `{value}` is not index=color"))?;
                let index: usize = index
                    .trim()
                    .parse()
                    .map_err(|_| format!("line {line}: `{index}` is not a palette index"))?;
                let color = parse_color(value.trim())
                    .ok_or_else(|| format!("line {line}: `{value}` is not a color"))?;
                theme
                    .set_ansi(index, color)
                    .ok_or_else(|| format!("line {line}: palette index {index} is outside 0-15"))?;
            }
            other => return Err(format!("line {line}: unknown theme key `{other}`")),
        }
    }
    Ok(theme)
}

/// `%APPDATA%\tking\themes`.
pub fn user_theme_dir() -> Option<PathBuf> {
    std::env::var_os("APPDATA").map(|dir| PathBuf::from(dir).join("tking").join("themes"))
}

/// Read the user theme whose file name matches `name`.
pub fn user_theme(name: &str) -> Result<Option<Theme>, String> {
    let Some(dir) = user_theme_dir() else {
        return Ok(None);
    };
    let Ok(entries) = std::fs::read_dir(&dir) else {
        return Ok(None);
    };
    let key = normalize(name);
    for entry in entries.flatten() {
        let path = entry.path();
        let extension = path.extension().and_then(|ext| ext.to_str());
        if extension.is_some_and(|ext| !ext.eq_ignore_ascii_case("conf")) {
            continue;
        }
        let Some(stem) = path.file_stem().and_then(|stem| stem.to_str()) else {
            continue;
        };
        if normalize(stem) != key {
            continue;
        }
        let text = std::fs::read_to_string(&path)
            .map_err(|err| format!("cannot read {}: {err}", path.display()))?;
        let theme =
            parse_theme(&key, &text).map_err(|message| format!("{}: {message}", path.display()))?;
        return Ok(Some(theme));
    }
    Ok(None)
}

/// The user theme names, sorted.
pub fn user_names() -> Vec<String> {
    let Some(dir) = user_theme_dir() else {
        return Vec::new();
    };
    let Ok(entries) = std::fs::read_dir(&dir) else {
        return Vec::new();
    };
    let mut names: Vec<String> = entries
        .flatten()
        .filter_map(|entry| {
            let path = entry.path();
            let extension = path.extension().and_then(|ext| ext.to_str());
            if extension.is_some_and(|ext| !ext.eq_ignore_ascii_case("conf")) {
                return None;
            }
            path.file_stem()
                .and_then(|stem| stem.to_str())
                .map(normalize)
        })
        .collect();
    names.sort();
    names.dedup();
    names
}

/// Look up a theme a config may name: a user theme first, then the catalog.
pub fn lookup(name: &str) -> Option<Theme> {
    match user_theme(name) {
        Ok(Some(theme)) => Some(theme),
        _ => builtin(name),
    }
}

/// Resolve a theme name, naming a broken user theme file.
pub fn resolve(name: &str) -> Result<Theme, String> {
    match user_theme(name)? {
        Some(theme) => Ok(theme),
        None => builtin(name).ok_or_else(|| format!("unknown theme `{name}` (try --list-themes)")),
    }
}

fn normalize(name: &str) -> String {
    name.trim().to_ascii_lowercase().replace(['_', ' '], "-")
}

/// Parse `#rgb`, `#rrggbb` or the same without the leading `#`.
pub fn parse_color(text: &str) -> Option<Rgb> {
    let text = text.trim();
    let hex = text.strip_prefix('#').unwrap_or(text);
    if !hex.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return None;
    }
    match hex.len() {
        3 => {
            let mut digits = hex.chars().map(|ch| ch.to_digit(16));
            let r = digits.next()?? as u8;
            let g = digits.next()?? as u8;
            let b = digits.next()?? as u8;
            Some(Rgb {
                r: r * 17,
                g: g * 17,
                b: b * 17,
            })
        }
        6 => {
            let value = u32::from_str_radix(hex, 16).ok()?;
            Some(rgb(value))
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_advertised_theme_resolves() {
        for name in builtin_names() {
            let theme = builtin(&name).unwrap_or_else(|| panic!("{name} is missing"));
            assert_eq!(theme.name, name);
        }
    }

    #[test]
    fn theme_lookup_ignores_case_and_separator_style() {
        assert_eq!(
            builtin("Catppuccin_Mocha").map(|theme| theme.name),
            Some("catppuccin-mocha".to_owned())
        );
        assert_eq!(
            builtin("Catppuccin Mocha").map(|theme| theme.name),
            Some("catppuccin-mocha".to_owned())
        );
        assert_eq!(builtin("no-such-theme"), None);
    }

    #[test]
    fn the_default_theme_exists_and_is_dark() {
        let theme = builtin(DEFAULT_THEME).expect("default theme");
        let luminance = |color: Rgb| {
            0.2126 * color.r as f32 + 0.7152 * color.g as f32 + 0.0722 * color.b as f32
        };
        assert!(luminance(theme.background) < 64.0);
        assert!(luminance(theme.foreground) > 128.0);
    }

    #[test]
    fn the_catalog_is_the_sixty_odd_ghostty_files() {
        let names = builtin_names();
        assert!(names.len() >= 60, "{} themes", names.len());
        assert!(names.contains(&"dracula".to_owned()));
        assert!(names.contains(&"catppuccin-mocha".to_owned()));
        assert!(names.contains(&"one-dark".to_owned()));
        assert!(names.contains(&"tokyo-night".to_owned()));
        assert!(names.contains(&"solarized-dark".to_owned()));
        assert!(names.windows(2).all(|pair| pair[0] < pair[1]), "sorted");
    }

    #[test]
    fn latte_is_light_and_dracula_is_dark() {
        assert!(!builtin("catppuccin-latte").unwrap().is_dark());
        assert!(builtin("dracula").unwrap().is_dark());
        assert!(builtin("nord").unwrap().is_dark());
    }

    #[test]
    fn ansi_overrides_stay_in_range() {
        let mut theme = builtin(DEFAULT_THEME).unwrap();
        let red = Rgb { r: 1, g: 2, b: 3 };
        assert_eq!(theme.set_ansi(1, red), Some(()));
        assert_eq!(theme.ansi[1], red);
        assert_eq!(theme.set_ansi(16, red), None);
    }

    #[test]
    fn parses_hex_colors_in_both_forms() {
        assert_eq!(
            parse_color("#1e1e2e"),
            Some(Rgb {
                r: 0x1e,
                g: 0x1e,
                b: 0x2e
            })
        );
        assert_eq!(
            parse_color("f80"),
            Some(Rgb {
                r: 0xff,
                g: 0x88,
                b: 0x00
            })
        );
        assert_eq!(parse_color("#12345"), None);
        assert_eq!(parse_color("nope"), None);
        assert_eq!(parse_color("#gggggg"), None);
    }

    #[test]
    fn a_theme_file_keeps_the_base_for_keys_it_omits() {
        let theme = parse_theme("mine", "background = #010203\n").expect("theme");
        assert_eq!(theme.name, "mine");
        assert_eq!(theme.background, parse_color("#010203").unwrap());
        assert_eq!(theme.foreground, base("x").foreground);
        assert_eq!(theme.ansi[15], base("x").ansi[15]);
    }

    #[test]
    fn a_theme_file_parses_palette_entries_and_cursor_text() {
        let theme = parse_theme(
            "mine",
            "palette = 1=#aabbcc\ncursor-text = #ffffff\nselection-background = #123456\n",
        )
        .expect("theme");
        assert_eq!(theme.ansi[1], parse_color("#aabbcc").unwrap());
        assert_eq!(theme.cursor_text, parse_color("#ffffff").unwrap());
        assert_eq!(theme.selection_background, parse_color("#123456").unwrap());
    }

    #[test]
    fn a_bad_theme_file_names_its_line() {
        let message = parse_theme("mine", "background = nope\n").expect_err("bad color");
        assert!(message.starts_with("line 1:"), "{message}");
        let message = parse_theme("mine", "what = #000000\n").expect_err("bad key");
        assert!(message.contains("unknown theme key"), "{message}");
        let message = parse_theme("mine", "palette = 16=#000000\n").expect_err("bad index");
        assert!(message.contains("outside 0-15"), "{message}");
    }
}
