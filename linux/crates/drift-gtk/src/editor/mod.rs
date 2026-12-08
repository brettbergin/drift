//! The editor: a widget of drift's own that draws one view of a document
//! with Pango and takes text through an input method, as the Mac's
//! `EditorView` draws with CoreText. It keeps no text: every frame asks
//! the engine for the lines in sight (`Engine::viewport`), and every key
//! is a command.

mod imp;
mod input;

pub(crate) use imp::step_color;
pub(crate) use input::font_size;
pub(crate) mod metrics;

use std::cell::RefCell;
use std::rc::Rc;

use gtk::glib;
use gtk::prelude::*;
use gtk::subclass::prelude::*;
use serde_json::{Value, json};

use crate::engine::{Failure, Shared};
use drift_shell::folds::FoldMap;
use drift_shell::theme::ThemeColors;

glib::wrapper! {
    /// One view of one document, drawn and typed into.
    pub struct EditorView(ObjectSubclass<imp::EditorView>)
        @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget, gtk::Scrollable;
}

/// What the view shows: the document, the view of it, and how it looks.
pub(crate) struct State {
    pub engine: Shared,
    pub doc: u64,
    pub view: u64,
    pub theme: ThemeColors,
    /// The primary caret as the engine last told it: line and UTF-16 column.
    pub caret: (u64, u32),
    /// The widest line drawn so far, in pixels, for the horizontal scroll.
    pub widest: f64,
    /// What the view has folded away.
    pub folds: FoldMap,
    /// Who is looking, for what is being looked for (`highlight.set`
    /// slot 0): the window, so that each draws only its own find.
    pub scope: u64,
    /// Whether lines too long for the view go on over more rows.
    pub wrap: bool,
}

type Listener = Rc<dyn Fn(&EditorView)>;
type TypedListener = Rc<dyn Fn(&EditorView, &str)>;
pub(crate) type Typed = RefCell<Vec<TypedListener>>;

impl EditorView {
    /// A view of the document `doc` through its view `view`.
    pub fn new(engine: Shared, doc: u64, view: u64, theme: ThemeColors) -> Self {
        let editor: Self = glib::Object::new();
        editor.imp().state.replace(Some(State {
            engine,
            doc,
            view,
            theme,
            caret: (0, 0),
            widest: 0.0,
            folds: FoldMap::default(),
            scope: 0,
            wrap: false,
        }));
        editor.refresh_caret();
        // A feature's mark says its note when the pointer rests on it.
        editor.set_has_tooltip(true);
        editor.connect_query_tooltip(|editor, x, y, _, tooltip| {
            let imp = editor.imp();
            let Some(line) = imp.gutter_line_at(f64::from(x), f64::from(y)) else {
                return false;
            };
            match imp.feature_mark(line) {
                Some(mark) if !mark.note.is_empty() => {
                    tooltip.set_text(Some(&mark.note));
                    true
                }
                _ => false,
            }
        });
        editor
    }

    /// Calls `listener` after anything the view does changes the document
    /// or the caret: the window updates its title and status line.
    pub fn connect_changed(&self, listener: impl Fn(&Self) + 'static) {
        self.imp().listeners.borrow_mut().push(Rc::new(listener));
    }

    /// Calls `listener` with what a key typed, once it is in the text:
    /// language servers are asked for completions and signatures.
    pub fn connect_typed(&self, listener: impl Fn(&Self, &str) + 'static) {
        self.imp().typed.borrow_mut().push(Rc::new(listener));
    }

    pub(crate) fn notify_typed(&self, text: &str) {
        let listeners: Vec<TypedListener> = self.imp().typed.borrow().clone();
        for listener in listeners {
            listener(self, text);
        }
    }

    /// The place in the document at a point of the widget: line, and
    /// column in UTF-16 units.
    pub fn place_at(&self, x: f64, y: f64) -> Option<(u64, u32)> {
        self.imp().place_at(x, y)
    }

    /// Where the primary caret is drawn, in the widget's coordinates.
    pub fn caret_rect(&self) -> gtk::gdk::Rectangle {
        let (x, y, height) = self.imp().caret_point().unwrap_or((0.0, 0.0, 16.0));
        gtk::gdk::Rectangle::new(x as i32, y as i32, 1, height.ceil() as i32)
    }

    /// The text of line `line`, if it is not one too long to hold whole.
    pub fn line_text(&self, line: u64) -> Option<String> {
        let (engine, view) = self.with_state(|state| (state.engine.clone(), state.view));
        let engine = engine.borrow();
        let viewport = engine.viewport(view, line, 1)?;
        let first = viewport
            .lines
            .first()
            .filter(|first| first.number == line && !first.long)?;
        Some(viewport.text(first).to_owned())
    }

    /// Shows the name on `line` from `start` to `end` (UTF-16 columns)
    /// as a link, or none.
    pub fn set_link(&self, link: Option<(u64, u64, u64)>) {
        if self.imp().link.replace(link) != link {
            self.queue_draw();
        }
    }

    /// The name shown as a link, if one is.
    pub fn imp_link(&self) -> Option<(u64, u64, u64)> {
        self.imp().link.get()
    }

    /// Lays `peek`, `tall` pixels high, over the lines under the caret's
    /// line, in place of any other; `None` takes it away. The editor
    /// becomes its parent.
    pub fn set_peek(&self, peek: Option<(&gtk::Widget, i32)>) {
        if let Some((old, _)) = self.imp().peek.take() {
            old.unparent();
        }
        if let Some((peek, tall)) = peek {
            peek.set_parent(self);
            self.imp().peek.replace(Some((peek.clone(), tall)));
        }
        self.queue_allocate();
        self.queue_draw();
    }

    /// The document's number in the engine.
    pub fn doc(&self) -> u64 {
        self.with_state(|state| state.doc)
    }

    /// The engine.
    pub fn engine(&self) -> Shared {
        self.with_state(|state| state.engine.clone())
    }

    /// The primary caret: line and column, from 0, in UTF-16 units.
    pub fn caret(&self) -> (u64, u32) {
        self.with_state(|state| state.caret)
    }

    /// Says who is looking: what the window's find bar looks for is
    /// marked in this view, and no other window's.
    pub fn set_scope(&self, scope: u64) {
        if let Some(state) = self.imp().state.borrow_mut().as_mut() {
            state.scope = scope;
        }
        self.queue_draw();
    }

    /// Whether the view wraps lines too long for it.
    pub fn wraps(&self) -> bool {
        self.with_state(|state| state.wrap)
    }

    /// Wraps lines too long for the view, or stops.
    pub fn set_wrap(&self, wrap: bool) {
        if let Some(state) = self.imp().state.borrow_mut().as_mut() {
            state.wrap = wrap;
            state.widest = 0.0;
        }
        if let Some(adjustment) = self.hadjustment() {
            adjustment.set_value(0.0);
        }
        self.imp().configure_adjustments();
        self.scroll_to_caret();
        self.queue_draw();
    }

    /// The number of the view this editor shows.
    pub fn view(&self) -> u64 {
        self.with_state(|state| state.view)
    }

    /// Changes the colors.
    /// Draws this editor faded, or not: a pane without the keyboard.
    pub fn set_faded(&self, faded: bool) {
        if self.imp().faded.replace(faded) != faded {
            self.queue_draw();
        }
    }

    /// Says how far the file is read (0 to 1) with a thin bar along the
    /// top, or takes the bar away (None).
    pub fn set_load_progress(&self, progress: Option<f64>) {
        if self.imp().load_progress.replace(progress) != progress {
            self.queue_draw();
        }
    }

    pub fn set_theme(&self, theme: ThemeColors) {
        if let Some(state) = self.imp().state.borrow_mut().as_mut() {
            state.theme = theme;
        }
        self.queue_draw();
    }

    pub(crate) fn with_state<R>(&self, with: impl FnOnce(&State) -> R) -> R {
        let state = self.imp().state.borrow();
        with(state.as_ref().expect("an editor is made with a document"))
    }

    /// Runs `name` through this view, then follows the caret and redraws.
    pub fn command(&self, name: &str, mut args: Value) -> Result<Value, Failure> {
        let (engine, view) = self.with_state(|state| (state.engine.clone(), state.view));
        if let Value::Object(fields) = &mut args {
            fields.insert("view".to_owned(), json!(view));
        } else {
            args = json!({ "view": view });
        }
        let outcome = engine.run(name, args);
        match &outcome {
            Ok(answer) => self.took(answer),
            Err(failure) => crate::log::problem(&format!("{name} did not run"), &failure.message),
        }
        outcome
    }

    /// Takes in what a command answered: where the caret is now.
    fn took(&self, answer: &Value) {
        if let Some(caret) = answer.get("caret") {
            let line = caret.get("line").and_then(Value::as_u64).unwrap_or(0);
            let column = caret.get("column").and_then(Value::as_u64).unwrap_or(0);
            if let Some(state) = self.imp().state.borrow_mut().as_mut() {
                state.caret = (line, u32::try_from(column).unwrap_or(u32::MAX));
            }
        }
        if let Some(hidden) = answer.get("hidden").and_then(Value::as_array) {
            let pairs: Vec<[u64; 2]> = hidden
                .iter()
                .filter_map(|pair| Some([pair.get(0)?.as_u64()?, pair.get(1)?.as_u64()?]))
                .collect();
            if let Some(state) = self.imp().state.borrow_mut().as_mut() {
                state.folds = FoldMap::from_pairs(&pairs);
            }
        }
        self.imp().restart_blink();
        self.scroll_to_caret();
        self.queue_draw();
        self.notify_changed();
    }

    /// Asks the engine where the caret is.
    fn refresh_caret(&self) {
        let (engine, view) = self.with_state(|state| (state.engine.clone(), state.view));
        if let Ok(answer) = engine.run("view.state", json!({ "view": view })) {
            self.took(&answer);
        }
    }

    pub(crate) fn notify_changed(&self) {
        let listeners: Vec<Listener> = self.imp().listeners.borrow().clone();
        for listener in listeners {
            listener(self);
        }
    }

    /// The text each cursor has selected, joined by lines.
    pub fn selected_text(&self) -> String {
        self.selected_parts().join("\n")
    }

    /// The text each cursor has selected, a part a cursor, in the order
    /// of the text.
    pub fn selected_parts(&self) -> Vec<String> {
        let (engine, view) = self.with_state(|state| (state.engine.clone(), state.view));
        engine
            .run("doc.selected_text", json!({ "view": view }))
            .ok()
            .and_then(|answer| {
                answer.as_array().map(|parts| {
                    parts
                        .iter()
                        .filter_map(Value::as_str)
                        .map(str::to_owned)
                        .collect()
                })
            })
            .unwrap_or_default()
    }

    /// Copies what is selected to the clipboard. False if nothing is.
    pub fn copy(&self) -> bool {
        let text = self.selected_text();
        if text.is_empty() {
            return false;
        }
        self.clipboard().set_text(&text);
        true
    }

    /// Cuts what is selected to the clipboard.
    pub fn cut(&self) {
        if self.copy() {
            let _ = self.command("edit.delete", json!({ "what": "backward" }));
        }
    }

    /// Pastes the clipboard's text at every cursor.
    pub fn paste(&self) {
        let editor = self.clone();
        self.clipboard()
            .read_text_async(None::<&gtk::gio::Cancellable>, move |text| {
                if let Ok(Some(text)) = text {
                    let _ = editor.command("edit.paste", json!({ "text": text.as_str() }));
                }
            });
    }

    /// The line at the top of the view, from 0, and how far through it
    /// the view is scrolled.
    pub fn top_line(&self) -> f64 {
        self.imp().top_line()
    }

    /// Scrolls so the primary caret is in sight.
    /// Scrolls the caret's line a third of the way down the view.
    pub fn place_caret_line(&self) {
        self.imp().place_caret_line();
    }

    pub fn scroll_to_caret(&self) {
        self.imp().scroll_to_caret();
    }

    /// Calls `drawn` with how long each drawing of the view took, in ms
    /// (the benchmark's measure); None stops.
    pub fn set_on_draw(&self, drawn: Option<imp::OnDraw>) {
        self.imp().on_draw.replace(drawn);
    }

    /// The document's text was put in place of what it had (its file
    /// read again, or a large file read whole): what was known of its
    /// lines goes, and the caret and folds are where the engine has
    /// them now.
    pub fn text_replaced(&self) {
        self.imp().forget_lines();
        if let Some(state) = self.imp().state.borrow_mut().as_mut() {
            state.widest = 0.0;
        }
        // Its carets and folds, as the engine kept them.
        self.refresh_caret();
    }
}

impl Default for EditorView {
    fn default() -> Self {
        glib::Object::new()
    }
}

pub(crate) type Listeners = RefCell<Vec<Listener>>;
