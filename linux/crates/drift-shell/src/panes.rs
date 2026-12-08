//! How a window is divided into panes: a tree of splits with a pane at each
//! leaf. The Mac's `PaneLayout` (Sources/DriftCore/PaneLayout.swift), in Rust.
//!
//! Every split divides its space in two, side by side or one above the
//! other, at a ratio that can move. Splitting a pane puts a split where it
//! was; closing one gives its space back to what it was split from. Nothing
//! rebalances by itself. A pane is known by a number never given to another
//! pane of the same layout.

/// A pane's number.
pub type Pane = usize;

/// How a split divides its space.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Axis {
    /// Side by side: the first part on the left.
    Horizontal,
    /// One above the other: the first part on top.
    Vertical,
}

/// A way to go from a pane.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    /// To the left.
    Left,
    /// To the right.
    Right,
    /// Up.
    Up,
    /// Down.
    Down,
}

impl Direction {
    /// The kind of split whose divider lies across this direction.
    pub fn axis(self) -> Axis {
        match self {
            Self::Left | Self::Right => Axis::Horizontal,
            Self::Up | Self::Down => Axis::Vertical,
        }
    }

    /// Toward the second part of such a split.
    pub fn is_forward(self) -> bool {
        matches!(self, Self::Right | Self::Down)
    }
}

/// A part of the tree: a pane, or a split of two parts.
#[derive(Debug, Clone, PartialEq)]
pub enum Node {
    /// One pane.
    Pane(Pane),
    /// Two parts. `ratio` is the first part's share, between 0 and 1.
    Split {
        /// Side by side, or one above the other.
        axis: Axis,
        /// The first part's share of the space.
        ratio: f64,
        /// Left or top.
        first: Box<Node>,
        /// Right or bottom.
        second: Box<Node>,
    },
}

/// A rectangle in the unit square, for finding neighbors.
#[derive(Debug, Clone, Copy)]
struct Rect {
    x: f64,
    y: f64,
    width: f64,
    height: f64,
}

impl Rect {
    fn max_x(self) -> f64 {
        self.x + self.width
    }
    fn max_y(self) -> f64 {
        self.y + self.height
    }
}

impl Node {
    /// The panes in reading order: left before right, top before bottom.
    pub fn panes(&self) -> Vec<Pane> {
        let mut panes = Vec::new();
        self.collect(&mut panes);
        panes
    }

    fn collect(&self, into: &mut Vec<Pane>) {
        match self {
            Self::Pane(pane) => into.push(*pane),
            Self::Split { first, second, .. } => {
                first.collect(into);
                second.collect(into);
            }
        }
    }

    fn contains(&self, pane: Pane) -> bool {
        match self {
            Self::Pane(own) => *own == pane,
            Self::Split { first, second, .. } => first.contains(pane) || second.contains(pane),
        }
    }

    fn replacing(self, pane: Pane, change: &dyn Fn(Self) -> Self) -> Self {
        match self {
            Self::Pane(own) if own == pane => change(self),
            Self::Pane(_) => self,
            Self::Split {
                axis,
                ratio,
                first,
                second,
            } => Self::Split {
                axis,
                ratio,
                first: Box::new(first.replacing(pane, change)),
                second: Box::new(second.replacing(pane, change)),
            },
        }
    }

    /// This tree without `pane`: the other part of its split takes the
    /// split's place. `heir` is the pane of that part nearest to where
    /// `pane` was.
    fn removing(self, pane: Pane, heir: &mut Option<Pane>) -> Self {
        let Self::Split {
            axis,
            ratio,
            first,
            second,
        } = self
        else {
            return self;
        };
        if *first == Self::Pane(pane) {
            *heir = second.panes().first().copied();
            return *second;
        }
        if *second == Self::Pane(pane) {
            *heir = first.panes().last().copied();
            return *first;
        }
        Self::Split {
            axis,
            ratio,
            first: Box::new(first.removing(pane, heir)),
            second: Box::new(second.removing(pane, heir)),
        }
    }

    fn place(&self, frame: Rect, report: &mut dyn FnMut(Pane, Rect)) {
        match self {
            Self::Pane(pane) => report(*pane, frame),
            Self::Split {
                axis,
                ratio,
                first,
                second,
            } => {
                let (lead, rest) = match axis {
                    Axis::Horizontal => {
                        let lead = frame.width * ratio;
                        (
                            Rect {
                                width: lead,
                                ..frame
                            },
                            Rect {
                                x: frame.x + lead,
                                width: frame.width - lead,
                                ..frame
                            },
                        )
                    }
                    Axis::Vertical => {
                        let lead = frame.height * ratio;
                        (
                            Rect {
                                height: lead,
                                ..frame
                            },
                            Rect {
                                y: frame.y + lead,
                                height: frame.height - lead,
                                ..frame
                            },
                        )
                    }
                };
                first.place(lead, report);
                second.place(rest, report);
            }
        }
    }

    fn at_mut(&mut self, path: &[usize]) -> Option<&mut Self> {
        let Some((&step, rest)) = path.split_first() else {
            return Some(self);
        };
        match self {
            Self::Split { first, .. } if step == 0 => first.at_mut(rest),
            Self::Split { second, .. } if step == 1 => second.at_mut(rest),
            _ => None,
        }
    }

    /// How many panes wide (or tall) this is when it sits in a row (or
    /// column) along `along`.
    fn weight(&self, along: Axis) -> usize {
        match self {
            Self::Split {
                axis,
                first,
                second,
                ..
            } if *axis == along => first.weight(along) + second.weight(along),
            _ => 1,
        }
    }

    fn equalize(&mut self) {
        if let Self::Split {
            axis,
            ratio,
            first,
            second,
        } = self
        {
            let lead = first.weight(*axis) as f64;
            let rest = second.weight(*axis) as f64;
            *ratio = lead / (lead + rest);
            first.equalize();
            second.equalize();
        }
    }
}

/// A window's panes.
#[derive(Debug, Clone, PartialEq)]
pub struct PaneLayout {
    root: Node,
    next: Pane,
    zoomed: Option<Pane>,
}

impl Default for PaneLayout {
    fn default() -> Self {
        Self::new()
    }
}

impl PaneLayout {
    /// How many panes a window can be split into.
    pub const MAXIMUM_PANES: usize = 32;

    /// One pane, numbered 0.
    pub fn new() -> Self {
        Self {
            root: Node::Pane(0),
            next: 1,
            zoomed: None,
        }
    }

    /// The tree, for drawing.
    pub fn root(&self) -> &Node {
        &self.root
    }

    /// The panes in reading order: left before right, top before bottom.
    pub fn panes(&self) -> Vec<Pane> {
        self.root.panes()
    }

    /// Whether `pane` is one of them.
    pub fn contains(&self, pane: Pane) -> bool {
        self.root.contains(pane)
    }

    /// The pane that has the whole window for now, if one is zoomed.
    pub fn zoomed(&self) -> Option<Pane> {
        self.zoomed
    }

    /// Splits `pane` in two, half each, with a new pane on the side
    /// `direction` names. The new pane, or `None` if there is no such pane
    /// or the window is full.
    pub fn split(&mut self, pane: Pane, direction: Direction) -> Option<Pane> {
        if !self.contains(pane) || self.panes().len() >= Self::MAXIMUM_PANES {
            return None;
        }
        let new = self.next;
        self.next += 1;
        let root = std::mem::replace(&mut self.root, Node::Pane(0));
        self.root = root.replacing(pane, &|old| {
            let fresh = Box::new(Node::Pane(new));
            let (first, second) = if direction.is_forward() {
                (Box::new(old), fresh)
            } else {
                (fresh, Box::new(old))
            };
            Node::Split {
                axis: direction.axis(),
                ratio: 0.5,
                first,
                second,
            }
        });
        self.zoomed = None;
        Some(new)
    }

    /// Removes `pane`; what it was split from takes its space. The pane
    /// that should take the keyboard, the nearest one on that side, or
    /// `None` if there is no such pane or it is the only one.
    pub fn close(&mut self, pane: Pane) -> Option<Pane> {
        if !self.contains(pane) || self.panes().len() < 2 {
            return None;
        }
        let mut heir = None;
        let root = std::mem::replace(&mut self.root, Node::Pane(0));
        self.root = root.removing(pane, &mut heir);
        self.zoomed = None;
        heir
    }

    /// Gives `pane` the whole window, or gives it back. Zooming another
    /// pane moves the zoom. Nothing for a pane that is not there, or when
    /// there is only one.
    pub fn toggle_zoom(&mut self, pane: Pane) {
        if !self.contains(pane) || self.panes().len() < 2 {
            return;
        }
        self.zoomed = if self.zoomed == Some(pane) {
            None
        } else {
            Some(pane)
        };
    }

    /// Sets the share of the split at `path` (from the outermost split, 0
    /// for its first part and 1 for its second) that its first part has.
    /// Kept between 0.05 and 0.95, so no part ever goes; nothing if there
    /// is no such split.
    pub fn set_ratio(&mut self, path: &[usize], share: f64) {
        if !share.is_finite() {
            return;
        }
        if let Some(Node::Split { ratio, .. }) = self.root.at_mut(path) {
            *ratio = share.clamp(0.05, 0.95);
        }
    }

    /// Gives panes that sit in a row, or in a column, the same share of
    /// it. A column inside a row counts as one pane of the row.
    pub fn equalize(&mut self) {
        self.root.equalize();
    }

    /// The pane across `pane`'s edge in `direction`: of those that share
    /// the edge, the one that shares most of it, and the first in reading
    /// order when they share it equally. `None` at the edge of the window.
    pub fn neighbor(&self, pane: Pane, direction: Direction) -> Option<Pane> {
        let mut unit = Vec::new();
        self.root.place(
            Rect {
                x: 0.0,
                y: 0.0,
                width: 1.0,
                height: 1.0,
            },
            &mut |pane, frame| unit.push((pane, frame)),
        );
        let from = unit.iter().find(|(own, _)| *own == pane)?.1;
        let close = 1e-9;
        let mut best: Option<(Pane, f64)> = None;
        for &(candidate, to) in &unit {
            if candidate == pane {
                continue;
            }
            let across_y = from.max_y().min(to.max_y()) - from.y.max(to.y);
            let across_x = from.max_x().min(to.max_x()) - from.x.max(to.x);
            let (gap, shared) = match direction {
                Direction::Left => (from.x - to.max_x(), across_y),
                Direction::Right => (to.x - from.max_x(), across_y),
                Direction::Up => (from.y - to.max_y(), across_x),
                Direction::Down => (to.y - from.max_y(), across_x),
            };
            if gap.abs() < close && shared > close && shared > best.map_or(0.0, |(_, s)| s) + close
            {
                best = Some((candidate, shared));
            }
        }
        best.map(|(pane, _)| pane)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Direction::*;

    #[test]
    fn one_pane_to_start() {
        let layout = PaneLayout::new();
        assert_eq!(layout.panes(), vec![0]);
        assert_eq!(layout.zoomed(), None);
    }

    #[test]
    fn splitting_puts_the_new_pane_on_the_side_named() {
        let mut layout = PaneLayout::new();
        assert_eq!(layout.split(0, Right), Some(1));
        assert_eq!(layout.panes(), vec![0, 1]);
        assert_eq!(layout.split(0, Left), Some(2));
        assert_eq!(layout.panes(), vec![2, 0, 1]);
        assert_eq!(layout.split(1, Down), Some(3));
        assert_eq!(layout.split(1, Up), Some(4));
        assert_eq!(layout.panes(), vec![2, 0, 4, 1, 3]);
        assert_eq!(layout.split(99, Right), None);
    }

    #[test]
    fn a_window_holds_so_many_panes() {
        let mut layout = PaneLayout::new();
        for _ in 1..PaneLayout::MAXIMUM_PANES {
            assert!(layout.split(0, Right).is_some());
        }
        assert_eq!(layout.split(0, Right), None);
    }

    #[test]
    fn closing_gives_the_space_back_and_names_the_nearest_pane() {
        let mut layout = PaneLayout::new();
        layout.split(0, Right);
        layout.split(1, Down);
        // 0 | (1 over 2)
        assert_eq!(layout.close(1), Some(2));
        assert_eq!(layout.panes(), vec![0, 2]);
        assert_eq!(layout.close(2), Some(0));
        assert_eq!(layout.panes(), vec![0]);
        assert_eq!(layout.close(0), None, "the last pane stays");
    }

    #[test]
    fn closing_a_first_part_hands_over_to_the_nearest_of_the_second() {
        let mut layout = PaneLayout::new();
        layout.split(0, Right);
        layout.split(1, Right);
        // 0 | (1 | 2): the nearest of (1 | 2) to 0 is 1.
        assert_eq!(layout.close(0), Some(1));
    }

    #[test]
    fn neighbors_share_an_edge() {
        let mut layout = PaneLayout::new();
        layout.split(0, Right);
        layout.split(1, Down);
        // 0 | (1 over 2)
        assert_eq!(layout.neighbor(0, Right), Some(1), "first in reading order");
        assert_eq!(layout.neighbor(1, Left), Some(0));
        assert_eq!(layout.neighbor(2, Left), Some(0));
        assert_eq!(layout.neighbor(1, Down), Some(2));
        assert_eq!(layout.neighbor(2, Up), Some(1));
        assert_eq!(layout.neighbor(0, Left), None);
        assert_eq!(layout.neighbor(0, Up), None);
        assert_eq!(layout.neighbor(1, Right), None);
    }

    #[test]
    fn the_neighbor_sharing_most_of_the_edge_wins() {
        let mut layout = PaneLayout::new();
        layout.split(0, Right);
        layout.split(1, Down);
        layout.set_ratio(&[1], 0.3);
        // 1 is short and 2 is tall: 2 shares more of 0's right edge.
        assert_eq!(layout.neighbor(0, Right), Some(2));
    }

    #[test]
    fn zoom_moves_and_comes_back_and_a_split_ends_it() {
        let mut layout = PaneLayout::new();
        layout.toggle_zoom(0);
        assert_eq!(layout.zoomed(), None, "nothing to zoom from with one pane");
        layout.split(0, Right);
        layout.toggle_zoom(0);
        assert_eq!(layout.zoomed(), Some(0));
        layout.toggle_zoom(1);
        assert_eq!(layout.zoomed(), Some(1));
        layout.toggle_zoom(1);
        assert_eq!(layout.zoomed(), None);
        layout.toggle_zoom(1);
        layout.split(0, Down);
        assert_eq!(layout.zoomed(), None);
    }

    #[test]
    fn ratios_stay_inside_and_equalize_shares_a_row() {
        let mut layout = PaneLayout::new();
        layout.split(0, Right);
        layout.split(1, Right);
        layout.set_ratio(&[], 2.0);
        let Node::Split { ratio, .. } = layout.root() else {
            panic!("a split")
        };
        assert!((ratio - 0.95).abs() < 1e-9);
        layout.set_ratio(&[0], 0.5);
        assert_eq!(layout.panes(), vec![0, 1, 2], "no split there: nothing");
        layout.equalize();
        let Node::Split { ratio, second, .. } = layout.root() else {
            panic!("a split")
        };
        assert!((ratio - 1.0 / 3.0).abs() < 1e-9);
        let Node::Split { ratio, .. } = second.as_ref() else {
            panic!("a split")
        };
        assert!((ratio - 0.5).abs() < 1e-9);
    }
}
