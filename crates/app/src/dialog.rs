//! Modal dialogs drawn in the terminal theme.

use tking_core::Theme as CoreTheme;
use tking_dialog::{Color, Dialog, Role, Theme};
use tking_vt_sys::Rgb;

/// Ask whether a surface whose child is still running may be closed.
pub fn confirm_close(owner: isize, theme: &CoreTheme) -> bool {
    let palette = palette(theme);
    Dialog::new(
        "tking",
        "The process is still running. Close this terminal?",
        &palette,
    )
    .owner(owner)
    .button("Cancel", Role::Secondary)
    .button("Close terminal", Role::Danger)
    .default_button(0)
    .cancel_button(0)
    .show()
        == 1
}

/// Ask whether the verified update should be installed now.
pub fn confirm_update(owner: isize, theme: &CoreTheme, version: tking_core::Version) -> bool {
    let palette = palette(theme);
    let text = format!("tking {version} is ready to install.\n\nInstall now and restart?");
    Dialog::new("tking update", &text, &palette)
        .owner(owner)
        .button("Later", Role::Secondary)
        .button("Install update", Role::Primary)
        .default_button(1)
        .cancel_button(0)
        .show()
        == 1
}

/// Report a startup error when no window exists yet.
pub fn error(message: &str) {
    let palette = Theme::dracula();
    Dialog::new("tking", message, &palette)
        .button("OK", Role::Primary)
        .default_button(0)
        .cancel_button(0)
        .show();
}

fn palette(theme: &CoreTheme) -> Theme {
    Theme {
        background: color(theme.background),
        foreground: color(theme.foreground),
        accent: color(theme.ansi[4]),
        danger: color(theme.ansi[1]),
    }
}

fn color(rgb: Rgb) -> Color {
    Color::new(rgb.r, rgb.g, rgb.b)
}
