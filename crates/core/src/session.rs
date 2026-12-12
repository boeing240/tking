//! A terminal session: the VT state plus the snapshot used for drawing.

use std::io::{self, Write};
use std::sync::{Arc, Mutex};

use tking_vt_sys::{RenderState, Result, Terminal, TerminalCallbacks};

/// Default scrollback kept by a session.
pub const DEFAULT_SCROLLBACK_LINES: usize = 10_000;

/// One terminal: grid state fed by pty bytes, plus a render snapshot.
pub struct Session {
    terminal: Terminal,
    render: RenderState,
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
    fn write_without_a_pty_is_an_error() {
        let mut session = Session::new(20, 2).expect("create session");
        let err = session.write(b"x").expect_err("no writer attached");
        assert_eq!(err.kind(), io::ErrorKind::NotConnected);
    }
}
