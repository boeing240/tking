#![cfg(windows)]

use tking_core::{PaneId, Rect, Session};
use tking_ui::{CaptionButton, Frame, Header, HeaderHit, PaneView, Ui, UiConfig};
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
fn styled_cells_use_palette_colors_and_a_real_bold_face() {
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
    assert_eq!(
        x_quads.len(),
        1,
        "a bold glyph is drawn once from its bold face"
    );
}

#[test]
fn cursor_is_drawn_as_a_cell_sized_block() {
    let cursor_text = Rgb { r: 1, g: 2, b: 3 };
    let mut ui = Ui::new(UiConfig {
        cursor_text,
        ..Default::default()
    })
    .expect("ui");
    let cell = ui.cell_metrics();
    let mut session = Session::new(20, 4).expect("session");
    session.feed(b"abc\x1b[1G");

    let scene = ui.build(&mut session, 200, 100).expect("scene");
    let cursor = scene
        .solids
        .iter()
        .find(|quad| quad.width == cell.cell_width as f32 && quad.height == cell.cell_height as f32)
        .expect("a full-cell cursor block");
    assert_eq!(cursor.x, 0.0);
    assert_eq!(cursor.y, 0.0);
    assert!(
        scene
            .glyphs
            .iter()
            .any(|quad| quad.x == 0.0 && quad.color == cursor_text),
        "the glyph under a block cursor takes the cursor text color"
    );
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
        padding: (4, 8),
        ..Default::default()
    })
    .expect("ui");
    assert_eq!(
        padded.grid_size(10 * cell.cell_width + 7, 4 * cell.cell_height + 15),
        (9, 3)
    );
    assert_eq!(
        padded.grid_size(10 * cell.cell_width + 8, 4 * cell.cell_height + 16),
        (10, 4)
    );
    assert_eq!(
        padded.pane_padding(cell.cell_width + 2, cell.cell_height + 4),
        (1, 2),
        "a tight pane keeps its first cell inside the pane"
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
fn an_emoji_lands_in_the_colour_atlas() {
    if tking_font::FontDatabase::new()
        .resolve(&["Segoe UI Emoji"])
        .is_none()
    {
        return;
    }
    let mut ui = ui();
    let mut session = Session::new(20, 4).expect("session");
    session.feed("😀".as_bytes());

    let scene = ui.build(&mut session, 200, 100).expect("scene");
    assert_eq!(scene.color_glyphs.len(), 1, "the emoji is one colour quad");
    assert!(
        scene.glyphs.is_empty(),
        "a colour glyph must not also draw a coverage quad"
    );
    assert_eq!(
        ui.color_atlas().len(),
        1,
        "the emoji packs into the RGBA atlas"
    );
    assert_eq!(ui.color_atlas().channels(), 4);
}

#[test]
fn a_ligature_family_joins_the_arrow_in_the_scene() {
    if tking_font::FontDatabase::new()
        .resolve(&["Cascadia Code"])
        .is_none()
    {
        return;
    }
    let families = vec!["Cascadia Code".to_owned()];
    let mut ligatures = Ui::new(UiConfig {
        font_families: families.clone(),
        ..Default::default()
    })
    .expect("ui");
    let mut plain = Ui::new(UiConfig {
        font_families: families,
        font_features: vec![tking_core::FontFeature {
            tag: *b"calt",
            value: 0,
        }],
        ..Default::default()
    })
    .expect("ui");

    let quads = |ui: &mut Ui| {
        let mut session = Session::new(20, 4).expect("session");
        session.feed(b"\x1b[?25l->");
        let scene = ui.build(&mut session, 200, 100).expect("scene");
        let mut sources: Vec<(u32, u32)> = scene
            .glyphs
            .iter()
            .map(|quad| (quad.u as u32, quad.v as u32))
            .collect();
        sources.sort_unstable();
        sources
    };
    assert_eq!(quads(&mut ligatures).len(), 2, "one quad per cell");
    assert_eq!(quads(&mut plain).len(), 2, "one quad per cell");
    assert_ne!(
        ligatures.atlas().pixels(),
        plain.atlas().pixels(),
        "font-feature = -calt must rasterize different glyphs"
    );
}

#[test]
fn a_combining_mark_shapes_inside_its_base_cell() {
    let build = |text: &str| {
        let mut ui = ui();
        let mut session = Session::new(20, 4).expect("session");
        session.feed(text.as_bytes());
        let scene = ui.build(&mut session, 200, 100).expect("scene");
        let xs: Vec<f32> = scene.glyphs.iter().map(|quad| quad.x).collect();
        (xs, ui.atlas().pixels().to_vec())
    };
    let (two_cells, _) = build("ex");
    let (plain, plain_atlas) = build("e");
    let (mark, mark_atlas) = build("e\u{0301}");
    assert_eq!(two_cells.len(), 2);
    assert_eq!(plain.len(), 1);
    assert!(
        mark.iter().all(|x| *x < two_cells[1]),
        "the mark draws over its base, not in the next cell"
    );
    assert_ne!(
        plain_atlas, mark_atlas,
        "the cluster must reach the shaper as one text run"
    );
}

#[test]
fn an_emoji_cluster_does_not_shift_the_row() {
    if tking_font::FontDatabase::new()
        .resolve(&["Segoe UI Emoji"])
        .is_none()
    {
        return;
    }
    let build = |text: &str| {
        let mut ui = ui();
        let mut session = Session::new(20, 4).expect("session");
        session.feed(text.as_bytes());
        let scene = ui.build(&mut session, 200, 100).expect("scene");
        let xs: Vec<f32> = scene.glyphs.iter().map(|quad| quad.x).collect();
        (xs, scene.color_glyphs.len())
    };
    let (plain, _) = build("aa");
    let cell = plain[1] - plain[0];
    let (joined, colors) = build("a\u{1F44D}\u{1F3FD}a");
    assert_eq!(colors, 1, "the skin tone folds into the base glyph");
    assert_eq!(joined.len(), 2, "two mask glyphs around the emoji");
    assert_eq!(
        joined[1] - joined[0],
        5.0 * cell,
        "the row keeps the core's columns"
    );
}

#[test]
fn a_kitty_image_lands_in_the_scene() {
    let mut ui = ui();
    let mut session = Session::new(20, 4).expect("session");
    session.resize(20, 4, 10, 20).expect("resize");
    session.feed(b"\x1b_Ga=T,f=32,s=2,v=2,i=3;/wAA//8AAP//AAD//wAA/w==\x1b\\");

    let scene = ui.build(&mut session, 200, 100).expect("scene");
    assert_eq!(scene.images.len(), 1, "one placement is one quad");
    let quad = scene.images[0];
    assert_eq!(quad.image_id, 3);
    assert_eq!(quad.source, [0, 0, 2, 2]);
    assert!(
        ui.image_pixels(3, quad.generation).is_some(),
        "the ui caches the pixels the quad needs"
    );
}

#[test]
fn bold_text_draws_one_quad_per_glyph() {
    let mut ui = ui();
    let mut session = Session::new(20, 4).expect("session");
    session.feed(b"\x1b[1mAB\x1b[0m");
    let scene = ui.build(&mut session, 200, 100).expect("scene");
    assert_eq!(
        scene.glyphs.len(),
        2,
        "a bold glyph is drawn once, not as a doubled offset copy"
    );
}

#[test]
fn bold_and_italic_cells_take_their_own_atlas_entries() {
    let mut ui = ui();
    let mut session = Session::new(20, 4).expect("session");
    session.feed(b"A\x1b[1mA\x1b[3mA\x1b[0m");
    let scene = ui.build(&mut session, 200, 100).expect("scene");
    let mut sources: Vec<(u32, u32)> = scene
        .glyphs
        .iter()
        .map(|q| (q.u as u32, q.v as u32))
        .collect();
    sources.sort_unstable();
    sources.dedup();
    assert_eq!(
        sources.len(),
        3,
        "regular, bold and italic A must not share one cached glyph"
    );
}

#[test]
fn selection_uses_the_configured_colors() {
    let selection_bg = Rgb { r: 1, g: 2, b: 3 };
    let selection_fg = Rgb {
        r: 255,
        g: 255,
        b: 255,
    };
    let mut ui = Ui::new(UiConfig {
        selection_background: Some(selection_bg),
        selection_foreground: Some(selection_fg),
        ..Default::default()
    })
    .expect("ui");
    let cell = ui.cell_metrics();
    let mut session = Session::new(20, 4).expect("session");
    session.feed(b"\x1b[38;2;1;2;3ma\x1b[0mb");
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
        "default and low-contrast colored text take the selection foreground"
    );
}

#[test]
fn padding_is_logical_and_follows_the_scale() {
    let mut ui = Ui::new(UiConfig {
        padding: (4, 6),
        ..Default::default()
    })
    .expect("ui");
    assert_eq!(ui.padding(), (4, 6));
    ui.set_scale(2.0).expect("scale");
    assert_eq!(ui.padding(), (8, 12), "logical padding scales with the DPI");
    let cell = ui.cell_metrics();
    let (width, height) = ui.grid_area_size(3, 3);
    assert_eq!(
        ui.cell_at(
            f64::from(8 + cell.cell_width),
            f64::from(12 + cell.cell_height),
            width,
            height,
        ),
        (1, 1),
        "hit-testing shares the scaled row and column boundaries"
    );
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
                scrollbar: 0.0,
                scrollbar_hover: 0.0,
                overlay: false,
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
                scrollbar: 0.0,
                scrollbar_hover: 0.0,
                overlay: false,
            },
        ],
        header: None,
        find: None,
        suggestions: None,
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
fn an_overlay_pane_covers_its_sibling_in_the_overlay_layer() {
    let mut ui = ui();
    let mut base = Session::new(20, 4).expect("session");
    base.feed(b"B");
    let mut overlay = Session::new(20, 4).expect("session");
    overlay.feed(b"O");
    let background = overlay
        .render_mut()
        .expect("render")
        .background()
        .expect("background");

    let mut frame = Frame {
        width: 400,
        height: 200,
        panes: vec![
            PaneView {
                id: PaneId(1),
                rect: Rect {
                    // The terminal keeps its full width under the overlay.
                    x: 0,
                    y: 0,
                    width: 400,
                    height: 200,
                },
                session: &mut base,
                focused: false,
                scrollbar: 0.0,
                scrollbar_hover: 0.0,
                overlay: false,
            },
            PaneView {
                id: PaneId(2),
                rect: Rect {
                    x: 200,
                    y: 0,
                    width: 200,
                    height: 200,
                },
                session: &mut overlay,
                focused: true,
                scrollbar: 0.0,
                scrollbar_hover: 0.0,
                overlay: true,
            },
        ],
        header: None,
        find: None,
        suggestions: None,
    };
    let scene = ui.build_frame(&mut frame).expect("scene");

    let (overlay_solid, overlay_glyph) = scene.overlay.expect("an overlay layer");
    assert!(
        scene.solids[overlay_solid..]
            .iter()
            .any(|quad| quad.x <= 200.0
                && quad.y == 0.0
                && quad.width >= 200.0
                && quad.height == 200.0
                && quad.color == background),
        "the overlay pane fills its rect with the default background"
    );
    assert!(
        scene.glyphs[..overlay_glyph]
            .iter()
            .all(|quad| quad.x < 200.0),
        "the covered pane stays in the base layer"
    );
    assert!(
        scene.glyphs[overlay_glyph..]
            .iter()
            .any(|quad| quad.x >= 200.0),
        "the overlay pane's glyph paints after the boundary"
    );
}

#[test]
fn the_header_draws_each_title_inside_its_tab() {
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
    let header = ui.header_height();
    assert_eq!(header, 52);

    let mut frame = Frame {
        width: 800,
        height: 200,
        panes: vec![PaneView {
            id: PaneId(1),
            rect: Rect {
                x: 0,
                y: header,
                width: 800,
                height: 200 - header,
            },
            session: &mut session,
            focused: true,
            scrollbar: 0.0,
            scrollbar_hover: 0.0,
            overlay: false,
        }],
        header: Some(Header {
            titles: &titles,
            active: 0,
            hover: None,
            motion: None,
            maximized: false,
            focused: true,
        }),
        find: None,
        suggestions: None,
    };
    let scene = ui.build_frame(&mut frame).expect("scene");

    let layout = ui.header_layout(800, 2);
    assert_eq!(
        layout.tabs[0].width, 170,
        "tabs stop growing at the maximum"
    );
    let title_quads: Vec<_> = scene
        .glyphs
        .iter()
        .filter(|quad| quad.y + quad.height <= header as f32)
        .collect();
    assert_eq!(title_quads.len(), 6, "one glyph per letter of both titles");
    for quad in title_quads {
        assert!(
            layout
                .tabs
                .iter()
                .any(|rect| quad.x >= rect.x as f32 && quad.x < (rect.x + rect.width) as f32),
            "title glyph at x = {} stays inside a tab",
            quad.x
        );
    }

    let active: Vec<_> = scene
        .solids
        .iter()
        .filter(|quad| quad.y == 9.0 && quad.height == 34.0 && quad.width == 150.0)
        .collect();
    assert!(
        active.iter().any(|quad| quad.color
            == Rgb {
                r: 65,
                g: 67,
                b: 77
            }),
        "the active tab gets a soft fill over the terminal background"
    );
    assert!(
        !scene.solids.iter().any(|quad| quad.x == 0.0
            && quad.y == 0.0
            && quad.width == 800.0
            && quad.height == header as f32),
        "the header shares the terminal background instead of a band"
    );
    let inactive = layout.tabs[1];
    assert!(
        !scene.solids.iter().any(|quad| quad.x >= inactive.x as f32
            && quad.x + quad.width <= (inactive.x + inactive.width) as f32
            && quad.y >= inactive.y as f32
            && quad.y + quad.height <= (inactive.y + inactive.height) as f32
            && quad.width > 0.0),
        "inactive tabs stay transparent"
    );
    assert!(
        !scene
            .solids
            .iter()
            .any(|quad| quad.y == header as f32 - 1.0 && quad.height == 1.0 && quad.width == 800.0),
        "the header separates from the pane by shade, not a rule"
    );
}

#[test]
fn the_header_places_tabs_before_the_window_controls() {
    let layout = tking_ui::header_layout(1000, 36, 3, 1.0);
    let last = *layout.tabs.last().expect("tabs");
    assert!(last.x + last.width <= layout.new_tab.x);
    assert!(layout.new_tab.x + layout.new_tab.width <= layout.minimize.x);
    assert!(layout.close.x + layout.close.width <= 1000);

    let first = layout.tabs[0];
    assert_eq!(
        layout.hit(first.x as f64 + 2.0, 20.0),
        Some(HeaderHit::Tab(0))
    );
    assert_eq!(
        layout.hit(995.0, 20.0),
        Some(HeaderHit::Caption(CaptionButton::Close))
    );
    assert_eq!(
        layout.hit(800.0, 20.0),
        Some(HeaderHit::Drag),
        "empty header space drags the window"
    );
    assert_eq!(layout.hit(5.0, 100.0), None, "below the header is the pane");

    let close = layout.closes[0];
    assert_eq!(
        layout.hit(close.x as f64 + 1.0, close.y as f64 + 1.0),
        Some(HeaderHit::CloseTab(0)),
        "the close button wins over the tab"
    );
}

#[test]
fn the_tab_close_button_sits_on_the_header_middle() {
    let layout = tking_ui::header_layout(1000, 36, 3, 1.0);
    for (index, close) in layout.closes.iter().enumerate() {
        assert_eq!(
            close.y + close.height / 2,
            layout.height / 2,
            "the close button of tab {index} is centred on the header row"
        );
    }
}

#[test]
fn many_tabs_shrink_to_fit_before_the_controls() {
    let layout = tking_ui::header_layout(800, 36, 20, 1.0);
    let last = *layout.tabs.last().expect("tabs");
    assert!(
        last.x + last.width < layout.minimize.x,
        "20 tabs still end left of the controls"
    );
    for (width, count, scale) in [(800, 20, 1.0), (420, 5, 1.0), (840, 10, 2.0)] {
        let layout = tking_ui::header_layout(width, (52.0 * scale) as u32, count, scale);
        for (index, (tab, close)) in layout.tabs.iter().zip(&layout.closes).enumerate() {
            assert!(close.width > 0 && close.x >= tab.x);
            assert!(close.x + close.width <= tab.x + tab.width);
            assert_eq!(
                layout.hit(
                    f64::from(close.x + close.width / 2),
                    f64::from(close.y + close.height / 2)
                ),
                Some(HeaderHit::CloseTab(index))
            );
            assert_eq!(
                layout.hit(f64::from(tab.x + tab.width / 2), f64::from(tab.y + 2)),
                Some(HeaderHit::Tab(index))
            );
        }
    }
}

#[test]
fn the_find_bar_stays_inside_its_pane() {
    let pane = Rect {
        x: 100,
        y: 40,
        width: 300,
        height: 200,
    };
    let layout = tking_ui::find_bar_layout(pane, 1.0);
    assert!(layout.rect.x >= pane.x);
    assert!(layout.rect.x + layout.rect.width <= pane.x + pane.width);
    assert!(layout.rect.y >= pane.y);
    assert!(layout.rect.y + layout.rect.height <= pane.y + pane.height);
    assert_eq!(layout.rect.width, 284, "the pane minus its margin");
    assert_eq!(
        layout.hit(layout.rect.x as f64 + 2.0, layout.rect.y as f64 + 2.0),
        Some(tking_ui::FindBarHit::Text)
    );
    assert_eq!(
        layout.hit(layout.close.x as f64 + 1.0, layout.close.y as f64 + 1.0),
        Some(tking_ui::FindBarHit::Close)
    );
    assert_eq!(
        layout.hit(layout.next.x as f64 + 1.0, layout.next.y as f64 + 1.0),
        Some(tking_ui::FindBarHit::Next)
    );
    assert_eq!(layout.hit(0.0, 0.0), None, "outside the bar");

    let narrow = tking_ui::find_bar_layout(
        Rect {
            x: 0,
            y: 0,
            width: 200,
            height: 100,
        },
        1.0,
    );
    assert!(narrow.rect.x + narrow.rect.width <= 200);
}

fn settled_search(session: &mut Session, needle: &str) {
    session.search_set(needle).expect("search");
    for _ in 0..200 {
        if session.search_step(64).expect("step") == tking_vt_sys::SearchStatus::Complete {
            return;
        }
    }
    panic!("the search did not finish");
}

#[test]
fn the_find_bar_draws_only_inside_its_rect() {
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
    session.feed(b"needle here");
    settled_search(&mut session, "needle");

    let pane = Rect {
        x: 0,
        y: 0,
        width: 600,
        height: 200,
    };
    let layout = ui.find_bar_layout(pane);
    let mut bare = Frame {
        width: 600,
        height: 200,
        panes: vec![PaneView {
            id: PaneId(1),
            rect: pane,
            session: &mut session,
            focused: true,
            scrollbar: 0.0,
            scrollbar_hover: 0.0,
            overlay: false,
        }],
        header: None,
        find: None,
        suggestions: None,
    };
    let without = ui.build_frame(&mut bare).expect("scene");

    let mut with_bar = Frame {
        width: 600,
        height: 200,
        panes: vec![PaneView {
            id: PaneId(1),
            rect: pane,
            session: &mut session,
            focused: true,
            scrollbar: 0.0,
            scrollbar_hover: 0.0,
            overlay: false,
        }],
        header: None,
        find: Some(tking_ui::FindBar {
            needle: "needle",
            focused: true,
            total: 1,
            selected: None,
            running: false,
            pane,
        }),
        suggestions: None,
    };
    let scene = ui.build_frame(&mut with_bar).expect("scene");

    let extra: Vec<_> = scene
        .solids
        .iter()
        .filter(|quad| !without.solids.contains(quad))
        .collect();
    assert!(!extra.is_empty(), "the bar draws something");
    for quad in extra {
        assert!(
            quad.x >= layout.rect.x as f32
                && quad.y >= layout.rect.y as f32
                && quad.x + quad.width <= (layout.rect.x + layout.rect.width) as f32
                && quad.y + quad.height <= (layout.rect.y + layout.rect.height) as f32,
            "bar quad {quad:?} escapes {:?}",
            layout.rect
        );
    }
}

#[test]
fn the_find_bar_paints_in_the_overlay_layer() {
    let mut ui = ui();
    let mut session = Session::new(20, 4).expect("session");
    session.feed(b"needle here");
    settled_search(&mut session, "needle");
    let pane = Rect {
        x: 0,
        y: 0,
        width: 600,
        height: 200,
    };
    let layout = ui.find_bar_layout(pane);

    let mut bare = Frame {
        width: 600,
        height: 200,
        panes: vec![PaneView {
            id: PaneId(1),
            rect: pane,
            session: &mut session,
            focused: true,
            scrollbar: 0.0,
            scrollbar_hover: 0.0,
            overlay: false,
        }],
        header: None,
        find: None,
        suggestions: None,
    };
    let without = ui.build_frame(&mut bare).expect("scene");

    let mut with_bar = Frame {
        width: 600,
        height: 200,
        panes: vec![PaneView {
            id: PaneId(1),
            rect: pane,
            session: &mut session,
            focused: true,
            scrollbar: 0.0,
            scrollbar_hover: 0.0,
            overlay: false,
        }],
        header: None,
        find: Some(tking_ui::FindBar {
            needle: "needle",
            focused: true,
            total: 1,
            selected: None,
            running: false,
            pane,
        }),
        suggestions: None,
    };
    let scene = ui.build_frame(&mut with_bar).expect("scene");

    let (solids, glyphs) = scene
        .overlay
        .expect("the bar opens an overlay layer above the grid text");
    assert_eq!(
        (solids, glyphs),
        (without.solids.len(), without.glyphs.len()),
        "every grid quad stays in the base layer"
    );
    let fill = scene.solids[solids];
    let centre_x = layout.rect.x as f32 + layout.rect.width as f32 / 2.0;
    let centre_y = layout.rect.y as f32 + layout.rect.height as f32 / 2.0;
    assert!(
        fill.x >= layout.rect.x as f32
            && fill.y >= layout.rect.y as f32
            && fill.x + fill.width <= (layout.rect.x + layout.rect.width) as f32
            && fill.y + fill.height <= (layout.rect.y + layout.rect.height) as f32,
        "the bar background stays inside the bar, got {fill:?}"
    );
    assert!(
        fill.x <= centre_x
            && centre_x <= fill.x + fill.width
            && fill.y <= centre_y
            && centre_y <= fill.y + fill.height,
        "the bar background covers the bar's centre, got {fill:?}"
    );
    assert_ne!(
        fill.color, scene.background,
        "the bar separates from the grid"
    );
}

#[test]
fn search_matches_get_a_soft_highlight_distinct_from_selection() {
    let selection_bg = Rgb { r: 1, g: 2, b: 3 };
    let selection_fg = Rgb {
        r: 255,
        g: 255,
        b: 255,
    };
    let mut ui = Ui::new(UiConfig {
        selection_background: Some(selection_bg),
        selection_foreground: Some(selection_fg),
        ..Default::default()
    })
    .expect("ui");
    let cell = ui.cell_metrics();
    let mut session = Session::new(20, 4).expect("session");
    session.feed(b"abab");
    settled_search(&mut session, "ab");

    let mut frame = Frame {
        width: 400,
        height: 200,
        panes: vec![PaneView {
            id: PaneId(1),
            rect: Rect {
                x: 0,
                y: 0,
                width: 400,
                height: 200,
            },
            session: &mut session,
            focused: true,
            scrollbar: 0.0,
            scrollbar_hover: 0.0,
            overlay: false,
        }],
        header: None,
        find: None,
        suggestions: None,
    };
    let scene = ui.build_frame(&mut frame).expect("scene");
    let matched = scene
        .solids
        .iter()
        .filter(|quad| {
            quad.width == cell.cell_width as f32
                && quad.height == cell.cell_height as f32
                && quad.color != scene.background
                && quad.color != selection_fg
                && quad.color != selection_bg
        })
        .count();
    assert_eq!(matched, 4, "every match cell gets a soft highlight fill");
}

#[test]
fn the_selected_match_gets_an_outline() {
    let mut ui = ui();
    let cell = ui.cell_metrics();
    let mut session = Session::new(20, 4).expect("session");
    session.feed(b"find me");
    settled_search(&mut session, "find");
    session
        .search_navigate(tking_core::SearchDirection::Next)
        .expect("select the match");

    let mut frame = Frame {
        width: 400,
        height: 200,
        panes: vec![PaneView {
            id: PaneId(1),
            rect: Rect {
                x: 0,
                y: 0,
                width: 400,
                height: 200,
            },
            session: &mut session,
            focused: true,
            scrollbar: 0.0,
            scrollbar_hover: 0.0,
            overlay: false,
        }],
        header: None,
        find: None,
        suggestions: None,
    };
    let scene = ui.build_frame(&mut frame).expect("scene");
    let width = 4.0 * cell.cell_width as f32;
    let tops: Vec<_> = scene
        .solids
        .iter()
        .filter(|quad| quad.width == width && quad.height == 2.0 && quad.x == 0.0)
        .collect();
    assert_eq!(tops.len(), 2, "the box has a top and a bottom edge");
    assert_eq!(tops[0].y, 0.0);
    assert_eq!(tops[1].y, cell.cell_height as f32 - 2.0);
    let sides: Vec<_> = scene
        .solids
        .iter()
        .filter(|quad| quad.width == 2.0 && quad.height == cell.cell_height as f32)
        .collect();
    assert_eq!(sides.len(), 2, "the box has two sides");
}

#[test]
fn an_unknown_font_family_falls_back_to_the_default() {
    let ui = Ui::new(UiConfig {
        font_families: vec!["No Such Font 12345".to_owned()],
        ..Default::default()
    });
    assert!(ui.is_ok(), "a missing family must not break startup");
}

#[test]
fn a_failed_command_paints_the_gutter_mark() {
    let mut ui = Ui::new(UiConfig {
        padding: (8, 8),
        ..Default::default()
    })
    .expect("ui");
    let cell = ui.cell_metrics();
    let mut session = Session::new(20, 4).expect("session");
    session.feed(b"\x1b]133;A\x07PS> \x1b]133;B\x07ls\x1b]133;C\x07out\r\n\x1b]133;D;1\x07");
    let red = session
        .render_mut()
        .expect("render")
        .palette()
        .expect("palette")[1];

    let scene = ui.build(&mut session, 200, 100).expect("scene");
    let mark = scene
        .solids
        .iter()
        .find(|quad| quad.color == red && quad.height == cell.cell_height as f32)
        .expect("a red gutter mark for the failed command");
    assert!(
        mark.x + mark.width <= ui.padding().0 as f32,
        "the mark stays in the left padding: {mark:?}"
    );
    assert_eq!(mark.y, ui.padding().1 as f32, "on the prompt row");
}

#[test]
fn a_prompt_without_a_command_gets_the_neutral_mark() {
    let mut ui = Ui::new(UiConfig {
        padding: (8, 8),
        ..Default::default()
    })
    .expect("ui");
    let cell = ui.cell_metrics();
    let mut session = Session::new(20, 4).expect("session");
    session.feed(b"\x1b]133;A\x07PS> \x1b]133;B\x07");

    let scene = ui.build(&mut session, 200, 100).expect("scene");
    let bars: Vec<_> = scene
        .solids
        .iter()
        .filter(|quad| quad.height == cell.cell_height as f32 && quad.x < ui.padding().0 as f32)
        .collect();
    assert_eq!(bars.len(), 1, "one prompt mark: {bars:?}");
    assert_eq!(bars[0].y, ui.padding().1 as f32);
}

#[test]
fn a_scrollbar_draws_only_when_enabled_and_no_pane_floats() {
    let mut ui = ui();
    let mut session = Session::new(20, 4).expect("session");
    for line in 0..20 {
        session.feed(format!("line{line}\r\n").as_bytes());
    }
    let rect = Rect {
        x: 0,
        y: 0,
        width: 400,
        height: 200,
    };
    let build = |ui: &mut Ui, session: &mut Session, scrollbar: f32, hover: f32, overlay: bool| {
        let mut frame = Frame {
            width: 400,
            height: 200,
            panes: vec![PaneView {
                id: PaneId(1),
                rect,
                session,
                focused: true,
                scrollbar,
                scrollbar_hover: hover,
                overlay,
            }],
            header: None,
            find: None,
            suggestions: None,
        };
        ui.build_frame(&mut frame).expect("scene")
    };

    let drawn = build(&mut ui, &mut session, 1.0, 0.0, false);
    let (solids, _) = drawn.overlay.expect("the scrollbar uses the overlay layer");
    assert!(
        drawn.solids.len() > solids,
        "the scrollbar thumb draws without a track"
    );
    let hovered = build(&mut ui, &mut session, 1.0, 1.0, false);
    assert_ne!(
        hovered.solids, drawn.solids,
        "hover highlights the scrollbar"
    );
    assert!(
        build(&mut ui, &mut session, 0.0, 0.0, false)
            .overlay
            .is_none(),
        "opacity 0 draws no bar"
    );
    let floating_with = build(&mut ui, &mut session, 1.0, 0.0, true);
    let floating_without = build(&mut ui, &mut session, 0.0, 0.0, true);
    assert_eq!(
        floating_with.solids, floating_without.solids,
        "a floating pane hides every scrollbar"
    );
}
