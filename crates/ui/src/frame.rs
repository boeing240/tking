//! What the app asks the UI to draw: panes in their rectangles and the tab
//! strip above them.

use tking_core::{PaneId, Rect, Session};

/// One pane's area and the session it shows.
pub struct PaneView<'a> {
    pub id: PaneId,
    /// Physical pixels inside the window.
    pub rect: Rect,
    pub session: &'a mut Session,
    /// Only the focused pane draws a cursor.
    pub focused: bool,
}

/// The tab strip: titles in order and the active index.
pub struct TabStrip<'a> {
    pub titles: &'a [String],
    pub active: usize,
}

/// One frame of the window.
pub struct Frame<'a> {
    pub width: u32,
    pub height: u32,
    pub panes: Vec<PaneView<'a>>,
    /// `None` hides the strip, which is the single-tab case.
    pub tabs: Option<TabStrip<'a>>,
}

/// Tab rectangles across `width`, in physical pixels.
///
/// Tabs share the width evenly up to a maximum of 220 logical pixels; when
/// they do not fill the strip, the remaining space stays background.
pub fn tab_rects(width: u32, count: usize, height: u32, scale: f32) -> Vec<Rect> {
    if count == 0 {
        return Vec::new();
    }
    let max_width = (220.0 * scale).round().max(1.0) as u32;
    let tab_width = max_width.min(width / count as u32).max(1);
    (0..count)
        .map(|index| Rect {
            x: index as u32 * tab_width,
            y: 0,
            width: tab_width,
            height,
        })
        .collect()
}
