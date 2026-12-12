//! Built-in color themes and hex color parsing.

use std::fmt;

use tking_vt_sys::Rgb;

/// The theme used when the config does not name one.
pub const DEFAULT_THEME: &str = "catppuccin-mocha";

/// Names accepted by `theme = ...`, in menu order.
pub const THEME_NAMES: &[&str] = &[
    "catppuccin-mocha",
    "catppuccin-latte",
    "tokyo-night",
    "dracula",
    "nord",
    "gruvbox-dark",
    "solarized-dark",
    "one-dark",
];

/// One complete look: base colors, selection colors and the 16 ANSI colors.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Theme {
    pub name: String,
    pub background: Rgb,
    pub foreground: Rgb,
    pub cursor: Rgb,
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

fn theme(
    name: &str,
    background: u32,
    foreground: u32,
    cursor: u32,
    selection_background: u32,
    selection_foreground: u32,
    ansi: [u32; 16],
) -> Theme {
    Theme {
        name: name.to_owned(),
        background: rgb(background),
        foreground: rgb(foreground),
        cursor: rgb(cursor),
        selection_background: rgb(selection_background),
        selection_foreground: rgb(selection_foreground),
        ansi: ansi.map(rgb),
    }
}

/// Look up a built-in theme by name (case-insensitive, `_` equals `-`).
pub fn builtin(name: &str) -> Option<Theme> {
    let key = name.trim().to_ascii_lowercase().replace('_', "-");
    Some(match key.as_str() {
        "catppuccin-mocha" => theme(
            "catppuccin-mocha",
            0x1e1e2e,
            0xcdd6f4,
            0xf5e0dc,
            0x585b70,
            0xcdd6f4,
            [
                0x45475a, 0xf38ba8, 0xa6e3a1, 0xf9e2af, 0x89b4fa, 0xf5c2e7, 0x94e2d5, 0xbac2de,
                0x585b70, 0xf38ba8, 0xa6e3a1, 0xf9e2af, 0x89b4fa, 0xf5c2e7, 0x94e2d5, 0xa6adc8,
            ],
        ),
        "catppuccin-latte" => theme(
            "catppuccin-latte",
            0xeff1f5,
            0x4c4f69,
            0xdc8a78,
            0xccd0da,
            0x4c4f69,
            [
                0x5c5f77, 0xd20f39, 0x40a02b, 0xdf8e1d, 0x1e66f5, 0xea76cb, 0x179299, 0xacb0be,
                0x6c6f85, 0xd20f39, 0x40a02b, 0xdf8e1d, 0x1e66f5, 0xea76cb, 0x179299, 0xbcc0cc,
            ],
        ),
        "tokyo-night" => theme(
            "tokyo-night",
            0x1a1b26,
            0xc0caf5,
            0xc0caf5,
            0x283457,
            0xc0caf5,
            [
                0x15161e, 0xf7768e, 0x9ece6a, 0xe0af68, 0x7aa2f7, 0xbb9af7, 0x7dcfff, 0xa9b1d6,
                0x414868, 0xf7768e, 0x9ece6a, 0xe0af68, 0x7aa2f7, 0xbb9af7, 0x7dcfff, 0xc0caf5,
            ],
        ),
        "dracula" => theme(
            "dracula",
            0x282a36,
            0xf8f8f2,
            0xf8f8f2,
            0x44475a,
            0xf8f8f2,
            [
                0x21222c, 0xff5555, 0x50fa7b, 0xf1fa8c, 0xbd93f9, 0xff79c6, 0x8be9fd, 0xf8f8f2,
                0x6272a4, 0xff6e6e, 0x69ff94, 0xffffa5, 0xd6acff, 0xff92df, 0xa4ffff, 0xffffff,
            ],
        ),
        "nord" => theme(
            "nord",
            0x2e3440,
            0xd8dee9,
            0xd8dee9,
            0x4c566a,
            0xd8dee9,
            [
                0x3b4252, 0xbf616a, 0xa3be8c, 0xebcb8b, 0x81a1c1, 0xb48ead, 0x88c0d0, 0xe5e9f0,
                0x4c566a, 0xbf616a, 0xa3be8c, 0xebcb8b, 0x81a1c1, 0xb48ead, 0x8fbcbb, 0xeceff4,
            ],
        ),
        "gruvbox-dark" => theme(
            "gruvbox-dark",
            0x282828,
            0xebdbb2,
            0xebdbb2,
            0x504945,
            0xebdbb2,
            [
                0x282828, 0xcc241d, 0x98971a, 0xd79921, 0x458588, 0xb16286, 0x689d6a, 0xa89984,
                0x928374, 0xfb4934, 0xb8bb26, 0xfabd2f, 0x83a598, 0xd3869b, 0x8ec07c, 0xebdbb2,
            ],
        ),
        "solarized-dark" => theme(
            "solarized-dark",
            0x002b36,
            0x839496,
            0x839496,
            0x073642,
            0x839496,
            [
                0x073642, 0xdc322f, 0x859900, 0xb58900, 0x268bd2, 0xd33682, 0x2aa198, 0xeee8d5,
                0x002b36, 0xcb4b16, 0x586e75, 0x657b83, 0x839496, 0x6c71c4, 0x93a1a1, 0xfdf6e3,
            ],
        ),
        "one-dark" => theme(
            "one-dark",
            0x282c34,
            0xabb2bf,
            0x528bff,
            0x3e4451,
            0xabb2bf,
            [
                0x282c34, 0xe06c75, 0x98c379, 0xe5c07b, 0x61afef, 0xc678dd, 0x56b6c2, 0xabb2bf,
                0x5c6370, 0xe06c75, 0x98c379, 0xe5c07b, 0x61afef, 0xc678dd, 0x56b6c2, 0xffffff,
            ],
        ),
        _ => return None,
    })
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
        for name in THEME_NAMES {
            let theme = builtin(name).unwrap_or_else(|| panic!("{name} is missing"));
            assert_eq!(&theme.name, name);
        }
    }

    #[test]
    fn theme_lookup_ignores_case_and_separator_style() {
        assert_eq!(
            builtin("Catppuccin_Mocha").map(|theme| theme.name),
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
    fn every_dark_theme_is_dark_and_latte_is_not() {
        for name in THEME_NAMES
            .iter()
            .filter(|name| **name != "catppuccin-latte")
        {
            assert!(builtin(name).unwrap().is_dark(), "{name} should be dark");
        }
        assert!(!builtin("catppuccin-latte").unwrap().is_dark());
    }

    #[test]
    fn ansi_overrides_stay_in_range() {
        let mut theme = builtin(DEFAULT_THEME).unwrap();
        let red = Rgb { r: 1, g: 2, b: 3 };
        assert_eq!(theme.set_ansi(1, red), Some(()));
        assert_eq!(theme.ansi[1], red);
        assert_eq!(theme.set_ansi(16, red), None);
    }
}
