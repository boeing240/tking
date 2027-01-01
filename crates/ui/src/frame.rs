//! What the app asks the UI to draw: the window header (title bar with tabs
//! and window controls) and the panes below it.

use tking_core::{PaneId, Rect, Session};

/// One pane's area and the session it shows.
pub struct PaneView<'a> {
    pub id: PaneId,
    /// Physical pixels inside the window.
    pub rect: Rect,
    pub session: &'a mut Session,
    /// Only the focused pane draws a cursor.
    pub focused: bool,
    /// Scrollbar opacity, 0.0..=1.0; 0 hides the bar. Animated by the app.
    pub scrollbar: f32,
    /// Scrollbar hover weight, 0.0..=1.0; 1 adds the track and brightens the thumb.
    pub scrollbar_hover: f32,
    /// Paint the pane in the overlay layer over its sibling, filling its
    /// area with the default background first. The panes before it keep
    /// their own rects and never see a resize.
    pub overlay: bool,
}

/// The window header: one tab per surface, the new-tab button and the window
/// controls.
pub struct Header<'a> {
    pub titles: &'a [String],
    pub active: usize,
    /// What the pointer is over, from [`HeaderLayout::hit`].
    pub hover: Option<HeaderHit>,
    /// Eased weights for hover and tab-switch transitions; `None` draws the
    /// states immediately.
    pub motion: Option<&'a HeaderMotion>,
    /// The window is maximized, so its control offers restore.
    pub maximized: bool,
    /// An unfocused window dims the header text.
    pub focused: bool,
}

/// Eased 0.0..=1.0 weights for the header's hover and tab-switch transitions.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct HeaderMotion {
    /// Per tab: hovering the tab or its close button.
    pub tabs: Vec<f32>,
    /// Per tab: hovering the tab's close button.
    pub closes: Vec<f32>,
    /// Per tab: how active the tab is (1 for the selected tab).
    pub active: Vec<f32>,
    /// Hover over the new-tab button.
    pub new_tab: f32,
    /// Hover over each window control.
    pub minimize: f32,
    pub maximize: f32,
    pub close: f32,
}

/// One frame of the window.
pub struct Frame<'a> {
    pub width: u32,
    pub height: u32,
    pub panes: Vec<PaneView<'a>>,
    /// `None` leaves the top of the window to the panes.
    pub header: Option<Header<'a>>,
    /// The find bar drawn over the focused pane.
    pub find: Option<FindBar<'a>>,
    /// The command suggestion popup over the focused pane.
    pub suggestions: Option<SuggestionPopup<'a>>,
}

/// The command suggestion popup: a list above or below the input row.
pub struct SuggestionPopup<'a> {
    pub pane: Rect,
    /// Cursor column in viewport cells.
    pub col: u16,
    /// Input row in viewport cells.
    pub row: u32,
    pub items: &'a [tking_core::Suggestion],
    pub selected: usize,
}

/// Where the suggestion popup draws, in physical pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SuggestionLayout {
    pub rect: Rect,
    pub row_height: u32,
    pub pad: u32,
}

pub(crate) const SUGGESTION_WIDTH: f32 = 420.0;
pub(crate) const SUGGESTION_ROW: f32 = 28.0;
pub(crate) const SUGGESTION_GAP: f32 = 4.0;
pub(crate) const OVERLAY_RADIUS: f32 = 10.0;
pub(crate) const OVERLAY_ITEM_RADIUS: f32 = 6.0;
pub(crate) const OVERLAY_PAD: f32 = 6.0;

/// Where the input row and cursor sit, in cells, plus the grid metrics.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SuggestionAnchor {
    pub col: u16,
    pub row: u32,
    pub cell_width: u32,
    pub cell_height: u32,
    pub padding: (u32, u32),
}

/// Lay the suggestion popup out near the cursor, above the input row when
/// there is room and below it otherwise, clamped to the pane.
pub fn suggestion_layout(
    pane: Rect,
    anchor: SuggestionAnchor,
    count: usize,
    scale: f32,
) -> SuggestionLayout {
    suggestion_layout_avoiding(pane, anchor, count, scale, None)
}

pub(crate) fn suggestion_layout_avoiding(
    pane: Rect,
    anchor: SuggestionAnchor,
    count: usize,
    scale: f32,
    find: Option<Rect>,
) -> SuggestionLayout {
    let SuggestionAnchor {
        col,
        row,
        cell_width,
        cell_height,
        padding: (padding_x, padding_y),
    } = anchor;
    let pad = scaled(OVERLAY_PAD, scale);
    let gap = scaled(SUGGESTION_GAP, scale);
    let row_height = scaled(SUGGESTION_ROW, scale).max(1);
    let width = scaled(SUGGESTION_WIDTH, scale).min(pane.width.saturating_sub(2 * pad));
    let anchor_x = pane
        .x
        .saturating_add(padding_x)
        .saturating_add(col as u32 * cell_width);
    let x = anchor_x.min(pane.x + pane.width - width);
    let bottom = pane.y + pane.height;
    let top = find
        .filter(|bar| bar.width > 0 && bar.height > 0 && bar.x < x + width && x < bar.x + bar.width)
        .map_or(pane.y, |bar| {
            (bar.y + bar.height + gap).clamp(pane.y, bottom)
        });
    let input_top = pane
        .y
        .saturating_add(padding_y)
        .saturating_add(row * cell_height)
        .min(bottom);
    let above_end = input_top.saturating_sub(gap).max(top);
    let below_start = input_top
        .saturating_add(cell_height + gap)
        .clamp(top, bottom);
    let rows_above = above_end.saturating_sub(top + 2 * pad) / row_height;
    let rows_below = bottom.saturating_sub(below_start + 2 * pad) / row_height;
    let count = u32::try_from(count).unwrap_or(u32::MAX);
    let above = rows_above >= count || rows_above >= rows_below;
    let rows = if above { rows_above } else { rows_below }.min(count);
    let height = if rows > 0 {
        rows * row_height + 2 * pad
    } else {
        0
    };
    let y = if above {
        above_end - height
    } else {
        below_start
    };
    SuggestionLayout {
        rect: Rect {
            x,
            y,
            width,
            height,
        },
        row_height,
        pad,
    }
}

/// The find bar: a small overlay in the top-right of the focused pane.
pub struct FindBar<'a> {
    pub needle: &'a str,
    pub focused: bool,
    pub total: usize,
    pub selected: Option<usize>,
    pub running: bool,
    /// The pane the bar sits in.
    pub pane: Rect,
}

/// What a pointer position in the header lands on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HeaderHit {
    /// A tab; a click activates it.
    Tab(usize),
    /// The close button inside a tab.
    CloseTab(usize),
    /// The button after the last tab.
    NewTab,
    /// A window control at the right edge.
    Caption(CaptionButton),
    /// Empty header space; the window drags from here.
    Drag,
}

/// The window controls at the right edge of the header.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CaptionButton {
    Minimize,
    Maximize,
    Close,
}

/// Where the header draws its parts, in physical pixels.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HeaderLayout {
    pub height: u32,
    /// One rectangle per tab, left to right.
    pub tabs: Vec<Rect>,
    /// The close button of each tab; zero-width when the tab is too narrow.
    pub closes: Vec<Rect>,
    pub new_tab: Rect,
    pub minimize: Rect,
    pub maximize: Rect,
    pub close: Rect,
}

/// Header metrics in logical pixels; the app and the drawing share them.
pub(crate) const HEADER_HEIGHT: u32 = 52;
pub(crate) const HEADER_INSET: f32 = 10.0;
pub(crate) const TAB_GAP: f32 = 5.0;
pub(crate) const TAB_HEIGHT: f32 = 34.0;
pub(crate) const TAB_MAX_WIDTH: f32 = 170.0;
pub(crate) const TAB_TEXT_INSET: f32 = 16.0;
pub(crate) const TAB_RADIUS: f32 = 10.0;
pub(crate) const CLOSE_SIZE: f32 = 18.0;
pub(crate) const CLOSE_INSET: f32 = 12.0;
pub(crate) const NEW_TAB_SIZE: f32 = 30.0;
pub(crate) const CAPTION_WIDTH: f32 = 46.0;

/// Interface typography and the header's fill and glyph styling, in logical
/// pixels and blend amounts over the terminal background.
pub(crate) const UI_FAMILY: &str = "Segoe UI";
pub(crate) const UI_FONT_SIZE: f32 = 15.0;
pub(crate) const GLYPH_STROKE: f32 = 1.5;
pub(crate) const TAB_CROSS_SIZE: f32 = 8.0;
pub(crate) const PLUS_SIZE: f32 = 12.0;
pub(crate) const CAPTION_GLYPH: f32 = 10.0;
pub(crate) const TAB_ACTIVE_BLEND: f32 = 0.12;
pub(crate) const TAB_ACTIVE_HOVER_BLEND: f32 = 0.15;
pub(crate) const TAB_HOVER_BLEND: f32 = 0.06;
pub(crate) const TAB_TEXT_DIM: f32 = 0.85;
pub(crate) const TAB_TEXT_HOVER: f32 = 0.88;
pub(crate) const TAB_TEXT_UNFOCUSED: f32 = 0.45;
pub(crate) const NEW_TAB_RADIUS: f32 = 8.0;
pub(crate) const FIND_BAR_WIDTH: f32 = 360.0;
pub(crate) const FIND_BAR_HEIGHT: f32 = 40.0;
pub(crate) const FIND_BAR_INSET: f32 = 8.0;
pub(crate) const FIND_BUTTON: f32 = 26.0;
pub(crate) const FIND_COUNTER_WIDTH: f32 = 56.0;
pub(crate) const SCROLLBAR_WIDTH: f32 = 6.0;
pub(crate) const SCROLLBAR_INSET: f32 = 2.0;
pub(crate) const SCROLLBAR_MIN_THUMB: f32 = 16.0;

/// A logical pixel count at `scale`, rounded to whole physical pixels.
pub(crate) fn scaled(value: f32, scale: f32) -> u32 {
    (value * scale).round().max(0.0) as u32
}

/// Lay the header out across `width`.
///
/// Tabs start at the left edge, share the space evenly up to
/// [`TAB_MAX_WIDTH`] and shrink further when many of them have to fit; the
/// new-tab button follows the last tab and the window controls sit at the
/// right edge.
pub fn header_layout(width: u32, height: u32, count: usize, scale: f32) -> HeaderLayout {
    let inset = scaled(HEADER_INSET, scale);
    let tab_height = scaled(TAB_HEIGHT, scale).min(height);
    let top = (height - tab_height) / 2;
    let caption = scaled(CAPTION_WIDTH, scale);
    let caption_width = caption * 3;
    let caption_start = width.saturating_sub(caption_width);
    let available = caption_start.saturating_sub(inset);
    let new_tab_size = if available < scaled(CLOSE_SIZE, scale) {
        0
    } else {
        scaled(NEW_TAB_SIZE, scale).min(available)
    };

    // Each slot includes its trailing gap. Compress gaps on crowded headers
    // rather than pushing the new-tab button into the window controls.
    let tab_area = available.saturating_sub(new_tab_size);
    let slot = (tab_area as usize / count.max(1)) as u32;
    let close_size = scaled(CLOSE_SIZE, scale);
    let gap = scaled(TAB_GAP, scale).min(slot.saturating_sub(close_size));
    let tab_width = (slot - gap).min(scaled(TAB_MAX_WIDTH, scale));

    let tabs: Vec<Rect> = (0..count)
        .map(|index| Rect {
            x: inset + index as u32 * (tab_width + gap),
            y: top,
            width: tab_width,
            height: tab_height,
        })
        .collect();

    let close_inset = scaled(CLOSE_INSET, scale);
    let min_close = scaled(TAB_CROSS_SIZE, scale) + 2 * scaled(GLYPH_STROKE, scale);
    let closes = tabs
        .iter()
        .map(|tab| {
            // Give up the title and inset before giving up the cross itself.
            let size = close_size.min(tab.width).min(tab.height);
            if size < min_close {
                return Rect {
                    x: tab.x + tab.width,
                    y: tab.y,
                    width: 0,
                    height: 0,
                };
            }
            // Shrinks with the title's width/8 inset so the ellipsis still
            // fits beside the cross.
            let right_inset = close_inset.min(tab.width / 8).min((tab.width - size) / 2);
            Rect {
                x: tab.x + tab.width - size - right_inset,
                // Centred on the header row, so the tab crosses line up with
                // the new-tab button and the window controls.
                y: (height - size) / 2,
                width: size,
                height: size,
            }
        })
        .collect();

    let new_tab = Rect {
        x: inset + count as u32 * (tab_width + gap),
        y: (height.saturating_sub(new_tab_size)) / 2,
        width: new_tab_size,
        height: new_tab_size,
    };

    let caption_rect = |index: u32| Rect {
        x: caption_start + index * caption,
        y: 0,
        width: caption,
        height,
    };

    HeaderLayout {
        height,
        tabs,
        closes,
        new_tab,
        minimize: caption_rect(0),
        maximize: caption_rect(1),
        close: caption_rect(2),
    }
}

/// Where the find bar draws its parts, in physical pixels.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FindBarLayout {
    pub rect: Rect,
    /// The needle field.
    pub text: Rect,
    /// The `k/n` counter.
    pub counter: Rect,
    /// The chevron toward older matches.
    pub next: Rect,
    /// The chevron toward newer matches.
    pub prev: Rect,
    pub close: Rect,
}

/// What a pointer position in the find bar lands on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FindBarHit {
    Text,
    Next,
    Previous,
    Close,
}

/// Lay the find bar out in the top-right corner of `pane`.
///
/// It never widens the grid: the bar floats over the pane, so opening it does
/// not reflow the shell.
pub fn find_bar_layout(pane: Rect, scale: f32) -> FindBarLayout {
    let inset = scaled(FIND_BAR_INSET, scale);
    let margin = scaled(16.0, scale);
    let height = scaled(FIND_BAR_HEIGHT, scale).min(pane.height.saturating_sub(inset));
    let width = scaled(FIND_BAR_WIDTH, scale).min(pane.width.saturating_sub(margin));
    let rect = Rect {
        x: pane.x + pane.width.saturating_sub(inset + width),
        y: pane.y + inset,
        width,
        height,
    };
    let pad = scaled(OVERLAY_PAD, scale).min(width / 2);
    let gap = scaled(3.0, scale).min(width.saturating_sub(2 * pad) / 8);
    let button = scaled(FIND_BUTTON, scale)
        .min(height.saturating_sub(scaled(8.0, scale)))
        .min(width.saturating_sub(2 * pad + 2 * gap) / 3);
    let button_y = rect.y + height.saturating_sub(button) / 2;
    let close = Rect {
        x: rect.x + rect.width.saturating_sub(pad + button),
        y: button_y,
        width: button,
        height: button,
    };
    let prev = Rect {
        x: close.x - button - gap,
        y: button_y,
        width: button,
        height: button,
    };
    let next = Rect {
        x: prev.x - button - gap,
        y: button_y,
        width: button,
        height: button,
    };
    let text_x = rect.x + pad;
    let counter_width = scaled(FIND_COUNTER_WIDTH, scale).min(next.x.saturating_sub(text_x) / 2);
    let counter = Rect {
        x: next.x - counter_width,
        y: button_y,
        width: counter_width,
        height: button,
    };
    let text = Rect {
        x: text_x,
        y: button_y,
        width: counter.x.saturating_sub(text_x),
        height: button,
    };
    FindBarLayout {
        rect,
        text,
        counter,
        next,
        prev,
        close,
    }
}

impl FindBarLayout {
    /// What `(x, y)` lands on; `None` outside the bar.
    pub fn hit(&self, x: f64, y: f64) -> Option<FindBarHit> {
        if !self.rect.contains(x, y) {
            return None;
        }
        if self.close.contains(x, y) {
            return Some(FindBarHit::Close);
        }
        if self.next.contains(x, y) {
            return Some(FindBarHit::Next);
        }
        if self.prev.contains(x, y) {
            return Some(FindBarHit::Previous);
        }
        Some(FindBarHit::Text)
    }
}

impl HeaderLayout {
    /// What `(x, y)` lands on; `None` outside the header.
    ///
    /// The close button of a tab wins over the tab itself, and the window
    /// controls win over everything at the right edge.
    pub fn hit(&self, x: f64, y: f64) -> Option<HeaderHit> {
        if y < 0.0 || y >= self.height as f64 || x < 0.0 {
            return None;
        }
        if self.close.contains(x, y) {
            return Some(HeaderHit::Caption(CaptionButton::Close));
        }
        if self.maximize.contains(x, y) {
            return Some(HeaderHit::Caption(CaptionButton::Maximize));
        }
        if self.minimize.contains(x, y) {
            return Some(HeaderHit::Caption(CaptionButton::Minimize));
        }
        for (index, rect) in self.closes.iter().enumerate() {
            if rect.contains(x, y) {
                return Some(HeaderHit::CloseTab(index));
            }
        }
        for (index, rect) in self.tabs.iter().enumerate() {
            if rect.contains(x, y) {
                return Some(HeaderHit::Tab(index));
            }
        }
        if self.new_tab.contains(x, y) {
            return Some(HeaderHit::NewTab);
        }
        Some(HeaderHit::Drag)
    }
}

/// Where a pane's scrollbar draws, in physical pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScrollbarLayout {
    pub track: Rect,
    pub thumb: Rect,
}

/// What a pointer position on a scrollbar lands on.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ScrollbarHit {
    /// The thumb; dragging moves the viewport by the pointer delta.
    Thumb,
    /// The track; the value is the scroll range fraction (0 = top, 1 = bottom).
    Track(f64),
}

impl ScrollbarLayout {
    /// What `(x, y)` lands on; `None` outside the track.
    pub fn hit(&self, x: f64, y: f64) -> Option<ScrollbarHit> {
        if !self.track.contains(x, y) {
            return None;
        }
        if self.thumb.contains(x, y) {
            return Some(ScrollbarHit::Thumb);
        }
        let travel = self.track.height.saturating_sub(self.thumb.height) as f64;
        if travel <= 0.0 {
            return None;
        }
        let center = y - self.thumb.height as f64 / 2.0;
        let offset = (center - self.track.y as f64).clamp(0.0, travel);
        Some(ScrollbarHit::Track(offset / travel))
    }
}

/// Whether any pane shows a scrollbar: enabled and no floating pane
/// covering the panes. Both drawing and mouse handling use this rule.
pub fn scrollbar_visible(enabled: bool, has_overlay: bool) -> bool {
    enabled && !has_overlay
}

/// Lay out a pane's scrollbar from its scrollback geometry.
///
/// `None` when there is nothing to scroll (`total <= len`).
pub fn scrollbar_layout(
    pane: Rect,
    total: usize,
    offset: usize,
    len: usize,
    scale: f32,
) -> Option<ScrollbarLayout> {
    if total <= len || len == 0 || pane.width == 0 || pane.height == 0 {
        return None;
    }
    let width = scaled(SCROLLBAR_WIDTH, scale).max(2);
    let inset = scaled(SCROLLBAR_INSET, scale);
    if pane.width <= width + inset * 2 || pane.height <= inset * 2 {
        return None;
    }
    let track = Rect {
        x: pane.x + pane.width - width - inset,
        y: pane.y + inset,
        width,
        height: pane.height - inset * 2,
    };
    let range = total - len;
    let min_thumb = scaled(SCROLLBAR_MIN_THUMB, scale).max(width);
    let thumb_height = ((len as f64 / total as f64) * track.height as f64)
        .round()
        .max(min_thumb as f64)
        .min(track.height as f64) as u32;
    let travel = track.height.saturating_sub(thumb_height);
    let fraction = if range == 0 {
        0.0
    } else {
        (offset.min(range) as f64 / range as f64).clamp(0.0, 1.0)
    };
    let thumb_y = track.y + (travel as f64 * fraction).round() as u32;
    Some(ScrollbarLayout {
        track,
        thumb: Rect {
            x: track.x,
            y: thumb_y,
            width: track.width,
            height: thumb_height,
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const PANE: Rect = Rect {
        x: 10,
        y: 40,
        width: 400,
        height: 210,
    };

    #[test]
    fn a_scrollbar_hides_without_scrollback() {
        assert!(scrollbar_layout(PANE, 24, 0, 24, 1.0).is_none());
        assert!(scrollbar_layout(PANE, 0, 0, 0, 1.0).is_none());
    }

    #[test]
    fn the_thumb_moves_with_the_offset() {
        let top = scrollbar_layout(PANE, 124, 0, 24, 1.0).expect("bar");
        let bottom = scrollbar_layout(PANE, 124, 100, 24, 1.0).expect("bar");
        let middle = scrollbar_layout(PANE, 124, 50, 24, 1.0).expect("bar");
        assert_eq!(top.track.x + top.track.width, PANE.x + PANE.width - 2);
        assert_eq!(top.thumb.y, top.track.y);
        assert_eq!(
            bottom.thumb.y + bottom.thumb.height,
            bottom.track.y + bottom.track.height
        );
        assert!(top.thumb.y < middle.thumb.y && middle.thumb.y < bottom.thumb.y);
        assert_eq!(top.thumb.height, bottom.thumb.height);
    }

    #[test]
    fn a_short_thumb_stays_draggable() {
        let bar = scrollbar_layout(PANE, 10_000, 0, 24, 1.0).expect("bar");
        assert_eq!(bar.thumb.height, 16);
        let scaled = scrollbar_layout(PANE, 10_000, 0, 24, 2.0).expect("bar");
        assert_eq!(scaled.thumb.height, 32);
    }

    #[test]
    fn the_hit_test_separates_thumb_and_track() {
        let bar = scrollbar_layout(PANE, 124, 50, 24, 1.0).expect("bar");
        let cx = bar.thumb.x as f64 + 1.0;
        let thumb_y = bar.thumb.y as f64 + 1.0;
        assert_eq!(bar.hit(cx, thumb_y), Some(ScrollbarHit::Thumb));
        let top = bar.hit(cx, bar.track.y as f64 + 1.0);
        assert!(
            matches!(top, Some(ScrollbarHit::Track(f)) if f < 0.2),
            "{top:?}"
        );
        let bottom = bar.hit(cx, (bar.track.y + bar.track.height - 1) as f64);
        assert!(
            matches!(bottom, Some(ScrollbarHit::Track(f)) if f > 0.8),
            "{bottom:?}"
        );
        assert!(bar.hit(bar.track.x as f64 - 1.0, thumb_y).is_none());
        assert!(bar.hit(cx, bar.track.y as f64 - 1.0).is_none());
    }
}
