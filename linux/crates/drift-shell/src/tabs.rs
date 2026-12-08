//! A window's tabs and the panes that hold them: the Mac's `PaneTabs`
//! (Sources/DriftCore/PaneTabs.swift) with the layout, the tab each pane
//! shows, and the pane with the keyboard, in one place the GTK window
//! follows.
//!
//! The window keeps one list of its tabs, in their order; each pane holds
//! some of them, shown in that order in its own tab bar. Every tab is held
//! by at least one pane, and the same tab may be held by more than one
//! (Split Right shows what was showing in two). A pane holding nothing is
//! closed, unless it is the last.

use std::collections::BTreeMap;

use crate::panes::{Direction, Pane, PaneLayout};

/// What closing a tab in a pane did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Closed {
    /// No pane holds the tab now: it left the window, and its document
    /// can be closed.
    pub left_window: bool,
    /// The pane held nothing else and was closed.
    pub pane_closed: bool,
    /// The window has no tab left: it closes.
    pub window_empty: bool,
}

/// A window's tabs, panes, and focus. `T` is what a tab is known by: the
/// GTK shell uses the engine's document number.
#[derive(Debug, Clone, PartialEq)]
pub struct WindowTabs<T> {
    layout: PaneLayout,
    order: Vec<T>,
    held: BTreeMap<Pane, Vec<T>>,
    showing: BTreeMap<Pane, T>,
    focus: Pane,
}

impl<T: Copy + Eq> WindowTabs<T> {
    /// One pane, holding and showing `first`.
    pub fn new(first: T) -> Self {
        Self {
            layout: PaneLayout::new(),
            order: vec![first],
            held: BTreeMap::from([(0, vec![first])]),
            showing: BTreeMap::from([(0, first)]),
            focus: 0,
        }
    }

    /// How the window is divided.
    pub fn layout(&self) -> &PaneLayout {
        &self.layout
    }

    /// Every tab of the window, in order.
    pub fn order(&self) -> &[T] {
        &self.order
    }

    /// The pane with the keyboard.
    pub fn focus(&self) -> Pane {
        self.focus
    }

    /// Gives `pane` the keyboard. False if there is no such pane.
    pub fn set_focus(&mut self, pane: Pane) -> bool {
        if !self.layout.contains(pane) {
            return false;
        }
        self.focus = pane;
        true
    }

    /// What `pane` holds, in the window's order.
    pub fn tabs(&self, pane: Pane) -> Vec<T> {
        let Some(mine) = self.held.get(&pane) else {
            return Vec::new();
        };
        self.order
            .iter()
            .copied()
            .filter(|tab| mine.contains(tab))
            .collect()
    }

    /// The tab `pane` shows.
    pub fn showing(&self, pane: Pane) -> Option<T> {
        self.showing.get(&pane).copied()
    }

    /// The tab the pane with the keyboard shows.
    pub fn current(&self) -> Option<T> {
        self.showing(self.focus)
    }

    /// The panes that hold `tab`, in reading order.
    pub fn holders(&self, tab: T) -> Vec<Pane> {
        self.layout
            .panes()
            .into_iter()
            .filter(|pane| self.held.get(pane).is_some_and(|held| held.contains(&tab)))
            .collect()
    }

    /// Every pane and a tab it holds: what needs a view.
    pub fn views(&self) -> Vec<(Pane, T)> {
        self.layout
            .panes()
            .into_iter()
            .flat_map(|pane| self.tabs(pane).into_iter().map(move |tab| (pane, tab)))
            .collect()
    }

    /// Opens `tab` in the pane with the keyboard and shows it. A tab new
    /// to the window goes after the one showing there.
    pub fn open(&mut self, tab: T) {
        if !self.order.contains(&tab) {
            let at = self
                .current()
                .and_then(|current| self.order.iter().position(|kept| *kept == current))
                .map_or(self.order.len(), |index| index + 1);
            self.order.insert(at, tab);
        }
        let held = self.held.entry(self.focus).or_default();
        if !held.contains(&tab) {
            held.push(tab);
        }
        self.showing.insert(self.focus, tab);
    }

    /// Puts `tab` in `pane` and shows it there, leaving the keyboard where
    /// it is: a Markdown preview beside its file. A tab new to the window
    /// goes just after `after` in the order, or at the end. False if there
    /// is no such pane.
    pub fn place(&mut self, tab: T, pane: Pane, after: Option<T>) -> bool {
        if !self.layout.contains(pane) {
            return false;
        }
        if !self.order.contains(&tab) {
            let at = after
                .and_then(|after| self.order.iter().position(|kept| *kept == after))
                .map_or(self.order.len(), |index| index + 1);
            self.order.insert(at, tab);
        }
        let held = self.held.entry(pane).or_default();
        if !held.contains(&tab) {
            held.push(tab);
        }
        self.showing.insert(pane, tab);
        true
    }

    /// Splits `pane` toward `direction` and puts `tab` alone in the new
    /// pane (`place`), leaving the keyboard where it is. The new pane, or
    /// `None` if there is no such pane or the window is full.
    pub fn split_off(
        &mut self,
        pane: Pane,
        direction: Direction,
        tab: T,
        after: Option<T>,
    ) -> Option<Pane> {
        let new = self.layout.split(pane, direction)?;
        self.place(tab, new, after);
        Some(new)
    }

    /// Shows `tab` in `pane` and gives that pane the keyboard. False if
    /// the pane does not hold it.
    pub fn select(&mut self, pane: Pane, tab: T) -> bool {
        if !self.held.get(&pane).is_some_and(|held| held.contains(&tab)) {
            return false;
        }
        self.showing.insert(pane, tab);
        self.focus = pane;
        true
    }

    /// Shows the tab `by` places on from the one showing in the pane with
    /// the keyboard (back for a negative number), going round at the ends.
    pub fn step(&mut self, by: isize) {
        let tabs = self.tabs(self.focus);
        let Some(current) = self.current() else {
            return;
        };
        let Some(index) = tabs.iter().position(|tab| *tab == current) else {
            return;
        };
        let count = tabs.len() as isize;
        let next = (index as isize + by).rem_euclid(count) as usize;
        self.showing.insert(self.focus, tabs[next]);
    }

    /// Splits the pane with the keyboard toward `direction`. The new pane
    /// holds and shows what that pane showed, and takes the keyboard.
    pub fn split(&mut self, direction: Direction) -> Option<Pane> {
        let showing = self.current()?;
        let new = self.layout.split(self.focus, direction)?;
        self.held.insert(new, vec![showing]);
        self.showing.insert(new, showing);
        self.focus = new;
        Some(new)
    }

    /// Gives the keyboard to the pane across the focused pane's edge in
    /// `direction`, if there is one.
    pub fn focus_toward(&mut self, direction: Direction) -> Option<Pane> {
        let next = self.layout.neighbor(self.focus, direction)?;
        self.focus = next;
        Some(next)
    }

    /// Takes `tab` out of `pane`. The pane shows the tab after it, or else
    /// the one before; a pane left holding nothing closes, unless it is
    /// the last one.
    pub fn close_tab(&mut self, pane: Pane, tab: T) -> Closed {
        let mut closed = Closed {
            left_window: false,
            pane_closed: false,
            window_empty: false,
        };
        let tabs = self.tabs(pane);
        let Some(index) = tabs.iter().position(|held| *held == tab) else {
            return closed;
        };
        if let Some(held) = self.held.get_mut(&pane) {
            held.retain(|held| *held != tab);
        }
        if self.showing(pane) == Some(tab) {
            let next = tabs
                .get(index + 1)
                .or(index.checked_sub(1).and_then(|i| tabs.get(i)));
            match next {
                Some(next) => {
                    self.showing.insert(pane, *next);
                }
                None => {
                    self.showing.remove(&pane);
                }
            }
        }
        if self.held.get(&pane).is_none_or(Vec::is_empty)
            && let Some(heir) = self.layout.close(pane)
        {
            self.forget(pane);
            if self.focus == pane || !self.layout.contains(self.focus) {
                self.focus = heir;
            }
            closed.pane_closed = true;
        }
        if self.holders(tab).is_empty() {
            self.order.retain(|kept| *kept != tab);
            closed.left_window = true;
        }
        closed.window_empty = self.order.is_empty();
        closed
    }

    /// Closes `pane`: the tabs it held go to the pane that takes its
    /// place, which takes the keyboard. That pane, or `None` for the last
    /// pane or one that is not there.
    pub fn close_pane(&mut self, pane: Pane) -> Option<Pane> {
        let heir = self.layout.close(pane)?;
        let moving = self.held.remove(&pane).unwrap_or_default();
        let held = self.held.entry(heir).or_default();
        for tab in moving {
            if !held.contains(&tab) {
                held.push(tab);
            }
        }
        self.showing.remove(&pane);
        if self.showing(heir).is_none()
            && let Some(first) = self.tabs(heir).first()
        {
            self.showing.insert(heir, *first);
        }
        if self.focus == pane || !self.layout.contains(self.focus) {
            self.focus = heir;
        }
        Some(heir)
    }

    /// Gives the pane with the keyboard the whole window, or gives it back.
    pub fn toggle_zoom(&mut self) {
        self.layout.toggle_zoom(self.focus);
    }

    /// Gives panes in a row, or a column, the same share of it.
    pub fn equalize(&mut self) {
        self.layout.equalize();
    }

    /// Sets the first part's share of the split at `path`
    /// (`PaneLayout::set_ratio`).
    pub fn set_ratio(&mut self, path: &[usize], share: f64) {
        self.layout.set_ratio(path, share);
    }

    /// Puts `new` where `old` is, in every pane and in the order: a blank
    /// tab a file opened next takes the place of.
    pub fn replace(&mut self, old: T, new: T) {
        if self.order.contains(&new) {
            return;
        }
        for tab in self
            .order
            .iter_mut()
            .chain(self.held.values_mut().flatten())
            .chain(self.showing.values_mut())
        {
            if *tab == old {
                *tab = new;
            }
        }
    }

    /// Moves `tab` from `from` into `to`, in gap `gap` of `to`'s row (0 is
    /// before its first tab, its count after the last), shown there with
    /// the keyboard: a tab dragged along a bar or onto another pane's. The
    /// pane it left shows its neighbor, and closes if it holds nothing
    /// now. False, and nothing done, if `from` does not hold it or there
    /// is no `to`.
    pub fn move_tab(&mut self, tab: T, from: Pane, to: Pane, gap: usize) -> bool {
        if !self.layout.contains(to) || !self.held.get(&from).is_some_and(|h| h.contains(&tab)) {
            return false;
        }
        self.put_in_gap(tab, to, gap);
        if from != to {
            if let Some(held) = self.held.get_mut(&to)
                && !held.contains(&tab)
            {
                held.push(tab);
            }
            self.close_tab(from, tab);
        }
        self.showing.insert(to, tab);
        self.focus = to;
        true
    }

    /// Moves `tab` from `from` into a pane made by splitting `target`
    /// toward `direction`, where it shows with the keyboard: a tab let go
    /// of at a pane's edge. The new pane, or `None` (nothing done) if
    /// `from` does not hold the tab, the window is full, or the tab is all
    /// `target` holds and is `from` (it would only move to where it is).
    pub fn split_move(
        &mut self,
        tab: T,
        from: Pane,
        target: Pane,
        direction: Direction,
    ) -> Option<Pane> {
        let held = self.held.get(&from)?;
        if !held.contains(&tab) || (from == target && held.len() == 1) {
            return None;
        }
        let new = self.layout.split(target, direction)?;
        self.held.insert(new, vec![tab]);
        self.showing.insert(new, tab);
        self.close_tab(from, tab);
        self.focus = new;
        Some(new)
    }

    /// The window's first pane, its own; the others are its split
    /// screen (the Mac's `firstPane`).
    pub fn first_pane(&self) -> Pane {
        self.layout.panes().first().copied().unwrap_or(0)
    }

    /// Add to Split Screen: moves `tab` out of the first pane into the
    /// pane on its right, made for it if there is none, where it shows
    /// with the keyboard. False, and nothing done, if `from` is not the
    /// first pane, does not hold the tab, or the tab is all it holds.
    pub fn add_to_split_screen(&mut self, tab: T, from: Pane) -> bool {
        let first = self.first_pane();
        let held = self.tabs(from);
        if from != first || !held.contains(&tab) || held.len() < 2 {
            return false;
        }
        match self.layout.neighbor(first, Direction::Right) {
            Some(right) => {
                let gap = self.tabs(right).len();
                self.move_tab(tab, from, right, gap)
            }
            None => self
                .split_move(tab, from, first, Direction::Right)
                .is_some(),
        }
    }

    /// Exit Split Screen: moves `tab` from `from`, a pane of the split
    /// screen, back to the end of the first pane's row, where it shows
    /// with the keyboard. A pane left with no tab closes. False, and
    /// nothing done, if `from` is the first pane or does not hold it.
    pub fn exit_split_screen(&mut self, tab: T, from: Pane) -> bool {
        let first = self.first_pane();
        if from == first {
            return false;
        }
        let gap = self.tabs(first).len();
        self.move_tab(tab, from, first, gap)
    }

    /// Takes `tab` out of every pane, as when it goes to another window.
    /// What the last of those panes did (`close_tab`).
    pub fn take(&mut self, tab: T) -> Closed {
        let mut closed = Closed {
            left_window: false,
            pane_closed: false,
            window_empty: self.order.is_empty(),
        };
        for pane in self.holders(tab) {
            let last = self.close_tab(pane, tab);
            closed.pane_closed |= last.pane_closed;
            closed.left_window = last.left_window;
            closed.window_empty = last.window_empty;
        }
        closed
    }

    /// Takes in `tab`, from another window, in gap `gap` of `pane`'s row,
    /// shown there with the keyboard. False if there is no such pane.
    pub fn insert(&mut self, tab: T, pane: Pane, gap: usize) -> bool {
        if !self.layout.contains(pane) {
            return false;
        }
        self.put_in_gap(tab, pane, gap);
        let held = self.held.entry(pane).or_default();
        if !held.contains(&tab) {
            held.push(tab);
        }
        self.showing.insert(pane, tab);
        self.focus = pane;
        true
    }

    /// Puts `tab` in the window's order where gap `gap` of `pane`'s row
    /// is, counting the row without `tab` itself (`TabOrder` on the Mac).
    fn put_in_gap(&mut self, tab: T, pane: Pane, gap: usize) {
        let row = self.tabs(pane);
        let at = match row.iter().position(|kept| *kept == tab) {
            // Either gap beside it leaves it where it is.
            Some(from) if gap == from || gap == from + 1 => return,
            Some(from) if gap > from => gap - 1,
            _ => gap,
        };
        let others: Vec<T> = row.into_iter().filter(|kept| *kept != tab).collect();
        self.order.retain(|kept| *kept != tab);
        let index = match others.get(at.min(others.len())) {
            Some(before) => self.order.iter().position(|kept| kept == before),
            None => others
                .last()
                .and_then(|last| self.order.iter().position(|kept| kept == last))
                .map(|index| index + 1),
        };
        let index = index.unwrap_or(self.order.len());
        self.order.insert(index, tab);
    }

    /// Moves the nearest divider across `direction` from the pane with the
    /// keyboard by `points` (`PaneLayout::resize`), for a grid `width` by
    /// `height` points. False if there is none.
    pub fn resize(&mut self, direction: Direction, points: f64, width: f64, height: f64) -> bool {
        self.layout
            .resize(self.focus, direction, points, width, height)
    }

    /// Puts the tabs, panes, and focus back as a session kept them: `layout`
    /// with what each pane `held` and shows. Panes the layout lacks, tabs
    /// not in `order`, and a pane left with nothing are mended as `settle`
    /// on the Mac does: such a pane takes every tab no pane holds, or is
    /// closed. None if `order` is empty.
    pub fn restored(
        layout: PaneLayout,
        order: Vec<T>,
        held: BTreeMap<Pane, Vec<T>>,
        showing: BTreeMap<Pane, T>,
        focus: Pane,
    ) -> Option<Self> {
        let first = *order.first()?;
        let mut tabs = Self {
            layout,
            order,
            held: BTreeMap::new(),
            showing: BTreeMap::new(),
            focus: 0,
        };
        let panes = tabs.layout.panes();
        for pane in &panes {
            let mine: Vec<T> = held
                .get(pane)
                .map(|held| {
                    held.iter()
                        .copied()
                        .filter(|tab| tabs.order.contains(tab))
                        .collect()
                })
                .unwrap_or_default();
            tabs.held.insert(*pane, mine);
        }
        // Tabs no pane holds go to the first pane.
        let lost: Vec<T> = tabs
            .order
            .iter()
            .copied()
            .filter(|tab| tabs.holders(*tab).is_empty())
            .collect();
        if let Some(home) = panes.first() {
            tabs.held.entry(*home).or_default().extend(lost);
        }
        // Panes holding nothing go.
        for pane in panes {
            if tabs.held.get(&pane).is_none_or(Vec::is_empty) && tabs.layout.close(pane).is_some() {
                tabs.held.remove(&pane);
            }
        }
        for pane in tabs.layout.panes() {
            let row = tabs.tabs(pane);
            let shown = showing
                .get(&pane)
                .copied()
                .filter(|tab| row.contains(tab))
                .or_else(|| row.first().copied())
                .unwrap_or(first);
            tabs.showing.insert(pane, shown);
        }
        tabs.focus = if tabs.layout.contains(focus) {
            focus
        } else {
            tabs.layout.panes()[0]
        };
        Some(tabs)
    }

    /// What each pane holds, as a session keeps it.
    pub fn held(&self) -> BTreeMap<Pane, Vec<T>> {
        self.layout
            .panes()
            .into_iter()
            .map(|pane| (pane, self.tabs(pane)))
            .collect()
    }

    fn forget(&mut self, pane: Pane) {
        self.held.remove(&pane);
        self.showing.remove(&pane);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Direction::*;

    #[test]
    fn add_to_split_screen_makes_the_pane_on_the_right() {
        let mut window = WindowTabs::new(1);
        window.open(2);
        window.open(3);
        assert!(window.add_to_split_screen(3, 0));
        let panes = window.layout().panes();
        assert_eq!(panes.len(), 2);
        let right = panes[1];
        assert_eq!(window.tabs(0), vec![1, 2]);
        assert_eq!(window.tabs(right), vec![3]);
        assert_eq!(window.focus(), right);
        // A second goes into the same pane.
        assert!(window.add_to_split_screen(2, 0));
        assert_eq!(window.layout().panes().len(), 2);
        assert_eq!(window.tabs(right), vec![3, 2], "at the end of its row");
        assert_eq!(window.showing(right), Some(2));
        // The first pane's last tab stays.
        assert!(!window.add_to_split_screen(1, 0));
        // A tab in the split screen is not added again.
        assert!(!window.add_to_split_screen(3, right));
    }

    #[test]
    fn exit_split_screen_goes_back_and_an_empty_pane_closes() {
        let mut window = WindowTabs::new(1);
        window.open(2);
        assert!(window.add_to_split_screen(2, 0));
        let right = window.layout().panes()[1];
        assert!(!window.exit_split_screen(1, 0));
        assert!(window.exit_split_screen(2, right));
        assert_eq!(window.layout().panes(), vec![0]);
        assert_eq!(window.tabs(0), vec![1, 2]);
        assert_eq!(window.current(), Some(2));
    }

    #[test]
    fn opening_adds_after_the_tab_showing_and_shows_it() {
        let mut window = WindowTabs::new(1);
        window.open(2);
        window.open(3);
        window.select(0, 2);
        window.open(4);
        assert_eq!(window.order(), &[1, 2, 4, 3]);
        assert_eq!(window.tabs(0), vec![1, 2, 4, 3]);
        assert_eq!(window.current(), Some(4));
        window.open(1);
        assert_eq!(window.order(), &[1, 2, 4, 3], "an open tab is only shown");
        assert_eq!(window.current(), Some(1));
    }

    #[test]
    fn splitting_shows_the_same_tab_in_the_new_pane_which_takes_the_keyboard() {
        let mut window = WindowTabs::new(1);
        window.open(2);
        assert_eq!(window.split(Right), Some(1));
        assert_eq!(window.focus(), 1);
        assert_eq!(window.tabs(1), vec![2]);
        assert_eq!(window.showing(1), Some(2));
        assert_eq!(window.holders(2), vec![0, 1]);
        window.open(3);
        assert_eq!(window.tabs(1), vec![2, 3]);
        assert_eq!(window.tabs(0), vec![1, 2], "the other pane does not get it");
        assert_eq!(
            window.views(),
            vec![(0, 1), (0, 2), (1, 2), (1, 3)],
            "one view for each pane and tab"
        );
    }

    #[test]
    fn stepping_goes_round_in_the_focused_pane() {
        let mut window = WindowTabs::new(1);
        window.open(2);
        window.open(3);
        window.step(1);
        assert_eq!(window.current(), Some(1));
        window.step(-1);
        assert_eq!(window.current(), Some(3));
        window.step(-1);
        assert_eq!(window.current(), Some(2));
    }

    #[test]
    fn focus_moves_to_a_neighbor() {
        let mut window = WindowTabs::new(1);
        window.split(Right);
        window.split(Down);
        // 0 | (1 over 2), 2 focused
        assert_eq!(window.focus_toward(Up), Some(1));
        assert_eq!(window.focus_toward(Left), Some(0));
        assert_eq!(window.focus_toward(Left), None);
        assert_eq!(window.focus(), 0);
        assert!(!window.set_focus(9));
    }

    #[test]
    fn closing_a_tab_shows_the_next_then_the_one_before() {
        let mut window = WindowTabs::new(1);
        window.open(2);
        window.open(3);
        window.select(0, 2);
        let closed = window.close_tab(0, 2);
        assert!(closed.left_window && !closed.pane_closed && !closed.window_empty);
        assert_eq!(window.current(), Some(3));
        window.close_tab(0, 3);
        assert_eq!(window.current(), Some(1));
        let closed = window.close_tab(0, 1);
        assert!(closed.window_empty);
        assert_eq!(window.current(), None);
    }

    #[test]
    fn a_tab_held_twice_stays_in_the_window_until_its_last_pane_lets_go() {
        let mut window = WindowTabs::new(1);
        window.open(2);
        window.split(Right);
        // 0 holds 1, 2; 1 holds 2.
        let closed = window.close_tab(0, 2);
        assert!(!closed.left_window);
        assert_eq!(window.order(), &[1, 2]);
        let closed = window.close_tab(1, 2);
        assert!(closed.left_window && closed.pane_closed && !closed.window_empty);
        assert_eq!(window.layout().panes(), vec![0]);
        assert_eq!(window.focus(), 0);
        assert_eq!(window.order(), &[1]);
    }

    #[test]
    fn closing_a_pane_hands_its_tabs_and_the_keyboard_on() {
        let mut window = WindowTabs::new(1);
        window.split(Right);
        window.open(2);
        // 0 holds 1; 1 holds 1, 2.
        assert_eq!(window.close_pane(1), Some(0));
        assert_eq!(window.focus(), 0);
        assert_eq!(window.tabs(0), vec![1, 2]);
        assert_eq!(window.showing(0), Some(1));
        assert_eq!(window.close_pane(0), None, "the last pane stays");
    }

    #[test]
    fn closing_a_pane_that_is_not_focused_leaves_the_keyboard_where_it_is() {
        let mut window = WindowTabs::new(1);
        window.split(Right);
        window.split(Right);
        assert_eq!(window.focus(), 2);
        window.close_pane(0);
        assert_eq!(window.focus(), 2);
        assert_eq!(window.layout().panes(), vec![1, 2]);
    }

    #[test]
    fn a_blank_tab_is_replaced_in_place() {
        let mut window = WindowTabs::new(1);
        window.open(2);
        window.split(Down);
        window.replace(2, 7);
        assert_eq!(window.order(), &[1, 7]);
        assert_eq!(window.showing(0), Some(7));
        assert_eq!(window.showing(1), Some(7));
        assert_eq!(window.holders(7), vec![0, 1]);
    }

    #[test]
    fn zoom_follows_the_focus() {
        let mut window = WindowTabs::new(1);
        window.split(Right);
        window.toggle_zoom();
        assert_eq!(window.layout().zoomed(), Some(1));
        window.toggle_zoom();
        assert_eq!(window.layout().zoomed(), None);
    }

    #[test]
    fn a_tab_placed_beside_leaves_the_keyboard_where_it_was() {
        let mut window = WindowTabs::new(1);
        window.open(2);
        window.open(3);
        let right = window.split_off(0, Right, 9, Some(2)).unwrap();
        assert_eq!(window.focus(), 0, "the file keeps the keyboard");
        assert_eq!(window.order(), &[1, 2, 9, 3], "just after its file");
        assert_eq!(window.tabs(right), vec![9]);
        assert_eq!(window.showing(right), Some(9));
        assert_eq!(window.showing(0), Some(3));
        window.place(8, right, Some(3));
        assert_eq!(window.order(), &[1, 2, 9, 3, 8]);
        assert_eq!(window.tabs(right), vec![9, 8]);
        assert_eq!(window.showing(right), Some(8));
        assert!(!window.place(7, 42, None), "no such pane");
    }

    #[test]
    fn a_tab_dragged_along_its_bar_goes_in_the_gap() {
        let mut tabs = WindowTabs::new(1);
        tabs.open(2);
        tabs.open(3);
        assert!(tabs.move_tab(1, 0, 0, 3));
        assert_eq!(tabs.order(), &[2, 3, 1]);
        assert_eq!(tabs.current(), Some(1));
        // Either gap beside it leaves it where it is.
        assert!(tabs.move_tab(3, 0, 0, 1));
        assert!(tabs.move_tab(3, 0, 0, 2));
        assert_eq!(tabs.order(), &[2, 3, 1]);
        assert!(tabs.move_tab(1, 0, 0, 0));
        assert_eq!(tabs.order(), &[1, 2, 3]);
        assert!(!tabs.move_tab(9, 0, 0, 0));
    }

    #[test]
    fn a_tab_dragged_to_another_pane_leaves_its_own_and_takes_the_keyboard() {
        let mut tabs = WindowTabs::new(1);
        tabs.open(2);
        let right = tabs.split(Right).unwrap();
        tabs.set_focus(0);
        tabs.open(3);
        // Pane 0 holds 1, 2, 3; the right pane holds 2.
        assert!(tabs.move_tab(3, 0, right, 0));
        assert_eq!(tabs.tabs(right), vec![3, 2]);
        assert_eq!(tabs.tabs(0), vec![1, 2]);
        assert_eq!(tabs.focus(), right);
        assert_eq!(tabs.current(), Some(3));
        // The last tab of a pane dragged out closes the pane.
        assert!(tabs.move_tab(2, right, 0, 2));
        assert!(tabs.move_tab(3, right, 0, 2));
        assert_eq!(tabs.layout().panes(), vec![0]);
        assert_eq!(tabs.tabs(0), vec![1, 2, 3]);
    }

    #[test]
    fn a_tab_let_go_at_a_pane_edge_splits_it() {
        let mut tabs = WindowTabs::new(1);
        tabs.open(2);
        let below = tabs.split_move(2, 0, 0, Down).unwrap();
        assert_eq!(tabs.tabs(0), vec![1]);
        assert_eq!(tabs.tabs(below), vec![2]);
        assert_eq!(tabs.focus(), below);
        // A pane's only tab does not split its own pane.
        assert_eq!(tabs.split_move(2, below, below, Right), None);
        // It goes back the other way, and its pane closes.
        assert!(tabs.split_move(2, below, 0, Left).is_some());
        assert_eq!(tabs.layout().panes().len(), 2);
        assert_eq!(tabs.tabs(tabs.layout().panes()[0]), vec![2]);
    }

    #[test]
    fn a_tab_taken_to_another_window_leaves_every_pane() {
        let mut tabs = WindowTabs::new(1);
        tabs.open(2);
        tabs.split(Right);
        let closed = tabs.take(2);
        assert!(closed.left_window);
        assert!(closed.pane_closed);
        assert!(!closed.window_empty);
        assert_eq!(tabs.order(), &[1]);
        let mut other = WindowTabs::new(7);
        assert!(other.insert(2, 0, 0));
        assert_eq!(other.order(), &[2, 7]);
        assert_eq!(other.current(), Some(2));
        assert!(tabs.take(1).window_empty);
    }

    #[test]
    fn tabs_come_back_from_a_session_mended() {
        let mut tabs = WindowTabs::new(1);
        tabs.open(2);
        let right = tabs.split(Right).unwrap();
        tabs.open(3);
        let back = WindowTabs::restored(
            tabs.layout().clone(),
            tabs.order().to_vec(),
            tabs.held(),
            BTreeMap::from([(0, 2), (right, 3)]),
            right,
        )
        .unwrap();
        assert_eq!(back, tabs);
        // A pane that holds nothing that is left goes; lost tabs go to the
        // first pane.
        let back = WindowTabs::restored(
            tabs.layout().clone(),
            vec![1, 2],
            BTreeMap::from([(right, vec![3])]),
            BTreeMap::new(),
            right,
        )
        .unwrap();
        assert_eq!(back.layout().panes(), vec![0]);
        assert_eq!(back.tabs(0), vec![1, 2]);
        assert_eq!(back.focus(), 0);
        assert!(
            WindowTabs::<u64>::restored(
                PaneLayout::new(),
                vec![],
                BTreeMap::new(),
                BTreeMap::new(),
                0
            )
            .is_none()
        );
    }

    #[test]
    fn a_divider_moves_from_the_focused_pane() {
        let mut tabs = WindowTabs::new(1);
        tabs.split(Right);
        assert!(tabs.resize(Left, 100.0, 1000.0, 500.0));
        assert!(!tabs.resize(Down, 100.0, 1000.0, 500.0));
    }
}
