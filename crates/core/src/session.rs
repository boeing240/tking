//! A terminal session: the VT state plus the snapshot used for drawing.

use std::io::{self, Write};
use std::sync::{Arc, Mutex};

use tking_vt_sys::{
    CursorStyle, GhosttyPoint, GhosttySelection, KeyEncoder, KeyEvent, PasteOutcome, RenderState,
    Result, Terminal, TerminalCallbacks, TrackedRef,
};

use crate::input::KeyInput;
use crate::theme::Theme;

/// Default scrollback kept by a session.
pub const DEFAULT_SCROLLBACK_LINES: usize = 10_000;

/// One terminal: grid state fed by pty bytes, plus a render snapshot.
pub struct Session {
    terminal: Terminal,
    render: RenderState,
    encoder: KeyEncoder,
    selection_anchor: Option<TrackedRef>,
    /// Shared with the `write_pty` callback so terminal replies reach the pty.
    writer: Option<Arc<Mutex<Box<dyn Write + Send>>>>,
}

impl Session {
    /// Create a session with `cols` x `rows` cells and default scrollback.
    pub fn new(cols: u16, rows: u16) -> Result<Session> {
        let mut terminal = Terminal::new(cols, rows)?;
        terminal.set_scrollback_max_lines(DEFAULT_SCROLLBACK_LINES)?;
        let mut render = RenderState::new()?;
        render.update(&terminal)?;
        Ok(Session {
            terminal,
            render,
            encoder: KeyEncoder::new()?,
            selection_anchor: None,
            writer: None,
        })
    }

    /// Attach the pty's input side.
    ///
    /// Bytes the terminal produces on its own (query replies, pastes) are
    /// written to it, and [`Session::write`] sends user input the same way.
    pub fn attach_writer(&mut self, writer: Box<dyn Write + Send>) -> Result<()> {
        let shared = Arc::new(Mutex::new(writer));
        let sink = Arc::clone(&shared);
        self.terminal.set_callbacks(TerminalCallbacks {
            write_pty: Some(Box::new(move |bytes: &[u8]| {
                if let Ok(mut writer) = sink.lock() {
                    let _ = writer.write_all(bytes);
                }
            })),
            ..Default::default()
        })?;
        self.writer = Some(shared);
        Ok(())
    }

    /// Write encoded input (keys, mouse, paste) to the pty.
    pub fn write(&mut self, bytes: &[u8]) -> io::Result<()> {
        let Some(writer) = self.writer.as_ref() else {
            return Err(io::Error::new(
                io::ErrorKind::NotConnected,
                "session has no pty writer attached",
            ));
        };
        writer
            .lock()
            .map_err(|_| io::Error::other("pty writer poisoned"))?
            .write_all(bytes)
    }

    /// Feed bytes coming from the pty (shell output, escape sequences).
    pub fn feed(&mut self, bytes: &[u8]) {
        self.terminal.vt_write(bytes);
    }

    /// Encode one key event and send it to the pty.
    ///
    /// The encoder is synced from the terminal first, so cursor-key
    /// application mode, `modifyOtherKeys` and the Kitty protocol follow what
    /// the program asked for. An event that encodes to nothing writes nothing.
    pub fn key(&mut self, input: &KeyInput) -> io::Result<()> {
        let bytes = self
            .encode_key(input)
            .map_err(|err| io::Error::other(err.to_string()))?;
        if bytes.is_empty() {
            return Ok(());
        }
        let _ = self.terminal.scroll_to_bottom();
        self.write(&bytes)
    }

    fn encode_key(&mut self, input: &KeyInput) -> Result<Vec<u8>> {
        self.encoder.sync_from_terminal(&self.terminal)?;
        let mut event = KeyEvent::new()?;
        event.set_action(input.action)?;
        event.set_key(input.key)?;
        event.set_mods(input.mods)?;
        event.set_text(&input.text)?;
        if let Some(codepoint) = input.unshifted {
            event.set_unshifted_codepoint(codepoint)?;
        }
        self.encoder.encode(&event)
    }

    /// Paste clipboard text through the terminal's paste path, which applies
    /// bracketed paste and the line-break safety rule.
    pub fn paste(&mut self, text: &str, allow_unsafe: bool) -> Result<PasteOutcome> {
        self.terminal.paste(text, allow_unsafe)
    }

    /// Scroll the viewport by `delta` rows; negative is up.
    pub fn scroll(&mut self, delta: isize) -> Result<()> {
        self.terminal.scroll_lines(delta)?;
        self.render.update(&self.terminal)
    }

    /// Return the viewport to the active area.
    pub fn scroll_to_bottom(&mut self) -> Result<()> {
        self.terminal.scroll_to_bottom()?;
        self.render.update(&self.terminal)
    }

    /// Scrollbar geometry of the scrollable area.
    pub fn scrollbar(&self) -> Result<tking_vt_sys::Scrollbar> {
        self.terminal.scrollbar()
    }

    /// Replace the scrollback limit, in lines.
    pub fn set_scrollback_lines(&mut self, lines: usize) -> Result<()> {
        self.terminal.set_scrollback_max_lines(lines)?;
        self.render.update(&self.terminal)
    }

    /// Apply a theme: the 16 ANSI colors on top of the library palette, plus
    /// the default background, foreground and cursor colors.
    ///
    /// Indices 16-255 keep the library's generated palette.
    pub fn apply_theme(&mut self, theme: &Theme) -> Result<()> {
        let mut palette = self.terminal.palette_default()?;
        palette[..theme.ansi.len()].copy_from_slice(&theme.ansi);
        self.terminal.set_palette(&palette)?;
        self.terminal.set_color_background(theme.background)?;
        self.terminal.set_color_foreground(theme.foreground)?;
        self.terminal.set_color_cursor(theme.cursor)?;
        self.render.update(&self.terminal)
    }

    /// Set the cursor shape and blink used when a program does not pick one.
    pub fn set_cursor(&mut self, style: CursorStyle, blink: bool) -> Result<()> {
        self.terminal.set_default_cursor_style(style)?;
        self.terminal.set_default_cursor_blink(blink)?;
        self.render.update(&self.terminal)
    }

    /// Start a selection at a viewport cell.
    pub fn begin_selection(&mut self, x: u16, y: u32) -> Result<()> {
        let anchor = self.terminal.track(GhosttyPoint::viewport(x, y))?;
        let cell = anchor.snapshot()?;
        self.terminal.set_selection(Some(&GhosttySelection {
            start: cell,
            end: cell,
            rectangle: false,
        }))?;
        self.selection_anchor = Some(anchor);
        self.refresh()
    }

    /// Extend the active selection to a viewport cell.
    pub fn extend_selection(&mut self, x: u16, y: u32) -> Result<()> {
        let Some(anchor) = self.selection_anchor.as_ref() else {
            return Ok(());
        };
        let start = anchor.snapshot()?;
        let end = self.terminal.grid_ref_at(GhosttyPoint::viewport(x, y))?;
        self.terminal.set_selection(Some(&GhosttySelection {
            start,
            end,
            rectangle: false,
        }))?;
        self.refresh()
    }

    /// Finish a drag; the selection itself stays in the terminal.
    pub fn end_selection(&mut self) {
        self.selection_anchor = None;
    }

    /// Select the word under a viewport cell.
    pub fn select_word_at(&mut self, x: u16, y: u32) -> Result<()> {
        let reference = self.terminal.grid_ref_at(GhosttyPoint::viewport(x, y))?;
        if let Some(selection) = self.terminal.select_word(reference)? {
            self.terminal.set_selection(Some(&selection))?;
        }
        self.selection_anchor = None;
        self.refresh()
    }

    /// Select the line under a viewport cell.
    pub fn select_line_at(&mut self, x: u16, y: u32) -> Result<()> {
        let reference = self.terminal.grid_ref_at(GhosttyPoint::viewport(x, y))?;
        if let Some(selection) = self.terminal.select_line(reference)? {
            self.terminal.set_selection(Some(&selection))?;
        }
        self.selection_anchor = None;
        self.refresh()
    }

    /// The selected text, or an empty string when nothing is selected.
    pub fn selection_text(&self) -> Result<String> {
        match self.terminal.selection() {
            Some(selection) => self.terminal.selection_text(&selection),
            None => Ok(String::new()),
        }
    }

    /// Whether the terminal has a selection.
    pub fn has_selection(&self) -> bool {
        self.terminal.selection().is_some()
    }

    /// Drop the terminal's selection.
    pub fn clear_selection(&mut self) -> Result<()> {
        self.selection_anchor = None;
        self.terminal.set_selection(None)?;
        self.refresh()
    }

    /// Row-major flags of the viewport cells inside the selection.
    ///
    /// Empty when there is no selection. The scene builder uses it to invert
    /// the colors of selected cells.
    pub fn selection_cells(&self, cols: u16, rows: u16) -> Vec<bool> {
        let Some(selection) = self.terminal.selection() else {
            return Vec::new();
        };
        let mut cells = Vec::with_capacity(cols as usize * rows as usize);
        for y in 0..rows as u32 {
            for x in 0..cols {
                let inside = self
                    .terminal
                    .selection_contains(&selection, GhosttyPoint::viewport(x, y))
                    .unwrap_or(false);
                cells.push(inside);
            }
        }
        cells
    }

    /// Refresh the render snapshot from the terminal.
    pub fn refresh(&mut self) -> Result<()> {
        self.render.update(&self.terminal)
    }

    /// Refresh the snapshot and borrow it for scene building.
    pub fn render_mut(&mut self) -> Result<&mut RenderState> {
        self.render.update(&self.terminal)?;
        Ok(&mut self.render)
    }

    /// Resize the grid and refresh the snapshot.
    ///
    /// The cell size is in physical pixels and is only used for size reports
    /// the application can query (CSI 18 t and friends).
    pub fn resize(
        &mut self,
        cols: u16,
        rows: u16,
        cell_width: u32,
        cell_height: u32,
    ) -> Result<()> {
        self.terminal.resize(cols, rows, cell_width, cell_height)?;
        self.render.update(&self.terminal)
    }

    /// Grid size in cells.
    pub fn size(&self) -> Result<(u16, u16)> {
        self.terminal.size()
    }

    /// Cursor position, 0-based, within the active area.
    pub fn cursor(&self) -> Result<(u16, u16)> {
        self.terminal.cursor()
    }

    /// Terminal title set by the shell (OSC 0/2), if any.
    pub fn title(&self) -> Option<String> {
        self.terminal.title()
    }

    /// The visible viewport as text, one entry per row.
    pub fn text(&mut self) -> Result<Vec<String>> {
        self.refresh()?;
        self.render.text()
    }

    /// Default background color from the snapshot.
    pub fn background(&self) -> Result<tking_vt_sys::Rgb> {
        self.render.background()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn feeding_text_updates_the_grid() {
        let mut session = Session::new(20, 4).expect("create session");
        session.feed(b"hello\r\n\x1b[1;32mworld\x1b[0m");

        let lines = session.text().expect("read text");
        assert_eq!(lines[0], "hello");
        assert_eq!(lines[1], "world");
        assert_eq!(session.cursor().expect("cursor"), (5, 1));
    }

    #[test]
    fn theme_colors_reach_the_snapshot() {
        let mut fresh = Session::new(20, 4).expect("create session");
        let default_palette = fresh
            .render_mut()
            .expect("render snapshot")
            .palette()
            .expect("palette");

        let mut session = Session::new(20, 4).expect("create session");
        let theme = crate::theme::builtin(crate::theme::DEFAULT_THEME).expect("default theme");
        session.apply_theme(&theme).expect("apply theme");
        session
            .set_cursor(CursorStyle::Bar, true)
            .expect("set cursor");

        let render = session.render_mut().expect("render snapshot");
        assert_eq!(render.background().expect("background"), theme.background);
        assert_eq!(render.foreground().expect("foreground"), theme.foreground);
        assert_eq!(
            render.cursor_color().expect("cursor color"),
            Some(theme.cursor)
        );
        let palette = render.palette().expect("palette");
        assert_eq!(&palette[..16], &theme.ansi[..], "the 16 ANSI colors");
        assert_eq!(&palette[16..], &default_palette[16..], "16-255 are kept");
        let cursor = render.cursor().expect("cursor").expect("visible cursor");
        assert_eq!(cursor.style, CursorStyle::Bar);
        assert!(cursor.blinking);
    }

    #[test]
    fn title_from_osc_sequence() {
        let mut session = Session::new(20, 2).expect("create session");
        session.feed(b"\x1b]2;tking test\x07");
        assert_eq!(session.title().as_deref(), Some("tking test"));
    }

    #[derive(Clone, Default)]
    struct Sink(Arc<Mutex<Vec<u8>>>);

    impl Write for Sink {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(buf);
            Ok(buf.len())
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn replies_and_input_share_the_attached_writer() {
        let sink = Sink::default();
        let mut session = Session::new(20, 4).expect("create session");
        session
            .attach_writer(Box::new(sink.clone()))
            .expect("attach writer");

        session.feed(b"\x1b[?7$p");
        assert!(
            sink.0.lock().unwrap().starts_with(b"\x1b[?7;"),
            "DECRQM reply expected"
        );

        session.write(b"echo hi\r").expect("write input");
        assert!(sink.0.lock().unwrap().ends_with(b"echo hi\r"));
    }

    #[test]
    fn resize_keeps_text_and_refreshes_the_snapshot() {
        let mut session = Session::new(20, 4).expect("create session");
        session.feed(b"hello");
        session.resize(30, 6, 8, 16).expect("resize the session");

        assert_eq!(session.size().expect("size"), (30, 6));
        let render = session.render_mut().expect("render snapshot");
        assert_eq!(render.size().expect("snapshot size"), (30, 6));
        assert_eq!(render.row_text(0).expect("first row"), "hello");
    }

    #[test]
    fn snapshot_is_clean_after_cleaning_and_dirty_after_input() {
        let mut session = Session::new(20, 4).expect("create session");
        session.refresh().expect("refresh");
        let render = session.render_mut().expect("render snapshot");
        render.clean().expect("clean");
        assert!(!render.dirty().expect("dirty flag"));

        session.feed(b"x");
        session.refresh().expect("refresh");
        assert!(
            session
                .render_mut()
                .expect("render snapshot")
                .dirty()
                .expect("dirty flag")
        );
    }

    #[test]
    fn write_without_a_pty_is_an_error() {
        let mut session = Session::new(20, 2).expect("create session");
        let err = session.write(b"x").expect_err("no writer attached");
        assert_eq!(err.kind(), io::ErrorKind::NotConnected);
    }

    fn session_with_sink() -> (Session, Sink) {
        let sink = Sink::default();
        let mut session = Session::new(20, 4).expect("create session");
        session
            .attach_writer(Box::new(sink.clone()))
            .expect("attach writer");
        (session, sink)
    }

    fn press(
        key: tking_vt_sys::GhosttyKey,
        mods: tking_vt_sys::GhosttyMods,
        text: &str,
    ) -> KeyInput {
        KeyInput {
            key,
            mods,
            action: tking_vt_sys::KeyAction::Press,
            text: text.to_owned(),
            unshifted: None,
        }
    }

    #[test]
    fn ctrl_c_encodes_as_etx() {
        use tking_vt_sys::{GHOSTTY_MODS_CTRL, GhosttyKey};

        let (mut session, sink) = session_with_sink();
        session
            .key(&press(GhosttyKey::C, GHOSTTY_MODS_CTRL, "c"))
            .expect("encode Ctrl+C");

        assert_eq!(sink.0.lock().unwrap().as_slice(), b"\x03");
    }

    #[test]
    fn ctrl_d_encodes_as_eot_without_text() {
        use tking_vt_sys::{GHOSTTY_MODS_CTRL, GhosttyKey};

        let (mut session, sink) = session_with_sink();
        session
            .key(&press(GhosttyKey::D, GHOSTTY_MODS_CTRL, ""))
            .expect("encode Ctrl+D");

        assert_eq!(sink.0.lock().unwrap().as_slice(), b"\x04");
    }

    #[test]
    fn layout_text_is_written_verbatim() {
        use tking_vt_sys::GhosttyKey;

        let (mut session, sink) = session_with_sink();
        session
            .key(&press(GhosttyKey::A, 0, "ф"))
            .expect("encode Cyrillic text");

        assert_eq!(sink.0.lock().unwrap().as_slice(), "ф".as_bytes());
    }

    #[test]
    fn arrow_keys_follow_the_application_cursor_mode() {
        use tking_vt_sys::GhosttyKey;

        let (mut session, sink) = session_with_sink();
        session
            .key(&press(GhosttyKey::ArrowRight, 0, ""))
            .expect("encode arrow");
        assert_eq!(sink.0.lock().unwrap().as_slice(), b"\x1b[C");

        sink.0.lock().unwrap().clear();
        session.feed(b"\x1b[?1h");
        session
            .key(&press(GhosttyKey::ArrowRight, 0, ""))
            .expect("encode arrow in application mode");
        assert_eq!(sink.0.lock().unwrap().as_slice(), b"\x1bOC");
    }

    #[test]
    fn paste_uses_bracketed_paste_when_the_program_asked_for_it() {
        use tking_vt_sys::PasteOutcome;

        let (mut session, sink) = session_with_sink();
        session.feed(b"\x1b[?2004h");

        let outcome = session.paste("hi\nthere", false).expect("paste");
        assert_eq!(outcome, PasteOutcome::Written);
        assert_eq!(
            sink.0.lock().unwrap().as_slice(),
            b"\x1b[200~hi\nthere\x1b[201~"
        );
    }

    #[test]
    fn paste_refuses_a_line_break_outside_bracketed_paste() {
        use tking_vt_sys::PasteOutcome;

        let (mut session, sink) = session_with_sink();
        let outcome = session.paste("a\nb", false).expect("paste");

        assert_eq!(outcome, PasteOutcome::Unsafe);
        assert!(sink.0.lock().unwrap().is_empty());
    }

    fn feed_lines(session: &mut Session, count: usize) {
        for line in 0..count {
            session.feed(format!("line{line}\r\n").as_bytes());
        }
    }

    #[test]
    fn scrolling_moves_the_viewport_through_scrollback() {
        let mut session = Session::new(10, 3).expect("create session");
        feed_lines(&mut session, 20);

        let bar = session.scrollbar().expect("scrollbar");
        assert!(bar.total > bar.len, "scrollbar: {bar:?}");

        let bottom = session.text().expect("bottom text");
        session.scroll(-3).expect("scroll up");
        assert_ne!(session.text().expect("scrolled text"), bottom);

        session.scroll_to_bottom().expect("scroll to bottom");
        assert_eq!(session.text().expect("bottom text"), bottom);
    }

    #[test]
    fn typing_returns_the_viewport_to_the_active_area() {
        use tking_vt_sys::GhosttyKey;

        let (mut session, _sink) = session_with_sink();
        feed_lines(&mut session, 20);
        let bottom = session.text().expect("bottom text");

        session.scroll(-3).expect("scroll up");
        assert_ne!(session.text().expect("scrolled text"), bottom);

        session
            .key(&press(GhosttyKey::A, 0, "a"))
            .expect("type a letter");
        assert_eq!(session.text().expect("bottom text"), bottom);
    }

    #[test]
    fn dragging_a_selection_formats_the_covered_text() {
        let mut session = Session::new(20, 4).expect("create session");
        session.feed(b"hello world\r\nsecond line");

        session.begin_selection(0, 0).expect("start selection");
        session.extend_selection(4, 0).expect("extend selection");
        assert_eq!(session.selection_text().expect("selection text"), "hello");

        let cells = session.selection_cells(20, 4);
        assert!(cells[0]);
        assert!(!cells[6]);

        session.end_selection();
        session.clear_selection().expect("clear selection");
        assert!(!session.has_selection());
    }

    #[test]
    fn word_and_line_selection_follow_the_library_rules() {
        let mut session = Session::new(20, 4).expect("create session");
        session.feed(b"hello world\r\nsecond line");

        session.select_word_at(1, 0).expect("select word");
        assert_eq!(session.selection_text().expect("selection text"), "hello");

        session.select_line_at(2, 1).expect("select line");
        assert_eq!(
            session.selection_text().expect("selection text"),
            "second line"
        );
    }
}
