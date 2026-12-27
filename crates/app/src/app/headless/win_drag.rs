//! WIN-10: a header drag must stay a drag after winit's dummy CursorMoved.

use winit::dpi::PhysicalPosition;
use winit::event::ElementState;

use super::{Child, READY_ECHO_SCRIPT};
use tking_ui::HeaderHit;

#[test]
fn win_10_header_drag_ignores_the_dummy_origin_cursor_move() {
    let mut child = Child::start("tking-win10", READY_ECHO_SCRIPT);
    let state = &mut child.state;
    let header = f64::from(state.ui.header_height());
    let width = f64::from(state.window.inner_size().width);
    let y = (header / 2.0).max(8.0);
    let drag_x = (0..width as u32)
        .map(|x| f64::from(x) + 0.5)
        .find(|&x| {
            let point = PhysicalPosition::new(x, y);
            state.resize_direction(point).is_none()
                && state.header_hit(point) == Some(HeaderHit::Drag)
        })
        .expect("a header drag area");
    state.cursor_moved(PhysicalPosition::new(drag_x, y));
    state.mouse_left(ElementState::Pressed);
    state.mouse_left(ElementState::Released);
    {
        let calls = child.window_calls.lock().unwrap();
        assert_eq!(calls.drags, 1, "header press drags the window");
        assert!(calls.resizes.is_empty(), "header press is not a resize");
    }
    // The second drag starts more than a double-click interval later.
    state.header_click = None;
    // winit answers WM_NCLBUTTONDOWN/HTCAPTION with a dummy WM_MOUSEMOVE at
    // (0,0), delivered as CursorMoved(0,0) after the modal move loop ends.
    state.cursor_moved(PhysicalPosition::new(0.0, 0.0));
    state.mouse_left(ElementState::Pressed);
    state.mouse_left(ElementState::Released);
    {
        let calls = child.window_calls.lock().unwrap();
        assert_eq!(calls.drags, 2, "the next header press still drags");
        assert!(
            calls.resizes.is_empty(),
            "the dummy origin move did not become a NorthWest resize"
        );
    }
    child.finish();
}
