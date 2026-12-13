//! Integration-style tests against the vendored library: they feed real
//! VT bytes and read back what the safe wrappers expose.

use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use crate::ffi::*;
use crate::*;

static BELLS: AtomicUsize = AtomicUsize::new(0);
static TITLE_CHANGES: AtomicUsize = AtomicUsize::new(0);
static REPLIES: Mutex<Vec<u8>> = Mutex::new(Vec::new());
static PASTED: Mutex<Vec<u8>> = Mutex::new(Vec::new());

fn count_bell() {
    BELLS.fetch_add(1, Ordering::SeqCst);
}

fn count_title_change() {
    TITLE_CHANGES.fetch_add(1, Ordering::SeqCst);
}

fn record_reply(bytes: &[u8]) {
    REPLIES.lock().unwrap().extend_from_slice(bytes);
}

fn record_paste(bytes: &[u8]) {
    PASTED.lock().unwrap().extend_from_slice(bytes);
}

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
fn a_combining_mark_stays_in_one_cell() {
    let mut terminal = Terminal::new(20, 2).expect("terminal");
    terminal.vt_write("e\u{0301}x".as_bytes());
    let mut render = RenderState::new().expect("render");
    render.update(&terminal).expect("update");

    let row = render.row_cells(0).expect("row");
    assert_eq!(row[0].ch, Some('e'));
    assert_eq!(row[0].cluster.as_deref(), Some("e\u{0301}"));
    // A one-codepoint cell keeps no cluster, so the hot path allocates nothing.
    assert_eq!(row[1].ch, Some('x'));
    assert_eq!(row[1].cluster, None);
    assert_eq!(render.row_text(0).expect("text"), "e\u{0301}x");
}

#[test]
fn a_variation_selector_joins_the_base_cell() {
    let mut terminal = Terminal::new(20, 2).expect("terminal");
    terminal.vt_write("\u{2764}\u{FE0F}".as_bytes());
    let mut render = RenderState::new().expect("render");
    render.update(&terminal).expect("update");

    let row = render.row_cells(0).expect("row");
    assert_eq!(row[0].ch, Some('\u{2764}'));
    assert_eq!(row[0].cluster.as_deref(), Some("\u{2764}\u{FE0F}"));
}

#[test]
fn a_kitty_image_reports_a_placement_and_pixels() {
    let mut terminal = Terminal::new(20, 4).expect("terminal");
    if terminal.kitty_graphics().is_none() {
        return;
    }
    // Placements need a cell size: without one the library reports zero
    // sized images and drops them from the list.
    terminal.resize(20, 4, 10, 20).expect("resize");
    // 2x2 opaque red, transmitted inline as raw RGBA (f=32).
    terminal.vt_write(b"\x1b_Ga=T,f=32,s=2,v=2,i=7;/wAA//8AAP//AAD//wAA/w==\x1b\\");

    let mut render = RenderState::new().expect("render");
    render.update(&terminal).expect("update");
    println!(
        "stored = {:?}",
        terminal.image_pixels(7).map(|i| (i.width, i.height))
    );
    let placements = render.images().expect("images");
    assert_eq!(placements.len(), 1, "one placement for one image");
    let placement = placements[0];
    assert_eq!(placement.image_id, 7);
    assert_eq!(placement.grid_cols, 1, "a 2 px image in a wide cell");
    assert!(placement.generation > 0);

    let image = terminal.image_pixels(7).expect("pixels");
    assert_eq!((image.width, image.height), (2, 2));
    assert_eq!(image.rgba.len(), 16);
    assert_eq!(&image.rgba[..4], &[255, 0, 0, 255]);
    assert!(terminal.image_pixels(99).is_none(), "unknown id");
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
fn bell_callback_fires() {
    let mut terminal = Terminal::new(20, 2).expect("terminal");
    terminal
        .set_callbacks(TerminalCallbacks {
            bell: Some(Box::new(count_bell)),
            ..Default::default()
        })
        .expect("callbacks");
    terminal.vt_write(b"\x07");
    assert_eq!(BELLS.load(Ordering::SeqCst), 1);
}

#[test]
fn write_pty_callback_receives_query_replies() {
    let mut terminal = Terminal::new(20, 2).expect("terminal");
    terminal
        .set_callbacks(TerminalCallbacks {
            write_pty: Some(Box::new(record_reply)),
            ..Default::default()
        })
        .expect("callbacks");
    // DECRQM for mode 7 (autowrap); the terminal answers with DECRPM.
    terminal.vt_write(b"\x1b[?7$p");
    let replies = REPLIES.lock().unwrap().clone();
    assert!(
        replies.starts_with(b"\x1b[?7;") && replies.ends_with(b"$y"),
        "unexpected reply: {replies:?}"
    );
}

#[test]
fn title_changed_callback_fires() {
    let mut terminal = Terminal::new(20, 2).expect("terminal");
    terminal
        .set_callbacks(TerminalCallbacks {
            title_changed: Some(Box::new(count_title_change)),
            ..Default::default()
        })
        .expect("callbacks");
    terminal.vt_write(b"\x1b]0;tking\x07");
    assert_eq!(TITLE_CHANGES.load(Ordering::SeqCst), 1);
    assert_eq!(terminal.title().as_deref(), Some("tking"));
}

#[test]
fn callbacks_can_capture_state() {
    // The pty writer and app state reach callbacks this way.
    let bells = std::rc::Rc::new(std::cell::Cell::new(0usize));
    let counter = std::rc::Rc::clone(&bells);
    let mut terminal = Terminal::new(20, 2).expect("terminal");
    terminal
        .set_callbacks(TerminalCallbacks {
            bell: Some(Box::new(move || counter.set(counter.get() + 1))),
            ..Default::default()
        })
        .expect("callbacks");
    terminal.vt_write(b"\x07\x07");
    assert_eq!(bells.get(), 2);
}

#[test]
fn paste_wraps_in_bracketed_mode_and_flags_unsafe() {
    // Without a `write_pty` callback there is nowhere to send the paste.
    let mut bare = Terminal::new(20, 2).expect("terminal");
    assert!(bare.paste("hi", false).is_err());

    let mut terminal = Terminal::new(20, 2).expect("terminal");
    terminal
        .set_callbacks(TerminalCallbacks {
            write_pty: Some(Box::new(record_paste)),
            ..Default::default()
        })
        .expect("callbacks");

    // Without bracketed paste mode the text goes through as-is.
    assert_eq!(
        terminal.paste("hi", false).expect("paste"),
        PasteOutcome::Written
    );
    // With it, the terminal wraps the text in the bracketed markers.
    terminal.vt_write(b"\x1b[?2004h");
    assert_eq!(
        terminal.paste("hi", false).expect("paste"),
        PasteOutcome::Written
    );
    assert_eq!(*PASTED.lock().unwrap(), b"hi\x1b[200~hi\x1b[201~");

    // Inside a bracketed paste a line break is safe; outside it could run a
    // command, so it needs explicit consent.
    terminal.vt_write(b"\x1b[?2004l");
    assert_eq!(
        terminal.paste("rm -rf /\n", false).expect("paste"),
        PasteOutcome::Unsafe
    );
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

#[test]
fn search_finds_a_needle_across_scrollback() {
    let mut terminal = Terminal::new(20, 4).expect("terminal");
    for line in 0..50 {
        terminal.vt_write(format!("line{line}\r\n").as_bytes());
    }
    terminal.vt_write(b"a needle in history\r\n");

    let mut search = Search::new(&terminal).expect("search");
    search.set_needle("needle").expect("needle");
    assert_eq!(search.status().expect("status"), SearchStatus::FeedRequired);
    search.run().expect("run");

    assert_eq!(search.status().expect("status"), SearchStatus::Complete);
    assert_eq!(search.total().expect("total"), 1);
    assert_eq!(search.selected_index().expect("index"), None);
}

#[test]
fn search_next_and_prev_walk_and_wrap() {
    let mut terminal = Terminal::new(20, 10).expect("terminal");
    terminal.vt_write(b"x\r\nx\r\nx\r\n");

    let mut search = Search::new(&terminal).expect("search");
    search.set_needle("x").expect("needle");
    search.run().expect("run");
    assert_eq!(search.total().expect("total"), 3);

    assert!(search.select_next().expect("next"));
    let first = search.selected_index().expect("index");
    assert!(search.selected_match().expect("match").is_some());
    assert!(search.select_next().expect("next"));
    assert_ne!(search.selected_index().expect("index"), first);
    assert!(search.select_next().expect("next"));
    assert!(search.select_next().expect("next"));
    assert_eq!(search.selected_index().expect("index"), first, "wrap");

    assert!(search.select_prev().expect("prev"));
    assert_ne!(search.selected_index().expect("index"), first);
}

#[test]
fn search_viewport_matches_clip_to_the_screen() {
    let mut terminal = Terminal::new(20, 4).expect("terminal");
    terminal.vt_write(b"match one\r\nmatch two\r\nmatch three\r\n");

    let mut search = Search::new(&terminal).expect("search");
    search.set_needle("match").expect("needle");
    search.run().expect("run");
    assert_eq!(search.total().expect("total"), 3);

    let matches = search.viewport_matches().expect("viewport matches");
    assert_eq!(matches.len(), 3);
    for selection in &matches {
        let start = terminal
            .point_from_grid_ref(&selection.start, GhosttyPointTag::Viewport)
            .expect("point")
            .expect("in viewport");
        assert_eq!(start.x, 0);
        assert!(start.y < 4);
    }
}

#[test]
fn osc8_hyperlink_uri_is_read_per_cell() {
    let mut terminal = Terminal::new(40, 2).expect("terminal");
    terminal.vt_write(b"\x1b]8;;https://example.com/x\x1b\\link\x1b]8;;\x1b\\ plain");

    let linked = terminal.cell_at(0, 0).expect("cell").expect("linked cell");
    assert!(linked.has_hyperlink().expect("hyperlink flag"));
    let reference = terminal
        .grid_ref_at(GhosttyPoint::viewport(0, 0))
        .expect("reference");
    assert_eq!(
        terminal.hyperlink_uri(&reference).expect("uri"),
        Some("https://example.com/x".to_owned())
    );

    let plain = terminal.cell_at(6, 0).expect("cell").expect("plain cell");
    assert!(!plain.has_hyperlink().expect("hyperlink flag"));
    let reference = terminal
        .grid_ref_at(GhosttyPoint::viewport(6, 0))
        .expect("reference");
    assert_eq!(terminal.hyperlink_uri(&reference).expect("uri"), None);
}

#[test]
fn clipboard_write_reaches_the_callback() {
    let seen = std::rc::Rc::new(std::cell::RefCell::new(Vec::<Vec<u8>>::new()));
    let recorder = std::rc::Rc::clone(&seen);
    let mut terminal = Terminal::new(20, 2).expect("terminal");
    terminal
        .set_callbacks(TerminalCallbacks {
            clipboard_write: Some(Box::new(move |write: &ClipboardWrite| {
                recorder
                    .borrow_mut()
                    .extend(write.contents.iter().map(|content| content.data.clone()));
                ClipboardWriteOutcome::Success
            })),
            ..Default::default()
        })
        .expect("callbacks");

    // OSC 52 write of base64("hi").
    terminal.vt_write(b"\x1b]52;c;aGk=\x07");
    assert_eq!(*seen.borrow(), vec![b"hi".to_vec()]);
}

#[test]
fn clipboard_read_policy_controls_the_answer() {
    let replies = std::rc::Rc::new(std::cell::RefCell::new(Vec::<u8>::new()));
    let sink = std::rc::Rc::clone(&replies);
    let allow = std::rc::Rc::new(std::cell::Cell::new(true));
    let policy = std::rc::Rc::clone(&allow);
    let mut terminal = Terminal::new(20, 2).expect("terminal");
    terminal
        .set_callbacks(TerminalCallbacks {
            write_pty: Some(Box::new(move |bytes: &[u8]| {
                sink.borrow_mut().extend_from_slice(bytes)
            })),
            clipboard_read: Some(Box::new(move |read: &ClipboardReadRequest| {
                assert_eq!(read.mimes, ["text/plain"]);
                if policy.get() {
                    ClipboardReadReply {
                        outcome: ClipboardReadOutcome::Success,
                        contents: vec![ClipboardContent {
                            mime: "text/plain".to_owned(),
                            data: b"hi".to_vec(),
                        }],
                    }
                } else {
                    ClipboardReadReply::new(ClipboardReadOutcome::Denied)
                }
            })),
            ..Default::default()
        })
        .expect("callbacks");

    terminal.vt_write(b"\x1b]52;c;?\x07");
    let allowed = String::from_utf8_lossy(&replies.borrow()).into_owned();
    assert!(allowed.contains("aGk="), "allowed reply: {allowed:?}");

    replies.borrow_mut().clear();
    allow.set(false);
    terminal.vt_write(b"\x1b]52;c;?\x07");
    let denied = String::from_utf8_lossy(&replies.borrow()).into_owned();
    assert!(!denied.contains("aGk="), "denied reply: {denied:?}");
}

#[test]
fn dirty_flag_tracks_changes_and_cleaning() {
    let mut terminal = Terminal::new(10, 2).expect("terminal");
    let mut render = RenderState::new().expect("render");
    render.update(&terminal).expect("update");
    render.clean().expect("clean");
    assert!(!render.dirty().expect("dirty flag"));

    terminal.vt_write(b"x");
    render.update(&terminal).expect("update");
    assert!(render.dirty().expect("dirty flag"));
    assert_eq!(render.cursor_color().expect("cursor color"), None);
}

#[test]
fn semantic_prompt_reports_each_step_and_the_exit_code() {
    let events = std::rc::Rc::new(std::cell::RefCell::new(Vec::<SemanticPromptEvent>::new()));
    let recorder = std::rc::Rc::clone(&events);
    let mut terminal = Terminal::new(20, 4).expect("terminal");
    terminal
        .set_callbacks(TerminalCallbacks {
            semantic_prompt: Some(Box::new(move |event: &SemanticPromptEvent| {
                recorder.borrow_mut().push(event.clone());
            })),
            ..Default::default()
        })
        .expect("callbacks");

    terminal.vt_write(b"\x1b]133;A\x07PS> \x1b]133;B\x07");
    terminal.vt_write(b"\x1b]133;C;cmdline_url=ls%20-la\x07out\r\n\x1b]133;D;3\x07");

    let events = events.borrow();
    assert_eq!(events.len(), 4, "{events:?}");
    assert_eq!(events[0].step, Some(PromptStep::PromptStart));
    assert_eq!(events[0].prompt, Some(PromptKind::Primary));
    assert_eq!(events[1].step, Some(PromptStep::InputStart));
    assert_eq!(events[2].step, Some(PromptStep::OutputStart));
    assert_eq!(events[2].command, "ls -la");
    assert_eq!(events[3].step, Some(PromptStep::CommandEnd));
    assert_eq!(events[3].exit_code, Some(3));
}

#[test]
fn semantic_prompt_reports_the_right_prompt_kind() {
    let seen = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    let recorder = std::rc::Rc::clone(&seen);
    let mut terminal = Terminal::new(20, 4).expect("terminal");
    terminal
        .set_callbacks(TerminalCallbacks {
            semantic_prompt: Some(Box::new(move |event: &SemanticPromptEvent| {
                recorder.borrow_mut().push(event.clone());
            })),
            ..Default::default()
        })
        .expect("callbacks");

    terminal.vt_write(b"\x1b]133;P;k=r\x07");
    assert_eq!(seen.borrow()[0].prompt, Some(PromptKind::Right), "{seen:?}");
}

#[test]
fn desktop_notification_reaches_the_callback() {
    let seen = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    let recorder = std::rc::Rc::clone(&seen);
    let mut terminal = Terminal::new(20, 4).expect("terminal");
    terminal
        .set_callbacks(TerminalCallbacks {
            desktop_notification: Some(Box::new(move |notification: &DesktopNotification| {
                recorder.borrow_mut().push(notification.clone());
            })),
            ..Default::default()
        })
        .expect("callbacks");

    terminal.vt_write(b"\x1b]9;Build done\x07");
    terminal.vt_write(b"\x1b]777;notify;tking;Deploy finished\x07");

    let seen = seen.borrow();
    assert_eq!(seen.len(), 2, "{seen:?}");
    assert_eq!(seen[0].title, "");
    assert_eq!(seen[0].body, "Build done");
    assert_eq!(seen[1].title, "tking");
    assert_eq!(seen[1].body, "Deploy finished");
}

#[test]
fn progress_reports_reach_the_callback() {
    let seen = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    let recorder = std::rc::Rc::clone(&seen);
    let mut terminal = Terminal::new(20, 4).expect("terminal");
    terminal
        .set_callbacks(TerminalCallbacks {
            progress: Some(Box::new(move |report: ProgressReport| {
                recorder.borrow_mut().push(report);
            })),
            ..Default::default()
        })
        .expect("callbacks");

    terminal.vt_write(b"\x1b]9;4;1;42\x07");
    terminal.vt_write(b"\x1b]9;4;3\x07");
    terminal.vt_write(b"\x1b]9;4;0\x07");

    let seen = seen.borrow();
    assert_eq!(seen.len(), 3, "{seen:?}");
    assert_eq!(
        seen[0],
        ProgressReport {
            state: ProgressState::Set,
            percent: Some(42)
        }
    );
    assert_eq!(seen[1].state, ProgressState::Indeterminate);
    assert_eq!(seen[1].percent, None);
    assert_eq!(seen[2].state, ProgressState::Remove);
}

#[test]
fn cursor_state_follows_osc_133() {
    let mut terminal = Terminal::new(20, 4).expect("terminal");
    terminal.vt_write(b"\x1b]133;A\x07PS> \x1b]133;B\x07");
    assert!(terminal.cursor_at_prompt().expect("cursor at prompt"));

    terminal.vt_write(b"\x1b]133;C\x07ls\r\n");
    assert!(!terminal.cursor_at_prompt().expect("cursor at prompt"));
}

#[test]
fn pwd_from_osc_9_9_is_stored() {
    let mut terminal = Terminal::new(20, 4).expect("terminal");
    terminal.vt_write(b"\x1b]9;9;C:\\Users\\me\x07");
    assert_eq!(terminal.pwd().as_deref(), Some("C:\\Users\\me"));
}

#[test]
fn semantic_prompt_reports_the_cursor_at_event_time() {
    let seen = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    let recorder = std::rc::Rc::clone(&seen);
    let mut terminal = Terminal::new(20, 4).expect("terminal");
    terminal
        .set_callbacks(TerminalCallbacks {
            semantic_prompt: Some(Box::new(move |event: &SemanticPromptEvent| {
                recorder.borrow_mut().push(event.clone());
            })),
            ..Default::default()
        })
        .expect("callbacks");

    terminal.vt_write(b"\x1b]133;A\x07PS> \x1b]133;B\x07");
    let seen = seen.borrow();
    assert_eq!(seen[1].cursor, Some((4, 0)), "{seen:?}");
}
