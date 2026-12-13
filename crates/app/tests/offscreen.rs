#![cfg(windows)]

use tking_app::d3d11::{Renderer, create_target_texture, create_target_view, read_pixels};
use tking_core::Session;
use tking_ui::{Scene, SolidQuad, Ui, UiConfig};
use tking_vt_sys::Rgb;

const WIDTH: u32 = 64;
const HEIGHT: u32 = 64;

#[test]
fn solid_quads_reach_the_target_texture() {
    let mut renderer = Renderer::new().expect("a D3D11 device");
    let texture = create_target_texture(renderer.device(), WIDTH, HEIGHT).expect("texture");
    let view = create_target_view(renderer.device(), &texture).expect("view");
    let ui = Ui::new(UiConfig::default()).expect("ui");

    let red = Rgb { r: 255, g: 0, b: 0 };
    let scene = Scene {
        width: WIDTH,
        height: HEIGHT,
        background: Rgb { r: 0, g: 0, b: 0 },
        solids: vec![SolidQuad {
            x: 0.0,
            y: 0.0,
            width: WIDTH as f32,
            height: HEIGHT as f32,
            color: red,
        }],
        glyphs: Vec::new(),
        overlay: None,
        atlas_generation: ui.atlas_generation(),
    };

    renderer
        .draw(&view, WIDTH, HEIGHT, &ui, &scene)
        .expect("draw");
    let pixels = read_pixels(
        renderer.device(),
        renderer.context(),
        &texture,
        WIDTH,
        HEIGHT,
    )
    .expect("read back");
    let center = ((HEIGHT / 2 * WIDTH + WIDTH / 2) * 4) as usize;
    assert_eq!(&pixels[center..center + 4], &[255, 0, 0, 255]);
}

#[test]
fn overlay_solids_paint_above_glyphs() {
    let mut renderer = Renderer::new().expect("a D3D11 device");
    let mut ui = Ui::new(UiConfig::default()).expect("ui");
    let mut session = Session::new(20, 4).expect("session");
    session.feed(b"\x1b[?25lHHHHHHHHHHHHHHHHHHHH");

    let mut scene = ui.build(&mut session, 200, 100).expect("scene");
    assert!(!scene.glyphs.is_empty(), "the grid paints glyphs");
    let bar = Rgb { r: 0, g: 0, b: 255 };
    scene.begin_overlay();
    scene.solids.push(SolidQuad {
        x: 40.0,
        y: 10.0,
        width: 120.0,
        height: 30.0,
        color: bar,
    });

    let texture = create_target_texture(renderer.device(), 200, 100).expect("texture");
    let view = create_target_view(renderer.device(), &texture).expect("view");
    renderer.draw(&view, 200, 100, &ui, &scene).expect("draw");
    let pixels =
        read_pixels(renderer.device(), renderer.context(), &texture, 200, 100).expect("read back");

    for y in 12..38 {
        for x in 42..158 {
            let at = ((y * 200 + x) * 4) as usize;
            assert_eq!(
                &pixels[at..at + 4],
                &[0, 0, 255, 255],
                "glyph pixels must not reach through the overlay fill at ({x}, {y})"
            );
        }
    }
}

#[test]
fn glyphs_alone_paint_pixels() {
    let mut renderer = Renderer::new().expect("a D3D11 device");
    let mut ui = Ui::new(UiConfig::default()).expect("ui");
    let mut session = Session::new(20, 4).expect("session");
    session.feed(b"\x1b[?25lHHHH");

    let scene = ui.build(&mut session, 200, 100).expect("scene");
    assert!(!scene.glyphs.is_empty(), "the scene must contain glyphs");

    let texture = create_target_texture(renderer.device(), 200, 100).expect("texture");
    let view = create_target_view(renderer.device(), &texture).expect("view");
    renderer.draw(&view, 200, 100, &ui, &scene).expect("draw");
    let pixels =
        read_pixels(renderer.device(), renderer.context(), &texture, 200, 100).expect("read back");

    let background = [scene.background.r, scene.background.g, scene.background.b];
    let painted = pixels
        .chunks_exact(4)
        .filter(|pixel| pixel[0..3] != background)
        .count();
    assert!(painted > 0, "glyph pixels differ from the background");
}

#[test]
fn glyphs_reach_the_target_texture() {
    let mut renderer = Renderer::new().expect("a D3D11 device");
    let mut ui = Ui::new(UiConfig::default()).expect("ui");
    let mut session = Session::new(20, 4).expect("session");
    session.feed(b"HHHH");

    let scene = ui.build(&mut session, 200, 100).expect("scene");
    assert!(!scene.glyphs.is_empty(), "the scene must contain glyphs");

    let texture = create_target_texture(renderer.device(), 200, 100).expect("texture");
    let view = create_target_view(renderer.device(), &texture).expect("view");
    renderer.draw(&view, 200, 100, &ui, &scene).expect("draw");
    let pixels =
        read_pixels(renderer.device(), renderer.context(), &texture, 200, 100).expect("read back");

    let background = [scene.background.r, scene.background.g, scene.background.b];
    let painted = pixels
        .chunks_exact(4)
        .any(|pixel| pixel[0..3] != background);
    assert!(
        painted,
        "at least one glyph pixel differs from the background"
    );
}
