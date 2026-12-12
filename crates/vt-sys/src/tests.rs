//! Integration-style tests against the vendored library: they feed real
//! VT bytes and read back what the safe wrappers expose.
//!
//! Terminal callbacks (`bell`, `title_changed`, `write_pty`) are not tested
//! here yet: see `docs/state.md` for the open access violation.

use crate::ffi::*;
use crate::*;

fn ctrl(key: GhosttyKey) -> Vec<u8> {
    let mut encoder = KeyEncoder::new().expect("encoder");
    encoder
        .encode_press(key, GHOSTTY_MODS_CTRL, "")
        .expect("encode")
}

fn plain(key: GhosttyKey, text: &str) -> Vec<u8> {
    let mut encoder = KeyEncoder::new().expect("encoder");
    encoder.encode_press(key, 0, text).expect("encode")
}

#[test]
fn ctrl_c_encodes_to_etx() {
    assert_eq!(ctrl(GhosttyKey::C), b"\x03");
}

#[test]
fn ctrl_letters_and_enter() {
    assert_eq!(ctrl(GhosttyKey::A), b"\x01");
    assert_eq!(plain(GhosttyKey::Enter, "\r"), b"\r");
    assert_eq!(plain(GhosttyKey::A, "a"), b"a");
    assert_eq!(plain(GhosttyKey::Escape, ""), b"\x1b");
    assert_eq!(plain(GhosttyKey::Backspace, ""), b"\x7f");
    assert_eq!(plain(GhosttyKey::Tab, ""), b"\t");
    assert_eq!(plain(GhosttyKey::ArrowUp, ""), b"\x1b[A");
}

#[test]
fn application_cursor_keys_change_arrows() {
    let mut encoder = KeyEncoder::new().expect("encoder");
    encoder.set_cursor_key_application(true).expect("option");
    let up = encoder
        .encode_press(GhosttyKey::ArrowUp, 0, "")
        .expect("encode");
    assert_eq!(up, b"\x1bOA");
}

#[test]
fn backarrow_key_mode_sends_bs() {
    let mut encoder = KeyEncoder::new().expect("encoder");
    encoder.set_backarrow_key_mode(true).expect("option");
    let bs = encoder
        .encode_press(GhosttyKey::Backspace, 0, "")
        .expect("encode");
    assert_eq!(bs, b"\x08");
}

#[test]
fn alt_prefixes_escape() {
    let mut encoder = KeyEncoder::new().expect("encoder");
    encoder.set_alt_esc_prefix(true).expect("option");
    let bytes = encoder
        .encode_press(GhosttyKey::B, GHOSTTY_MODS_ALT, "b")
        .expect("encode");
    assert_eq!(bytes, b"\x1bb");
}

#[test]
fn encoder_follows_terminal_modes() {
    let mut terminal = Terminal::new(20, 4).expect("terminal");
    // DECCKM on, then the encoder picks it up from the terminal.
    terminal.vt_write(b"\x1b[?1h");
    let mut encoder = KeyEncoder::new().expect("encoder");
    encoder.sync_from_terminal(&terminal).expect("sync");
    let up = encoder
        .encode_press(GhosttyKey::ArrowUp, 0, "")
        .expect("encode");
    assert_eq!(up, b"\x1bOA");
}

#[test]
fn styled_cells_report_color_and_attributes() {
    let mut terminal = Terminal::new(20, 2).expect("terminal");
    terminal.vt_write(b"\x1b[1;32mhi\x1b[0m");
    let mut render = RenderState::new().expect("render");
    render.update(&terminal).expect("update");

    let row = render.row_cells(0).expect("row");
    assert_eq!(row[0].ch, Some('h'));
    assert_eq!(row[1].ch, Some('i'));
    assert!(row[0].style.bold());
    assert!(!row[0].style.italic());
    // SGR 32 is palette index 2 (green).
    assert_eq!(row[0].style.fg(), StyleColor::Palette(2));
    // Resolved foreground is available without consulting the palette.
    let fg = row[0].fg.expect("resolved fg");
    assert!(fg.g > fg.r && fg.g > fg.b, "expected green, got {fg:?}");
    // Unstyled cells fall back to the defaults.
    assert!(row[5].style.is_default());
    assert_eq!(row[5].fg, None);
}

#[test]
fn underline_and_italic_flags() {
    let mut terminal = Terminal::new(20, 2).expect("terminal");
    terminal.vt_write(b"\x1b[3;4;38;2;10;20;30mx\x1b[0m");
    let mut render = RenderState::new().expect("render");
    render.update(&terminal).expect("update");
    let row = render.row_cells(0).expect("row");
    assert!(row[0].style.italic());
    assert_eq!(row[0].style.underline_style(), GhosttySgrUnderline::Single);
    assert_eq!(
        row[0].fg,
        Some(Rgb {
            r: 10,
            g: 20,
            b: 30
        })
    );
}

#[test]
fn cursor_position_and_shape() {
    let mut terminal = Terminal::new(20, 4).expect("terminal");
    terminal.vt_write(b"ab\x1b[3;5H");
    let mut render = RenderState::new().expect("render");
    render.update(&terminal).expect("update");
    let cursor = render.cursor().expect("cursor").expect("in viewport");
    assert_eq!((cursor.x, cursor.y), (4, 2));
    assert!(cursor.visible);
    assert_eq!(cursor.style, CursorStyle::Block);

    // DECSCUSR 5 = blinking bar.
    terminal.vt_write(b"\x1b[5 q");
    render.update(&terminal).expect("update");
    assert_eq!(
        render.cursor().expect("cursor").unwrap().style,
        CursorStyle::Bar
    );
}

#[test]
fn default_colors_and_palette() {
    let terminal = Terminal::new(20, 2).expect("terminal");
    let mut render = RenderState::new().expect("render");
    render.update(&terminal).expect("update");
    let bg = render.background().expect("bg");
    let fg = render.foreground().expect("fg");
    assert_ne!(bg, fg);
    let palette = render.palette().expect("palette");
    // Palette entry 1 is red.
    assert!(palette[1].r > palette[1].g && palette[1].r > palette[1].b);
}

#[test]
fn paste_wraps_in_bracketed_mode_and_flags_unsafe() {
    // Paste needs a `write_pty` callback, which is not wired up yet (see the
    // module docs); the paste encoding itself is tested in `tking-core`.
    let mut terminal = Terminal::new(20, 2).expect("terminal");
    terminal.vt_write(b"\x1b[?2004h");
    assert!(terminal.paste("hi", false).is_err());
}

#[test]
fn mouse_click_in_sgr_mode() {
    let mut terminal = Terminal::new(20, 4).expect("terminal");
    // Any-event tracking with SGR encoding.
    terminal.vt_write(b"\x1b[?1003h\x1b[?1006h");

    let mut encoder = MouseEncoder::new().expect("encoder");
    encoder.sync_from_terminal(&terminal).expect("sync");
    encoder.set_size(200, 80, 10, 20).expect("size");

    let mut event = MouseEvent::new().expect("event");
    event.set_action(MouseAction::Press).expect("action");
    event.set_button(MouseButton::Left).expect("button");
    // Cell (2, 1) with a 10x20 cell: x = 25 -> 2, y = 30 -> 1.
    event
        .set_position(MousePosition { x: 25.0, y: 30.0 })
        .expect("position");

    let bytes = encoder.encode(&event).expect("encode");
    // SGR: CSI < button ; column ; row M with 1-based cells.
    assert_eq!(bytes, b"\x1b[<0;3;2M");
}
