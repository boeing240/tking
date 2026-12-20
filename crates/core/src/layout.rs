//! Tabs and splits: the pane tree and the workspace that owns it.
//!
//! Pure geometry and bookkeeping: this module knows nothing about ptys,
//! sessions or the window, so every rule here is testable without a terminal.
//! `crates/app` maps each [`PaneId`] to a surface and renders the rectangles
//! this module computes.

use std::fmt;

/// One terminal surface.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct PaneId(pub u32);

impl fmt::Display for PaneId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "pane {}", self.0)
    }
}

/// How a split divides its area.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SplitAxis {
    /// Side by side: the first child on the left.
    Horizontal,
    /// Stacked: the first child on top.
    Vertical,
}

/// Where a new split goes, or where focus moves.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SplitDirection {
    Left,
    Right,
    Up,
    Down,
    Previous,
    Next,
}

/// A rectangle in physical pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Rect {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

impl Rect {
    /// Whether a pixel position falls inside the rectangle.
    pub fn contains(&self, x: f64, y: f64) -> bool {
        x >= self.x as f64
            && x < (self.x + self.width) as f64
            && y >= self.y as f64
            && y < (self.y + self.height) as f64
    }

    fn center(&self) -> (f64, f64) {
        (
            self.x as f64 + self.width as f64 / 2.0,
            self.y as f64 + self.height as f64 / 2.0,
        )
    }
}

/// A binary tree of panes: leaves are surfaces, inner nodes split their area.
#[derive(Debug, Clone, PartialEq)]
pub struct SplitTree {
    root: Node,
    /// Panes that overlay their sibling instead of taking space from it.
    floating: Vec<PaneId>,
}

#[derive(Debug, Clone, PartialEq)]
enum Node {
    Leaf(PaneId),
    Split {
        axis: SplitAxis,
        ratio: f32,
        first: Box<Node>,
        second: Box<Node>,
    },
}

/// The shape of a split tree without pane ids, for saving and restoring.
#[derive(Debug, Clone, PartialEq)]
pub enum TreeShape {
    Leaf,
    Split {
        axis: SplitAxis,
        ratio: f32,
        first: Box<TreeShape>,
        second: Box<TreeShape>,
    },
}

impl TreeShape {
    /// Number of panes (leaves) the shape describes.
    pub fn leaves(&self) -> usize {
        match self {
            TreeShape::Leaf => 1,
            TreeShape::Split { first, second, .. } => first.leaves() + second.leaves(),
        }
    }
}

use crate::extension::SurfaceRef;

/// One tab's saved layout: the split shape, the focused leaf in tree order,
/// each leaf's working directory and what each leaf runs.
#[derive(Debug, Clone, PartialEq)]
pub struct TabSnapshot {
    pub shape: TreeShape,
    pub focused: usize,
    pub cwds: Vec<Option<String>>,
    pub kinds: Vec<SurfaceRef>,
}

/// Every tab of a window, for session restore.
#[derive(Debug, Clone, PartialEq)]
pub struct WorkspaceSnapshot {
    pub tabs: Vec<TabSnapshot>,
    pub active: usize,
}

/// Which child of a split contains the pane we are looking at.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Step {
    First,
    Second,
}

struct Ancestor {
    step: Step,
    axis: SplitAxis,
    extent: u32,
}

impl SplitTree {
    /// A tree with a single pane.
    pub fn new(pane: PaneId) -> SplitTree {
        SplitTree {
            root: Node::Leaf(pane),
            floating: Vec::new(),
        }
    }

    /// Split `target` in half along `axis` and put `pane` in the second half.
    ///
    /// Returns `false` when the tree has no such pane.
    pub fn split(&mut self, target: PaneId, axis: SplitAxis, pane: PaneId) -> bool {
        self.root.split(target, axis, pane)
    }

    /// Remove a pane; its sibling takes the parent's area.
    ///
    /// Returns `false` when `pane` is the only pane: the caller decides whether
    /// that closes the tab.
    pub fn close(&mut self, pane: PaneId) -> bool {
        if !self.contains(pane) || self.panes().len() == 1 {
            return false;
        }
        let root = std::mem::replace(&mut self.root, Node::Leaf(pane));
        let (root, _) = close_node(root, pane);
        self.root = root;
        self.floating.retain(|id| *id != pane);
        true
    }

    /// Make `pane` overlay its sibling. The sibling keeps its full area and
    /// the floating pane takes its own side of the split on top of it, so
    /// resizing never reflows what is underneath. `false` puts it back in
    /// the layout.
    pub fn set_floating(&mut self, pane: PaneId, floating: bool) {
        if floating {
            if self.contains(pane) && !self.floating.contains(&pane) {
                self.floating.push(pane);
            }
        } else {
            self.floating.retain(|id| *id != pane);
        }
    }

    /// Whether `pane` overlays its sibling.
    pub fn is_floating(&self, pane: PaneId) -> bool {
        self.floating.contains(&pane)
    }

    /// Whether the tree holds `pane`.
    pub fn contains(&self, pane: PaneId) -> bool {
        self.root.contains(pane)
    }

    /// Panes in tree order: first child before second, depth first.
    pub fn panes(&self) -> Vec<PaneId> {
        let mut panes = Vec::new();
        self.root.panes(&mut panes);
        panes
    }

    /// The tree's shape without pane ids.
    pub fn shape(&self) -> TreeShape {
        self.root.shape()
    }

    /// Rebuild a tree from `shape`; `pane` is called once per leaf in tree
    /// order.
    pub fn from_shape(shape: &TreeShape, mut pane: impl FnMut() -> PaneId) -> SplitTree {
        SplitTree {
            root: Node::from_shape(shape, &mut pane),
            floating: Vec::new(),
        }
    }

    /// The area of every pane, row-major in tree order, floating panes last.
    ///
    /// `min_width` and `min_height` keep both sides of a split usable; when
    /// the area is too small for that, it is divided evenly instead.
    pub fn rects(&self, area: Rect, min_width: u32, min_height: u32) -> Vec<(PaneId, Rect)> {
        let mut rects = Vec::new();
        self.root
            .rects(area, min_width, min_height, &self.floating, &mut rects);
        rects.sort_by_key(|(pane, _)| self.floating.contains(pane));
        rects
    }

    /// The pane next to `from` in `direction`, if any.
    ///
    /// `Previous` and `Next` walk the tree order; the four sides pick the
    /// nearest pane that lies that way and overlaps the current one.
    pub fn focus(
        &self,
        from: PaneId,
        direction: SplitDirection,
        area: Rect,
        min_width: u32,
        min_height: u32,
    ) -> Option<PaneId> {
        let order = self.panes();
        let position = order.iter().position(|pane| *pane == from)?;
        match direction {
            SplitDirection::Previous => Some(order[(position + order.len() - 1) % order.len()]),
            SplitDirection::Next => Some(order[(position + 1) % order.len()]),
            _ => {
                let rects = self.rects(area, min_width, min_height);
                let current = rects.iter().find(|(pane, _)| *pane == from)?.1;
                let (cx, cy) = current.center();
                let mut best: Option<(f64, PaneId)> = None;
                for (pane, rect) in &rects {
                    if *pane == from {
                        continue;
                    }
                    let (px, py) = rect.center();
                    let (dx, dy) = (px - cx, py - cy);
                    let (along, across, overlaps) = match direction {
                        SplitDirection::Left => (
                            -dx,
                            dy.abs(),
                            rect.y < current.y + current.height && current.y < rect.y + rect.height,
                        ),
                        SplitDirection::Right => (
                            dx,
                            dy.abs(),
                            rect.y < current.y + current.height && current.y < rect.y + rect.height,
                        ),
                        SplitDirection::Up => (
                            -dy,
                            dx.abs(),
                            rect.x < current.x + current.width && current.x < rect.x + rect.width,
                        ),
                        SplitDirection::Down => (
                            dy,
                            dx.abs(),
                            rect.x < current.x + current.width && current.x < rect.x + rect.width,
                        ),
                        SplitDirection::Previous | SplitDirection::Next => unreachable!(),
                    };
                    if along <= 0.0 || !overlaps {
                        continue;
                    }
                    let score = along + across * 2.0;
                    if best.is_none_or(|(best, _)| score < best) {
                        best = Some((score, *pane));
                    }
                }
                best.map(|(_, pane)| pane)
            }
        }
    }

    /// Move the split around `pane` by `amount` pixels toward `direction`.
    ///
    /// The nearest ancestor split on the matching axis changes its ratio; the
    /// two sides keep at least `min_width`/`min_height` pixels. Returns
    /// `false` when there is no split to move or the ratio did not change.
    pub fn resize(
        &mut self,
        pane: PaneId,
        direction: SplitDirection,
        amount: u32,
        area: Rect,
        min_width: u32,
        min_height: u32,
    ) -> bool {
        let want = match direction {
            SplitDirection::Left | SplitDirection::Right => SplitAxis::Horizontal,
            SplitDirection::Up | SplitDirection::Down => SplitAxis::Vertical,
            SplitDirection::Previous | SplitDirection::Next => return false,
        };
        let mut ancestors = Vec::new();
        if !self
            .root
            .ancestors(pane, area, min_width, min_height, &mut ancestors)
        {
            return false;
        }
        let Some((index, ancestor)) = ancestors
            .iter()
            .enumerate()
            .find(|(_, ancestor)| ancestor.axis == want)
        else {
            return false;
        };
        let extent = ancestor.extent.max(1) as f32;
        let min_extent = match want {
            SplitAxis::Horizontal => min_width,
            SplitAxis::Vertical => min_height,
        } as f32;
        let min_ratio = (min_extent / extent).min(0.5);
        let delta = amount as f32 / extent
            * if matches!(direction, SplitDirection::Right | SplitDirection::Down) {
                1.0
            } else {
                -1.0
            };
        // `ancestors` is deepest first; the path from the root is its reverse.
        let path_index = ancestors.len() - 1 - index;
        let steps: Vec<Step> = ancestors.iter().rev().map(|a| a.step).collect();
        let Some(ratio) = ratio_at(&mut self.root, &steps[..path_index]) else {
            return false;
        };
        let new_ratio = (*ratio + delta).clamp(min_ratio, 1.0 - min_ratio);
        if (new_ratio - *ratio).abs() < f32::EPSILON {
            return false;
        }
        *ratio = new_ratio;
        true
    }
}

impl Node {
    fn contains(&self, pane: PaneId) -> bool {
        match self {
            Node::Leaf(id) => *id == pane,
            Node::Split { first, second, .. } => first.contains(pane) || second.contains(pane),
        }
    }

    fn panes(&self, panes: &mut Vec<PaneId>) {
        match self {
            Node::Leaf(id) => panes.push(*id),
            Node::Split { first, second, .. } => {
                first.panes(panes);
                second.panes(panes);
            }
        }
    }

    fn shape(&self) -> TreeShape {
        match self {
            Node::Leaf(_) => TreeShape::Leaf,
            Node::Split {
                axis,
                ratio,
                first,
                second,
            } => TreeShape::Split {
                axis: *axis,
                ratio: *ratio,
                first: Box::new(first.shape()),
                second: Box::new(second.shape()),
            },
        }
    }

    fn from_shape(shape: &TreeShape, pane: &mut impl FnMut() -> PaneId) -> Node {
        match shape {
            TreeShape::Leaf => Node::Leaf(pane()),
            TreeShape::Split {
                axis,
                ratio,
                first,
                second,
            } => Node::Split {
                axis: *axis,
                ratio: if ratio.is_finite() {
                    ratio.clamp(0.05, 0.95)
                } else {
                    0.5
                },
                first: Box::new(Node::from_shape(first, pane)),
                second: Box::new(Node::from_shape(second, pane)),
            },
        }
    }

    fn split(&mut self, target: PaneId, axis: SplitAxis, pane: PaneId) -> bool {
        if matches!(self, Node::Leaf(id) if *id == target) {
            *self = Node::Split {
                axis,
                ratio: 0.5,
                first: Box::new(Node::Leaf(target)),
                second: Box::new(Node::Leaf(pane)),
            };
            return true;
        }
        match self {
            Node::Leaf(_) => false,
            Node::Split { first, second, .. } => {
                first.split(target, axis, pane) || second.split(target, axis, pane)
            }
        }
    }

    fn rects(
        &self,
        rect: Rect,
        min_width: u32,
        min_height: u32,
        floating: &[PaneId],
        out: &mut Vec<(PaneId, Rect)>,
    ) {
        match self {
            Node::Leaf(id) => out.push((*id, rect)),
            Node::Split {
                axis,
                ratio,
                first,
                second,
            } => {
                let (a, b) = divide(rect, *axis, *ratio, min_width, min_height);
                let first_floats = first.has_floating(floating);
                let second_floats = second.has_floating(floating);
                // A floating second child covers the first instead of taking
                // space from it; the first keeps the whole node's area.
                let first_rect = if second_floats && !first_floats {
                    rect
                } else {
                    a
                };
                let second_rect = if first_floats && !second_floats {
                    rect
                } else {
                    b
                };
                first.rects(first_rect, min_width, min_height, floating, out);
                second.rects(second_rect, min_width, min_height, floating, out);
            }
        }
    }

    fn has_floating(&self, floating: &[PaneId]) -> bool {
        match self {
            Node::Leaf(id) => floating.contains(id),
            Node::Split { first, second, .. } => {
                first.has_floating(floating) || second.has_floating(floating)
            }
        }
    }

    fn ancestors(
        &self,
        pane: PaneId,
        rect: Rect,
        min_width: u32,
        min_height: u32,
        out: &mut Vec<Ancestor>,
    ) -> bool {
        match self {
            Node::Leaf(id) => *id == pane,
            Node::Split {
                axis,
                ratio,
                first,
                second,
            } => {
                let (a, b) = divide(rect, *axis, *ratio, min_width, min_height);
                let extent = match axis {
                    SplitAxis::Horizontal => rect.width,
                    SplitAxis::Vertical => rect.height,
                };
                if first.ancestors(pane, a, min_width, min_height, out) {
                    out.push(Ancestor {
                        step: Step::First,
                        axis: *axis,
                        extent,
                    });
                    true
                } else if second.ancestors(pane, b, min_width, min_height, out) {
                    out.push(Ancestor {
                        step: Step::Second,
                        axis: *axis,
                        extent,
                    });
                    true
                } else {
                    false
                }
            }
        }
    }
}

/// Remove `pane` and replace the parent with the sibling; the root leaf is
/// never reached because the caller rejects a single-pane tree.
fn close_node(node: Node, pane: PaneId) -> (Node, bool) {
    match node {
        Node::Leaf(id) => (Node::Leaf(id), false),
        Node::Split {
            axis,
            ratio,
            first,
            second,
        } => {
            if matches!(*first, Node::Leaf(id) if id == pane) {
                return (*second, true);
            }
            if matches!(*second, Node::Leaf(id) if id == pane) {
                return (*first, true);
            }
            let (first, closed) = close_node(*first, pane);
            if closed {
                return (
                    Node::Split {
                        axis,
                        ratio,
                        first: Box::new(first),
                        second,
                    },
                    true,
                );
            }
            let (second, closed) = close_node(*second, pane);
            (
                Node::Split {
                    axis,
                    ratio,
                    first: Box::new(first),
                    second: Box::new(second),
                },
                closed,
            )
        }
    }
}

fn ratio_at<'a>(node: &'a mut Node, steps: &[Step]) -> Option<&'a mut f32> {
    let mut node = node;
    for step in steps {
        match node {
            Node::Leaf(_) => return None,
            Node::Split { first, second, .. } => {
                node = match step {
                    Step::First => first,
                    Step::Second => second,
                };
            }
        }
    }
    match node {
        Node::Leaf(_) => None,
        Node::Split { ratio, .. } => Some(ratio),
    }
}

/// Split a rectangle in two; both sides keep at least the minimum, and the
/// first side is the rounded ratio of the total.
fn divide(
    rect: Rect,
    axis: SplitAxis,
    ratio: f32,
    min_width: u32,
    min_height: u32,
) -> (Rect, Rect) {
    let (total, min) = match axis {
        SplitAxis::Horizontal => (rect.width, min_width.min(rect.width / 2)),
        SplitAxis::Vertical => (rect.height, min_height.min(rect.height / 2)),
    };
    let min = min.min(total / 2);
    let first = ((total as f32 * ratio).round() as u32).clamp(min, total - min);
    match axis {
        SplitAxis::Horizontal => (
            Rect {
                width: first,
                ..rect
            },
            Rect {
                x: rect.x + first,
                width: total - first,
                ..rect
            },
        ),
        SplitAxis::Vertical => (
            Rect {
                height: first,
                ..rect
            },
            Rect {
                y: rect.y + first,
                height: total - first,
                ..rect
            },
        ),
    }
}

/// One tab: a split tree plus the pane that has focus.
#[derive(Debug, Clone, PartialEq)]
pub struct Tab {
    pub layout: SplitTree,
    pub focused: PaneId,
}

impl Tab {
    fn new(pane: PaneId) -> Tab {
        Tab {
            layout: SplitTree::new(pane),
            focused: pane,
        }
    }
}

/// What closing a surface did, so the app knows what to tear down.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CloseEffect {
    /// The pane itself was removed.
    pub pane_closed: bool,
    /// The tab it was the last pane of was removed.
    pub tab_closed: bool,
    /// No tabs are left; the window should close.
    pub window_empty: bool,
    /// The pane that has focus afterwards, when any.
    pub focused: Option<PaneId>,
}

/// The tabs of one window and the panes inside them.
#[derive(Debug, Clone, PartialEq)]
pub struct Workspace {
    tabs: Vec<Tab>,
    active: usize,
    last_active: Option<usize>,
    next_pane: u32,
    zoomed: bool,
}

impl Default for Workspace {
    fn default() -> Workspace {
        Workspace::new().0
    }
}

impl Workspace {
    /// A workspace with one tab and one pane.
    pub fn new() -> (Workspace, PaneId) {
        let pane = PaneId(1);
        (
            Workspace {
                tabs: vec![Tab::new(pane)],
                active: 0,
                last_active: None,
                next_pane: 2,
                zoomed: false,
            },
            pane,
        )
    }

    fn allocate(&mut self) -> PaneId {
        let pane = PaneId(self.next_pane);
        self.next_pane += 1;
        pane
    }

    pub fn tabs(&self) -> &[Tab] {
        &self.tabs
    }

    pub fn tab_count(&self) -> usize {
        self.tabs.len()
    }

    pub fn active_index(&self) -> usize {
        self.active
    }

    pub fn active_tab(&self) -> &Tab {
        &self.tabs[self.active]
    }

    pub fn focused_pane(&self) -> PaneId {
        self.active_tab().focused
    }

    pub fn zoomed(&self) -> bool {
        self.zoomed
    }

    /// Add a tab with a fresh pane and activate it.
    pub fn new_tab(&mut self) -> (usize, PaneId) {
        let pane = self.allocate();
        self.last_active = Some(self.active);
        self.tabs.push(Tab::new(pane));
        self.active = self.tabs.len() - 1;
        self.zoomed = false;
        (self.active, pane)
    }

    /// Make a pane overlay its sibling; see [`SplitTree::set_floating`].
    pub fn set_floating(&mut self, pane: PaneId, floating: bool) {
        for tab in &mut self.tabs {
            if tab.layout.contains(pane) {
                tab.layout.set_floating(pane, floating);
                return;
            }
        }
    }

    /// Whether `pane` is a floating overlay pane; see [`SplitTree::is_floating`].
    pub fn is_floating(&self, pane: PaneId) -> bool {
        self.tabs.iter().any(|tab| tab.layout.is_floating(pane))
    }

    /// Split the focused pane; the new pane takes focus.
    pub fn new_split(&mut self, axis: SplitAxis) -> Option<PaneId> {
        let target = self.focused_pane();
        if !self.active_tab().layout.contains(target) {
            return None;
        }
        let pane = self.allocate();
        let tab = &mut self.tabs[self.active];
        tab.layout.split(target, axis, pane);
        tab.focused = pane;
        self.zoomed = false;
        Some(pane)
    }

    /// Close one surface. A tab whose last pane closes disappears; the last
    /// tab leaves the workspace empty.
    pub fn close_surface(&mut self, pane: PaneId) -> CloseEffect {
        let Some(index) = self.tabs.iter().position(|tab| tab.layout.contains(pane)) else {
            return CloseEffect::default();
        };
        let order = self.tabs[index].layout.panes();
        let position = order.iter().position(|id| *id == pane).unwrap_or(0);
        let remaining: Vec<PaneId> = order.into_iter().filter(|id| *id != pane).collect();
        let was_focused = self.tabs[index].focused == pane;
        let was_zoomed = self.zoomed;
        let closed = self.tabs[index].layout.close(pane);
        if was_zoomed && index == self.active && remaining.len() == 1 {
            // The zoomed pane is gone: there is nothing left to zoom onto.
            self.zoomed = false;
        }
        if !closed {
            self.tabs.remove(index);
            self.last_active = None;
            self.zoomed = false;
            if self.tabs.is_empty() {
                self.active = 0;
                return CloseEffect {
                    pane_closed: true,
                    tab_closed: true,
                    window_empty: true,
                    focused: None,
                };
            }
            if index < self.active {
                self.active -= 1;
            }
            if self.active >= self.tabs.len() {
                self.active = self.tabs.len() - 1;
            }
            return CloseEffect {
                pane_closed: true,
                tab_closed: true,
                window_empty: false,
                focused: Some(self.focused_pane()),
            };
        }
        let tab = &mut self.tabs[index];
        if was_focused {
            tab.focused = remaining
                .get(position.min(remaining.len() - 1))
                .copied()
                .unwrap_or(tab.focused);
        }
        CloseEffect {
            pane_closed: true,
            tab_closed: false,
            window_empty: false,
            focused: Some(self.focused_pane()),
        }
    }

    /// Close a whole tab and return the panes the app must kill.
    pub fn close_tab(&mut self, index: usize) -> Vec<PaneId> {
        if index >= self.tabs.len() {
            return Vec::new();
        }
        let panes = self.tabs.remove(index).layout.panes();
        self.last_active = None;
        self.zoomed = false;
        if self.tabs.is_empty() {
            self.active = 0;
            return panes;
        }
        if index < self.active {
            self.active -= 1;
        }
        if self.active >= self.tabs.len() {
            self.active = self.tabs.len() - 1;
        }
        panes
    }

    /// Activate tab `number`, counting from one.
    pub fn goto_tab(&mut self, number: usize) -> bool {
        if number == 0 || number > self.tabs.len() {
            return false;
        }
        let target = number - 1;
        if target == self.active {
            return true;
        }
        self.last_active = Some(self.active);
        self.active = target;
        self.zoomed = false;
        true
    }

    /// Toggle back to the previously active tab.
    pub fn last_tab(&mut self) -> bool {
        let Some(last) = self
            .last_active
            .filter(|index| *index < self.tabs.len() && *index != self.active)
        else {
            return false;
        };
        let previous = self.active;
        self.active = last;
        self.last_active = Some(previous);
        self.zoomed = false;
        true
    }

    pub fn next_tab(&mut self) -> bool {
        self.step_tab(1)
    }

    pub fn previous_tab(&mut self) -> bool {
        self.step_tab(-1)
    }

    fn step_tab(&mut self, step: isize) -> bool {
        if self.tabs.len() < 2 {
            return false;
        }
        let count = self.tabs.len() as isize;
        let target = (self.active as isize + step).rem_euclid(count) as usize;
        self.last_active = Some(self.active);
        self.active = target;
        self.zoomed = false;
        true
    }

    /// Show only the focused pane, or the whole layout again.
    pub fn toggle_zoom(&mut self) -> bool {
        self.zoomed = !self.zoomed;
        true
    }

    /// Focus a pane of the active tab; `false` when it already has focus or
    /// belongs to another tab.
    pub fn focus_pane(&mut self, pane: PaneId) -> bool {
        if !self.active_tab().layout.contains(pane) {
            return false;
        }
        let tab = &mut self.tabs[self.active];
        if tab.focused == pane {
            return false;
        }
        tab.focused = pane;
        true
    }

    /// Move focus to a neighboring pane in the active tab.
    pub fn focus(
        &mut self,
        direction: SplitDirection,
        area: Rect,
        min_width: u32,
        min_height: u32,
    ) -> bool {
        let tab = &mut self.tabs[self.active];
        let Some(next) = tab
            .layout
            .focus(tab.focused, direction, area, min_width, min_height)
        else {
            return false;
        };
        if next == tab.focused {
            return false;
        }
        tab.focused = next;
        true
    }

    /// Resize the split around the focused pane.
    pub fn resize(
        &mut self,
        direction: SplitDirection,
        amount: u32,
        area: Rect,
        min_width: u32,
        min_height: u32,
    ) -> bool {
        let tab = &mut self.tabs[self.active];
        tab.layout
            .resize(tab.focused, direction, amount, area, min_width, min_height)
    }

    /// The areas to draw: one pane when zoomed, the whole layout otherwise.
    pub fn visible_rects(
        &self,
        area: Rect,
        min_width: u32,
        min_height: u32,
    ) -> Vec<(PaneId, Rect)> {
        if self.tabs.is_empty() {
            return Vec::new();
        }
        if self.zoomed {
            vec![(self.focused_pane(), area)]
        } else {
            self.active_tab().layout.rects(area, min_width, min_height)
        }
    }

    /// Capture every tab's split shape, focused leaf, each pane's working
    /// directory and what each pane runs.
    pub fn snapshot(
        &self,
        mut cwd: impl FnMut(PaneId) -> Option<String>,
        mut kind: impl FnMut(PaneId) -> SurfaceRef,
    ) -> WorkspaceSnapshot {
        let tabs = self
            .tabs
            .iter()
            .map(|tab| {
                let panes = tab.layout.panes();
                let focused = panes
                    .iter()
                    .position(|pane| *pane == tab.focused)
                    .unwrap_or(0);
                let cwds = panes.iter().map(|pane| cwd(*pane)).collect();
                let kinds = panes.iter().map(|pane| kind(*pane)).collect();
                TabSnapshot {
                    shape: tab.layout.shape(),
                    focused,
                    cwds,
                    kinds,
                }
            })
            .collect();
        WorkspaceSnapshot {
            tabs,
            active: self.active,
        }
    }

    /// Rebuild a workspace from a snapshot with fresh pane ids.
    ///
    /// Returns the workspace and each pane's saved working directory; `None`
    /// when the snapshot has no tabs or its leaf count does not match.
    pub fn restore(snapshot: &WorkspaceSnapshot) -> Option<RestoredWorkspace> {
        if snapshot.tabs.is_empty() {
            return None;
        }
        let mut next_pane = 1u32;
        let mut tabs = Vec::with_capacity(snapshot.tabs.len());
        let mut restored = Vec::new();
        let mut restored_kinds = Vec::new();
        for saved in &snapshot.tabs {
            let leaves = saved.shape.leaves();
            if saved.cwds.len() != leaves || saved.kinds.len() != leaves || saved.focused >= leaves
            {
                return None;
            }
            let mut panes = Vec::with_capacity(leaves);
            let layout = SplitTree::from_shape(&saved.shape, || {
                let pane = PaneId(next_pane);
                next_pane += 1;
                panes.push(pane);
                pane
            });
            for (index, pane) in panes.iter().enumerate() {
                restored.push((*pane, saved.cwds[index].clone()));
                restored_kinds.push((*pane, saved.kinds[index].clone()));
            }
            tabs.push(Tab {
                layout,
                focused: panes[saved.focused],
            });
        }
        let active = snapshot.active.min(tabs.len() - 1);
        Some(RestoredWorkspace {
            workspace: Workspace {
                tabs,
                active,
                last_active: None,
                next_pane,
                zoomed: false,
            },
            cwds: restored,
            kinds: restored_kinds,
        })
    }
}

/// A rebuilt workspace and the saved working directory and kind of each pane.
#[derive(Debug, Clone)]
pub struct RestoredWorkspace {
    pub workspace: Workspace,
    pub cwds: Vec<(PaneId, Option<String>)>,
    pub kinds: Vec<(PaneId, SurfaceRef)>,
}

#[cfg(test)]
mod tests {
    use super::*;

    const AREA: Rect = Rect {
        x: 0,
        y: 0,
        width: 1000,
        height: 600,
    };
    const MIN_W: u32 = 40;
    const MIN_H: u32 = 20;

    fn tree_with_splits() -> (SplitTree, PaneId, PaneId, PaneId) {
        let mut tree = SplitTree::new(PaneId(1));
        assert!(tree.split(PaneId(1), SplitAxis::Horizontal, PaneId(2)));
        assert!(tree.split(PaneId(2), SplitAxis::Vertical, PaneId(3)));
        (tree, PaneId(1), PaneId(2), PaneId(3))
    }

    #[test]
    fn a_fresh_tree_has_one_pane_over_the_whole_area() {
        let tree = SplitTree::new(PaneId(1));
        assert_eq!(tree.panes(), vec![PaneId(1)]);
        assert_eq!(tree.rects(AREA, MIN_W, MIN_H), vec![(PaneId(1), AREA)]);
    }

    #[test]
    fn a_split_halves_the_area_and_rounds_the_boundary() {
        let mut tree = SplitTree::new(PaneId(1));
        assert!(tree.split(PaneId(1), SplitAxis::Horizontal, PaneId(2)));
        let rects = tree.rects(AREA, MIN_W, MIN_H);
        assert_eq!(rects.len(), 2);
        assert_eq!(rects[0].1, Rect { width: 500, ..AREA });
        assert_eq!(
            rects[1].1,
            Rect {
                x: 500,
                width: 500,
                ..AREA
            }
        );

        let mut odd = SplitTree::new(PaneId(1));
        odd.split(PaneId(1), SplitAxis::Vertical, PaneId(2));
        let rects = odd.rects(
            Rect {
                width: 101,
                height: 601,
                ..AREA
            },
            MIN_W,
            MIN_H,
        );
        assert_eq!(rects[0].1.height, 301);
        assert_eq!(rects[1].1.height, 300);
        assert_eq!(rects[1].1.y, 301);
    }

    #[test]
    fn the_minimum_size_clamps_the_ratio() {
        let mut tree = SplitTree::new(PaneId(1));
        tree.split(PaneId(1), SplitAxis::Horizontal, PaneId(2));
        assert!(tree.resize(PaneId(1), SplitDirection::Right, 10_000, AREA, MIN_W, MIN_H));
        let rects = tree.rects(AREA, MIN_W, MIN_H);
        assert_eq!(rects[0].1.width, 1000 - MIN_W);
        assert_eq!(rects[1].1.width, MIN_W);
    }

    #[test]
    fn splitting_a_pane_keeps_the_siblings_intact() {
        let (tree, one, two, three) = tree_with_splits();
        let rects = tree.rects(AREA, MIN_W, MIN_H);
        assert_eq!(rects.len(), 3);
        assert_eq!(rects[0], (one, Rect { width: 500, ..AREA }));
        assert_eq!(
            rects[1],
            (
                two,
                Rect {
                    x: 500,
                    y: 0,
                    width: 500,
                    height: 300
                }
            )
        );
        assert_eq!(
            rects[2],
            (
                three,
                Rect {
                    x: 500,
                    y: 300,
                    width: 500,
                    height: 300
                }
            )
        );
    }

    #[test]
    fn closing_a_pane_gives_its_area_to_the_sibling() {
        let (mut tree, one, _, three) = tree_with_splits();
        assert!(tree.close(PaneId(2)));
        assert_eq!(tree.panes(), vec![one, three]);
        let rects = tree.rects(AREA, MIN_W, MIN_H);
        assert_eq!(rects[0], (one, Rect { width: 500, ..AREA }));
        assert_eq!(
            rects[1],
            (
                three,
                Rect {
                    x: 500,
                    width: 500,
                    ..AREA
                }
            )
        );
    }

    #[test]
    fn closing_the_last_pane_is_refused() {
        let mut tree = SplitTree::new(PaneId(1));
        assert!(!tree.close(PaneId(1)));
        assert_eq!(tree.panes(), vec![PaneId(1)]);
        assert!(!tree.close(PaneId(9)));
    }

    #[test]
    fn focus_moves_geometrically_between_panes() {
        let (tree, one, two, three) = tree_with_splits();
        assert_eq!(
            tree.focus(one, SplitDirection::Right, AREA, MIN_W, MIN_H),
            Some(two)
        );
        assert_eq!(
            tree.focus(three, SplitDirection::Left, AREA, MIN_W, MIN_H),
            Some(one)
        );
        assert_eq!(
            tree.focus(two, SplitDirection::Down, AREA, MIN_W, MIN_H),
            Some(three)
        );
        assert_eq!(
            tree.focus(one, SplitDirection::Up, AREA, MIN_W, MIN_H),
            None
        );
        assert_eq!(
            tree.focus(one, SplitDirection::Next, AREA, MIN_W, MIN_H),
            Some(two)
        );
        assert_eq!(
            tree.focus(one, SplitDirection::Previous, AREA, MIN_W, MIN_H),
            Some(three)
        );
    }

    #[test]
    fn resizing_moves_the_nearest_split_of_the_matching_axis() {
        let (mut tree, _, two, three) = tree_with_splits();
        // The vertical split between two and three is 300 px tall.
        assert!(tree.resize(three, SplitDirection::Down, 30, AREA, MIN_W, MIN_H));
        let rects = tree.rects(AREA, MIN_W, MIN_H);
        let three_rect = rects
            .iter()
            .find(|(pane, _)| *pane == three)
            .expect("three")
            .1;
        assert_eq!(three_rect.height, 270, "the top pane grows");

        // Left/right with no horizontal ancestor of that pane above it: the
        // horizontal split is the only one and still moves.
        assert!(tree.resize(two, SplitDirection::Left, 50, AREA, MIN_W, MIN_H));
        let rects = tree.rects(AREA, MIN_W, MIN_H);
        assert_eq!(rects[0].1.width, 450);
        assert_eq!(rects[1].1.width, 550);
    }

    #[test]
    fn resizing_without_a_matching_split_does_nothing() {
        let mut tree = SplitTree::new(PaneId(1));
        tree.split(PaneId(1), SplitAxis::Horizontal, PaneId(2));
        assert!(!tree.resize(PaneId(1), SplitDirection::Down, 10, AREA, MIN_W, MIN_H));
    }

    #[test]
    fn tabs_allocate_panes_and_switch() {
        let (mut workspace, first) = Workspace::new();
        assert_eq!(workspace.tab_count(), 1);
        assert_eq!(workspace.focused_pane(), first);

        let (index, second) = workspace.new_tab();
        assert_eq!(index, 1);
        assert_eq!(workspace.tab_count(), 2);
        assert_eq!(workspace.focused_pane(), second);
        assert_ne!(first, second);

        assert!(workspace.goto_tab(1));
        assert_eq!(workspace.focused_pane(), first);
        assert!(workspace.last_tab());
        assert_eq!(workspace.focused_pane(), second);
        assert!(workspace.previous_tab());
        assert_eq!(workspace.focused_pane(), first);
        assert!(workspace.next_tab());
        assert_eq!(workspace.focused_pane(), second);
        assert!(!workspace.goto_tab(9));
    }

    #[test]
    fn a_split_takes_focus_and_zoom_follows_it() {
        let (mut workspace, first) = Workspace::new();
        let second = workspace.new_split(SplitAxis::Horizontal).expect("split");
        assert_eq!(workspace.focused_pane(), second);
        assert_eq!(workspace.active_tab().layout.panes(), vec![first, second]);

        assert!(workspace.toggle_zoom());
        assert!(workspace.zoomed());
        assert_eq!(
            workspace.visible_rects(AREA, MIN_W, MIN_H),
            vec![(second, AREA)]
        );
        workspace.toggle_zoom();
        assert_eq!(workspace.visible_rects(AREA, MIN_W, MIN_H).len(), 2);
    }

    #[test]
    fn an_empty_workspace_has_no_visible_rects() {
        let (mut workspace, pane) = Workspace::new();
        let effect = workspace.close_surface(pane);
        assert!(effect.window_empty);
        assert!(workspace.visible_rects(AREA, MIN_W, MIN_H).is_empty());
    }

    #[test]
    fn closing_the_focused_pane_focuses_a_neighbor() {
        let (mut workspace, first) = Workspace::new();
        let second = workspace.new_split(SplitAxis::Horizontal).expect("split");
        let third = workspace.new_split(SplitAxis::Vertical).expect("split");
        assert_eq!(workspace.focused_pane(), third);

        let effect = workspace.close_surface(third);
        assert!(effect.pane_closed);
        assert!(!effect.tab_closed);
        assert_eq!(effect.focused, Some(second));
        assert_eq!(workspace.active_tab().layout.panes(), vec![first, second]);

        let effect = workspace.close_surface(second);
        assert!(!effect.tab_closed, "one pane is left in the tab");
        assert_eq!(effect.focused, Some(first));
    }

    #[test]
    fn closing_the_last_pane_closes_the_tab_and_the_last_tab_the_window() {
        let (mut workspace, first) = Workspace::new();
        let (_, second) = workspace.new_tab();

        let effect = workspace.close_surface(second);
        assert!(effect.tab_closed);
        assert!(!effect.window_empty);
        assert_eq!(effect.focused, Some(first));
        assert_eq!(workspace.tab_count(), 1);

        let effect = workspace.close_surface(first);
        assert!(effect.tab_closed);
        assert!(effect.window_empty);
        assert_eq!(effect.focused, None);
    }

    #[test]
    fn closing_a_tab_returns_its_panes_and_activates_a_neighbor() {
        let (mut workspace, first) = Workspace::new();
        let (_, second) = workspace.new_tab();
        let third = workspace.new_split(SplitAxis::Horizontal).expect("split");
        assert_eq!(workspace.active_index(), 1);

        let panes = workspace.close_tab(1);
        assert_eq!(panes, vec![second, third]);
        assert_eq!(workspace.tab_count(), 1);
        assert_eq!(workspace.focused_pane(), first);
        assert!(workspace.close_tab(5).is_empty());
    }

    #[test]
    fn zoom_clears_when_the_tab_changes() {
        let (mut workspace, _first) = Workspace::new();
        workspace.new_tab();
        assert!(workspace.toggle_zoom());
        assert!(workspace.goto_tab(1));
        assert!(!workspace.zoomed());
    }

    #[test]
    fn closing_the_zoomed_pane_restores_the_layout() {
        let (mut workspace, first) = Workspace::new();
        let _second = workspace.new_split(SplitAxis::Horizontal).expect("split");
        assert_eq!(workspace.visible_rects(AREA, MIN_W, MIN_H).len(), 2);
        assert!(workspace.toggle_zoom());
        let before = workspace.visible_rects(AREA, MIN_W, MIN_H);
        assert_eq!(before.len(), 1);
        let zoomed_pane = before[0].0;
        assert_ne!(zoomed_pane, first);
        workspace.close_surface(zoomed_pane);
        assert!(!workspace.zoomed());
        assert_eq!(
            workspace.visible_rects(AREA, MIN_W, MIN_H),
            vec![(first, AREA)]
        );

        // Closing the zoomed pane when a pane remains unzooms rather than
        // zooming onto the neighbour.
        let third = workspace.new_split(SplitAxis::Horizontal).expect("split");
        assert!(workspace.toggle_zoom());
        workspace.close_surface(third);
        assert!(!workspace.zoomed());
        assert_eq!(
            workspace.visible_rects(AREA, MIN_W, MIN_H),
            vec![(first, AREA)]
        );
    }

    #[test]
    fn a_floating_pane_overlays_its_sibling_without_taking_space() {
        let mut tree = SplitTree::new(PaneId(1));
        assert!(tree.split(PaneId(1), SplitAxis::Horizontal, PaneId(2)));
        tree.set_floating(PaneId(2), true);
        assert!(tree.is_floating(PaneId(2)));
        let rects = tree.rects(AREA, MIN_W, MIN_H);
        assert_eq!(rects[0], (PaneId(1), AREA));
        assert_eq!(
            rects[1],
            (
                PaneId(2),
                Rect {
                    x: 500,
                    width: 500,
                    ..AREA
                }
            )
        );
    }

    #[test]
    fn resizing_a_floating_split_moves_only_the_overlay() {
        let mut tree = SplitTree::new(PaneId(1));
        tree.split(PaneId(1), SplitAxis::Horizontal, PaneId(2));
        tree.set_floating(PaneId(2), true);
        assert!(tree.resize(PaneId(2), SplitDirection::Left, 100, AREA, MIN_W, MIN_H));
        let rects = tree.rects(AREA, MIN_W, MIN_H);
        assert_eq!(rects[0], (PaneId(1), AREA));
        assert_eq!(rects[1].1.x, 400);
        assert_eq!(rects[1].1.width, 600);
    }

    #[test]
    fn closing_a_floating_pane_clears_its_flag() {
        let (mut workspace, first) = Workspace::new();
        let second = workspace.new_split(SplitAxis::Horizontal).expect("split");
        workspace.set_floating(second, true);
        assert!(workspace.is_floating(second));
        let rects = workspace.visible_rects(AREA, MIN_W, MIN_H);
        assert_eq!(rects[0], (first, AREA));
        assert_eq!(rects[1].1.width, 500);

        workspace.close_surface(second);
        assert!(!workspace.is_floating(second));
        assert_eq!(
            workspace.visible_rects(AREA, MIN_W, MIN_H),
            vec![(first, AREA)]
        );
    }

    #[test]
    fn unsetting_floating_restores_the_normal_split() {
        let mut tree = SplitTree::new(PaneId(1));
        tree.split(PaneId(1), SplitAxis::Horizontal, PaneId(2));
        tree.set_floating(PaneId(2), true);
        tree.set_floating(PaneId(2), false);
        let rects = tree.rects(AREA, MIN_W, MIN_H);
        assert_eq!(rects[0].1.width, 500);
        assert_eq!(
            rects[1].1,
            Rect {
                x: 500,
                width: 500,
                ..AREA
            }
        );
    }
}
