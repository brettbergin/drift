//! The breadcrumbs (the Mac's `BreadcrumbBarView` and
//! `EditorWindowController+Breadcrumbs`): the bar over the panes that says
//! where the caret of the pane with the keyboard is, the folders down to
//! its file from the window's folder, the file, and the things in it the
//! caret is inside. They follow the caret as it moves.
//!
//! Clicking a folder or the file lists what is beside it in its folder:
//! choosing a file opens it, choosing a folder lists what is in that.
//! Clicking a thing in the file lists the things beside it (inside what it
//! is inside), and choosing one goes to its name. Each goes through the
//! jump list.
//!
//! The outline they come from is asked for again when the document in
//! front changes, and, while it is being typed in, a moment after the
//! typing stops: the caret moves on the outline it has.

use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

use adw::prelude::*;
use adw::subclass::prelude::*;
use gtk::{gdk, glib, graphene, gsk, pango};
use serde_json::{Value, json};

use crate::editor::{EditorView, metrics};
use crate::lsp;
use crate::picker::{self, Item};
use crate::window::Window;
use drift_shell::breadcrumbs::{self, Crumb, Kind, Measures};
use drift_shell::outline::{self, Spot, Symbol};
use drift_shell::theme::{Accent, Rgb};
use drift_shell::tree;

/// How tall the bar is at the usual size, and its space at each end and
/// each side of the mark between two crumbs.
const HEIGHT: f64 = 22.0;
const INSET: f64 = 10.0;
const GAP: f64 = 6.0;
/// How long after the last change the outline is asked for again.
const PAUSE_MS: u64 = 200;

/// What the outline the crumbs come from is of.
#[derive(Clone, Copy, PartialEq, Eq)]
struct Source {
    doc: u64,
    revision: u64,
}

#[derive(Default)]
pub(crate) struct State {
    crumbs: Vec<Crumb>,
    /// Where each crumb was last drawn.
    frames: Vec<Option<(f64, f64)>>,
    hovered: Option<usize>,
    outline: Vec<Symbol>,
    source: Option<Source>,
    /// A parse was still owed when the outline was asked for.
    pending: bool,
    /// The file the crumbs are of, and its place from the window's folder.
    file: Option<PathBuf>,
    relative: Option<String>,
}

/// A window's bar. Cheap to clone.
#[derive(Clone)]
pub(crate) struct Bar {
    area: Area,
    state: Rc<RefCell<State>>,
    /// Asks for the outline again, while that is waiting.
    timer: Rc<Cell<Option<glib::SourceId>>>,
    /// Counts the outlines asked for, so the outline page knows a new one.
    asked: Rc<Cell<u64>>,
}

impl Bar {
    /// An empty bar, hidden until there is a file in front.
    pub(crate) fn new() -> Self {
        let area: Area = glib::Object::new();
        area.add_css_class("drift-crumbs");
        area.set_hexpand(true);
        area.set_visible(false);
        let bar = Self {
            area,
            state: Rc::default(),
            timer: Rc::default(),
            asked: Rc::default(),
        };
        bar.area.imp().state.replace(Some(Rc::clone(&bar.state)));
        let motion = gtk::EventControllerMotion::new();
        let this = bar.clone();
        motion.connect_motion(move |_, x, _| this.hover(Some(x)));
        let this = bar.clone();
        motion.connect_leave(move |_| this.hover(None));
        bar.area.add_controller(motion);
        bar.area.set_cursor_from_name(Some("default"));
        bar
    }

    /// What the window shows.
    pub(crate) fn widget(&self) -> &Area {
        &self.area
    }

    /// Has a click on a crumb choose it in `window`.
    pub(crate) fn connect(&self, window: &Window) {
        let click = gtk::GestureClick::new();
        let weak = window.downgrade();
        let this = self.clone();
        click.connect_released(move |_, _, x, _| {
            let Some(window) = weak.upgrade() else {
                return;
            };
            let index = {
                let state = this.state.borrow();
                breadcrumbs::crumb_at(&state.frames, x)
            };
            if let Some(index) = index {
                this.choose(&window, index);
            }
        });
        self.area.add_controller(click);
    }

    fn hover(&self, x: Option<f64>) {
        let mut state = self.state.borrow_mut();
        let hovered = x.and_then(|x| breadcrumbs::crumb_at(&state.frames, x));
        if hovered != state.hovered {
            state.hovered = hovered;
            drop(state);
            self.area.queue_draw();
        }
    }

    /// Redraws the bar: the theme or the font size changed.
    pub(crate) fn redraw(&self) {
        self.area.queue_resize();
        self.area.queue_draw();
    }

    /// Brings the crumbs up to date with the editor in front, `info` being
    /// what its document says of itself, and `root` the window's folder.
    /// There are none, and no bar, for a document that is no file.
    pub(crate) fn follow(
        &self,
        window: &Window,
        editor: &EditorView,
        info: &Value,
        root: Option<&Path>,
    ) {
        let source = Source {
            doc: editor.doc(),
            revision: info.get("revision").and_then(Value::as_u64).unwrap_or(0),
        };
        let (had, pending) = {
            let state = self.state.borrow();
            (state.source, state.pending)
        };
        match had {
            Some(had) if had.doc == source.doc => {
                // The same document, typed in or still being parsed: asked
                // again when that settles.
                if had != source || pending {
                    self.ask_soon(window);
                }
            }
            _ => self.ask(editor, source),
        }
        let Some(path) = info.get("path").and_then(Value::as_str).map(PathBuf::from) else {
            self.area.set_visible(false);
            self.state.borrow_mut().crumbs.clear();
            return;
        };
        let relative = root
            .and_then(|root| path.strip_prefix(root).ok())
            .map(|rest| rest.to_string_lossy().into_owned());
        let name = path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
        let (line, column) = editor.caret();
        let caret = Spot {
            line,
            column: u64::from(column),
        };
        let mut state = self.state.borrow_mut();
        let crumbs = breadcrumbs::crumbs(&name, relative.as_deref(), &state.outline, caret);
        let changed = crumbs != state.crumbs;
        state.crumbs = crumbs;
        state.file = Some(path);
        state.relative = relative;
        drop(state);
        self.area.set_visible(true);
        if changed {
            self.area.queue_draw();
        }
    }

    /// Asks for the outline of `editor`'s document now.
    fn ask(&self, editor: &EditorView, source: Source) {
        if let Some(timer) = self.timer.take() {
            timer.remove();
        }
        let answer = editor
            .engine()
            .run(
                "syntax.outline",
                json!({ "doc": editor.doc(), "view": editor.view() }),
            )
            .unwrap_or(Value::Null);
        let (symbols, pending) = outline::read(&answer);
        let mut state = self.state.borrow_mut();
        state.outline = symbols;
        state.pending = pending;
        state.source = Some(source);
        self.asked.set(self.asked.get() + 1);
    }

    /// The outline the crumbs come from, with its count: the outline page
    /// shows the same.
    pub(crate) fn outline(&self) -> (u64, Vec<Symbol>) {
        (self.asked.get(), self.state.borrow().outline.clone())
    }

    /// Asks for the outline again a moment from now, unless that is
    /// already waiting; the crumbs then follow.
    fn ask_soon(&self, window: &Window) {
        let taken = self.timer.take();
        let waiting = taken.is_some();
        self.timer.set(taken);
        if waiting {
            return;
        }
        let weak = window.downgrade();
        let this = self.clone();
        let id = glib::timeout_add_local_once(Duration::from_millis(PAUSE_MS), move || {
            this.timer.set(None);
            let Some(window) = weak.upgrade() else {
                return;
            };
            let Some(editor) = window.editor() else {
                return;
            };
            let Ok(info) = window
                .engine()
                .run("doc.info", json!({ "doc": editor.doc() }))
            else {
                return;
            };
            let source = Source {
                doc: editor.doc(),
                revision: info.get("revision").and_then(Value::as_u64).unwrap_or(0),
            };
            this.ask(&editor, source);
            window.follow_caret(&editor, &info);
        });
        self.timer.set(Some(id));
    }

    /// What clicking crumb number `index` does.
    fn choose(&self, window: &Window, index: usize) {
        let (crumb, outline) = {
            let state = self.state.borrow();
            let Some(crumb) = state.crumbs.get(index).cloned() else {
                return;
            };
            (crumb, state.outline.clone())
        };
        match crumb.kind {
            Kind::Symbol => {
                if let Some(symbol) = crumb.symbol {
                    list_symbols(window, &outline, symbol);
                }
            }
            Kind::Folder | Kind::File => match &crumb.path {
                Some(path) => list_folder(
                    window,
                    breadcrumbs::folder_of(path).to_owned(),
                    Some(&crumb.title),
                ),
                // A file outside the folder: the files beside it.
                None => {
                    let file = self.state.borrow().file.clone();
                    if let Some(file) = file {
                        list_beside_outside(window, &file);
                    }
                }
            },
        }
    }
}

/// How tall the bar is at the look's size.
fn bar_height() -> i32 {
    (HEIGHT * scale()).round() as i32
}

/// How much bigger than the usual the look's text is.
fn scale() -> f64 {
    drift_shell::chrome::scale(metrics::look().font_size, metrics::settled_size())
}

/// What the crumbs are written in.
fn font() -> pango::FontDescription {
    let look = metrics::look();
    let mut font = pango::FontDescription::new();
    font.set_family(&look.font_family);
    font.set_absolute_size(11.0 * scale() * f64::from(pango::SCALE));
    font
}

fn draw(area: &Area, snapshot: &gtk::Snapshot, state: &mut State) {
    let (width, height) = (f64::from(area.width()), f64::from(area.height()));
    let colors = crate::config::colors();
    let text = colors.foreground;
    let quiet = colors.color(Accent::Subtext.source());
    let font = font();
    let layout_of = |words: &str| {
        let layout = area.create_pango_layout(Some(words));
        layout.set_font_description(Some(&font));
        layout
    };
    let width_of = |words: &str| f64::from(layout_of(words).pixel_size().0);
    let scale = scale();
    let separator = width_of(breadcrumbs::SEPARATOR);
    let gap = GAP * scale;
    let measures = Measures {
        width,
        inset: INSET * scale,
        step: separator + 2.0 * gap,
        cut: width_of(breadcrumbs::CUT),
    };
    let widths: Vec<f64> = state
        .crumbs
        .iter()
        .map(|crumb| width_of(&crumb.title))
        .collect();
    state.frames = breadcrumbs::frames(&widths, measures);
    let put = |words: &str, x: f64, room: f64, color: Rgb, alpha: f32| {
        let layout = layout_of(words);
        layout.set_width((room * f64::from(pango::SCALE)) as i32);
        layout.set_ellipsize(pango::EllipsizeMode::End);
        let tall = f64::from(layout.pixel_size().1);
        snapshot.save();
        snapshot.translate(&graphene::Point::new(
            x as f32,
            ((height - tall) / 2.0) as f32,
        ));
        snapshot.append_layout(&layout, &rgba(color, alpha));
        snapshot.restore();
    };
    let mut drawn_before = false;
    if let Some(first) = state.frames.iter().position(Option::is_some)
        && first > 0
    {
        put(
            breadcrumbs::CUT,
            measures.inset,
            measures.cut + 1.0,
            quiet,
            0.6,
        );
        drawn_before = true;
    }
    for (index, frame) in state.frames.iter().enumerate() {
        let Some((x, room)) = *frame else {
            continue;
        };
        if drawn_before {
            put(
                breadcrumbs::SEPARATOR,
                x - gap - separator,
                separator + 1.0,
                quiet,
                0.6,
            );
        }
        drawn_before = true;
        if state.hovered == Some(index) {
            let pill = graphene::Rect::new(
                (x - 4.0 * scale) as f32,
                (3.0 * scale) as f32,
                (room + 8.0 * scale) as f32,
                (height - 6.0 * scale) as f32,
            );
            let corner = graphene::Size::new((4.0 * scale) as f32, (4.0 * scale) as f32);
            snapshot
                .push_rounded_clip(&gsk::RoundedRect::new(pill, corner, corner, corner, corner));
            snapshot.append_color(&rgba(text, 0.10), &pill);
            snapshot.pop();
        }
        let color = if breadcrumbs::is_bright(&state.crumbs, index) {
            text
        } else {
            quiet
        };
        put(&state.crumbs[index].title, x, room + 1.0, color, 1.0);
    }
}

fn rgba(color: Rgb, alpha: f32) -> gdk::RGBA {
    let (red, green, blue) = color.fractions();
    gdk::RGBA::new(red, green, blue, alpha)
}

glib::wrapper! {
    /// The bar, drawn.
    pub struct Area(ObjectSubclass<imp::Area>)
        @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

mod imp {
    use super::*;

    #[derive(Default)]
    pub struct Area {
        pub(super) state: RefCell<Option<Rc<RefCell<State>>>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Area {
        const NAME: &'static str = "DriftCrumbs";
        type Type = super::Area;
        type ParentType = gtk::Widget;
    }

    impl ObjectImpl for Area {}

    impl WidgetImpl for Area {
        fn measure(&self, orientation: gtk::Orientation, _for_size: i32) -> (i32, i32, i32, i32) {
            match orientation {
                gtk::Orientation::Vertical => {
                    let height = bar_height();
                    (height, height, -1, -1)
                }
                _ => (0, 0, -1, -1),
            }
        }

        fn snapshot(&self, snapshot: &gtk::Snapshot) {
            let Some(state) = self.state.borrow().clone() else {
                return;
            };
            draw(&self.obj(), snapshot, &mut state.borrow_mut());
        }
    }
}

/// Lists the things beside the symbol at `index` of `symbols`; choosing
/// one goes to its name, through the jump list.
fn list_symbols(window: &Window, symbols: &[Symbol], index: usize) {
    let beside = outline::siblings(symbols, index);
    let rows = outline::rows(symbols);
    let items: Vec<Item> = beside
        .iter()
        .map(|each| Item {
            title: rows[*each].title.clone(),
            detail: rows[*each].detail.clone(),
            ..Item::default()
        })
        .collect();
    let places: Vec<Spot> = beside.iter().map(|each| rows[*each].position).collect();
    let this = window.clone();
    let source = lsp::ranked("Go to a symbol", items, move |chosen| {
        let place = places[chosen];
        crate::navigate::jump_to(&this, place.line, place.column);
    });
    let placeholder = match outline::parents(symbols)[index] {
        Some(outer) => format!("In {}", symbols[outer].name),
        None => "In this file".to_owned(),
    };
    picker::present_as(&window.window, source, &placeholder);
}

/// Lists what is in `folder`, from the window's folder: choosing a file
/// opens it, and choosing a folder lists what is in that.
fn list_folder(window: &Window, folder: String, _current: Option<&str>) {
    let Some((workspace, root)) = window.workspace_opened() else {
        return;
    };
    let mut args = json!({ "workspace": workspace });
    if !folder.is_empty() {
        args["folder"] = json!(folder);
    }
    let entries = window
        .engine()
        .run("workspace.children", args)
        .map(|answer| tree::entries(&answer))
        .unwrap_or_default();
    if entries.is_empty() {
        window.say_briefly("Nothing is in this folder");
        return;
    }
    let items: Vec<Item> = entries
        .iter()
        .map(|entry| Item {
            title: entry.name.clone(),
            detail: match entry.kind {
                tree::Kind::Folder => "folder".to_owned(),
                tree::Kind::File => folder.clone(),
            },
            ..Item::default()
        })
        .collect();
    let this = window.clone();
    let name = root
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    let source = lsp::ranked("Open a file", items, move |chosen| {
        let entry = &entries[chosen];
        match entry.kind {
            tree::Kind::Folder => {
                // After the picker that chose it is put away.
                let this = this.clone();
                let path = entry.path.clone();
                glib::idle_add_local_once(move || list_folder(&this, path, None));
            }
            tree::Kind::File => this.go_to(&root.join(&entry.path), 0, 0, true),
        }
    });
    let placeholder = if folder.is_empty() {
        format!("In {name}")
    } else {
        format!("In {folder}")
    };
    picker::present_as(&window.window, source, &placeholder);
}

/// Lists the files beside `file`, which is in no folder of the window.
fn list_beside_outside(window: &Window, file: &Path) {
    let Some(folder) = file.parent() else {
        return;
    };
    let mut files: Vec<PathBuf> = std::fs::read_dir(folder)
        .map(|entries| {
            entries
                .filter_map(Result::ok)
                .map(|entry| entry.path())
                .filter(|path| path.is_file())
                .collect()
        })
        .unwrap_or_default();
    files.sort();
    let items: Vec<Item> = files
        .iter()
        .map(|path| Item {
            title: path
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_default(),
            detail: folder.display().to_string(),
            ..Item::default()
        })
        .collect();
    let this = window.clone();
    let source = lsp::ranked("Open a file", items, move |chosen| {
        this.go_to(&files[chosen], 0, 0, true);
    });
    picker::present_as(&window.window, source, &format!("In {}", folder.display()));
}

/// The bar's look.
pub(crate) fn style(rule: &str) -> String {
    format!(".drift-crumbs {{ border-bottom: 1px solid {rule}; }}")
}
