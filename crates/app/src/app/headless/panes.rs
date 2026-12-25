//! Local split and focus scenarios (`docs/plans/integration-regression.md`):
//! creating splits and moving focus between panes.

use tking_core::{GhosttyKey, PaneId, Rect};
use winit::event::ElementState;
use winit::keyboard::ModifiersState;

use super::{Child, READY_ECHO_SCRIPT, cell_position, pane_has_line, pane_screen, type_text};
use crate::app::State;
use crate::input;

/// The pane's rect from the last layout.
fn pane_rect(state: &State, pane: PaneId) -> Rect {
    state
        .pane_rects
        .iter()
        .find(|(id, _)| *id == pane)
        .expect("pane rect")
        .1
}

/// The `got:` lines a pane's child printed, in order.
fn got_lines(state: &mut State, pane: PaneId) -> Vec<String> {
    pane_screen(state, pane)
        .into_iter()
        .filter(|row| row.trim_end().starts_with("got:"))
        .map(|row| row.trim_end().to_owned())
        .collect()
}

/// A plain left click on an empty cell of `pane`, away from the text, the
/// header and the window's resize band.
fn click_pane(child: &mut Child, pane: PaneId) {
    let at = cell_position(&child.state, pane, 20, 5);
    child.state.cursor_moved(at);
    child.state.mouse_left(ElementState::Pressed);
    child.state.mouse_left(ElementState::Released);
}

#[test]
fn pane_01_local_splits_right_and_down_take_input_by_mouse_and_keyboard() {
    let mut child = Child::start("tking-pane01", READY_ECHO_SCRIPT);
    let first = child.state.workspace.focused_pane();
    child.wait_for("first pane ready", |state| {
        pane_has_line(state, first, "ready")
    });

    // Split right (Ctrl+Shift+O): the new pane takes focus.
    let split = input::modifiers(ModifiersState::CONTROL | ModifiersState::SHIFT);
    assert!(
        child.state.run_chord(GhosttyKey::O, split),
        "Ctrl+Shift+O splits right"
    );
    let second = child.state.workspace.focused_pane();
    assert_ne!(second, first, "the right split takes focus");
    child.wait_for("right pane ready", |state| {
        pane_has_line(state, second, "ready")
    });

    // Split down (Ctrl+Shift+E) from the focused right pane.
    assert!(
        child.state.run_chord(GhosttyKey::E, split),
        "Ctrl+Shift+E splits down"
    );
    let third = child.state.workspace.focused_pane();
    assert!(
        third != first && third != second,
        "the down split takes focus"
    );
    child.wait_for("down pane ready", |state| {
        pane_has_line(state, third, "ready")
    });

    // Left pane spans the full height; right pane is split in two rows.
    let first_rect = pane_rect(&child.state, first);
    let second_rect = pane_rect(&child.state, second);
    let third_rect = pane_rect(&child.state, third);
    assert_eq!(child.state.pane_rects.len(), 3, "three panes laid out");
    assert_eq!(
        first_rect.x + first_rect.width,
        second_rect.x,
        "the right pane sits beside the left one"
    );
    assert_eq!(first_rect.width, second_rect.width, "split right halves it");
    assert_eq!(first_rect.y, second_rect.y, "both share the top");
    assert_eq!(
        first_rect.height,
        second_rect.height + third_rect.height,
        "the left pane spans both rows"
    );
    assert_eq!(second_rect.x, third_rect.x, "the down pane is below it");
    assert_eq!(second_rect.width, third_rect.width, "down keeps the width");
    assert_eq!(
        second_rect.y + second_rect.height,
        third_rect.y,
        "the down pane sits under the right pane"
    );

    let nav = input::modifiers(ModifiersState::CONTROL | ModifiersState::ALT);

    // Keyboard: Up from the bottom-right pane focuses the right pane.
    assert!(
        child.state.run_chord(GhosttyKey::ArrowUp, nav),
        "Ctrl+Alt+Up moves focus up"
    );
    assert_eq!(child.state.workspace.focused_pane(), second);
    type_text(&mut child.state, "k\r");
    child.wait_for("right pane got keyboard input", |state| {
        pane_has_line(state, second, "got:k")
    });
    assert_eq!(got_lines(&mut child.state, second), ["got:k"]);
    assert!(got_lines(&mut child.state, first).is_empty());
    assert!(got_lines(&mut child.state, third).is_empty());

    // Keyboard: Left focuses the left pane; input reaches only it.
    assert!(
        child.state.run_chord(GhosttyKey::ArrowLeft, nav),
        "Ctrl+Alt+Left moves focus left"
    );
    assert_eq!(child.state.workspace.focused_pane(), first);
    type_text(&mut child.state, "o\r");
    child.wait_for("left pane got keyboard input", |state| {
        pane_has_line(state, first, "got:o")
    });
    assert_eq!(got_lines(&mut child.state, first), ["got:o"]);
    assert_eq!(got_lines(&mut child.state, second), ["got:k"]);
    assert!(got_lines(&mut child.state, third).is_empty());

    // Mouse: click the bottom-right pane; input reaches only it.
    click_pane(&mut child, third);
    assert_eq!(child.state.workspace.focused_pane(), third);
    type_text(&mut child.state, "ok\r");
    child.wait_for("bottom-right pane got mouse-selected input", |state| {
        pane_has_line(state, third, "got:ok")
    });
    assert_eq!(got_lines(&mut child.state, third), ["got:ok"]);
    assert_eq!(got_lines(&mut child.state, first), ["got:o"]);
    assert_eq!(got_lines(&mut child.state, second), ["got:k"]);

    // Mouse: click the top-right pane.
    click_pane(&mut child, second);
    assert_eq!(child.state.workspace.focused_pane(), second);
    type_text(&mut child.state, "o\r");
    child.wait_for("top-right pane got mouse-selected input", |state| {
        pane_has_line(state, second, "got:o")
    });
    assert_eq!(got_lines(&mut child.state, second), ["got:k", "got:o"]);
    assert_eq!(got_lines(&mut child.state, first), ["got:o"]);
    assert_eq!(got_lines(&mut child.state, third), ["got:ok"]);

    // Mouse: click the left pane.
    click_pane(&mut child, first);
    assert_eq!(child.state.workspace.focused_pane(), first);
    type_text(&mut child.state, "k\r");
    child.wait_for("left pane got mouse-selected input", |state| {
        pane_has_line(state, first, "got:k")
    });
    assert_eq!(got_lines(&mut child.state, first), ["got:o", "got:k"]);
    assert_eq!(got_lines(&mut child.state, second), ["got:k", "got:o"]);
    assert_eq!(got_lines(&mut child.state, third), ["got:ok"]);

    child.finish();
}
