#![cfg(windows)]

use tking_core::{PaneId, Rect, Session};
use tking_ui::{Frame, PaneView, TabStrip, Ui, UiConfig, tab_rects};
use tking_vt_sys::{CursorStyle, Rgb};

fn ui() -> Ui {
    Ui::new(UiConfig::default()).expect("a system monospace font")
}

#[test]
fn text_becomes_glyph_quads_in_cell_coordinates() {
    let mut ui = ui();
    let cell = ui.cell_metrics();
    let mut session = Session::new(20, 4).expect("session");
    session.feed(b"hi");

    let scene = ui.build(&mut session, 200, 100).expect("scene");

    assert_eq!(scene.width, 200);
    assert_eq!(scene.height, 100);
    assert!(
        scene.glyphs.len() >= 2,
        "expected quads for both characters, got {}",
        scene.glyphs.len()
    );
    let first = scene.glyphs[0];
    assert!(
        first.x >= 0.0 && first.x < cell.cell_width as f32,
        "first glyph starts in the first cell, x = {}",
        first.x
    );
    assert!(
        first.width > 0.0 && first.height > 0.0,
        "glyph masks are non-empty"
    );
}

#[test]
fn styled_cells_use_palette_colors_and_bold_doubles_quads() {
    let mut ui = ui();
    let mut session = Session::new(20, 4).expect("session");
    session.feed(b"\x1b[1;31mX\x1b[0m");
    let red = session
        .render_mut()
        .expect("render")
        .palette()
        .expect("palette")[1];

    let scene = ui.build(&mut session, 200, 100).expect("scene");
    let x_quads: Vec<_> = scene
        .glyphs
        .iter()
        .filter(|quad| quad.color == red)
        .collect();
    assert_eq!(x_quads.len(), 2, "bold draws the glyph twice");
    assert_eq!(x_quads[1].x - x_quads[0].x, 1.0, "the bold copy is offset");
}

#[test]
fn cursor_is_drawn_as_a_cell_sized_block() {
    let mut ui = ui();
    let cell = ui.cell_metrics();
    let mut session = Session::new(20, 4).expect("session");
    session.feed(b"abc");

    let scene = ui.build(&mut session, 200, 100).expect("scene");
    let cursor = scene
        .solids
        .iter()
        .find(|quad| quad.width == cell.cell_width as f32 && quad.height == cell.cell_height as f32)
        .expect("a full-cell cursor block");
    assert_eq!(cursor.x, 3.0 * cell.cell_width as f32);
    assert_eq!(cursor.y, 0.0);
}

#[test]
fn cell_backgrounds_are_painted_only_where_they_differ() {
    let mut ui = ui();
    let mut session = Session::new(20, 4).expect("session");
    session.feed(b"\x1b[44mab\x1b[0m");
    let blue = session
        .render_mut()
        .expect("render")
        .palette()
        .expect("palette")[4];

    let scene = ui.build(&mut session, 200, 100).expect("scene");
    let blue_rects = scene
        .solids
        .iter()
        .filter(|quad| quad.color == blue)
        .count();
    assert_eq!(blue_rects, 2, "one background per colored cell");
}

#[test]
fn grid_size_follows_cell_metrics_and_padding() {
    let ui = ui();
    let cell = ui.cell_metrics();
    assert_eq!(
        ui.grid_size(10 * cell.cell_width, 4 * cell.cell_height),
        (10, 4)
    );
    assert_eq!(ui.grid_size(1, 1), (1, 1), "never smaller than one cell");

    let padded = Ui::new(UiConfig {
        padding: 4,
        ..Default::default()
    })
    .expect("ui");
    assert_eq!(
        padded.grid_size(10 * cell.cell_width, 4 * cell.cell_height),
        (10 - 1, 4 - 1)
    );
}

#[test]
fn glyphs_follow_the_cell_grid() {
    let mut ui = ui();
    let cell = ui.cell_metrics();
    let mut session = Session::new(80, 4).expect("session");
    session.feed(b"00000000000000000000000000000000");
    let scene = ui.build(&mut session, 800, 200).expect("scene");
    let widths: Vec<f32> = scene.glyphs.iter().map(|quad| quad.x).collect();
    eprintln!("cell_width={} xs={:?}", cell.cell_width, &widths[..6]);
    for (index, quad) in scene.glyphs.iter().enumerate() {
        let column = (quad.x / cell.cell_width as f32).round() as usize;
        assert_eq!(
            column, index,
            "glyph {index} is at x={} not its cell",
            quad.x
        );
    }
}

#[test]
fn bar_cursor_is_a_thin_stroke() {
    let mut ui = ui();
    let cell = ui.cell_metrics();
    let mut session = Session::new(20, 4).expect("session");
    session.feed(b"abc");
    session
        .set_cursor(CursorStyle::Bar, false)
        .expect("bar cursor style");

    let scene = ui.build(&mut session, 200, 100).expect("scene");
    let bar = scene
        .solids
        .iter()
        .find(|quad| quad.height == cell.cell_height as f32 && quad.width < cell.cell_width as f32)
        .expect("a thin bar cursor");
    assert_eq!(bar.x, 3.0 * cell.cell_width as f32);
    assert_eq!(bar.width, 2.0);
    assert_eq!(bar.height, cell.cell_height as f32);
}

#[test]
fn scale_change_reloads_the_font() {
    let mut ui = ui();
    let before = ui.cell_metrics();
    ui.set_scale(2.0).expect("scale");
    let after = ui.cell_metrics();
    assert!(
        after.cell_width > before.cell_width && after.cell_height > before.cell_height,
        "2x scale must grow the cells: {before:?} -> {after:?}"
    );
}

#[test]
fn selection_uses_the_configured_colors() {
    let selection_bg = Rgb { r: 1, g: 2, b: 3 };
    let selection_fg = Rgb { r: 9, g: 8, b: 7 };
    let mut ui = Ui::new(UiConfig {
        selection_background: Some(selection_bg),
        selection_foreground: Some(selection_fg),
        ..Default::default()
    })
    .expect("ui");
    let cell = ui.cell_metrics();
    let mut session = Session::new(20, 4).expect("session");
    session.feed(b"ab");
    session.begin_selection(0, 0).expect("selection anchor");
    session.extend_selection(1, 0).expect("selection end");

    let scene = ui.build(&mut session, 200, 100).expect("scene");
    let selected: Vec<_> = scene
        .solids
        .iter()
        .filter(|quad| quad.color == selection_bg)
        .collect();
    assert_eq!(selected.len(), 2, "one background per selected cell");
    assert_eq!(selected[0].width, cell.cell_width as f32);
    assert!(
        scene.glyphs.iter().all(|quad| quad.color == selection_fg),
        "default-colored text takes the selection foreground"
    );
}

#[test]
fn padding_is_logical_and_follows_the_scale() {
    let mut ui = Ui::new(UiConfig {
        padding: 4,
        ..Default::default()
    })
    .expect("ui");
    assert_eq!(ui.padding(), 4);
    ui.set_scale(2.0).expect("scale");
    assert_eq!(ui.padding(), 8, "logical padding scales with the DPI");
}

#[test]
fn panes_draw_inside_their_own_rectangles() {
    let mut ui = ui();
    let cell = ui.cell_metrics();
    let mut left = Session::new(20, 4).expect("session");
    left.feed(b"L");
    let mut right = Session::new(20, 4).expect("session");
    right.feed(b"R");

    let mut frame = Frame {
        width: 400,
        height: 200,
        panes: vec![
            PaneView {
                id: PaneId(1),
                rect: Rect {
                    x: 0,
                    y: 0,
                    width: 200,
                    height: 200,
                },
                session: &mut left,
                focused: true,
            },
            PaneView {
                id: PaneId(2),
                rect: Rect {
                    x: 200,
                    y: 0,
                    width: 200,
                    height: 200,
                },
                session: &mut right,
                focused: false,
            },
        ],
        tabs: None,
    };
    let scene = ui.build_frame(&mut frame).expect("scene");

    assert!(
        scene.glyphs.iter().any(|quad| quad.x < 200.0),
        "the left pane draws its glyph"
    );
    assert!(
        scene.glyphs.iter().any(|quad| quad.x >= 200.0),
        "the right pane draws its glyph"
    );
    let blocks: Vec<_> = scene
        .solids
        .iter()
        .filter(|quad| {
            quad.width == cell.cell_width as f32 && quad.height == cell.cell_height as f32
        })
        .collect();
    assert_eq!(blocks.len(), 1, "only the focused pane draws a cursor");
    assert!(blocks[0].x < 200.0);
}

#[test]
fn the_tab_strip_draws_titles_inside_their_tabs() {
    let mut ui = Ui::new(UiConfig {
        background: Rgb {
            r: 40,
            g: 42,
            b: 54,
        },
        foreground: Rgb {
            r: 248,
            g: 248,
            b: 242,
        },
        ..Default::default()
    })
    .expect("ui");
    let mut session = Session::new(20, 4).expect("session");
    session.feed(b"x");
    let titles = vec!["one".to_owned(), "two".to_owned()];
    let strip = ui.tab_bar_height();
    assert_eq!(strip, 30);

    let mut frame = Frame {
        width: 400,
        height: 200,
        panes: vec![PaneView {
            id: PaneId(1),
            rect: Rect {
                x: 0,
                y: strip,
                width: 400,
                height: 200 - strip,
            },
            session: &mut session,
            focused: true,
        }],
        tabs: Some(TabStrip {
            titles: &titles,
            active: 0,
        }),
    };
    let scene = ui.build_frame(&mut frame).expect("scene");

    let rects = tab_rects(400, 2, strip, 1.0);
    assert_eq!(rects[0].width, 200, "two tabs share the strip");
    let title_quads: Vec<_> = scene
        .glyphs
        .iter()
        .filter(|quad| quad.y + quad.height <= strip as f32)
        .collect();
    assert!(!title_quads.is_empty(), "the strip draws its titles");
    for quad in title_quads {
        assert!(
            rects
                .iter()
                .any(|rect| quad.x >= rect.x as f32 && quad.x < (rect.x + rect.width) as f32),
            "title glyph at x = {} stays inside a tab",
            quad.x
        );
    }
}

#[test]
fn an_unknown_font_family_falls_back_to_the_default() {
    let ui = Ui::new(UiConfig {
        font_family: Some("No Such Font 12345".to_owned()),
        ..Default::default()
    });
    assert!(ui.is_ok(), "a missing family must not break startup");
}
