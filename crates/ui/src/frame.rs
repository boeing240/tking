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
}

/// The window header: one tab per surface, the new-tab button and the window
/// controls.
pub struct Header<'a> {
    pub titles: &'a [String],
    pub active: usize,
    /// What the pointer is over, from [`HeaderLayout::hit`].
    pub hover: Option<HeaderHit>,
    /// The window is maximized, so its control offers restore.
    pub maximized: bool,
    /// An unfocused window dims the header text.
    pub focused: bool,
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
pub(crate) const HEADER_INSET: f32 = 8.0;
pub(crate) const TAB_GAP: f32 = 2.0;
pub(crate) const TAB_TOP: f32 = 4.0;
pub(crate) const TAB_MAX_WIDTH: f32 = 220.0;
pub(crate) const TAB_TEXT_INSET: f32 = 8.0;
pub(crate) const TAB_RADIUS: f32 = 6.0;
pub(crate) const CLOSE_SIZE: f32 = 18.0;
pub(crate) const CLOSE_INSET: f32 = 5.0;
pub(crate) const NEW_TAB_SIZE: f32 = 30.0;
pub(crate) const CAPTION_WIDTH: f32 = 46.0;
pub(crate) const FIND_BAR_WIDTH: f32 = 360.0;
pub(crate) const FIND_BAR_HEIGHT: f32 = 30.0;
pub(crate) const FIND_BAR_INSET: f32 = 8.0;
pub(crate) const FIND_BAR_RADIUS: f32 = 6.0;
pub(crate) const FIND_BUTTON: f32 = 22.0;
pub(crate) const FIND_COUNTER_WIDTH: f32 = 56.0;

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
    let gap = scaled(TAB_GAP, scale);
    let top = scaled(TAB_TOP, scale);
    let caption = scaled(CAPTION_WIDTH, scale);
    let new_tab_size = scaled(NEW_TAB_SIZE, scale);
    let caption_width = caption * 3;
    let caption_start = width.saturating_sub(caption_width);

    let tab_area = caption_start.saturating_sub(inset + new_tab_size + gap * 2);
    let tab_width = if count == 0 {
        0
    } else {
        let count = count as u32;
        let fit = tab_area.saturating_sub(gap * count.saturating_sub(1)) / count;
        fit.min(scaled(TAB_MAX_WIDTH, scale)).max(1)
    };

    let tabs: Vec<Rect> = (0..count)
        .map(|index| Rect {
            x: inset + index as u32 * (tab_width + gap),
            y: top,
            width: tab_width,
            height: height.saturating_sub(top),
        })
        .collect();

    let close_size = scaled(CLOSE_SIZE, scale);
    let close_inset = scaled(CLOSE_INSET, scale);
    let closes = tabs
        .iter()
        .map(|tab| {
            // A tab narrower than the text plus the button keeps no button.
            if tab.width < close_size * 3 {
                return Rect {
                    x: tab.x + tab.width,
                    y: tab.y,
                    width: 0,
                    height: 0,
                };
            }
            Rect {
                x: tab.x + tab.width - close_inset - close_size,
                // Centred on the header row, so the tab crosses line up with
                // the new-tab button and the window controls.
                y: (height.saturating_sub(close_size)) / 2,
                width: close_size,
                height: close_size,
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
    let height = scaled(FIND_BAR_HEIGHT, scale);
    let width = scaled(FIND_BAR_WIDTH, scale)
        .min(pane.width.saturating_sub(margin))
        .max(1);
    let rect = Rect {
        x: pane.x + pane.width.saturating_sub(inset + width),
        y: pane.y + inset,
        width,
        height,
    };
    let button = scaled(FIND_BUTTON, scale)
        .min(height.saturating_sub(scaled(8.0, scale)))
        .max(1);
    let pad = scaled(6.0, scale);
    let button_y = rect.y + height.saturating_sub(button) / 2;
    let close = Rect {
        x: rect.x + rect.width.saturating_sub(pad + button),
        y: button_y,
        width: button,
        height: button,
    };
    let prev = Rect {
        x: close.x.saturating_sub(button),
        y: button_y,
        width: button,
        height: button,
    };
    let next = Rect {
        x: prev.x.saturating_sub(button),
        y: button_y,
        width: button,
        height: button,
    };
    let counter = Rect {
        x: next.x.saturating_sub(scaled(FIND_COUNTER_WIDTH, scale)),
        y: rect.y,
        width: scaled(FIND_COUNTER_WIDTH, scale),
        height,
    };
    let text_x = rect.x + pad;
    let text = Rect {
        x: text_x,
        y: rect.y,
        width: counter.x.saturating_sub(text_x + pad),
        height,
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
