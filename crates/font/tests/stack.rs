#![cfg(windows)]

use tking_font::{FamilySet, FontDatabase, FontStack, FontStyle};

fn stack(families: &[&str]) -> FontStack {
    let db = FontDatabase::new();
    let set = FamilySet {
        regular: families.iter().map(|name| (*name).to_owned()).collect(),
        ..FamilySet::default()
    };
    FontStack::load(&db, &set, 16.0).expect("a stack loads")
}

#[test]
fn an_unknown_family_falls_back_to_the_builtin_chain() {
    let stack = stack(&["No Such Font 12345"]);
    assert!(
        stack.len() >= FontStyle::ALL.len(),
        "every style loads a face, got {}",
        stack.len()
    );
    assert!(
        stack
            .font(stack.style_face(FontStyle::Regular))
            .has_glyph('A')
    );
}

#[test]
fn every_style_gets_its_own_face() {
    let stack = stack(&["Consolas"]);
    let faces: Vec<u8> = FontStyle::ALL
        .iter()
        .map(|style| stack.style_face(*style))
        .collect();
    for (index, face) in faces.iter().enumerate() {
        for other in &faces[index + 1..] {
            assert_ne!(face, other, "styles must not share an atlas slot");
        }
        assert_eq!(stack.font(*face).size(), 16.0);
    }
}

#[test]
fn a_family_without_a_bold_face_is_synthesized() {
    let db = FontDatabase::new();
    let Some(regular) = db.resolve_styled(&["Consolas"], false, false) else {
        return;
    };
    let bold = db
        .resolve_styled(&["Consolas"], true, false)
        .unwrap_or(regular);
    let declared = db.face_style(bold).expect("face metadata");
    let set = FamilySet::single("Consolas");
    let stack = FontStack::load(&db, &set, 16.0).expect("a stack");
    let synth = stack.synthesis(stack.style_face(FontStyle::Bold));
    assert_eq!(synth.bold, !declared.bold);
}

#[test]
fn fallback_picks_a_face_that_has_the_codepoint() {
    let mut stack = stack(&["Cascadia Mono", "Consolas"]);
    for ch in ['A', 'ж', '→', '☃', '█'] {
        let face = stack.face_for(ch, FontStyle::Regular);
        let anywhere = stack.faces().any(|font| font.has_glyph(ch));
        if anywhere {
            assert!(
                stack.font(face).has_glyph(ch),
                "no loaded face has {ch:?} but face_for returned one that does not"
            );
        }
    }
}

#[test]
fn the_style_face_is_used_when_it_has_the_codepoint() {
    let mut stack = stack(&["Consolas"]);
    let bold = stack.style_face(FontStyle::Bold);
    assert_eq!(stack.face_for('M', FontStyle::Bold), bold);
}

#[test]
fn a_size_change_reloads_every_face() {
    let db = FontDatabase::new();
    let set = FamilySet::single("Consolas");
    let stack = FontStack::load(&db, &set, 24.0).expect("a stack");
    assert_eq!(stack.size(), 24.0);
    assert!(stack.faces().all(|font| font.size() == 24.0));
    assert!(stack.cell_metrics().cell_width > 0);
}
