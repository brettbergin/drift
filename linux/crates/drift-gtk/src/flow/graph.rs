//! Show Flow Graph: what was found, drawn in a window beside the editor's.
//! A box for each function a path goes through, the ones that hold a
//! source along the top and what they reach under them; a line is a call,
//! a dashed line what is handed back, a dotted line a function written
//! inside another. The path the list is on is picked out and the rest
//! dimmed, and the step the list is at is in the caret's color. A click on
//! a box goes to its function, on a line to the hop that makes it; the
//! arrows step along the path, and Escape gives the editor's window back
//! the keyboard. Where everything is drawn is `drift_shell::flow_graph`.

use std::cell::RefCell;

use adw::prelude::*;
use adw::subclass::prelude::*;
use gtk::{gdk, glib, graphene, gsk, pango};

use drift_shell::flow::{HopKind, Path, StepKind};
use drift_shell::flow_graph::{FlowGraph, Layout, Spot};
use drift_shell::theme::{Accent, Rgb, ThemeColors};

/// Go to a function: its file, line, and column.
type GoTo = Box<dyn Fn(&str, u64, u64)>;

/// What the graph tells flow.
pub struct Handlers {
    /// A box was chosen: its function's file, line, and column.
    pub node: GoTo,
    /// A line was chosen: hop `hop` of path `path`.
    pub hop: Box<dyn Fn(usize, usize)>,
    /// An arrow: step along the path.
    pub walk: Box<dyn Fn(i64)>,
    /// The window went.
    pub closed: Box<dyn Fn()>,
}

/// The graph's window.
pub struct GraphWindow {
    pub window: adw::Window,
    canvas: Canvas,
}

fn zoom() -> f64 {
    use crate::editor::metrics;
    drift_shell::chrome::scale(metrics::look().font_size, metrics::settled_size())
}

impl GraphWindow {
    pub fn new(parent: &adw::ApplicationWindow, handlers: Handlers) -> Self {
        let canvas: Canvas = glib::Object::new();
        canvas.set_focusable(true);
        let scroller = gtk::ScrolledWindow::new();
        scroller.set_child(Some(&canvas));
        scroller.set_vexpand(true);
        let header = adw::HeaderBar::new();
        let legend = gtk::Label::new(Some(
            "a line is a call, dashed hands back, dotted is written inside; by calls, not values",
        ));
        legend.add_css_class("dim-label");
        legend.add_css_class("caption");
        let body = adw::ToolbarView::new();
        body.add_top_bar(&header);
        body.set_content(Some(&scroller));
        body.add_bottom_bar(&legend);
        let window = adw::Window::new();
        window.set_title(Some("Flow Graph"));
        window.set_transient_for(Some(parent));
        window.set_default_size(820, 620);
        window.set_content(Some(&body));
        window.add_css_class("drift-window");

        let Handlers {
            node,
            hop,
            walk,
            closed,
        } = handlers;
        let click = gtk::GestureClick::new();
        let at = canvas.clone();
        click.connect_pressed(move |_, _, x, y| {
            let scale = zoom();
            let (x, y) = (x / scale, y / scale);
            at.grab_focus();
            let imp = at.imp();
            let graph = imp.graph.borrow();
            if let Some(index) = Layout::node_at(&graph, x, y) {
                let found = &graph.nodes[index];
                let place = found.at.unwrap_or_default();
                node(&found.file, place.line, place.column);
            } else if let Some(edge) = Layout::edge_at(&graph, x, y, |e| imp.edge_lit(&graph, e)) {
                let picked = imp.picked.get().map(|(path, _)| path);
                if let Some((path, number)) = graph.hop(edge, picked) {
                    drop(graph);
                    hop(path, number);
                }
            }
        });
        canvas.add_controller(click);
        let keys = gtk::EventControllerKey::new();
        let parent = parent.clone();
        keys.connect_key_pressed(move |_, key, _, _| {
            match key {
                gdk::Key::Down | gdk::Key::Right => walk(1),
                gdk::Key::Up | gdk::Key::Left => walk(-1),
                gdk::Key::Escape => parent.present(),
                _ => return glib::Propagation::Proceed,
            }
            glib::Propagation::Stop
        });
        canvas.add_controller(keys);
        window.connect_close_request(move |_| {
            closed();
            glib::Propagation::Proceed
        });
        Self { window, canvas }
    }

    /// Draws `paths`.
    pub fn set_paths(&self, paths: &[Path]) {
        let graph = FlowGraph::new(paths);
        self.canvas.imp().graph.replace(graph);
        self.canvas.queue_resize();
        self.canvas.queue_draw();
    }

    /// Picks out path `path`, at step `step` if the list is on one.
    pub fn pick(&self, picked: Option<(usize, Option<usize>)>) {
        let imp = self.canvas.imp();
        if imp.picked.get() == picked {
            return;
        }
        imp.picked.set(picked);
        self.canvas.queue_draw();
        // The step that is come to, into sight.
        let spot = imp.spot();
        let canvas = self.canvas.clone();
        if let Some(spot) = spot {
            glib::idle_add_local_once(move || {
                let rect = Layout::spot(&canvas.imp().graph.borrow(), spot);
                let Some(scroller) = canvas
                    .ancestor(gtk::ScrolledWindow::static_type())
                    .and_downcast::<gtk::ScrolledWindow>()
                else {
                    return;
                };
                for (adjustment, start, size) in [
                    (scroller.hadjustment(), rect.x, rect.width),
                    (scroller.vadjustment(), rect.y, rect.height),
                ] {
                    let (start, size) = (start * zoom(), size * zoom());
                    let value = adjustment.value();
                    let page = adjustment.page_size();
                    if start - 24.0 < value {
                        adjustment.set_value(start - 24.0);
                    } else if start + size + 24.0 > value + page {
                        adjustment.set_value(start + size + 24.0 - page);
                    }
                }
            });
        }
    }
}

glib::wrapper! {
    /// The graph, drawn.
    pub struct Canvas(ObjectSubclass<imp::Canvas>)
        @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

/// How strongly a box or a line is drawn.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Emphasis {
    /// No path is picked out.
    Plain,
    /// Of the path picked out.
    Lit,
    /// The step that is come to.
    Current,
    /// Not of the path picked out.
    Dim,
}

mod imp {
    use super::*;
    use std::cell::Cell;

    #[derive(Default)]
    pub struct Canvas {
        pub graph: RefCell<FlowGraph>,
        pub picked: Cell<Option<(usize, Option<usize>)>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Canvas {
        const NAME: &'static str = "DriftFlowCanvas";
        type Type = super::Canvas;
        type ParentType = gtk::Widget;
    }

    impl ObjectImpl for Canvas {}

    impl WidgetImpl for Canvas {
        fn measure(&self, orientation: gtk::Orientation, _for_size: i32) -> (i32, i32, i32, i32) {
            let (w, h) = Layout::size(&self.graph.borrow());
            let length = if orientation == gtk::Orientation::Horizontal {
                w
            } else {
                h
            };
            let extent = (length * super::zoom()).ceil() as i32;
            (extent, extent, -1, -1)
        }

        fn snapshot(&self, snapshot: &gtk::Snapshot) {
            snapshot.save();
            self.draw(snapshot);
            snapshot.restore();
        }
    }

    impl Canvas {
        pub fn spot(&self) -> Option<Spot> {
            let (path, step) = self.picked.get()?;
            self.graph.borrow().trail(path)?.spot(step?)
        }

        fn node_emphasis(&self, graph: &FlowGraph, index: usize) -> Emphasis {
            let Some(trail) = self.picked.get().and_then(|(path, _)| graph.trail(path)) else {
                return Emphasis::Plain;
            };
            if self.spot() == Some(Spot::Node(index)) {
                Emphasis::Current
            } else if trail.nodes.contains(&index) {
                Emphasis::Lit
            } else {
                Emphasis::Dim
            }
        }

        fn edge_emphasis(&self, graph: &FlowGraph, index: usize) -> Emphasis {
            let Some(trail) = self.picked.get().and_then(|(path, _)| graph.trail(path)) else {
                return Emphasis::Plain;
            };
            if self.spot() == Some(Spot::Edge(index)) {
                Emphasis::Current
            } else if trail.edges.contains(&index) {
                Emphasis::Lit
            } else {
                Emphasis::Dim
            }
        }

        /// Whether line `index` is of the path picked out, for a click
        /// between two lines.
        pub fn edge_lit(&self, graph: &FlowGraph, index: usize) -> bool {
            self.edge_emphasis(graph, index) != Emphasis::Dim
        }

        fn draw(&self, snapshot: &gtk::Snapshot) {
            let obj = self.obj();
            let theme = crate::config::colors();
            let (width, height) = (f64::from(obj.width()), f64::from(obj.height()));
            snapshot.append_color(&rgba(theme.background, 1.0), &rect(0.0, 0.0, width, height));
            let graph = self.graph.borrow();
            if graph.nodes.is_empty() {
                let layout = obj.create_pango_layout(Some("No paths to draw"));
                snapshot.save();
                snapshot.translate(&graphene::Point::new(24.0, 24.0));
                snapshot.append_layout(&layout, &rgba(subtext(&theme), 1.0));
                snapshot.restore();
                return;
            }
            // Node labels, boxes and edges share graph coordinates with picking.
            let scale = super::zoom() as f32;
            snapshot.scale(scale, scale);
            // The lines first, so the boxes are over their ends; the path
            // picked out last, over the rest.
            for emphasis in [
                Emphasis::Dim,
                Emphasis::Plain,
                Emphasis::Lit,
                Emphasis::Current,
            ] {
                for index in 0..graph.edges.len() {
                    if self.edge_emphasis(&graph, index) == emphasis {
                        self.draw_edge(snapshot, &graph, index, emphasis, &theme);
                    }
                }
            }
            for index in 0..graph.nodes.len() {
                self.draw_node(snapshot, &graph, index, &theme);
            }
        }

        fn draw_edge(
            &self,
            snapshot: &gtk::Snapshot,
            graph: &FlowGraph,
            index: usize,
            emphasis: Emphasis,
            theme: &ThemeColors,
        ) {
            let Some(curve) = Layout::curve(graph, index) else {
                return;
            };
            let edge = graph.edges[index];
            let builder = gsk::PathBuilder::new();
            builder.move_to(curve.start.0 as f32, curve.start.1 as f32);
            builder.cubic_to(
                curve.first.0 as f32,
                curve.first.1 as f32,
                curve.second.0 as f32,
                curve.second.1 as f32,
                curve.end.0 as f32,
                curve.end.1 as f32,
            );
            let path = builder.to_path();
            let (width, color) = match emphasis {
                Emphasis::Plain => (
                    if edge.paths > 1 { 1.8 } else { 1.1 },
                    rgba(subtext(theme), 0.85),
                ),
                Emphasis::Dim => (
                    if edge.paths > 1 { 1.8 } else { 1.1 },
                    rgba(subtext(theme), 0.25),
                ),
                Emphasis::Lit => (2.0, rgba(theme.foreground, 0.92)),
                Emphasis::Current => (2.6, rgba(theme.cursor, 1.0)),
            };
            let stroke = gsk::Stroke::new(width);
            match edge.kind {
                HopKind::Calls => {}
                HopKind::Returns => stroke.set_dash(&[5.0, 3.0]),
                HopKind::Encloses => stroke.set_dash(&[1.5, 3.0]),
            }
            snapshot.append_stroke(&path, &stroke, &color);
            // Its head, where it arrives.
            let (x, y) = curve.end;
            let reach = if matches!(emphasis, Emphasis::Lit | Emphasis::Current) {
                1.5
            } else {
                0.0
            };
            let head = gsk::PathBuilder::new();
            head.move_to(x as f32, y as f32);
            if curve.down {
                head.line_to((x - 4.0 - reach) as f32, (y - 6.0 - reach) as f32);
                head.line_to((x + 4.0 + reach) as f32, (y - 6.0 - reach) as f32);
            } else {
                head.line_to((x + 6.0 + reach) as f32, (y - 4.0 - reach) as f32);
                head.line_to((x + 6.0 + reach) as f32, (y + 4.0 + reach) as f32);
            }
            head.close();
            snapshot.append_fill(&head.to_path(), gsk::FillRule::Winding, &color);
        }

        fn draw_node(
            &self,
            snapshot: &gtk::Snapshot,
            graph: &FlowGraph,
            index: usize,
            theme: &ThemeColors,
        ) {
            let node = &graph.nodes[index];
            let frame = Layout::node(graph, index);
            let emphasis = self.node_emphasis(graph, index);
            let strength = if emphasis == Emphasis::Dim { 0.3 } else { 1.0 };
            let bounds =
                gsk::RoundedRect::from_rect(rect(frame.x, frame.y, frame.width, frame.height), 7.0);
            let fill = theme.background.mixed(
                theme.foreground,
                if emphasis == Emphasis::Dim { 0.04 } else { 0.1 },
            );
            snapshot.push_rounded_clip(&bounds);
            snapshot.append_color(
                &rgba(fill, 1.0),
                &rect(frame.x, frame.y, frame.width, frame.height),
            );
            snapshot.pop();
            let (border, line) = match emphasis {
                Emphasis::Plain | Emphasis::Dim => (
                    rgba(
                        theme.foreground.mixed(theme.background, 0.8),
                        strength as f32,
                    ),
                    1.0,
                ),
                Emphasis::Lit => (rgba(theme.foreground, 0.7), 1.5),
                Emphasis::Current => (rgba(theme.cursor, 1.0), 2.5),
            };
            snapshot.append_border(&bounds, &[line; 4], &[border; 4]);
            // A bar down the side of a function that holds a source, and
            // down the other side of one that holds a sink.
            let bar = |x: f64, kind: StepKind| {
                let bar = gsk::RoundedRect::from_rect(
                    rect(x, frame.y + 7.0, 3.0, frame.height - 14.0),
                    1.5,
                );
                snapshot.push_rounded_clip(&bar);
                snapshot.append_color(
                    &rgba(crate::editor::step_color(theme, kind), strength as f32),
                    &rect(x, frame.y, 3.0, frame.height),
                );
                snapshot.pop();
            };
            if node.has_source {
                bar(frame.x + 4.0, StepKind::Source);
            }
            if node.has_sink {
                bar(frame.x + frame.width - 7.0, StepKind::Sink);
            }
            let obj = self.obj();
            let text = |words: &str, size: i32, color: gdk::RGBA, top: f64, start: bool| {
                let layout = obj.create_pango_layout(Some(words));
                let mut font = pango::FontDescription::from_string(
                    &crate::editor::metrics::look().font_family,
                );
                font.set_size(size * pango::SCALE);
                layout.set_font_description(Some(&font));
                layout.set_width(((frame.width - 24.0) * f64::from(pango::SCALE)) as i32);
                layout.set_ellipsize(if start {
                    pango::EllipsizeMode::Start
                } else {
                    pango::EllipsizeMode::End
                });
                snapshot.save();
                snapshot.translate(&graphene::Point::new(
                    (frame.x + 12.0) as f32,
                    (frame.y + top) as f32,
                ));
                snapshot.append_layout(&layout, &color);
                snapshot.restore();
            };
            text(
                &node.title(),
                10,
                rgba(theme.foreground, 0.92 * strength as f32),
                6.0,
                false,
            );
            text(
                &node.place(),
                8,
                rgba(subtext(theme), strength as f32),
                25.0,
                true,
            );
        }
    }
}

fn subtext(theme: &ThemeColors) -> Rgb {
    theme.color(Accent::Subtext.source())
}

fn rgba(color: Rgb, alpha: f32) -> gdk::RGBA {
    gdk::RGBA::new(
        f32::from(color.r) / 255.0,
        f32::from(color.g) / 255.0,
        f32::from(color.b) / 255.0,
        alpha,
    )
}

fn rect(x: f64, y: f64, width: f64, height: f64) -> graphene::Rect {
    graphene::Rect::new(x as f32, y as f32, width as f32, height as f32)
}
