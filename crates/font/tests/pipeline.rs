#![cfg(windows)]

use tking_font::{
    Font, FontDatabase, GlyphAtlas, GlyphContent, GlyphKey, Rasterizer, Shaper, Synthesis,
};

#[test]
fn system_font_pipeline_works_end_to_end() {
    let db = FontDatabase::new();
    assert!(!db.is_empty(), "no system fonts discovered");
    let face = db
        .resolve_default()
        .expect("a monospaced system font is installed");
    let font = Font::from_database(&db, face, 16.0).expect("load the font");

    let metrics = font.cell_metrics();
    assert!(metrics.cell_width > 0, "cell width must be positive");
    assert!(
        metrics.cell_height > metrics.cell_width,
        "terminal cells are taller than wide"
    );
    assert!(
        metrics.baseline <= metrics.cell_height,
        "baseline must sit inside the cell"
    );

    let mut shaper = Shaper::new();
    let shaped = shaper.shape(&font, "Hello");
    assert_eq!(shaped.glyphs.len(), 5, "one glyph per ASCII letter");
    for glyph in &shaped.glyphs {
        assert!(
            (glyph.advance - metrics.cell_width as f32).abs() < 1.0,
            "monospaced advance {} must match cell width {}",
            glyph.advance,
            metrics.cell_width
        );
    }
    let expected_advance = metrics.cell_width as f32 * 5.0;
    assert!(
        (shaped.advance - expected_advance).abs() < 5.0,
        "run advance {} must match five cells {}",
        shaped.advance,
        expected_advance
    );

    let h = shaper.shape(&font, "H").glyphs[0].glyph_id;
    let mut rasterizer = Rasterizer::new();
    let image = rasterizer
        .rasterize(&font, h, Synthesis::default())
        .expect("rasterize H");
    assert!(image.width > 0 && image.height > 0, "H has a visible mask");
    assert!(
        image.data.iter().any(|&alpha| alpha > 0),
        "H mask must not be empty"
    );

    let mut atlas = GlyphAtlas::new(256, 256);
    let key = GlyphKey { face: 0, glyph: h };
    let first = atlas
        .get_or_insert(&mut rasterizer, 0, &font, h, Synthesis::default())
        .expect("pack H");
    let second = atlas
        .get_or_insert(&mut rasterizer, 0, &font, h, Synthesis::default())
        .expect("H comes from the cache");
    assert_eq!(first, second);
    assert_eq!(atlas.lookup(key), Some(first));
    assert_eq!(atlas.len(), 1);
    assert!(
        atlas.pixels().iter().any(|&alpha| alpha > 0),
        "atlas must contain the rasterized mask"
    );
}

#[test]
fn synthesis_changes_the_rasterized_mask() {
    let db = FontDatabase::new();
    let face = db
        .resolve_default()
        .expect("a monospaced system font is installed");
    let font = Font::from_database(&db, face, 32.0).expect("load the font");
    let mut rasterizer = Rasterizer::new();
    let glyph = Shaper::new().shape(&font, "H").glyphs[0].glyph_id;

    let plain = rasterizer
        .rasterize(&font, glyph, Synthesis::default())
        .expect("plain H");
    let bold = rasterizer
        .rasterize(
            &font,
            glyph,
            Synthesis {
                bold: true,
                italic: false,
            },
        )
        .expect("emboldened H");
    let italic = rasterizer
        .rasterize(
            &font,
            glyph,
            Synthesis {
                bold: false,
                italic: true,
            },
        )
        .expect("skewed H");

    assert_ne!(plain.data, bold.data, "emboldening must change the pixels");
    assert!(bold.width >= plain.width, "a faux bold glyph is wider");
    assert_ne!(plain.data, italic.data, "the skew must change the pixels");
    let lean = ink_lean(&italic) - ink_lean(&plain);
    assert!(
        lean > 1.0,
        "a skewed glyph leans right: top half sits {lean:.1}px right of the bottom half"
    );
}

#[test]
fn a_colour_glyph_comes_back_as_rgba() {
    let db = FontDatabase::new();
    let Some(face) = db.resolve(&["Segoe UI Emoji"]) else {
        return;
    };
    let font = Font::from_database(&db, face, 32.0).expect("load the emoji font");
    let glyph = Shaper::new().shape(&font, "😀").glyphs[0].glyph_id;
    assert_ne!(glyph, 0, "the emoji font maps the codepoint");

    let image = Rasterizer::new()
        .rasterize(&font, glyph, Synthesis::default())
        .expect("rasterize the emoji");
    assert_eq!(
        image.content,
        GlyphContent::Color,
        "an emoji is a colour glyph"
    );
    assert_eq!(
        image.data.len(),
        (image.width * image.height) as usize * 4,
        "colour pixels are four bytes each"
    );
    let pixels = image.data.chunks_exact(4);
    assert!(pixels.clone().any(|px| px[3] > 0), "the emoji has ink");
    assert!(
        pixels.clone().any(|px| px[0] != px[1] || px[1] != px[2]),
        "the emoji is coloured, not grey"
    );
}

#[test]
fn a_ligature_family_replaces_the_arrow_pair() {
    let db = FontDatabase::new();
    let Some(face) = db.resolve(&["Cascadia Code"]) else {
        return;
    };
    let font = Font::from_database(&db, face, 16.0).expect("load the font");
    let mut shaper = Shaper::new();
    let hyphen = shaper.shape(&font, "-").glyphs[0].glyph_id;
    let greater = shaper.shape(&font, ">").glyphs[0].glyph_id;
    let arrow: Vec<u16> = shaper
        .shape(&font, "->")
        .glyphs
        .iter()
        .map(|glyph| glyph.glyph_id)
        .collect();

    assert_ne!(
        arrow,
        vec![hyphen, greater],
        "calt must replace the plain hyphen and greater-than"
    );
    assert_eq!(
        arrow.len(),
        2,
        "a monospaced ligature keeps one glyph per cell"
    );
}

#[test]
fn turning_calt_off_restores_the_plain_pair() {
    let db = FontDatabase::new();
    let Some(face) = db.resolve(&["Cascadia Code"]) else {
        return;
    };
    let font = Font::from_database(&db, face, 16.0).expect("load the font");
    let mut shaper = Shaper::new();
    let hyphen = shaper.shape(&font, "-").glyphs[0].glyph_id;
    let greater = shaper.shape(&font, ">").glyphs[0].glyph_id;

    let mut plain = Shaper::with_overrides(&[(*b"calt", 0)]);
    let arrow: Vec<u16> = plain
        .shape(&font, "->")
        .glyphs
        .iter()
        .map(|glyph| glyph.glyph_id)
        .collect();
    assert_eq!(arrow, vec![hyphen, greater]);
}

fn ink_lean(image: &tking_font::GlyphImage) -> f32 {
    let width = image.width as usize;
    let half = image.height as usize / 2;
    let centroid = |rows: std::ops::Range<usize>| {
        let mut sum = 0.0f32;
        let mut weight = 0.0f32;
        for row in rows {
            for col in 0..width {
                let alpha = image.data[row * width + col] as f32;
                sum += alpha * col as f32;
                weight += alpha;
            }
        }
        if weight == 0.0 { 0.0 } else { sum / weight }
    };
    let top = centroid(0..half);
    let bottom = centroid(half..image.height as usize);
    top - bottom
}
