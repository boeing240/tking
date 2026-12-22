//! A terminal session: the VT state plus the snapshot used for drawing.

use std::cell::RefCell;
use std::collections::HashMap;
use std::io::{self, Write};
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use tking_vt_sys::{
    ClipboardContent, ClipboardReadOutcome, ClipboardReadReply, ClipboardReadRequest,
    ClipboardWrite, ClipboardWriteOutcome, CursorStyle, GhosttyKey, GhosttyPoint, GhosttyPointTag,
    GhosttySelection, Image, ImagePlacement, KeyEncoder, KeyEvent, PasteOutcome, ProgressState,
    PromptStep, RenderState, Result, Search, SearchStatus, SemanticPromptEvent, Terminal,
    TerminalCallbacks, TrackedRef,
};

use crate::clipboard::{Clipboard, ClipboardPolicy};
use crate::config::SearchDirection;
use crate::input::KeyInput;
use crate::links;
use crate::theme::Theme;

/// Default scrollback kept by a session.
pub const DEFAULT_SCROLLBACK_LINES: usize = 10_000;

/// The most arrow keys a click may send to move the shell cursor.
const MAX_CURSOR_MOVES: u16 = 512;

/// The most exit marks kept for prompt rows.
const MAX_EXIT_MARKS: usize = 1024;

/// The most prompt rows kept for the gutter.
const MAX_PROMPT_ROWS: usize = 4096;

/// Something the terminal reported that the window may want to show.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SessionEvent {
    /// BEL (0x07).
    Bell,
    /// A full reset (RIS); everything the shell reported is gone.
    Reset,
    /// The program asked for a desktop notification (OSC 9 or OSC 777).
    Notification { title: String, body: String },
    /// The program reported progress (OSC 9;4).
    Progress {
        state: ProgressState,
        percent: Option<u8>,
    },
    /// A command reported by shell integration ended.
    CommandFinished {
        exit: i32,
        duration: Duration,
        command: String,
    },
}

/// The status of a prompt row, from shell integration.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PromptMarkKind {
    /// A prompt with no command yet.
    Prompt,
    /// The command that started here exited successfully.
    Ok,
    /// The command that started here exited non-zero.
    Failed,
}

/// One prompt row in the viewport.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PromptMark {
    /// Viewport row, 0 being the top visible row.
    pub row: u32,
    pub kind: PromptMarkKind,
}

/// What a callback pushed before `vt_write` returned.
enum RawEvent {
    Bell,
    Reset,
    Prompt {
        step: PromptStep,
        exit: Option<i32>,
        command: String,
        /// Absolute row of the cursor when the shell sent the mark.
        row: Option<u32>,
        /// Column of the cursor when the shell sent the mark.
        col: Option<u16>,
    },
    Notification {
        title: String,
        body: String,
    },
    Progress {
        state: ProgressState,
        percent: Option<u8>,
    },
}

/// A command that started and has not finished yet.
struct RunningCommand {
    line: String,
    started: Instant,
}

/// One terminal: grid state fed by pty bytes, plus a render snapshot.
pub struct Session {
    /// Declared before the terminal so it is freed first.
    search: Option<Search>,
    /// The selected match in viewport coordinates, captured right after a
    /// selection so it survives later terminal writes.
    search_selected: Option<(u16, u32, u16, u32)>,
    terminal: Terminal,
    render: RenderState,
    encoder: KeyEncoder,
    selection_anchor: Option<TrackedRef>,
    /// The text captured when the selection was made, so a program repainting
    /// the selected cells does not change what Copy returns.
    selection_text: Option<String>,
    /// Shared with the `write_pty` callback so terminal replies reach the pty.
    writer: Option<Arc<Mutex<Box<dyn Write + Send>>>>,
    clipboard: Option<Arc<dyn Clipboard>>,
    policy: ClipboardPolicy,
    /// Events the callbacks push; drained after every `vt_write`.
    events: Rc<RefCell<Vec<RawEvent>>>,
    /// Events ready for the window.
    pending: Vec<SessionEvent>,
    /// Exit code per absolute row where a command's input started.
    exit_marks: HashMap<u32, i32>,
    /// Absolute rows where the shell reported a prompt.
    prompt_rows: Vec<u32>,
    /// Absolute row of the input area of the current prompt.
    input_abs_row: Option<u32>,
    /// Column where the current prompt's input starts.
    input_start_col: Option<u16>,
    /// The command between OSC 133 `C` and `D`.
    command: Option<RunningCommand>,
    /// Whether the user sent input since the current prompt's `133;B`.
    input_typed: bool,
    /// Whether `133;A` already opened the current prompt's row.
    prompt_started: bool,
}

/// What a find bar shows after a search step.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SearchProgress {
    /// Matches found so far.
    pub total: usize,
    /// Selected match, 0 being the newest.
    pub selected: Option<usize>,
    /// The scan is still running; the counter is not final yet.
    pub running: bool,
}

impl Session {
    /// Create a session with `cols` x `rows` cells and default scrollback.
    pub fn new(cols: u16, rows: u16) -> Result<Session> {
        let mut terminal = Terminal::new(cols, rows)?;
        terminal.set_scrollback_max_lines(DEFAULT_SCROLLBACK_LINES)?;
        let mut render = RenderState::new()?;
        render.update(&terminal)?;
        let mut session = Session {
            search: None,
            search_selected: None,
            terminal,
            render,
            encoder: KeyEncoder::new()?,
            selection_anchor: None,
            selection_text: None,
            writer: None,
            clipboard: None,
            policy: ClipboardPolicy::default(),
            events: Rc::new(RefCell::new(Vec::new())),
            pending: Vec::new(),
            exit_marks: HashMap::new(),
            prompt_rows: Vec::new(),
            input_abs_row: None,
            input_start_col: None,
            command: None,
            input_typed: false,
            prompt_started: false,
        };
        // Install the callbacks even before a writer exists, so shell
        // integration and notifications work in a bare session (tests,
        // headless harnesses).
        session.install_callbacks()?;
        Ok(session)
    }

    /// Attach the pty's input side.
    ///
    /// Bytes the terminal produces on its own (query replies, pastes) are
    /// written to it, and [`Session::write`] sends user input the same way.
    pub fn attach_writer(&mut self, writer: Box<dyn Write + Send>) -> Result<()> {
        self.writer = Some(Arc::new(Mutex::new(writer)));
        self.install_callbacks()
    }

    /// Install the clipboard and the policy programs see.
    ///
    /// A write is answered `DENIED` when `policy.write` denies it and a read
    /// `DENIED` when `policy.read` does; the program learns the answer.
    pub fn set_clipboard(
        &mut self,
        clipboard: Arc<dyn Clipboard>,
        policy: ClipboardPolicy,
    ) -> Result<()> {
        self.clipboard = Some(clipboard);
        self.policy = policy;
        self.install_callbacks()
    }

    fn install_callbacks(&mut self) -> Result<()> {
        let write_pty = self.writer.as_ref().map(|sink| {
            let sink = Arc::clone(sink);
            Box::new(move |bytes: &[u8]| {
                if let Ok(mut writer) = sink.lock() {
                    let _ = writer.write_all(bytes);
                }
            }) as Box<dyn FnMut(&[u8])>
        });
        let clipboard_write = self.clipboard.as_ref().map(|clipboard| {
            let clipboard = Arc::clone(clipboard);
            let policy = self.policy;
            Box::new(move |request: &ClipboardWrite| {
                if !policy.write.is_allowed() {
                    return ClipboardWriteOutcome::Denied;
                }
                let Some(content) = request
                    .contents
                    .iter()
                    .find(|content| content.mime.starts_with("text/plain"))
                else {
                    return ClipboardWriteOutcome::Unsupported;
                };
                let text = String::from_utf8_lossy(&content.data);
                if clipboard.write_text(&text) {
                    ClipboardWriteOutcome::Success
                } else {
                    ClipboardWriteOutcome::Busy
                }
            }) as Box<dyn FnMut(&ClipboardWrite) -> ClipboardWriteOutcome>
        });
        let clipboard_read = self.clipboard.as_ref().map(|clipboard| {
            let clipboard = Arc::clone(clipboard);
            let policy = self.policy;
            Box::new(move |_request: &ClipboardReadRequest| {
                if !policy.read.is_allowed() {
                    return ClipboardReadReply::new(ClipboardReadOutcome::Denied);
                }
                match clipboard.read_text() {
                    Some(text) => ClipboardReadReply {
                        outcome: ClipboardReadOutcome::Success,
                        contents: vec![ClipboardContent {
                            mime: "text/plain".to_owned(),
                            data: text.into_bytes(),
                        }],
                    },
                    None => ClipboardReadReply::new(ClipboardReadOutcome::Success),
                }
            }) as Box<dyn FnMut(&ClipboardReadRequest) -> ClipboardReadReply>
        });
        let events = Rc::clone(&self.events);
        let bell = {
            let events = Rc::clone(&events);
            Box::new(move || events.borrow_mut().push(RawEvent::Bell)) as Box<dyn FnMut()>
        };
        let reset = {
            let events = Rc::clone(&events);
            Box::new(move || events.borrow_mut().push(RawEvent::Reset)) as Box<dyn FnMut()>
        };
        let semantic_prompt = {
            let events = Rc::clone(&events);
            Box::new(move |event: &SemanticPromptEvent| {
                let Some(step) = event.step else {
                    return;
                };
                events.borrow_mut().push(RawEvent::Prompt {
                    step,
                    exit: event.exit_code,
                    command: event.command.clone(),
                    row: event
                        .cursor
                        .map(|(_, y)| event.scroll_offset as u32 + u32::from(y)),
                    col: event.cursor.map(|(x, _)| x),
                });
            })
        };
        let desktop_notification = {
            let events = Rc::clone(&events);
            Box::new(move |notification: &tking_vt_sys::DesktopNotification| {
                events.borrow_mut().push(RawEvent::Notification {
                    title: notification.title.clone(),
                    body: notification.body.clone(),
                });
            })
        };
        let progress = {
            let events = Rc::clone(&events);
            Box::new(move |report: tking_vt_sys::ProgressReport| {
                events.borrow_mut().push(RawEvent::Progress {
                    state: report.state,
                    percent: report.percent,
                });
            })
        };
        self.terminal.set_callbacks(TerminalCallbacks {
            write_pty,
            bell: Some(bell),
            reset: Some(reset),
            semantic_prompt: Some(semantic_prompt),
            desktop_notification: Some(desktop_notification),
            progress: Some(progress),
            clipboard_write,
            clipboard_read,
            ..Default::default()
        })
    }

    /// Write encoded input (keys, mouse, paste) to the pty.
    pub fn write(&mut self, bytes: &[u8]) -> io::Result<()> {
        let Some(writer) = self.writer.as_ref() else {
            return Err(io::Error::new(
                io::ErrorKind::NotConnected,
                "session has no pty writer attached",
            ));
        };
        if !bytes.is_empty() {
            self.input_typed = true;
        }
        writer
            .lock()
            .map_err(|_| io::Error::other("pty writer poisoned"))?
            .write_all(bytes)
    }

    /// Feed bytes coming from the pty (shell output, escape sequences).
    ///
    /// An open search is kept up to date: each write feeds it and makes a
    /// little progress, so highlights and counts do not go stale while
    /// output keeps arriving.
    pub fn feed(&mut self, bytes: &[u8]) {
        self.terminal.vt_write(bytes);
        self.apply_events();
        self.capture_input_start();
        self.search_after_output();
    }

    fn capture_input_start(&mut self) {
        if self.input_typed || !self.cursor_at_prompt() {
            return;
        }
        let Ok((cx, cy)) = self.cursor() else {
            return;
        };
        if cx == 0 {
            return;
        }
        let Ok(scrollbar) = self.terminal.scrollbar() else {
            return;
        };
        let Some(abs_row) = u32::from(cy).checked_add(scrollbar.offset as u32) else {
            return;
        };
        self.input_abs_row = Some(abs_row);
        self.input_start_col = Some(cx);
        match self.prompt_rows.last_mut() {
            Some(last) => *last = abs_row,
            None => self.push_prompt_row(Some(abs_row)),
        }
    }

    /// Take the events collected since the last call.
    pub fn take_events(&mut self) -> Vec<SessionEvent> {
        std::mem::take(&mut self.pending)
    }

    /// Turn the raw callback events into session state and window events.
    fn apply_events(&mut self) {
        let raw = std::mem::take(&mut *self.events.borrow_mut());
        for event in raw {
            match event {
                RawEvent::Bell => self.pending.push(SessionEvent::Bell),
                RawEvent::Reset => {
                    self.exit_marks.clear();
                    self.prompt_rows.clear();
                    self.input_abs_row = None;
                    self.input_start_col = None;
                    self.command = None;
                    self.input_typed = false;
                    self.prompt_started = false;
                    self.pending.push(SessionEvent::Reset);
                }
                RawEvent::Notification { title, body } => {
                    self.pending
                        .push(SessionEvent::Notification { title, body });
                }
                RawEvent::Progress { state, percent } => {
                    self.pending.push(SessionEvent::Progress { state, percent });
                }
                RawEvent::Prompt {
                    step,
                    exit,
                    command,
                    row,
                    col,
                } => match step {
                    PromptStep::PromptStart => {
                        // `133;A` may arrive before the previous command's
                        // `133;D`, so the input row it closes stays put.
                        self.input_start_col = None;
                        self.push_prompt_row(row);
                        self.prompt_started = true;
                    }
                    PromptStep::InputStart => {
                        self.input_abs_row = row;
                        self.input_start_col = col;
                        self.input_typed = false;
                        if self.prompt_started {
                            self.prompt_started = false;
                        } else {
                            self.push_prompt_row(row);
                        }
                    }
                    PromptStep::OutputStart => {
                        let line = if command.is_empty() {
                            self.input_line().unwrap_or_default()
                        } else {
                            command
                        };
                        self.command = Some(RunningCommand {
                            line,
                            started: Instant::now(),
                        });
                    }
                    PromptStep::CommandEnd => {
                        if let Some(row) = self.input_abs_row.take() {
                            if self.exit_marks.len() >= MAX_EXIT_MARKS {
                                self.exit_marks.clear();
                            }
                            self.exit_marks.insert(row, exit.unwrap_or(0));
                        }
                        self.input_start_col = None;
                        if let Some(running) = self.command.take() {
                            self.pending.push(SessionEvent::CommandFinished {
                                exit: exit.unwrap_or(0),
                                duration: running.started.elapsed(),
                                command: running.line,
                            });
                        }
                    }
                },
            }
        }
    }

    /// Remember a row the shell reported as a prompt.
    ///
    /// The gutter reads these instead of the terminal's per-cell prompt
    /// state, which a screen clear (`\x1b[2J`) erases: Windows PowerShell
    /// clears the screen on its first prompt, right after the shell has sent
    /// the marks for it.
    fn push_prompt_row(&mut self, row: Option<u32>) {
        let Some(row) = row else {
            return;
        };
        if self.prompt_rows.len() >= MAX_PROMPT_ROWS {
            self.prompt_rows.remove(0);
        }
        self.prompt_rows.push(row);
    }

    /// Whether the viewport row starts with text.
    ///
    /// A prompt always starts a line; a row the shell marked earlier and a
    /// screen clear has blanked since does not.
    fn row_starts_with_text(&self, row: u32) -> bool {
        matches!(
            self.terminal.cell_at(0, row),
            Ok(Some(cell)) if cell.has_text().unwrap_or(false)
        )
    }

    /// Whether the shell is at a prompt or typing a command (OSC 133).
    pub fn cursor_at_prompt(&self) -> bool {
        self.terminal.cursor_at_prompt().unwrap_or(false)
    }

    /// Prompt rows in the viewport with the status of the command that
    /// started there.
    pub fn prompt_marks(&self) -> Vec<PromptMark> {
        let Ok((_cols, rows)) = self.terminal.size() else {
            return Vec::new();
        };
        let Ok(scrollbar) = self.terminal.scrollbar() else {
            return Vec::new();
        };
        let offset = scrollbar.offset as u32;
        let mut marks: Vec<PromptMark> = self
            .prompt_rows
            .iter()
            .filter_map(|&abs| {
                let row = abs.checked_sub(offset)?;
                if row >= u32::from(rows) || !self.row_starts_with_text(row) {
                    return None;
                }
                Some(PromptMark {
                    row,
                    kind: match self.exit_marks.get(&abs) {
                        Some(0) => PromptMarkKind::Ok,
                        Some(_) => PromptMarkKind::Failed,
                        None => PromptMarkKind::Prompt,
                    },
                })
            })
            .collect();
        marks.sort_unstable_by_key(|mark| mark.row);
        marks.dedup_by_key(|mark| mark.row);
        marks
    }

    /// The working directory the shell reported (OSC 7 or OSC 9;9).
    pub fn working_dir(&self) -> Option<String> {
        self.terminal.pwd().map(|raw| decode_pwd(&raw))
    }

    /// Scroll to the previous (`delta < 0`) or next (`delta > 0`) prompt.
    pub fn jump_to_prompt(&mut self, delta: isize) -> Result<()> {
        self.terminal.scroll_prompt(delta)?;
        self.render.update(&self.terminal)
    }

    /// Move the shell's cursor to viewport cell `(x, y)` at the prompt.
    ///
    /// Returns false when the shell is not at a prompt, the row is not the
    /// cursor's row, or the row has no prompt to anchor the input area. A
    /// click inside the prompt itself goes to the start of the input, like
    /// `Home`; anything else is a run of arrow keys.
    pub fn move_cursor_to(&mut self, x: u16, y: u32) -> io::Result<bool> {
        if !self.cursor_at_prompt() {
            return Ok(false);
        }
        let (cursor_x, cursor_y) = self.terminal.cursor().map_err(vt_error)?;
        if y != u32::from(cursor_y) {
            return Ok(false);
        }
        let Some(start) = self.input_start_col else {
            return Ok(false);
        };
        let target = x.max(start);
        if target <= start {
            self.send_key(GhosttyKey::Home)?;
        } else if target < cursor_x {
            for _ in 0..(cursor_x - target).min(MAX_CURSOR_MOVES) {
                self.send_key(GhosttyKey::ArrowLeft)?;
            }
        } else if target > cursor_x {
            for _ in 0..(target - cursor_x).min(MAX_CURSOR_MOVES) {
                self.send_key(GhosttyKey::ArrowRight)?;
            }
        }
        Ok(true)
    }

    fn send_key(&mut self, key: GhosttyKey) -> io::Result<()> {
        self.key(&KeyInput {
            key,
            mods: 0,
            action: tking_vt_sys::KeyAction::Press,
            consumed_mods: 0,
            text: String::new(),
            unshifted: None,
        })
    }
    fn search_after_output(&mut self) {
        if self.search.is_none() {
            return;
        }
        let Some(search) = self.search.as_mut() else {
            return;
        };
        if search.feed().is_err() {
            return;
        }
        for _ in 0..8 {
            match search.tick() {
                Ok(SearchStatus::Running) => continue,
                _ => break,
            }
        }
        self.capture_search_selection();
    }

    /// Start (or restart) a search for `needle`; an empty needle clears it.
    pub fn search_set(&mut self, needle: &str) -> Result<()> {
        if needle.is_empty() {
            return self.search_clear();
        }
        if self.search.is_none() {
            self.search = Some(Search::new(&self.terminal)?);
        }
        let Some(search) = self.search.as_mut() else {
            return Ok(());
        };
        search.set_needle(needle)?;
        search.feed()?;
        self.search_selected = None;
        Ok(())
    }

    /// Make up to `max_ticks` steps of search progress.
    ///
    /// A step that needs the terminal feeds it first; the caller spreads the
    /// ticks over frames and keeps the UI responsive.
    pub fn search_step(&mut self, max_ticks: usize) -> Result<SearchStatus> {
        let Some(search) = self.search.as_mut() else {
            return Ok(SearchStatus::Complete);
        };
        let mut status = SearchStatus::FeedRequired;
        for _ in 0..max_ticks.max(1) {
            status = search.tick()?;
            match status {
                SearchStatus::Running => continue,
                SearchStatus::FeedRequired => search.feed()?,
                SearchStatus::Complete => break,
            }
        }
        if status == SearchStatus::Complete {
            self.capture_search_selection();
        }
        Ok(status)
    }

    /// Counts and the selected index for the find bar.
    pub fn search_progress(&self) -> Result<SearchProgress> {
        let Some(search) = self.search.as_ref() else {
            return Ok(SearchProgress::default());
        };
        Ok(SearchProgress {
            total: search.total()?,
            selected: search.selected_index()?,
            running: search.status()? != SearchStatus::Complete,
        })
    }

    /// Select the next or previous match and scroll it into view.
    pub fn search_navigate(&mut self, direction: SearchDirection) -> Result<SearchProgress> {
        if self.search.is_none() {
            return Ok(SearchProgress::default());
        }
        let Some(search) = self.search.as_mut() else {
            return Ok(SearchProgress::default());
        };
        match direction {
            SearchDirection::Next => {
                search.select_next()?;
            }
            SearchDirection::Previous => {
                search.select_prev()?;
            }
        }
        self.capture_search_selection();
        self.refresh()?;
        self.search_progress()
    }

    /// Drop the search and its highlights.
    pub fn search_clear(&mut self) -> Result<()> {
        self.search = None;
        self.search_selected = None;
        self.refresh()
    }

    /// Whether a search is open.
    pub fn has_search(&self) -> bool {
        self.search.is_some()
    }

    /// Row-major match flags of the viewport: 0 none, 1 match, 2 selected.
    pub fn search_cells(&self, cols: u16, rows: u16) -> Vec<u8> {
        let mut cells = vec![0u8; cols as usize * rows as usize];
        let Some(search) = self.search.as_ref() else {
            return cells;
        };
        let Ok(matches) = search.viewport_matches() else {
            return cells;
        };
        for selection in &matches {
            if let Some(range) = self.viewport_range(selection) {
                mark_range(&mut cells, cols, rows, range, 1);
            }
        }
        if let Some(range) = self.search_selected {
            mark_range(&mut cells, cols, rows, range, 2);
        }
        cells
    }

    fn capture_search_selection(&mut self) {
        self.search_selected = None;
        let Some(search) = self.search.as_ref() else {
            return;
        };
        let Ok(Some(selection)) = search.selected_match() else {
            return;
        };
        self.search_selected = self.viewport_range(&selection);
    }

    fn viewport_range(&self, selection: &GhosttySelection) -> Option<(u16, u32, u16, u32)> {
        let start = self
            .terminal
            .point_from_grid_ref(&selection.start, GhosttyPointTag::Viewport)
            .ok()??;
        let end = self
            .terminal
            .point_from_grid_ref(&selection.end, GhosttyPointTag::Viewport)
            .ok()??;
        Some((start.x, start.y, end.x, end.y))
    }

    /// The link under a viewport cell: an OSC 8 hyperlink first, a plain URL
    /// in the row second. Only `http`, `https` and `mailto` come back.
    pub fn hyperlink_at(&mut self, x: u16, y: u32) -> Result<Option<String>> {
        let reference = self.terminal.grid_ref_at(GhosttyPoint::viewport(x, y))?;
        if let Some(uri) = self.terminal.hyperlink_uri(&reference)?
            && links::openable(&uri)
        {
            return Ok(Some(uri));
        }
        let line = self.line_cells(y)?;
        Ok(links::url_at(&line, x as usize).filter(|url| links::openable(url)))
    }

    /// One viewport row as one character per column, blanks as spaces.
    pub fn line_cells(&mut self, row: u32) -> Result<Vec<char>> {
        let (cols, rows) = self.size()?;
        if row >= rows as u32 {
            return Ok(Vec::new());
        }
        self.refresh()?;
        let cells = self.render.row_cells(row as u16)?;
        let mut line: Vec<char> = cells
            .into_iter()
            .map(|cell| cell.ch.unwrap_or(' '))
            .collect();
        line.truncate(cols as usize);
        Ok(line)
    }

    fn prompt_input_row(&self) -> Option<u32> {
        let abs = self.input_abs_row?;
        let offset = self.terminal.scrollbar().ok()?.offset as u32;
        let (_cols, rows) = self.size().ok()?;
        let row = abs.checked_sub(offset)?;
        (row < u32::from(rows)).then_some(row)
    }

    fn input_line(&mut self) -> Option<String> {
        let start = self.input_start_col?;
        let row = self.prompt_input_row()?;
        let line = self.line_cells(row).ok()?;
        let text: String = line.get(start as usize..)?.iter().collect();
        let text = text.trim_end().to_owned();
        (!text.is_empty()).then_some(text)
    }

    /// The text typed at the current prompt, from the input start to the
    /// cursor, when the cursor is at the end of a single input row.
    pub fn input_text(&mut self) -> Option<(String, u16, u32)> {
        if !self.cursor_at_prompt() {
            return None;
        }
        let start = self.input_start_col?;
        let row = self.prompt_input_row()?;
        let (cx, cy) = self.cursor().ok()?;
        if u32::from(cy) != row || cx < start {
            return None;
        }
        let line = self.line_cells(row).ok()?;
        let start = start as usize;
        let end = (cx as usize).min(line.len());
        if start > end {
            return None;
        }
        if line
            .get(end..)
            .is_some_and(|rest| rest.iter().any(|ch| !ch.is_whitespace()))
        {
            return None;
        }
        let text: String = line[start..end].iter().collect();
        Some((text, cx, row))
    }

    /// Replace the text typed at the current prompt with `text`.
    pub fn replace_input(&mut self, text: &str) -> io::Result<()> {
        let Some((current, _, _)) = self.input_text() else {
            return Ok(());
        };
        for _ in 0..current.chars().count() {
            self.send_key(GhosttyKey::Backspace)?;
        }
        if !text.is_empty() {
            self.paste(text, true)
                .map_err(|err| io::Error::other(err.to_string()))?;
        }
        Ok(())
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
        event.set_consumed_mods(input.consumed_mods)?;
        event.set_text(&input.text)?;
        if let Some(codepoint) = input.unshifted {
            event.set_unshifted_codepoint(codepoint)?;
        }
        self.encoder.encode(&event)
    }

    /// Paste clipboard text through the terminal's paste path, which applies
    /// bracketed paste and the line-break safety rule.
    pub fn paste(&mut self, text: &str, allow_unsafe: bool) -> Result<PasteOutcome> {
        let outcome = self.terminal.paste(text, allow_unsafe);
        if matches!(outcome, Ok(PasteOutcome::Written)) {
            self.input_typed = true;
        }
        outcome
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

    /// Move the viewport so scrollback row `row` is at its top.
    pub fn scroll_to(&mut self, row: usize) -> Result<()> {
        self.terminal.scroll_to(row)?;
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

    /// Whether a resize may pull rows out of scrollback into the active area.
    ///
    /// A pty with its own screen buffer (ConPTY) needs this off: the grid
    /// must not show scrollback rows the pty will not repaint.
    pub fn set_resize_pull_scrollback(&mut self, enabled: bool) -> Result<()> {
        self.terminal.set_resize_pull_scrollback(enabled)?;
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
        self.selection_text = None;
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
        self.selection_text = None;
        self.refresh()
    }

    /// Finish a drag: the selection stays, and its text is captured so a
    /// program repainting the selected cells does not change what Copy
    /// returns.
    pub fn end_selection(&mut self) {
        self.selection_anchor = None;
        self.freeze_selection();
    }

    /// Select the word under a viewport cell.
    pub fn select_word_at(&mut self, x: u16, y: u32) -> Result<()> {
        let reference = self.terminal.grid_ref_at(GhosttyPoint::viewport(x, y))?;
        self.selection_anchor = None;
        self.selection_text = None;
        if let Some(selection) = self.terminal.select_word(reference)? {
            self.terminal.set_selection(Some(&selection))?;
            self.freeze_selection();
        }
        self.refresh()
    }

    /// Select the line under a viewport cell.
    pub fn select_line_at(&mut self, x: u16, y: u32) -> Result<()> {
        let reference = self.terminal.grid_ref_at(GhosttyPoint::viewport(x, y))?;
        self.selection_anchor = None;
        self.selection_text = None;
        if let Some(selection) = self.terminal.select_line(reference)? {
            self.terminal.set_selection(Some(&selection))?;
            self.freeze_selection();
        }
        self.refresh()
    }

    /// Capture the text currently under the selection.
    fn freeze_selection(&mut self) {
        self.selection_text = self
            .terminal
            .selection()
            .map(|selection| self.terminal.selection_text(&selection).unwrap_or_default());
    }

    /// The selected text, or an empty string when nothing is selected.
    ///
    /// A finished selection returns the text captured when it was made: a
    /// TUI like omo repaints its cells in place, and Copy must return what
    /// the user selected, not what the program drew there since.
    pub fn selection_text(&self) -> Result<String> {
        if let Some(text) = &self.selection_text {
            return Ok(text.clone());
        }
        match self.terminal.selection() {
            Some(selection) => self.terminal.selection_text(&selection),
            None => Ok(String::new()),
        }
    }

    /// Whether the session has a selection.
    pub fn has_selection(&self) -> bool {
        self.selection_text.is_some() || self.terminal.selection().is_some()
    }

    /// Drop the selection and the captured text.
    pub fn clear_selection(&mut self) -> Result<()> {
        self.selection_anchor = None;
        self.selection_text = None;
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
    /// The cell size is in physical pixels; image protocols and the size
    /// reports (CSI 18 t and friends) need it.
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

    /// Every Kitty graphics image placement in the last snapshot.
    ///
    /// Draw them by `layer`, then by `z`, lowest first.
    pub fn images(&mut self) -> Result<Vec<ImagePlacement>> {
        self.refresh()?;
        self.render.images()
    }

    /// Store and draw Kitty graphics images, or turn the protocol off.
    pub fn set_kitty_graphics(&mut self, enabled: bool) -> Result<()> {
        self.terminal
            .set_kitty_storage_limit(if enabled { None } else { Some(0) })
    }

    /// Changes whenever a placement moved, appeared or went away.
    pub fn image_generation(&mut self) -> Result<u64> {
        self.refresh()?;
        self.render.placements_generation()
    }

    /// RGBA pixels of a stored image, read once per `(id, generation)`.
    pub fn image_pixels(&self, image_id: u32) -> Option<Image> {
        self.terminal.image_pixels(image_id)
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

/// Turn a library error into the I/O error shape the input paths use.
fn vt_error(err: tking_vt_sys::Error) -> io::Error {
    io::Error::other(err.to_string())
}

/// Turn an OSC 7 `file://` URL or an OSC 9;9 path into a local path.
fn decode_pwd(raw: &str) -> String {
    let path = match raw.strip_prefix("file://") {
        Some(rest) => {
            let path = rest.find('/').map_or(rest, |at| &rest[at..]);
            percent_decode(path)
        }
        // OSC 9;9 quotes a path that may contain spaces, as ConEmu does.
        None => raw.trim_matches('"').to_owned(),
    };
    // `file:///C:/x` leaves `/C:/x`; Windows paths have no leading slash.
    let bytes = path.as_bytes();
    if path.starts_with('/') && bytes.len() > 2 && bytes[2] == b':' {
        path[1..].to_owned()
    } else {
        path
    }
}

/// Decode `%XX` escapes; invalid ones stay as they are.
fn percent_decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' && index + 2 < bytes.len() {
            let high = (bytes[index + 1] as char).to_digit(16);
            let low = (bytes[index + 2] as char).to_digit(16);
            if let (Some(high), Some(low)) = (high, low) {
                out.push((high * 16 + low) as u8);
                index += 3;
                continue;
            }
        }
        out.push(bytes[index]);
        index += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Mark every viewport cell in a linear range, clipped to the grid.
fn mark_range(
    cells: &mut [u8],
    cols: u16,
    rows: u16,
    (start_x, start_y, end_x, end_y): (u16, u32, u16, u32),
    value: u8,
) {
    if cols == 0 || rows == 0 {
        return;
    }
    let last_row = rows as u32 - 1;
    let last_col = cols as u32 - 1;
    for y in start_y..=end_y.min(last_row) {
        let first = if y == start_y { start_x as u32 } else { 0 };
        let last = if y == end_y { end_x as u32 } else { last_col };
        if first > last {
            continue;
        }
        let row = y as usize * cols as usize;
        for x in first..=last.min(last_col) {
            cells[row + x as usize] = value;
        }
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
    fn resize_with_pull_disabled_keeps_the_viewport_anchored() {
        let feed = |session: &mut Session| session.feed(b"a\r\nb\r\nc\r\nd\r\ne");

        let mut pulled = Session::new(5, 3).expect("create session");
        feed(&mut pulled);
        pulled.resize(5, 4, 8, 16).expect("resize");
        assert_eq!(
            pulled.text().expect("text")[0],
            "b",
            "the default pulls a scrollback row into the viewport"
        );

        let mut anchored = Session::new(5, 3).expect("create session");
        anchored
            .set_resize_pull_scrollback(false)
            .expect("pull flag");
        feed(&mut anchored);
        anchored.resize(5, 4, 8, 16).expect("resize");
        let rows = anchored.text().expect("text");
        assert_eq!(
            rows[0], "c",
            "without pull the viewport keeps its first row"
        );
        assert_eq!(rows[3], "", "the added row is blank");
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
            consumed_mods: 0,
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

    #[test]
    fn paste_with_consent_writes_a_line_break_outside_bracketed_paste() {
        use tking_vt_sys::PasteOutcome;

        let (mut session, sink) = session_with_sink();
        let outcome = session.paste("a\nb", true).expect("paste");

        assert_eq!(outcome, PasteOutcome::Written);
        assert_eq!(sink.0.lock().unwrap().as_slice(), b"a\rb");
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

        let bar = session.scrollbar().expect("scrollbar");
        let range = bar.total - bar.len;
        session.scroll_to(range / 2).expect("scroll to row");
        let middle = session.scrollbar().expect("scrollbar");
        assert_eq!(middle.offset, range / 2);
        assert_ne!(session.text().expect("middle text"), bottom);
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
    fn a_selection_keeps_its_text_when_the_program_redraws_the_cells() {
        let mut session = Session::new(20, 4).expect("create session");
        session.feed(b"hello world\r\nsecond line");
        session.begin_selection(0, 0).expect("start selection");
        session.extend_selection(4, 0).expect("extend selection");
        assert_eq!(session.selection_text().expect("selection text"), "hello");
        session.end_selection();

        session.feed(b"\x1b[1;1HXXXXX world");
        assert!(session.has_selection());
        assert_eq!(session.selection_text().expect("selection text"), "hello");
        assert!(session.selection_cells(20, 4)[0]);

        session.feed(b"\r\nthird\r\nfourth\r\nfifth");
        assert_eq!(session.selection_text().expect("selection text"), "hello");

        session.clear_selection().expect("clear selection");
        assert!(!session.has_selection());
        assert_eq!(session.selection_text().expect("selection text"), "");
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

        session.feed(b"\x1b[2;1HCHANGED");
        assert_eq!(
            session.selection_text().expect("selection text"),
            "second line"
        );
    }

    fn settle_search(session: &mut Session) {
        for _ in 0..200 {
            if session.search_step(64).expect("step") == SearchStatus::Complete {
                return;
            }
        }
        panic!("search did not finish");
    }

    #[test]
    fn search_marks_viewport_cells_and_selects_the_newest() {
        let mut session = Session::new(20, 6).expect("create session");
        session.feed(b"one needle\r\ntwo\r\nthree needle");

        session.search_set("needle").expect("set needle");
        settle_search(&mut session);

        let progress = session.search_progress().expect("progress");
        assert_eq!(progress.total, 2);
        assert!(!progress.running);

        let cells = session.search_cells(20, 6);
        assert_eq!(cells[4], 1, "the first match's column");
        assert_eq!(cells[0], 0);

        let progress = session
            .search_navigate(SearchDirection::Next)
            .expect("next");
        assert_eq!(progress.selected, Some(0));
        let cells = session.search_cells(20, 6);
        assert_eq!(cells[2 * 20 + 6], 2, "the selected match is distinct");
    }

    #[test]
    fn output_after_the_needle_refreshes_the_highlights() {
        let mut session = Session::new(20, 4).expect("create session");
        session.search_set("needle").expect("set needle");
        session.feed(b"needle here\r\n");
        settle_search(&mut session);

        let cells = session.search_cells(20, 4);
        assert!(
            cells.contains(&1),
            "the match arrived after the needle: {cells:?}"
        );
    }

    #[test]
    fn clearing_the_search_drops_every_highlight() {
        let mut session = Session::new(20, 4).expect("create session");
        session.feed(b"needle here");
        session.search_set("needle").expect("set needle");
        settle_search(&mut session);
        assert!(session.search_cells(20, 4).contains(&1));

        session.search_clear().expect("clear");
        assert!(!session.has_search());
        assert!(!session.search_cells(20, 4).contains(&1));
    }

    #[test]
    fn output_while_the_bar_is_open_keeps_the_search_fresh() {
        let mut session = Session::new(20, 4).expect("create session");
        session.feed(b"needle one\r\n");
        session.search_set("needle").expect("set needle");
        settle_search(&mut session);
        assert_eq!(session.search_progress().expect("progress").total, 1);

        session.feed(b"needle two\r\n");
        settle_search(&mut session);
        assert_eq!(session.search_progress().expect("progress").total, 2);
    }

    #[test]
    fn hyperlink_at_prefers_osc8_and_falls_back_to_plain_urls() {
        let mut session = Session::new(60, 4).expect("create session");
        session
            .feed(b"\x1b]8;;https://ghostty.org\x1b\\ghostty\x1b]8;;\x1b\\ https://example.com/x");

        assert_eq!(
            session.hyperlink_at(1, 0).expect("hyperlink"),
            Some("https://ghostty.org".to_owned())
        );
        assert_eq!(
            session.hyperlink_at(10, 0).expect("plain url"),
            Some("https://example.com/x".to_owned())
        );
        assert_eq!(session.hyperlink_at(7, 0).expect("space"), None);
    }

    #[test]
    fn a_hyperlink_with_another_scheme_is_ignored() {
        let mut session = Session::new(40, 2).expect("create session");
        session.feed(b"\x1b]8;;file:///c:/windows\x1b\\evil\x1b]8;;\x1b\\");
        assert_eq!(session.hyperlink_at(0, 0).expect("hyperlink"), None);
    }

    #[test]
    fn line_cells_is_one_character_per_column() {
        let mut session = Session::new(10, 2).expect("create session");
        session.feed("a\u{4f60}b".as_bytes());
        let line = session.line_cells(0).expect("line");
        assert_eq!(line.len(), 10);
        assert_eq!(&line[..4], &['a', '\u{4f60}', ' ', 'b']);
        assert!(line[4..].iter().all(|c| *c == ' '));
    }

    #[derive(Default)]
    struct FakeClipboard {
        text: Mutex<Option<String>>,
        written: Mutex<Vec<String>>,
    }

    impl crate::clipboard::Clipboard for FakeClipboard {
        fn read_text(&self) -> Option<String> {
            self.text.lock().unwrap().clone()
        }

        fn write_text(&self, text: &str) -> bool {
            self.written.lock().unwrap().push(text.to_owned());
            true
        }
    }

    fn session_with_clipboard(policy: ClipboardPolicy) -> (Session, Arc<FakeClipboard>, Sink) {
        let clipboard = Arc::new(FakeClipboard::default());
        let sink = Sink::default();
        let mut session = Session::new(20, 4).expect("create session");
        session
            .attach_writer(Box::new(sink.clone()))
            .expect("attach writer");
        session
            .set_clipboard(clipboard.clone(), policy)
            .expect("set clipboard");
        (session, clipboard, sink)
    }

    #[test]
    fn osc52_write_reaches_the_clipboard_when_allowed() {
        use crate::clipboard::Access;

        let (mut session, clipboard, _sink) = session_with_clipboard(ClipboardPolicy {
            write: Access::Allow,
            read: Access::Deny,
        });
        session.feed(b"\x1b]52;c;aGk=\x07");
        assert_eq!(*clipboard.written.lock().unwrap(), vec!["hi".to_owned()]);
    }

    #[test]
    fn osc52_write_is_denied_by_policy() {
        use crate::clipboard::Access;

        let (mut session, clipboard, _sink) = session_with_clipboard(ClipboardPolicy {
            write: Access::Deny,
            read: Access::Deny,
        });
        session.feed(b"\x1b]52;c;aGk=\x07");
        assert!(clipboard.written.lock().unwrap().is_empty());
    }

    #[test]
    fn osc52_read_is_denied_by_default_and_allowed_on_request() {
        use crate::clipboard::Access;

        let (mut session, clipboard, sink) = session_with_clipboard(ClipboardPolicy::default());
        *clipboard.text.lock().unwrap() = Some("secret".to_owned());
        session.feed(b"\x1b]52;c;?\x07");
        let denied = String::from_utf8_lossy(&sink.0.lock().unwrap()).into_owned();
        assert!(!denied.contains("c2VjcmV0"), "denied reply: {denied:?}");

        let (mut session, clipboard, sink) = session_with_clipboard(ClipboardPolicy {
            write: Access::Allow,
            read: Access::Allow,
        });
        *clipboard.text.lock().unwrap() = Some("secret".to_owned());
        session.feed(b"\x1b]52;c;?\x07");
        let allowed = String::from_utf8_lossy(&sink.0.lock().unwrap()).into_owned();
        assert!(allowed.contains("c2VjcmV0"), "allowed reply: {allowed:?}");
    }

    #[test]
    fn input_text_reads_the_prompt_line_and_captures_the_command() {
        let (mut session, _sink) = session_with_sink();
        session.feed(b"\x1b]133;A\x07PS> \x1b]133;B\x07");
        session.write(b"git st").expect("write input");
        session.feed(b"git st");
        let (text, col, row) = session.input_text().expect("input text");
        assert_eq!(text, "git st");
        assert_eq!((col, row), (10, 0));
        session.feed(b"\x1b[D");
        assert!(session.input_text().is_none(), "cursor is not at the end");
        session.feed(b"\x1b[C\r\n\x1b]133;C\x07\x1b]133;D;0\x07");
        let events = session.take_events();
        assert_eq!(events.len(), 1, "{events:?}");
        match &events[0] {
            SessionEvent::CommandFinished { command, .. } => assert_eq!(command, "git st"),
            other => panic!("expected a finished command, got {other:?}"),
        }
    }

    #[test]
    fn input_text_follows_the_drawn_prompt_row() {
        let (mut session, _sink) = session_with_sink();
        session.feed(b"\x1b]133;B\x07\r\nPS> ");

        let (text, col, row) = session.input_text().expect("input text");
        assert_eq!((text.as_str(), col, row), ("", 4, 1));
        assert_eq!(
            session.prompt_marks(),
            vec![PromptMark {
                row: 1,
                kind: PromptMarkKind::Prompt
            }]
        );
    }

    #[test]
    fn shell_integration_marks_a_failed_command() {
        let mut session = Session::new(20, 6).expect("create session");
        session.feed(b"\x1b]133;A\x07PS> \x1b]133;B\x07");
        session.feed(b"\x1b]133;C;cmdline_url=ls\x07out\r\n\x1b]133;D;2\x07");

        assert_eq!(
            session.prompt_marks(),
            vec![PromptMark {
                row: 0,
                kind: PromptMarkKind::Failed
            }]
        );
        let events = session.take_events();
        assert_eq!(events.len(), 1, "{events:?}");
        match &events[0] {
            SessionEvent::CommandFinished {
                exit,
                command,
                duration,
            } => {
                assert_eq!(*exit, 2);
                assert_eq!(command, "ls");
                assert!(*duration < Duration::from_secs(1));
            }
            other => panic!("expected a finished command, got {other:?}"),
        }
        assert!(session.take_events().is_empty(), "events are drained");
    }

    #[test]
    fn a_successful_command_gets_the_neutral_mark() {
        let mut session = Session::new(20, 6).expect("create session");
        session.feed(b"\x1b]133;A\x07PS> \x1b]133;B\x07ls\x1b]133;C\x07ok\r\n\x1b]133;D;0\x07");

        assert_eq!(
            session.prompt_marks(),
            vec![PromptMark {
                row: 0,
                kind: PromptMarkKind::Ok
            }]
        );
    }

    #[test]
    fn a_fresh_prompt_has_no_status_yet() {
        let mut session = Session::new(20, 6).expect("create session");
        session.feed(b"\x1b]133;A\x07PS> \x1b]133;B\x07");

        assert_eq!(
            session.prompt_marks(),
            vec![PromptMark {
                row: 0,
                kind: PromptMarkKind::Prompt
            }]
        );
        assert!(session.take_events().is_empty());
    }

    #[test]
    fn a_screen_clear_keeps_the_prompt_row() {
        // Windows PowerShell clears the screen on its first prompt, right
        // after the shell sent the marks for it.
        let mut session = Session::new(20, 4).expect("create session");
        session.feed(b"\x1b]133;A\x07\x1b]133;B\x07");
        session.feed(b"\x1b[2J\x1b[m\x1b[HPS> ");

        assert_eq!(
            session.prompt_marks(),
            vec![PromptMark {
                row: 0,
                kind: PromptMarkKind::Prompt
            }]
        );
    }

    #[test]
    fn alt_screen_hides_the_shell_and_restores_it() {
        let mut session = Session::new(20, 4).expect("create session");
        session.feed(b"shell line");
        assert_eq!(session.text().expect("text")[0], "shell line");

        session.feed(b"\x1b[?1049h");
        let rows = session.text().expect("text");
        assert!(rows.iter().all(|row| row.trim().is_empty()), "{rows:?}");
        session.feed(b"\x1b[1;1Hagent frame");
        assert_eq!(session.text().expect("text")[0].trim_end(), "agent frame");

        session.feed(b"\x1b[?1049l");
        assert_eq!(session.text().expect("text")[0], "shell line");
    }

    #[test]
    fn a_cleared_row_is_not_a_prompt() {
        let mut session = Session::new(20, 4).expect("create session");
        session.feed(b"\x1b]133;A\x07PS> \x1b]133;B\x07");
        session.feed(b"\x1b[2J\x1b[H");

        assert!(session.prompt_marks().is_empty());
    }

    #[test]
    fn working_dir_decodes_osc_7_and_osc_9_9() {
        let mut session = Session::new(20, 4).expect("create session");
        session.feed(b"\x1b]9;9;C:\\Users\\me\\proj\x07");
        assert_eq!(
            session.working_dir().as_deref(),
            Some("C:\\Users\\me\\proj")
        );

        session.feed(b"\x1b]9;9;\"C:\\Users\\me\\My Dir\"\x07");
        assert_eq!(
            session.working_dir().as_deref(),
            Some("C:\\Users\\me\\My Dir")
        );

        session.feed(b"\x1b]7;file://host/C:/Users/me/My%20Dir\x07");
        assert_eq!(session.working_dir().as_deref(), Some("C:/Users/me/My Dir"));
    }

    #[test]
    fn a_prompt_marked_before_its_text_lands_on_the_text_row() {
        // The shape the integration script sends: the prompt start and the
        // directory before the prompt text, the exit code and the input start
        // after it.
        let mut session = Session::new(40, 6).expect("create session");
        session.feed(b"\x1b]9;9;\"C:\\\"\x07\x1b]133;A\x07PS> \x1b]133;B\x07");
        session.feed(b"cmd\r\n\x1b]133;C\x07");
        session.feed(b"\x1b]9;9;\"C:\\\"\x07\x1b]133;A\x07PS> \x1b]133;D;7\x07\x1b]133;B\x07");

        assert_eq!(
            session.prompt_marks(),
            vec![
                PromptMark {
                    row: 0,
                    kind: PromptMarkKind::Failed
                },
                PromptMark {
                    row: 1,
                    kind: PromptMarkKind::Prompt
                }
            ]
        );
    }

    #[test]
    fn a_click_moves_the_shell_cursor_at_the_prompt() {
        let (mut session, sink) = session_with_sink();
        session.feed(b"\x1b]133;A\x07PS> \x1b]133;B\x07");

        assert!(session.move_cursor_to(6, 0).expect("move right"));
        assert_eq!(sink.0.lock().unwrap().as_slice(), b"\x1b[C\x1b[C");

        sink.0.lock().unwrap().clear();
        assert!(session.move_cursor_to(0, 0).expect("move home"));
        assert_eq!(sink.0.lock().unwrap().as_slice(), b"\x1b[H");
    }

    #[test]
    fn a_click_does_not_move_the_cursor_away_from_the_prompt() {
        let (mut session, sink) = session_with_sink();
        session.feed(b"out\r\n");
        assert!(!session.move_cursor_to(2, 0).expect("no move"));
        assert!(sink.0.lock().unwrap().is_empty());
    }

    #[test]
    fn jumping_between_prompts_moves_the_viewport() {
        let mut session = Session::new(20, 4).expect("create session");
        for _ in 0..8 {
            session.feed(b"\x1b]133;A\x07PS> \x1b]133;B\x07\r\n");
        }

        session.scroll(-100).expect("scroll to the top");
        let top = session.scrollbar().expect("scrollbar").offset;
        session.jump_to_prompt(1).expect("next prompt");
        let next = session.scrollbar().expect("scrollbar").offset;
        assert!(next > top, "top {top}, next {next}");
    }
}
