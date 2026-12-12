//! A terminal session: the VT state plus the snapshot used for drawing.

use tking_vt_sys::{RenderState, Result, Terminal};

/// Default scrollback kept by a session.
pub const DEFAULT_SCROLLBACK_LINES: usize = 10_000;

/// One terminal: grid state fed by pty bytes, plus a render snapshot.
pub struct Session {
    terminal: Terminal,
    render: RenderState,
}

impl Session {
    /// Create a session with `cols` x `rows` cells and default scrollback.
    pub fn new(cols: u16, rows: u16) -> Result<Session> {
        let mut terminal = Terminal::new(cols, rows)?;
        terminal.set_scrollback_max_lines(DEFAULT_SCROLLBACK_LINES)?;
        let mut render = RenderState::new()?;
        render.update(&terminal)?;
        Ok(Session { terminal, render })
    }

    /// Feed bytes coming from the pty (shell output, escape sequences).
    pub fn feed(&mut self, bytes: &[u8]) {
        self.terminal.vt_write(bytes);
    }

    /// Refresh the render snapshot from the terminal.
    pub fn refresh(&mut self) -> Result<()> {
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
    fn title_from_osc_sequence() {
        let mut session = Session::new(20, 2).expect("create session");
        session.feed(b"\x1b]2;tking test\x07");
        assert_eq!(session.title().as_deref(), Some("tking test"));
    }
}
