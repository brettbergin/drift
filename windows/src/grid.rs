//! A document is owned once by the editor. A group owns a view of each
//! document it displays. Membership uses stable document IDs, never tab indices.
use super::{Answer, Editor, Pane, json};
use drift_shell::panes::{Axis, Direction, Node, PaneLayout};
use drift_shell::session::{Caret, PaneState, Place, Window};
use std::collections::BTreeMap;

#[derive(Default)]
struct Group {
    order: Vec<u64>,
    members: BTreeMap<u64, Pane>,
    showing: u64,
}
impl Group {
    fn insert(&mut self, doc: u64, pane: Pane) {
        if self.members.insert(doc, pane).is_none() {
            self.order.push(doc);
        }
    }
    fn take(&mut self, doc: u64) -> Option<Pane> {
        let pane = self.members.remove(&doc)?;
        let pos = self.order.iter().position(|d| *d == doc).unwrap();
        self.order.remove(pos);
        if self.showing == doc {
            self.showing = self
                .order
                .get(pos)
                .or_else(|| self.order.last())
                .copied()
                .unwrap_or_default();
        }
        Some(pane)
    }
}
#[derive(Default)]
pub(super) struct Grid {
    layout: PaneLayout,
    focus: usize,
    groups: BTreeMap<usize, Group>,
}

impl Editor {
    pub fn focused(&self) -> usize {
        self.grid.focus
    }
    pub fn pane_ids(&self) -> Vec<usize> {
        self.grid.layout.panes()
    }
    pub fn tabs_in(&self, id: usize) -> Vec<usize> {
        let Some(group) = self.grid.groups.get(&id) else {
            return vec![];
        };
        let indices: std::collections::HashMap<_, _> = self
            .tabs
            .iter()
            .enumerate()
            .map(|(i, t)| (t.document, i))
            .collect();
        group
            .order
            .iter()
            .filter_map(|doc| indices.get(doc).copied())
            .collect()
    }
    pub(super) fn reorder_group(&mut self, target: usize) {
        let doc = self.tab().document;
        let group = self.grid.groups.get_mut(&self.grid.focus).unwrap();
        let Some(to) = group
            .order
            .iter()
            .position(|&id| id == self.tabs[target].document)
        else {
            return;
        };
        let at = group.order.iter().position(|&id| id == doc).unwrap();
        group.order.remove(at);
        group.order.insert(to, doc);
    }
    pub fn group_tabs(&self) -> Vec<usize> {
        self.tabs_in(self.focused())
    }
    pub fn cycle_tab(&mut self, back: bool) {
        let tabs = self.group_tabs();
        if let Some(at) = tabs.iter().position(|i| *i == self.current) {
            self.activate(tabs[(at + if back { tabs.len() - 1 } else { 1 }) % tabs.len()]);
        }
    }
    pub fn cycle_pane(&mut self) -> Answer {
        let ids = self.pane_ids();
        let i = ids
            .iter()
            .position(|id| *id == self.focused())
            .unwrap_or_default();
        self.focus_group(ids[(i + 1) % ids.len()])
    }
    fn slot(&self, id: usize, i: usize) -> Option<Pane> {
        let tab = &self.tabs[i];
        let pane = *self.grid.groups.get(&id)?.members.get(&tab.document)?;
        Some(if tab.view == pane.view {
            tab.snapshot()
        } else {
            pane
        })
    }
    pub fn visible(&self, id: usize) -> Option<(usize, Pane)> {
        let doc = self.grid.groups.get(&id)?.showing;
        let i = self.tabs.iter().position(|t| t.document == doc)?;
        Some((i, self.slot(id, i)?))
    }
    pub fn scroll_pane(&mut self, id: usize, delta: i64) {
        if let Some((i, pane)) = self.visible(id) {
            let top = pane
                .top
                .saturating_add_signed(delta)
                .min(self.tabs[i].lines.saturating_sub(1));
            if self.tabs[i].view == pane.view {
                self.tabs[i].top = top;
            } else if let Some(p) = self
                .grid
                .groups
                .get_mut(&id)
                .and_then(|g| g.members.get_mut(&self.tabs[i].document))
            {
                p.top = top;
            }
        }
    }
    // The last focused view of each document is also used for commands,
    // saves, and agent edits. Flush its offsets before handing that role on.
    fn use_view(&mut self, i: usize, pane: Pane) {
        let old = self.tabs[i].snapshot();
        if old.view != pane.view {
            for group in self.grid.groups.values_mut() {
                if let Some(p) = group.members.get_mut(&self.tabs[i].document)
                    && p.view == old.view
                {
                    *p = old;
                }
            }
        }
        if let Ok(state) = self.run("view.state", json!({"view":pane.view})) {
            let t = &mut self.tabs[i];
            t.view = pane.view;
            t.update(&state);
            t.top = pane.top.min(t.lines.saturating_sub(1));
            t.left = pane.left;
        }
    }
    pub(super) fn grid_select(&mut self, i: usize) {
        let doc = self.tabs[i].document;
        let mut id = self.focused();
        if !self
            .grid
            .groups
            .get(&id)
            .is_some_and(|g| g.members.contains_key(&doc))
        {
            if let Some((&other, _)) = self
                .grid
                .groups
                .iter()
                .find(|(_, g)| g.members.contains_key(&doc))
            {
                id = other;
            } else {
                self.grid
                    .groups
                    .entry(id)
                    .or_default()
                    .insert(doc, self.tabs[i].snapshot());
            }
        }
        self.grid.focus = id;
        if self.grid.layout.zoomed().is_some_and(|z| z != id) {
            self.grid.layout.toggle_zoom(id);
        }
        self.grid.groups.get_mut(&id).unwrap().showing = doc;
        self.current = i;
        let pane = self.slot(id, i).unwrap();
        self.use_view(i, pane);
    }
    pub fn focus_group(&mut self, id: usize) -> Answer {
        let (i, _) = self.visible(id).ok_or("This pane has closed.")?;
        self.grid.focus = id;
        self.activate(i);
        Ok(())
    }
    fn to(&self, d: Direction) -> Answer<usize> {
        self.grid
            .layout
            .neighbor(self.focused(), d)
            .ok_or_else(|| "No pane in that direction.".into())
    }
    pub fn neighbor(&mut self, d: Direction) -> Answer {
        self.focus_group(self.to(d)?)
    }
    fn duplicate_view(&mut self, src: Pane) -> Answer<Pane> {
        let state = self.run("view.open", json!({"view":src.view}))?;
        Ok(Pane {
            view: state["view"].as_u64().ok_or("Missing view")?,
            ..src
        })
    }
    fn add_group(&mut self, i: usize, d: Direction, move_tab: bool) -> Answer {
        let focus = self.focused();
        let mut layout = self.grid.layout.clone();
        let id = layout
            .split(focus, d)
            .ok_or("At most 32 panes can be open.")?;
        let doc = self.tabs[i].document;
        let pane = if move_tab && let Some(p) = self.slot(focus, i) {
            self.grid.groups.get_mut(&focus).unwrap().take(doc);
            p
        } else {
            self.duplicate_view(self.tabs[i].snapshot())?
        };
        self.active().preview = false;
        self.tabs[i].preview = false;
        self.grid.groups.insert(
            id,
            Group {
                order: vec![doc],
                members: BTreeMap::from([(doc, pane)]),
                showing: doc,
            },
        );
        self.grid.layout = layout;
        self.focus_group(if move_tab { focus } else { id })
    }
    pub fn divide(&mut self, d: Direction) -> Answer {
        self.add_group(self.current, d, false)
    }
    pub fn pair(&mut self, index: usize, stacked: bool) -> Answer {
        if index == self.current || index >= self.tabs.len() {
            return Err("Choose another open tab.".into());
        }
        self.add_group(
            index,
            if stacked {
                Direction::Down
            } else {
                Direction::Right
            },
            true,
        )
    }
    pub fn repeated(&self) -> bool {
        self.grid
            .groups
            .values()
            .filter(|g| g.members.contains_key(&self.tab().document))
            .count()
            > 1
    }
    fn prune(&mut self, id: usize) {
        if self
            .grid
            .groups
            .get(&id)
            .is_none_or(|g| g.members.is_empty())
            && let Some(heir) = self.grid.layout.close(id)
        {
            self.grid.groups.remove(&id);
            if self.focused() == id {
                self.grid.focus = heir;
            }
        }
    }
    pub(super) fn close_tab(&mut self) -> Answer {
        let id = self.focused();
        let doc = self.tab().document;
        if self.repeated() {
            let (i, other) = self
                .grid
                .groups
                .iter()
                .find_map(|(&p, g)| {
                    if p == id {
                        return None;
                    }
                    Some((self.current, *g.members.get(&doc)?))
                })
                .ok_or("Missing view")?;
            self.run("view.close", json!({"view":self.tab().view}))?;
            self.use_view(i, other);
        } else {
            self.run("doc.close", json!({"view":self.tab().view}))?;
            self.tabs.remove(self.current);
        }
        self.grid.groups.get_mut(&id).unwrap().take(doc);
        if self.tabs.is_empty() {
            self.grid = Grid::default();
            return self.blank();
        }
        self.prune(id);
        self.focus_group(self.focused())
    }
    fn move_view(&mut self, from: usize, to: usize, i: usize) -> Answer {
        let doc = self.tabs[i].document;
        let p = self.slot(from, i).ok_or("No tab here.")?;
        // Keep the destination's caret if it already shows the document.
        if let Some(existing) = self.slot(to, i) {
            self.run("view.close", json!({"view":p.view}))?;
            if self.tabs[i].view == p.view {
                self.use_view(i, existing);
            }
        } else {
            self.grid.groups.get_mut(&to).unwrap().insert(doc, p);
        }
        self.grid.groups.get_mut(&from).unwrap().take(doc);
        self.prune(from);
        Ok(())
    }
    pub fn move_to_group(&mut self, to: usize) -> Answer {
        if !self.grid.layout.contains(to) {
            return Err("This pane has closed.".into());
        }
        let from = self.focused();
        if from != to {
            self.move_view(from, to, self.current)?;
            self.grid.focus = to;
            self.activate(self.current);
        }
        Ok(())
    }
    pub fn transfer(&mut self, d: Direction) -> Answer {
        self.move_to_group(self.to(d)?)
    }
    pub fn join_group(&mut self) -> Answer {
        let from = self.focused();
        let mut layout = self.grid.layout.clone();
        let to = layout.close(from).ok_or("Only one pane is open.")?;
        for i in self.tabs_in(from) {
            self.move_view(from, to, i)?;
        }
        self.focus_group(to)
    }
    pub fn merge_panes(&mut self) -> Answer {
        let keep = self.focused();
        for id in self.pane_ids() {
            if keep != id {
                for i in self.tabs_in(id) {
                    self.move_view(id, keep, i)?;
                }
            }
        }
        self.focus_group(keep)
    }
    fn parent(&self) -> (Vec<usize>, &Node) {
        let mut path = vec![];
        let mut node = self.grid.layout.root();
        while let Node::Split { first, second, .. } = node {
            let right = second.panes().contains(&self.focused());
            let next = if right { second } else { first };
            if matches!(**next, Node::Pane(_)) {
                break;
            }
            path.push(usize::from(right));
            node = next;
        }
        (path, node)
    }
    pub fn adjust(&mut self, by: i32) {
        if by == 0 {
            self.grid.layout.equalize();
        } else if let (path, Node::Split { ratio, .. }) = self.parent() {
            self.grid
                .layout
                .set_ratio(&path, (*ratio + f64::from(by) / 100.).clamp(0.2, 0.8));
        }
        if let Some(id) = self.grid.layout.zoomed() {
            self.grid.layout.toggle_zoom(id);
        }
    }
    pub fn zoom_pane(&mut self) -> Answer {
        if self.pane_ids().len() < 2 {
            return Err("Split the editor first.".into());
        }
        self.grid.layout.toggle_zoom(self.focused());
        Ok(())
    }
    pub(crate) fn describe_grid(&mut self, w: &mut Window, included: &[usize]) {
        w.layout = self.grid.layout.root().clone();
        w.focus = self.focused();
        let positions: BTreeMap<_, _> = included
            .iter()
            .enumerate()
            .map(|(slot, i)| (*i, slot))
            .collect();
        for pane in self.pane_ids() {
            let mut group = PaneState {
                pane,
                ..Default::default()
            };
            for i in self.tabs_in(pane) {
                let Some(&tab) = positions.get(&i) else {
                    continue;
                };
                let Some(p) = self.slot(pane, i) else {
                    continue;
                };
                if group.tabs.is_empty() || self.grid.groups[&pane].showing == self.tabs[i].document
                {
                    group.showing = tab;
                }
                group.tabs.push(tab);
                let mut place = Place {
                    tab,
                    scroll: p.top as f64,
                    ..Default::default()
                };
                if let Ok(v) = self.run("view.state", json!({"view":p.view})) {
                    place.caret = Caret {
                        line: super::num(&v["caret"]["line"]),
                        column: super::num(&v["caret"]["column"]),
                    };
                    place.folds = super::items(&v["hidden"])
                        .iter()
                        .filter_map(|pair| pair[0].as_u64()?.checked_sub(1))
                        .collect();
                }
                group.places.push(place);
            }
            w.panes.push(group);
        }
    }
    pub(crate) fn restore_grid(&mut self, w: &Window, opened: &BTreeMap<usize, u64>) -> Answer {
        if opened.is_empty() {
            return Ok(());
        }
        self.merge_panes()?;
        let mut grid = Grid {
            layout: w.pane_layout(),
            focus: w.focus,
            ..Default::default()
        };
        let mut seen = std::collections::BTreeSet::new();
        for id in grid.layout.panes() {
            let group = grid.groups.entry(id).or_default();
            let Some(state) = w.panes.iter().find(|p| p.pane == id) else {
                continue;
            };
            for &index in state.tabs.iter().take(128) {
                let Some(&doc) = opened.get(&index) else {
                    continue;
                };
                if group.members.contains_key(&doc) {
                    continue;
                }
                let Some(i) = self.tabs.iter().position(|t| t.document == doc) else {
                    continue;
                };
                let mut pane = self.tabs[i].snapshot();
                let first = seen.insert(doc);
                if !first {
                    pane = self.duplicate_view(pane)?;
                }
                if let Some(place) = w.place(id, index) {
                    self.run("cursor.set",json!({"view":pane.view,"line":place.caret.line.min(self.tabs[i].lines.saturating_sub(1)),"column":place.caret.column}))?;
                    // A newly opened view inherits folds from its source.
                    // Rebuild only this pane's saved folds, skipping stale rows.
                    self.run("fold.none", json!({"view":pane.view}))?;
                    for &line in place.folds.iter().take(2048) {
                        if line < self.tabs[i].lines {
                            let _ = self.run("fold.toggle", json!({"view":pane.view,"line":line}));
                        }
                    }
                    pane.top = (place.scroll as u64).min(self.tabs[i].lines.saturating_sub(1));
                }
                if first {
                    self.use_view(i, pane);
                }
                if group.members.is_empty() || index == state.showing {
                    group.showing = doc;
                }
                group.insert(doc, pane);
            }
        }
        let first = grid.layout.panes()[0];
        if !grid.layout.contains(grid.focus) {
            grid.focus = first;
        }
        let fallback = grid.groups.get_mut(&first).unwrap();
        for t in &self.tabs {
            if !seen.contains(&t.document) {
                if fallback.members.is_empty() {
                    fallback.showing = t.document;
                }
                fallback.insert(t.document, t.snapshot());
            }
        }
        self.grid = grid;
        for id in self.pane_ids() {
            self.prune(id);
        }
        self.focus_group(self.focused())
    }
}
#[derive(Clone, Copy)]
pub struct Frame {
    pub id: usize,
    pub x0: f32,
    pub x1: f32,
    pub y0: f32,
    pub y1: f32,
}
#[derive(Clone)]
pub struct Handle {
    path: Vec<usize>,
    across: bool,
    bounds: Frame,
    at: f32,
}
impl Frame {
    pub fn contains(&self, x: f32, y: f32) -> bool {
        x >= self.x0 && x < self.x1 && y >= self.y0 && y < self.y1
    }
    fn collect(
        mut self,
        node: &Node,
        path: &mut Vec<usize>,
        frames: &mut Vec<Self>,
        bars: &mut Vec<Handle>,
    ) {
        match node {
            Node::Pane(id) => {
                self.id = *id;
                frames.push(self);
            }
            Node::Split {
                first,
                second,
                axis,
                ratio,
            } => {
                let across = *axis == Axis::Horizontal;
                let (a, b) = if across {
                    (self.x0, self.x1)
                } else {
                    (self.y0, self.y1)
                };
                let at = a + ((b - a) * *ratio as f32).round();
                bars.push(Handle {
                    path: path.clone(),
                    across,
                    bounds: self,
                    at,
                });
                let mut other = self;
                if across {
                    self.x1 = at;
                    other.x0 = at;
                } else {
                    self.y1 = at;
                    other.y0 = at;
                }
                path.push(0);
                self.collect(first, path, frames, bars);
                path.pop();
                path.push(1);
                other.collect(second, path, frames, bars);
                path.pop();
            }
        }
    }
}
impl Handle {
    pub fn hit(&self, x: f32, y: f32) -> bool {
        self.bounds.contains(x, y) && ((if self.across { x } else { y }) - self.at).abs() <= 3.
    }
}
impl Editor {
    pub fn pane_rects(&self, x0: f32, x1: f32, y1: f32) -> (Vec<Frame>, Vec<Handle>) {
        let root = Frame {
            id: self.focused(),
            x0,
            x1,
            y0: 0.,
            y1,
        };
        if self.grid.layout.zoomed().is_some() || self.tab().preview || self.work.graph.is_some() {
            return (vec![root], vec![]);
        }
        let (mut frames, mut bars) = (vec![], vec![]);
        root.collect(self.grid.layout.root(), &mut vec![], &mut frames, &mut bars);
        (frames, bars)
    }
    pub fn drag_split(&mut self, handle: &Handle, x: f32, y: f32) {
        let b = handle.bounds;
        let (p, start, end) = if handle.across {
            (x, b.x0, b.x1)
        } else {
            (y, b.y0, b.y1)
        };
        let size = (end - start).max(1.);
        let min = (PaneLayout::MINIMUM_PANE_SIZE as f32 / size).min(0.5);
        self.grid.layout.set_ratio(
            &handle.path,
            f64::from(((p - start) / size).clamp(min, 1. - min)),
        );
    }
}

impl Editor {
    pub fn shift_tab(&mut self, back: bool) -> Answer {
        let order = self.group_tabs();
        let at = order
            .iter()
            .position(|i| *i == self.current)
            .ok_or("This tab was closed.")?;
        let target = if back {
            at.saturating_sub(1)
        } else {
            (at + 1).min(order.len() - 1)
        };
        self.reorder(order[target])
    }
    pub fn close_document(&mut self) -> Answer {
        let doc = self.tab().document;
        while let Some(index) = self.tabs.iter().position(|t| t.document == doc) {
            self.activate(index);
            self.close()?;
        }
        Ok(())
    }
    // Save All and exit may select every dirty tab, including hidden tabs
    // in unrelated panes. Restore the selections even if a dialog is cancelled.
    pub fn with_selections<T>(&mut self, action: impl FnOnce(&mut Self) -> Answer<T>) -> Answer<T> {
        let focus = self.focused();
        let before: Vec<_> = self
            .grid
            .groups
            .iter()
            .map(|(&id, g)| (id, g.showing))
            .collect();
        let result = action(self);
        for (id, doc) in before {
            if let Some(group) = self.grid.groups.get_mut(&id)
                && group.members.contains_key(&doc)
            {
                group.showing = doc;
            }
        }
        self.focus_group(focus)?;
        result
    }
}
