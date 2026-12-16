//! Modal dialogs drawn in the terminal theme.

use tking_core::Theme as CoreTheme;
use tking_dialog::{Color, Dialog, ListDialog, ListResult, ListRow, Role, Theme};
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

/// Ask whether a paste that contains line breaks may go ahead.
///
/// The terminal state could not frame it as a bracketed paste, so the text
/// would reach the program as typed commands.
pub fn confirm_paste(owner: isize, theme: &CoreTheme) -> bool {
    let palette = palette(theme);
    Dialog::new(
        "tking",
        "You are about to paste text that contains multiple lines. If you paste this text into your shell, it may run commands.\n\nDo you wish to continue?",
        &palette,
    )
    .owner(owner)
    .button("Cancel", Role::Secondary)
    .button("Paste anyway", Role::Primary)
    .default_button(0)
    .cancel_button(0)
    .show()
        == 1
}

/// Ask whether a catalog extension may be installed with its permissions.
pub fn confirm_extension(
    owner: isize,
    theme: &CoreTheme,
    entry: &tking_core::Entry,
    verb: &str,
) -> bool {
    let palette = palette(theme);
    let mut text = format!("{} {} {}?\n\n", verb, entry.name, entry.version);
    if entry.permissions.is_empty() {
        text.push_str("It requests no permissions.");
    } else {
        text.push_str("Permissions:\n");
        for permission in &entry.permissions {
            text.push_str(&format!(
                "  {} — {}\n",
                permission,
                permission.description()
            ));
        }
    }
    Dialog::new("tking extensions", &text, &palette)
        .owner(owner)
        .button("Cancel", Role::Secondary)
        .button(verb, Role::Primary)
        .default_button(1)
        .cancel_button(0)
        .show()
        == 1
}

/// Ask whether an installed extension may be removed.
pub fn confirm_remove_extension(
    owner: isize,
    theme: &CoreTheme,
    entry: &tking_core::Entry,
) -> bool {
    let palette = palette(theme);
    let text = format!(
        "Remove {} {}?\n\nIts panes will be closed.",
        entry.name, entry.version
    );
    Dialog::new("tking extensions", &text, &palette)
        .owner(owner)
        .button("Cancel", Role::Secondary)
        .button("Remove", Role::Danger)
        .default_button(0)
        .cancel_button(0)
        .show()
        == 1
}

/// Ask a yes/no question over the window in the active theme.
pub fn confirm(owner: isize, theme: &CoreTheme, title: &str, text: &str) -> bool {
    let palette = palette(theme);
    Dialog::new(title, text, &palette)
        .owner(owner)
        .button("Cancel", Role::Secondary)
        .button("OK", Role::Primary)
        .default_button(1)
        .cancel_button(0)
        .show()
        == 1
}

/// Report a message over the window in the active theme.
pub fn message(owner: isize, theme: &CoreTheme, title: &str, text: &str) {
    let palette = palette(theme);
    Dialog::new(title, text, &palette)
        .owner(owner)
        .button("OK", Role::Primary)
        .default_button(0)
        .cancel_button(0)
        .show();
}

/// Let the user pick one of `options`; `None` when the dialog is cancelled.
pub fn choose(
    owner: isize,
    theme: &CoreTheme,
    title: &str,
    message: &str,
    options: &[String],
) -> Option<usize> {
    let palette = palette(theme);
    let rows = options
        .iter()
        .map(|option| ListRow::new(option.clone(), "", ""))
        .collect();
    let result = ListDialog::new(title, message, rows, &palette)
        .owner(owner)
        .button("Cancel", Role::Secondary)
        .button("Choose", Role::Primary)
        .default_button(1)
        .cancel_button(0)
        .show();
    (result.button == 1).then_some(result.row).flatten()
}

/// The extension manager list; button 0 Install, 1 Remove, 2 Update, 3 Close.
pub fn extensions_manager(
    owner: isize,
    theme: &CoreTheme,
    message: &str,
    rows: Vec<ListRow>,
) -> ListResult {
    let palette = palette(theme);
    ListDialog::new("Extensions", message, rows, &palette)
        .owner(owner)
        .button("Install", Role::Primary)
        .button("Remove", Role::Danger)
        .button("Update", Role::Secondary)
        .button("Close", Role::Secondary)
        .default_button(3)
        .cancel_button(3)
        .show()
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
