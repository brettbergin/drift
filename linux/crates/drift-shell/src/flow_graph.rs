//! What flow found, as a graph to draw: a node for each function a path
//! goes through, and a line for each hop between two of them; and where
//! each is drawn. A port of the Mac's `FlowGraph` and the geometry of its
//! `FlowCanvasView`.
//!
//! Paths that go through the same function share its node. A node is as
//! far down (its `layer`) as the shortest way to it from a function that
//! holds a source, so sources are at the top and what they reach is under
//! them.

#![allow(
    missing_docs,
    reason = "the fields are the engine's answers, described in docs/flow.md and docs/commands.md"
)]

use crate::flow::{HopKind, Path, Place, named};

/// A function, or the top of a file.
#[derive(Clone, Debug, PartialEq)]
pub struct Node {
    pub file: String,
    /// Empty for a function with no name, `None` for the top of the file.
    pub function: Option<String>,
    /// Where the function is. `None` for the top of a file.
    pub at: Option<Place>,
    pub layer: usize,
    pub has_source: bool,
    pub has_sink: bool,
}

impl Node {
    /// What to call it.
    pub fn title(&self) -> String {
        match &self.function {
            None => format!("the top of {}", self.file),
            Some(function) => named(Some(function)),
        }
    }

    /// Where it is, as a person writes it.
    pub fn place(&self) -> String {
        match self.at {
            Some(at) => format!("{}:{}", self.file, at.line + 1),
            None => self.file.clone(),
        }
    }

    fn is_the(&self, function: Option<&str>, file: &str, at: Option<Place>) -> bool {
        self.file == file
            && self.function.as_deref() == function
            && self.at.map(|p| (p.line, p.column)) == at.map(|p| (p.line, p.column))
    }
}

/// A hop that one path or more makes between two nodes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Edge {
    pub from: usize,
    pub to: usize,
    pub kind: HopKind,
    /// How many paths make it.
    pub paths: usize,
}

/// Somewhere in the graph: a node, or a line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Spot {
    Node(usize),
    Edge(usize),
}

/// One path's way through the graph.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Trail {
    pub nodes: Vec<usize>,
    pub edges: Vec<usize>,
}

impl Trail {
    /// Where step `step` of the path is: its source in the first node, a
    /// hop on its line, its sink in the last node.
    pub fn spot(&self, step: usize) -> Option<Spot> {
        if step == 0 {
            self.nodes.first().copied().map(Spot::Node)
        } else if step <= self.edges.len() {
            Some(Spot::Edge(self.edges[step - 1]))
        } else if step == self.edges.len() + 1 {
            self.nodes.last().copied().map(Spot::Node)
        } else {
            None
        }
    }
}

/// The graph of a look's paths.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FlowGraph {
    pub nodes: Vec<Node>,
    pub edges: Vec<Edge>,
    trails: Vec<Trail>,
    /// The hops that make each line: `(path, hop)`.
    made: Vec<Vec<(usize, usize)>>,
    layers: Vec<Vec<usize>>,
}

impl FlowGraph {
    /// The graph of `paths`.
    pub fn new(paths: &[Path]) -> Self {
        let mut graph = Self::default();
        for (number, path) in paths.iter().enumerate() {
            let mut here = graph.node(
                path.source.function.as_deref(),
                &path.source.file,
                path.source.function_at,
            );
            graph.nodes[here].has_source = true;
            let mut trail = Trail {
                nodes: vec![here],
                edges: Vec::new(),
            };
            for (hop_number, hop) in path.hops.iter().enumerate() {
                let next = graph.node(hop.to.as_deref(), &hop.to_file, Some(hop.to_at));
                let line = match graph
                    .edges
                    .iter()
                    .position(|e| e.from == here && e.to == next && e.kind == hop.kind)
                {
                    Some(known) => {
                        graph.edges[known].paths += 1;
                        known
                    }
                    None => {
                        graph.edges.push(Edge {
                            from: here,
                            to: next,
                            kind: hop.kind,
                            paths: 1,
                        });
                        graph.made.push(Vec::new());
                        graph.edges.len() - 1
                    }
                };
                graph.made[line].push((number, hop_number));
                trail.nodes.push(next);
                trail.edges.push(line);
                here = next;
            }
            graph.nodes[here].has_sink = true;
            graph.trails.push(trail);
        }
        // Each node as far down as the shortest way to it from a source.
        let mut layer: Vec<Option<usize>> = graph
            .nodes
            .iter()
            .map(|n| n.has_source.then_some(0))
            .collect();
        let mut reached: Vec<usize> = (0..graph.nodes.len())
            .filter(|&i| graph.nodes[i].has_source)
            .collect();
        let mut depth = 0;
        while !reached.is_empty() {
            depth += 1;
            let mut next = Vec::new();
            for edge in &graph.edges {
                if reached.contains(&edge.from) && layer[edge.to].is_none() {
                    layer[edge.to] = Some(depth);
                    next.push(edge.to);
                }
            }
            reached = next;
        }
        for (node, layer) in graph.nodes.iter_mut().zip(layer) {
            node.layer = layer.unwrap_or(0);
        }
        graph.layers = graph.order_layers();
        graph
    }

    fn node(&mut self, function: Option<&str>, file: &str, at: Option<Place>) -> usize {
        let at = function.and(at);
        if let Some(known) = self.nodes.iter().position(|n| n.is_the(function, file, at)) {
            return known;
        }
        self.nodes.push(Node {
            file: file.to_owned(),
            function: function.map(str::to_owned),
            at,
            layer: 0,
            has_source: false,
            has_sink: false,
        });
        self.nodes.len() - 1
    }

    /// The nodes of each layer, the top first; a node goes under the middle
    /// of what has a line to it from the layer above, so lines cross as
    /// little as may be.
    fn order_layers(&self) -> Vec<Vec<usize>> {
        let Some(deepest) = self.nodes.iter().map(|n| n.layer).max() else {
            return Vec::new();
        };
        let mut layers: Vec<Vec<usize>> = Vec::new();
        for layer in 0..=deepest {
            let members: Vec<usize> = (0..self.nodes.len())
                .filter(|&i| self.nodes[i].layer == layer)
                .collect();
            let Some(above) = layers.last() else {
                layers.push(members);
                continue;
            };
            let under = |node: usize| {
                let places: Vec<usize> = self
                    .edges
                    .iter()
                    .filter(|e| e.to == node)
                    .filter_map(|e| above.iter().position(|&a| a == e.from))
                    .collect();
                if places.is_empty() {
                    f64::INFINITY
                } else {
                    places.iter().sum::<usize>() as f64 / places.len() as f64
                }
            };
            let mut ordered: Vec<(usize, f64, usize)> = members
                .iter()
                .enumerate()
                .map(|(found, &node)| (node, under(node), found))
                .collect();
            ordered.sort_by(|a, b| a.1.total_cmp(&b.1).then(a.2.cmp(&b.2)));
            layers.push(ordered.into_iter().map(|(node, _, _)| node).collect());
        }
        layers
    }

    /// The nodes of each layer, the top layer first.
    pub fn layers(&self) -> &[Vec<usize>] {
        &self.layers
    }

    /// The way through the graph of path number `path`.
    pub fn trail(&self, path: usize) -> Option<&Trail> {
        self.trails.get(path)
    }

    /// The hop to show for line `edge`: of path `preferring` if that path
    /// makes it, else the first path's that does. `(path, hop)`.
    pub fn hop(&self, edge: usize, preferring: Option<usize>) -> Option<(usize, usize)> {
        let hops = self.made.get(edge)?;
        hops.iter()
            .find(|(path, _)| Some(*path) == preferring)
            .or_else(|| hops.first())
            .copied()
    }
}

/// A rectangle, in points.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl Rect {
    pub fn contains(&self, x: f64, y: f64) -> bool {
        x >= self.x && x <= self.x + self.width && y >= self.y && y <= self.y + self.height
    }
}

/// The line of a hop as it is drawn: a cubic curve.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Curve {
    pub start: (f64, f64),
    pub first: (f64, f64),
    pub second: (f64, f64),
    pub end: (f64, f64),
    /// Whether it goes down from under one box to over another, and not
    /// round by the side.
    pub down: bool,
}

impl Curve {
    /// The point `along` it, 0 at its start and 1 at its end.
    pub fn point(&self, along: f64) -> (f64, f64) {
        let left = 1.0 - along;
        let (a, b, c, d) = (
            left * left * left,
            3.0 * left * left * along,
            3.0 * left * along * along,
            along * along * along,
        );
        (
            a * self.start.0 + b * self.first.0 + c * self.second.0 + d * self.end.0,
            a * self.start.1 + b * self.first.1 + c * self.second.1 + d * self.end.1,
        )
    }

    /// How far `(x, y)` is from the nearest of it.
    pub fn distance(&self, x: f64, y: f64) -> f64 {
        (0..=32)
            .map(|step| {
                let (px, py) = self.point(f64::from(step) / 32.0);
                (px - x).hypot(py - y)
            })
            .fold(f64::INFINITY, f64::min)
    }
}

/// Where a graph's boxes and lines are drawn.
pub struct Layout;

impl Layout {
    pub const BOX_WIDTH: f64 = 184.0;
    pub const BOX_HEIGHT: f64 = 44.0;
    pub const ACROSS: f64 = 24.0;
    pub const DOWN: f64 = 48.0;
    pub const EDGE: f64 = 24.0;
    /// How near a line a click has to be to be on it.
    pub const REACH: f64 = 6.0;

    /// How large the whole graph is.
    pub fn size(graph: &FlowGraph) -> (f64, f64) {
        let layers = graph.layers();
        let widest = layers.iter().map(Vec::len).max().unwrap_or(0) as f64;
        let rows = layers.len() as f64;
        (
            2.0 * Self::EDGE
                + widest * Self::BOX_WIDTH
                + (widest - 1.0).max(0.0) * Self::ACROSS
                + 40.0,
            2.0 * Self::EDGE + rows * Self::BOX_HEIGHT + (rows - 1.0).max(0.0) * Self::DOWN,
        )
    }

    /// Where node `index` is drawn.
    pub fn node(graph: &FlowGraph, index: usize) -> Rect {
        let Some(node) = graph.nodes.get(index) else {
            return Rect::default();
        };
        let Some(place) = graph
            .layers()
            .get(node.layer)
            .and_then(|layer| layer.iter().position(|&n| n == index))
        else {
            return Rect::default();
        };
        Rect {
            x: Self::EDGE + place as f64 * (Self::BOX_WIDTH + Self::ACROSS),
            y: Self::EDGE + node.layer as f64 * (Self::BOX_HEIGHT + Self::DOWN),
            width: Self::BOX_WIDTH,
            height: Self::BOX_HEIGHT,
        }
    }

    /// The line for edge `index`: straight down from under one box to over
    /// the other where that is the way, round by the side where not.
    pub fn curve(graph: &FlowGraph, index: usize) -> Option<Curve> {
        let edge = graph.edges.get(index)?;
        let from = Self::node(graph, edge.from);
        let to = Self::node(graph, edge.to);
        if to.y > from.y + from.height {
            let start = (from.x + from.width / 2.0, from.y + from.height);
            let end = (to.x + to.width / 2.0, to.y);
            let bend = (end.1 - start.1) / 2.0;
            return Some(Curve {
                start,
                first: (start.0, start.1 + bend),
                second: (end.0, end.1 - bend),
                end,
                down: true,
            });
        }
        let start = (from.x + from.width, from.y + from.height / 2.0);
        let end = (to.x + to.width, to.y + to.height / 2.0 + 6.0);
        let out = start.0.max(end.0) + 26.0;
        Some(Curve {
            start,
            first: (out, start.1),
            second: (out, end.1),
            end,
            down: false,
        })
    }

    /// The node at `(x, y)`, if there is one.
    pub fn node_at(graph: &FlowGraph, x: f64, y: f64) -> Option<usize> {
        (0..graph.nodes.len()).find(|&i| Self::node(graph, i).contains(x, y))
    }

    /// The line nearest `(x, y)` within reach; of two as near, one `lit`
    /// says is picked out.
    pub fn edge_at(
        graph: &FlowGraph,
        x: f64,
        y: f64,
        lit: impl Fn(usize) -> bool,
    ) -> Option<usize> {
        (0..graph.edges.len())
            .filter_map(|i| {
                let far = Self::curve(graph, i)?.distance(x, y);
                (far <= Self::REACH).then_some((i, far, !lit(i)))
            })
            .min_by(|a, b| a.2.cmp(&b.2).then(a.1.total_cmp(&b.1)))
            .map(|(i, _, _)| i)
    }

    /// Where a spot is, to scroll it into sight.
    pub fn spot(graph: &FlowGraph, spot: Spot) -> Rect {
        match spot {
            Spot::Node(index) => Self::node(graph, index),
            Spot::Edge(index) => Self::curve(graph, index).map_or(Rect::default(), |c| Rect {
                x: c.start.0.min(c.end.0),
                y: c.start.1.min(c.end.1),
                width: (c.end.0 - c.start.0).abs(),
                height: (c.end.1 - c.start.1).abs(),
            }),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flow::tests::path;

    #[test]
    fn paths_through_one_function_share_its_box_and_lines() {
        let paths = vec![
            path("search", &[("run_query", "store/db.py")], "SQL"),
            path("search", &[("run_query", "store/db.py")], "Other"),
            path("login", &[("run_query", "store/db.py")], "SQL"),
        ];
        let graph = FlowGraph::new(&paths);
        assert_eq!(graph.nodes.len(), 3);
        assert_eq!(graph.edges.len(), 2);
        assert_eq!(graph.edges[0].paths, 2);
        assert_eq!(graph.layers(), &[vec![0, 2], vec![1]]);
        assert!(graph.nodes[1].has_sink && !graph.nodes[1].has_source);
        assert_eq!(graph.hop(0, Some(1)), Some((1, 0)));
        assert_eq!(graph.hop(0, Some(7)), Some((0, 0)));
        let trail = graph.trail(2).unwrap();
        assert_eq!(trail.spot(0), Some(Spot::Node(2)));
        assert_eq!(trail.spot(1), Some(Spot::Edge(1)));
        assert_eq!(trail.spot(2), Some(Spot::Node(1)));
        assert_eq!(trail.spot(3), None);
    }

    #[test]
    fn a_box_is_drawn_in_its_layer_and_a_click_finds_it() {
        let graph = FlowGraph::new(&[path("a", &[("b", "x.py"), ("c", "y.py")], "SQL")]);
        let b = Layout::node(&graph, 1);
        assert_eq!(b.y, Layout::EDGE + Layout::BOX_HEIGHT + Layout::DOWN);
        assert_eq!(Layout::node_at(&graph, b.x + 5.0, b.y + 5.0), Some(1));
        let curve = Layout::curve(&graph, 0).unwrap();
        assert!(curve.down);
        let (x, y) = curve.point(0.5);
        assert_eq!(Layout::edge_at(&graph, x + 2.0, y, |_| true), Some(0));
        assert_eq!(Layout::edge_at(&graph, x + 40.0, y, |_| true), None);
        let (width, height) = Layout::size(&graph);
        assert!(width > Layout::BOX_WIDTH && height > 3.0 * Layout::BOX_HEIGHT);
    }
}
