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
        opacity: 1.0,
        solids: vec![SolidQuad {
            x: 0.0,
            y: 0.0,
            width: WIDTH as f32,
            height: HEIGHT as f32,
            color: red,
        }],
        glyphs: Vec::new(),
        color_glyphs: Vec::new(),
        images: Vec::new(),
        background_image: None,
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
fn background_opacity_reaches_the_target_alpha() {
    let mut renderer = Renderer::new().expect("a D3D11 device");
    let texture = create_target_texture(renderer.device(), WIDTH, HEIGHT).expect("texture");
    let view = create_target_view(renderer.device(), &texture).expect("view");
    let ui = Ui::new(UiConfig::default()).expect("ui");
    let scene = Scene {
        width: WIDTH,
        height: HEIGHT,
        background: Rgb { r: 255, g: 0, b: 0 },
        opacity: 0.5,
        ..Scene::default()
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
    let [r, g, b, a] = [
        pixels[center],
        pixels[center + 1],
        pixels[center + 2],
        pixels[center + 3],
    ];
    assert!((r as i32 - 128).abs() <= 1, "premultiplied red: {r}");
    assert_eq!((g, b), (0, 0));
    assert!((a as i32 - 128).abs() <= 1, "alpha: {a}");
}

#[test]
fn a_background_image_fills_the_window_behind_the_grid() {
    let mut renderer = Renderer::new().expect("a D3D11 device");
    let mut ui = Ui::new(UiConfig::default()).expect("ui");
    ui.set_background_image(Some(tking_vt_sys::Image {
        width: 1,
        height: 1,
        rgba: vec![0, 255, 0, 255],
    }));
    let mut session = Session::new(20, 4).expect("session");
    session.feed(b"\x1b[?25l");
    let scene = ui.build(&mut session, 200, 100).expect("scene");
    assert!(
        scene.background_image.is_some(),
        "the picture is in the scene"
    );
    let texture = create_target_texture(renderer.device(), 200, 100).expect("texture");
    let view = create_target_view(renderer.device(), &texture).expect("view");
    renderer.draw(&view, 200, 100, &ui, &scene).expect("draw");
    let pixels =
        read_pixels(renderer.device(), renderer.context(), &texture, 200, 100).expect("read back");
    let at = ((50 * 200 + 10) * 4) as usize;
    assert_eq!(&pixels[at..at + 4], &[0, 255, 0, 255]);
}

#[test]
fn a_kitty_image_reaches_the_target_texture() {
    let mut renderer = Renderer::new().expect("a D3D11 device");
    let mut ui = Ui::new(UiConfig::default()).expect("ui");
    let mut session = Session::new(20, 4).expect("session");
    session.resize(20, 4, 10, 20).expect("resize");
    session.feed(b"\x1b[?25l\x1b_Ga=T,f=32,s=2,v=2,i=9;AP8A/wD/AP8A/wD/AP8A/w==\x1b\\");

    let scene = ui.build(&mut session, 200, 100).expect("scene");
    assert_eq!(scene.images.len(), 1, "the placement is one quad");
    let quad = scene.images[0];

    let texture = create_target_texture(renderer.device(), 200, 100).expect("texture");
    let view = create_target_view(renderer.device(), &texture).expect("view");
    renderer.draw(&view, 200, 100, &ui, &scene).expect("draw");
    let pixels =
        read_pixels(renderer.device(), renderer.context(), &texture, 200, 100).expect("read back");

    let x = (quad.x + quad.width / 2.0) as u32;
    let y = (quad.y + quad.height / 2.0) as u32;
    let at = ((y * 200 + x) * 4) as usize;
    assert_eq!(
        &pixels[at..at + 4],
        &[0, 255, 0, 255],
        "the image's green reaches the target at ({x}, {y})"
    );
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

#[test]
fn colour_glyphs_reach_the_target_texture_in_colour() {
    if tking_font::FontDatabase::new()
        .resolve(&["Segoe UI Emoji"])
        .is_none()
    {
        return;
    }
    let mut renderer = Renderer::new().expect("a D3D11 device");
    let mut ui = Ui::new(UiConfig::default()).expect("ui");
    let mut session = Session::new(20, 4).expect("session");
    session.feed("\x1b[?25l😀".as_bytes());

    let scene = ui.build(&mut session, 200, 100).expect("scene");
    assert!(
        !scene.color_glyphs.is_empty(),
        "the emoji must land in the colour layer"
    );

    let texture = create_target_texture(renderer.device(), 200, 100).expect("texture");
    let view = create_target_view(renderer.device(), &texture).expect("view");
    renderer.draw(&view, 200, 100, &ui, &scene).expect("draw");
    let pixels =
        read_pixels(renderer.device(), renderer.context(), &texture, 200, 100).expect("read back");

    let coloured = pixels.chunks_exact(4).filter(|pixel| {
        let max = pixel[0..3].iter().copied().max().unwrap_or(0);
        let min = pixel[0..3].iter().copied().min().unwrap_or(0);
        max - min > 40
    });
    assert!(
        coloured.count() > 10,
        "the emoji must paint saturated pixels, not a grey mask"
    );
}
