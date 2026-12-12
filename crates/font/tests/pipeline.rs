#![cfg(windows)]

use tking_font::{Font, FontDatabase, GlyphAtlas, Rasterizer, Shaper};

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
    let image = rasterizer.rasterize(&font, h).expect("rasterize H");
    assert!(image.width > 0 && image.height > 0, "H has a visible mask");
    assert!(
        image.data.iter().any(|&alpha| alpha > 0),
        "H mask must not be empty"
    );

    let mut atlas = GlyphAtlas::new(256, 256);
    let first = atlas
        .get_or_insert(&mut rasterizer, &font, h)
        .expect("pack H");
    let second = atlas
        .get_or_insert(&mut rasterizer, &font, h)
        .expect("H comes from the cache");
    assert_eq!(first, second);
    assert_eq!(atlas.len(), 1);
    assert!(
        atlas.pixels().iter().any(|&alpha| alpha > 0),
        "atlas must contain the rasterized mask"
    );
}
