//! The editor widget's GObject half: scrolling, drawing, the caret's blink.

use std::cell::{Cell, RefCell};

use drift_kernel::{
    FOLD_CAN, FOLD_FOLDED, MARK_BRACKET, MARK_ERROR, MARK_FOUND, MARK_HINT, MARK_INFO, MARK_KEPT,
    MARK_WARNING, ViewLine, Viewport,
};
use drift_shell::columns::{byte_of_column, column_of_byte};
use drift_shell::flow::StepKind;
use drift_shell::settings::Cursor;
use drift_shell::theme::{Accent, Rgb, role_is_bold};
use drift_shell::wrap::Blocks;
use gtk::glib::Properties;
use gtk::prelude::*;
use gtk::subclass::prelude::*;
use gtk::{gdk, glib, graphene, pango};

use super::metrics::{self, Metrics};
use super::{Listeners, State};

/// Soft wrap's estimate, with the revision, columns and folds it is for.
type MadeBlocks = (u64, u32, Vec<(u64, u64)>, Blocks);

/// Lines in each block of soft wrap's estimate.
const WRAP_BLOCK: u32 = 32;

/// How long the caret stays on, then off.
const BLINK_MS: u64 = 530;

#[derive(Properties)]
#[properties(wrapper_type = super::EditorView)]
pub struct EditorView {
    #[property(override_interface = gtk::Scrollable, get, set = Self::set_hadjustment, nullable)]
    hadjustment: RefCell<Option<gtk::Adjustment>>,
    #[property(override_interface = gtk::Scrollable, get, set = Self::set_vadjustment, nullable)]
    vadjustment: RefCell<Option<gtk::Adjustment>>,
    #[property(override_interface = gtk::Scrollable, get, set, builder(gtk::ScrollablePolicy::Minimum))]
    hscroll_policy: Cell<gtk::ScrollablePolicy>,
    #[property(override_interface = gtk::Scrollable, get, set, builder(gtk::ScrollablePolicy::Minimum))]
    vscroll_policy: Cell<gtk::ScrollablePolicy>,

    pub(crate) state: RefCell<Option<State>>,
    pub(crate) listeners: Listeners,
    /// Told what each key typed, once it is in the text.
    pub(crate) typed: super::Typed,
    pub(crate) im: RefCell<Option<gtk::IMMulticontext>>,
    /// The sizes, and the generation of the look they were measured for.
    metrics: RefCell<Option<(u64, Metrics)>>,
    /// Whether the caret is drawn in this half of its blink.
    caret_on: Cell<bool>,
    blink: RefCell<Option<glib::SourceId>>,
    /// A redraw is booked because the colors were still coming.
    pending_redraw: Cell<bool>,
    /// The pointer is over the margin.
    hover_gutter: Cell<bool>,
    /// Soft wrap's estimate, summed, and what it was made for: the
    /// text's revision, the columns, and the folds.
    blocks: RefCell<Option<MadeBlocks>>,
    /// The width last laid out at, and whether the caret was in sight
    /// when the view was last drawn: in wrapped text a new width is new
    /// rows, and a caret that was in sight stays in sight (a pane split,
    /// a window narrowed), as on the Mac.
    sized_width: Cell<i32>,
    caret_seen: Cell<bool>,
    /// The caret was to be brought into sight before the view had room
    /// to wrap in: it is, once it has.
    reveal_when_sized: Cell<bool>,
    /// Told how long each snapshot took, in ms: the benchmark's.
    pub(crate) on_draw: RefCell<Option<OnDraw>>,
    /// The lines flow's open path passes through in this document, as
    /// the engine keeps its marks (`marks.list`, owner `drift.flow`).
    pub(crate) tints: RefCell<Tints>,
    /// The name under the pointer while Ctrl is held, which a click goes
    /// to the definition of: its line and where it starts and ends.
    pub(crate) link: Cell<Option<(u64, u64, u64)>>,
    /// A peek at a definition, laid over the lines under the caret's
    /// line (`crate::peek`), with how tall it is.
    pub(crate) peek: RefCell<Option<(gtk::Widget, i32)>>,
    /// Drawn faded toward the background: a pane of a split window
    /// without the keyboard (`appearance.unfocused_pane_opacity`).
    pub(crate) faded: Cell<bool>,
    /// How far the file is read, 0 to 1, while it is being read: a thin
    /// bar along the top says so (`EditorView.loadProgress`).
    pub(crate) load_progress: Cell<Option<f64>>,
}

/// Flow's marks on a document's lines: each line's step and whether the
/// flow list is on that step, with the marks' revision they are of.
#[derive(Default)]
pub(crate) struct Tints {
    revision: Option<u64>,
    lines: std::collections::HashMap<u64, (StepKind, bool)>,
    /// Features' marks (docs/extending.md), by line: every owner's but
    /// flow's.
    features: std::collections::BTreeMap<u64, drift_shell::features::Mark>,
}

impl Default for EditorView {
    fn default() -> Self {
        Self {
            hadjustment: RefCell::default(),
            vadjustment: RefCell::default(),
            hscroll_policy: Cell::new(gtk::ScrollablePolicy::Minimum),
            vscroll_policy: Cell::new(gtk::ScrollablePolicy::Minimum),
            state: RefCell::default(),
            listeners: Listeners::default(),
            typed: super::Typed::default(),
            im: RefCell::default(),
            metrics: RefCell::default(),
            caret_on: Cell::new(true),
            blink: RefCell::default(),
            pending_redraw: Cell::new(false),
            hover_gutter: Cell::new(false),
            blocks: RefCell::default(),
            sized_width: Cell::new(0),
            caret_seen: Cell::new(false),
            reveal_when_sized: Cell::new(false),
            on_draw: RefCell::default(),
            tints: RefCell::default(),
            link: Cell::new(None),
            peek: RefCell::default(),
            faded: Cell::new(false),
            load_progress: Cell::new(None),
        }
    }
}

#[glib::object_subclass]
impl ObjectSubclass for EditorView {
    const NAME: &'static str = "DriftEditorView";
    type Type = super::EditorView;
    type ParentType = gtk::Widget;
    type Interfaces = (gtk::Scrollable,);

    fn class_init(class: &mut Self::Class) {
        class.set_css_name("drifteditor");
        class.set_accessible_role(gtk::AccessibleRole::TextBox);
    }
}

#[glib::derived_properties]
impl ObjectImpl for EditorView {
    fn constructed(&self) {
        self.parent_constructed();
        let editor = self.obj();
        editor.set_focusable(true);
        editor.set_can_focus(true);
        editor.set_overflow(gtk::Overflow::Hidden);
        editor.set_cursor_from_name(Some("text"));
        self.caret_on.set(true);
        super::input::attach(&editor);
    }

    fn dispose(&self) {
        if let Some(source) = self.blink.take() {
            source.remove();
        }
        // The popovers over the text (language servers').
        while let Some(child) = self.obj().first_child() {
            child.unparent();
        }
    }
}

impl WidgetImpl for EditorView {
    fn measure(&self, orientation: gtk::Orientation, _for_size: i32) -> (i32, i32, i32, i32) {
        let natural = if orientation == gtk::Orientation::Horizontal {
            800
        } else {
            600
        };
        (100, natural, -1, -1)
    }

    fn size_allocate(&self, width: i32, height: i32, baseline: i32) {
        self.parent_size_allocate(width, height, baseline);
        self.configure_adjustments();
        let resized = self.sized_width.replace(width) != width;
        if resized && width > 0 && height > 0 {
            let wraps = self.wrap_columns(&self.metrics()).is_some();
            if wraps && (self.caret_seen.get() || self.reveal_when_sized.get()) {
                self.scroll_to_caret();
            }
            self.reveal_when_sized.set(false);
        }
        // A popover is placed by the widget it points from.
        let mut child = self.obj().first_child();
        while let Some(widget) = child {
            if let Some(popover) = widget.downcast_ref::<gtk::Popover>() {
                popover.present();
            }
            child = widget.next_sibling();
        }
        // A peek lies under the caret's line, as wide as the text.
        if let Some((peek, tall)) = self.peek.borrow().as_ref() {
            let under = self
                .caret_point()
                .map_or(0.0, |(_, y, height)| y + height)
                .round() as i32;
            let _ = peek.measure(gtk::Orientation::Vertical, width);
            peek.size_allocate(&gtk::Allocation::new(0, under, width, *tall), -1);
        }
    }

    fn snapshot(&self, snapshot: &gtk::Snapshot) {
        let started = self
            .on_draw
            .borrow()
            .is_some()
            .then(std::time::Instant::now);
        self.snapshot_now(snapshot);
        if let (Some(started), Some(on_draw)) = (started, self.on_draw.borrow().as_ref()) {
            on_draw(started.elapsed().as_secs_f64() * 1000.0);
        }
    }
}

impl EditorView {
    fn snapshot_now(&self, snapshot: &gtk::Snapshot) {
        self.refresh_tints();
        self.draw(snapshot);
        self.note_caret_seen();
        // How far a large file is read, in the caret's color.
        if let Some([x, y, width, height]) = drift_shell::status_line::load_bar(
            f64::from(self.obj().width()),
            self.load_progress.get(),
        ) && let Some(caret) = self.state.borrow().as_ref().map(|state| state.theme.cursor)
        {
            fill(snapshot, caret, x, y, width, height);
        }
        // A pane without the keyboard fades toward the background, as on
        // the Mac: the background over it, as clear as the setting says.
        let opacity = crate::config::unfocused_pane_opacity();
        if self.faded.get() && opacity < 1.0 {
            let editor = self.obj();
            let background = self
                .state
                .borrow()
                .as_ref()
                .map(|state| state.theme.background);
            if let Some(background) = background {
                fill_alpha(
                    snapshot,
                    background,
                    (1.0 - opacity) as f32,
                    0.0,
                    0.0,
                    f64::from(editor.width()),
                    f64::from(editor.height()),
                );
            }
        }
        if let Some((peek, _)) = self.peek.borrow().as_ref() {
            // Its ground, a little apart from the file's, hides the
            // lines it lies over.
            if let Some(bounds) = peek.compute_bounds(&*self.obj())
                && let Some(theme) = self
                    .state
                    .borrow()
                    .as_ref()
                    .map(|state| state.theme.clone())
            {
                fill(
                    snapshot,
                    theme.background.mixed(theme.foreground, 0.07),
                    f64::from(bounds.x()),
                    f64::from(bounds.y()),
                    f64::from(bounds.width()),
                    f64::from(bounds.height()),
                );
            }
            self.obj().snapshot_child(peek, snapshot);
        }
    }
}

impl ScrollableImpl for EditorView {}

/// Told how long a snapshot took, in ms.
pub(crate) type OnDraw = Box<dyn Fn(f64)>;

/// Where a line is drawn and what it is drawn from.
struct Row<'a> {
    top: f64,
    left: f64,
    /// The text drawn, and the column it starts at: 0, or a slice's start.
    text: &'a str,
    start: u64,
    viewport: &'a Viewport,
    line: &'a ViewLine,
    /// Where the line wraps, if the view wraps.
    columns: Option<u32>,
}

impl EditorView {
    fn set_hadjustment(&self, adjustment: Option<gtk::Adjustment>) {
        self.set_adjustment(&self.hadjustment, adjustment);
    }

    fn set_vadjustment(&self, adjustment: Option<gtk::Adjustment>) {
        self.set_adjustment(&self.vadjustment, adjustment);
    }

    fn set_adjustment(
        &self,
        slot: &RefCell<Option<gtk::Adjustment>>,
        adjustment: Option<gtk::Adjustment>,
    ) {
        if let Some(adjustment) = &adjustment {
            let editor = self.obj().downgrade();
            adjustment.connect_value_changed(move |_| {
                if let Some(editor) = editor.upgrade() {
                    editor.queue_draw();
                }
            });
        }
        slot.replace(adjustment);
        self.configure_adjustments();
    }

    /// The sizes everything is laid out by, measured again when the look
    /// changes (a font size key, say).
    pub(crate) fn metrics(&self) -> Metrics {
        let generation = metrics::generation();
        if let Some((measured, metrics)) = self.metrics.borrow().as_ref()
            && *measured == generation
        {
            return metrics.clone().for_lines(self.total_lines());
        }
        let metrics = Metrics::measure(&self.obj().pango_context(), &metrics::look());
        self.metrics.replace(Some((generation, metrics.clone())));
        metrics.for_lines(self.total_lines())
    }

    /// Lines in the document.
    fn total_lines(&self) -> u64 {
        let state = self.state.borrow();
        let Some(state) = state.as_ref() else {
            return 1;
        };
        let engine = state.engine.borrow();
        engine
            .viewport(state.view, 0, 0)
            .map_or(1, |viewport| viewport.total_lines.max(1))
    }

    /// Rows the view shows: the lines less those folded away.
    fn total_rows(&self) -> u64 {
        let lines = self.total_lines();
        self.state
            .borrow()
            .as_ref()
            .map_or(lines, |state| state.folds.shown(lines))
            .max(1)
    }

    /// Sets the scroll bars' ranges from the document's size and the view's.
    pub(crate) fn configure_adjustments(&self) {
        let editor = self.obj();
        let width = f64::from(editor.width());
        let height = f64::from(editor.height());
        if self.state.borrow().is_none() {
            return;
        }
        let metrics = self.metrics();
        let columns = self.wrap_columns(&metrics);
        let rows = match columns.and_then(|columns| self.blocks(columns)) {
            Some(blocks) => blocks.total().max(1),
            None => self.total_rows(),
        };
        if let Some(adjustment) = self.vadjustment.borrow().as_ref() {
            // The last line can be scrolled up to the top, less a few rows.
            let content = metrics.look.padding_y * 2.0
                + rows as f64 * metrics.line_height
                + (height - metrics.line_height * 3.0).max(0.0);
            let value = adjustment.value().min((content - height).max(0.0));
            adjustment.configure(
                value,
                0.0,
                content.max(height),
                metrics.line_height,
                height * 0.9,
                height,
            );
        }
        if let Some(adjustment) = self.hadjustment.borrow().as_ref() {
            let gutter = metrics.gutter_width(self.total_lines());
            let widest = self
                .state
                .borrow()
                .as_ref()
                .map_or(0.0, |state| state.widest);
            let content = gutter + metrics.look.padding_x * 2.0 + widest + metrics.char_width * 4.0;
            let value = adjustment.value().min((content - width).max(0.0));
            adjustment.configure(
                value,
                0.0,
                content.max(width),
                metrics.char_width,
                width * 0.9,
                width,
            );
        }
    }

    pub(crate) fn scroll_offsets(&self) -> (f64, f64) {
        let x = self
            .hadjustment
            .borrow()
            .as_ref()
            .map_or(0.0, gtk::Adjustment::value);
        let y = self
            .vadjustment
            .borrow()
            .as_ref()
            .map_or(0.0, gtk::Adjustment::value);
        (x, y)
    }

    /// Where the text starts across, before scrolling: after the line
    /// numbers and the padding.
    pub(crate) fn text_left(&self, metrics: &Metrics) -> f64 {
        metrics.gutter_width(self.total_lines()) + metrics.look.padding_x
    }

    /// A Pango layout of one line of text, in the editor's font.
    pub(crate) fn layout(&self, metrics: &Metrics, text: &str) -> pango::Layout {
        let layout = pango::Layout::new(&self.obj().pango_context());
        layout.set_font_description(Some(&metrics.font));
        layout.set_text(text);
        layout
    }

    /// The columns a wrapped line takes before it goes on to another row:
    /// None when the view does not wrap.
    pub(crate) fn wrap_columns(&self, metrics: &Metrics) -> Option<u32> {
        let wrapping = self.state.borrow().as_ref().is_some_and(|state| state.wrap);
        if !wrapping {
            return None;
        }
        let width = f64::from(self.obj().width())
            - metrics.gutter_width(self.total_lines())
            - metrics.look.padding_x * 2.0;
        Some(((width / metrics.char_width).floor() as u32).max(10))
    }

    /// A layout of a line as the view draws it: wrapped at `columns`, its
    /// rows a row apart, or one row.
    pub(crate) fn line_layout(
        &self,
        metrics: &Metrics,
        text: &str,
        columns: Option<u32>,
    ) -> pango::Layout {
        let layout = self.layout(metrics, text);
        if let Some(columns) = columns {
            let scale = f64::from(pango::SCALE);
            layout.set_width((f64::from(columns) * metrics.char_width * scale) as i32);
            layout.set_wrap(pango::WrapMode::WordChar);
            layout.set_spacing(((metrics.line_height - metrics.natural) * scale) as i32);
        }
        layout
    }

    /// The stretches between two columns of a laid-out line, one for each
    /// row it is on: from and to across, and the row, from 0.
    pub(crate) fn pieces(
        &self,
        layout: &pango::Layout,
        text: &str,
        start: u32,
        end: u32,
    ) -> Vec<(f64, f64, u64)> {
        let scale = f64::from(pango::SCALE);
        let (from, to) = (
            byte_of_column(text, start) as i32,
            byte_of_column(text, end) as i32,
        );
        let mut pieces = Vec::new();
        let rows = layout.line_count();
        for index in 0..rows {
            let Some(line) = layout.line_readonly(index) else {
                continue;
            };
            let first = line.start_index();
            let last = first + line.length();
            let (piece_from, piece_to) = (from.max(first), to.min(last));
            let touches = piece_from < piece_to
                || (from == to && from >= first && (from < last || index == rows - 1));
            if !touches {
                continue;
            }
            let x0 = f64::from(line.index_to_x(piece_from, false)) / scale;
            let x1 = f64::from(line.index_to_x(piece_to, false)) / scale;
            pieces.push((x0, x1, u64::try_from(index).unwrap_or(0)));
        }
        pieces
    }

    /// Where a column is in a laid-out line: across, and its row.
    pub(crate) fn place_of(
        &self,
        metrics: &Metrics,
        layout: &pango::Layout,
        text: &str,
        column: u32,
    ) -> (f64, u64) {
        let byte = byte_of_column(text, column);
        let position = layout.index_to_pos(i32::try_from(byte).unwrap_or(i32::MAX));
        let scale = f64::from(pango::SCALE);
        let row = ((f64::from(position.y()) / scale + 1.0) / metrics.line_height)
            .floor()
            .max(0.0) as u64;
        (f64::from(position.x()) / scale, row)
    }

    /// How far into `text` column `column` is, in pixels.
    pub(crate) fn x_of(&self, layout: &pango::Layout, text: &str, column: u32) -> f64 {
        let byte = byte_of_column(text, column);
        let position = layout.index_to_pos(i32::try_from(byte).unwrap_or(i32::MAX));
        f64::from(position.x()) / f64::from(pango::SCALE)
    }

    /// The row a line is drawn on.
    fn row_of(&self, line: u64) -> u64 {
        self.state
            .borrow()
            .as_ref()
            .map_or(line, |state| state.folds.row_of(line))
    }

    /// Where the primary caret is drawn in the widget: its left, top,
    /// and the line's height.
    pub(crate) fn caret_point(&self) -> Option<(f64, f64, f64)> {
        let (line, column) = self.state.borrow().as_ref().map(|state| state.caret)?;
        let metrics = self.metrics();
        let (scroll_x, scroll_y) = self.scroll_offsets();
        let (across, row) = if let Some(columns) = self.wrap_columns(&metrics)
            && let Some(blocks) = self.blocks(columns)
        {
            let (x, within) = self.wrapped_place(&metrics, columns, line, column)?;
            (
                x,
                self.wrapped_row_of(&metrics, columns, &blocks, line) + within,
            )
        } else {
            let (engine, view) = self
                .state
                .borrow()
                .as_ref()
                .map(|state| (state.engine.clone(), state.view))?;
            let engine = engine.borrow();
            let viewport = engine.viewport(view, line, 1)?;
            let first = viewport
                .lines
                .first()
                .filter(|first| first.number == line)?;
            let x = if first.long {
                f64::from(column) * metrics.char_width
            } else {
                let text = viewport.text(first);
                self.x_of(&self.layout(&metrics, text), text, column)
            };
            (x, self.row_of(line))
        };
        Some((
            self.text_left(&metrics) + across - scroll_x,
            metrics.look.padding_y + row as f64 * metrics.line_height - scroll_y,
            metrics.line_height,
        ))
    }

    /// Scrolls so the primary caret is in sight.
    /// Scrolls the caret's line to a third of the way down, as a jump to
    /// a place shows it; then brings the caret into sight across.
    pub(crate) fn place_caret_line(&self) {
        self.configure_adjustments();
        let metrics = self.metrics();
        let wraps = self.wrap_columns(&metrics).is_some();
        let line = self.state.borrow().as_ref().map(|state| state.caret.0);
        if !wraps
            && let Some(line) = line
            && let Some(adjustment) = self.vadjustment.borrow().as_ref()
            && adjustment.page_size() > 0.0
        {
            let top = metrics.look.padding_y + self.row_of(line) as f64 * metrics.line_height;
            adjustment.set_value((top - adjustment.page_size() / 3.0).max(0.0));
        }
        self.scroll_to_caret();
    }

    /// Notes whether the caret is in sight, in wrapped text, for a
    /// change of width to keep it there.
    fn note_caret_seen(&self) {
        let height = f64::from(self.obj().height());
        let wraps = self.wrap_columns(&self.metrics()).is_some();
        let seen = wraps
            && self
                .caret_point()
                .is_some_and(|(_, top, tall)| top >= 0.0 && top + tall <= height);
        self.caret_seen.set(seen);
    }

    pub(crate) fn scroll_to_caret(&self) {
        let editor = self.obj();
        if editor.width() <= 0 || editor.height() <= 0 {
            // No room yet to know the rows by: once there is.
            self.reveal_when_sized.set(true);
        }
        self.configure_adjustments();
        let (line, column, view, engine) = {
            let state = self.state.borrow();
            let Some(state) = state.as_ref() else { return };
            (
                state.caret.0,
                state.caret.1,
                state.view,
                state.engine.clone(),
            )
        };
        let metrics = self.metrics();
        if let Some(columns) = self.wrap_columns(&metrics)
            && let Some(blocks) = self.blocks(columns)
        {
            let within = self
                .wrapped_place(&metrics, columns, line, column)
                .map_or(0, |place| place.1);
            let row = self.wrapped_row_of(&metrics, columns, &blocks, line) + within;
            self.show_row(&metrics, row);
            return;
        }
        if let Some(adjustment) = self.vadjustment.borrow().as_ref() {
            let top = metrics.look.padding_y + self.row_of(line) as f64 * metrics.line_height;
            let page = adjustment.page_size();
            let margin = metrics.line_height;
            if top - margin < adjustment.value() {
                adjustment.set_value((top - margin).max(0.0));
            } else if top + metrics.line_height + margin > adjustment.value() + page {
                adjustment.set_value(top + metrics.line_height + margin - page);
            }
        }
        // How far across the caret is: measured in its line, or, in a long
        // line, counted in characters of the fixed-width font.
        let across = {
            let engine = engine.borrow();
            engine.viewport(view, line, 1).and_then(|viewport| {
                let first = viewport
                    .lines
                    .first()
                    .filter(|first| first.number == line)?;
                Some(if first.long {
                    (
                        f64::from(column) * metrics.char_width,
                        first.length as f64 * metrics.char_width,
                    )
                } else {
                    let text = viewport.text(first);
                    let layout = self.layout(&metrics, text);
                    (
                        self.x_of(&layout, text, column),
                        f64::from(layout.pixel_size().0),
                    )
                })
            })
        };
        if let (Some((x, width)), Some(adjustment)) = (across, self.hadjustment.borrow().as_ref()) {
            if let Some(state) = self.state.borrow_mut().as_mut() {
                state.widest = state.widest.max(width);
            }
            self.configure_adjustments();
            let left = self.text_left(&metrics);
            let visible = adjustment.page_size() - left - metrics.look.padding_x;
            let margin = metrics.char_width * 4.0;
            if x - margin < adjustment.value() {
                adjustment.set_value((x - margin).max(0.0));
            } else if x + margin > adjustment.value() + visible {
                adjustment.set_value(x + margin - visible);
            }
        }
    }

    /// Scrolls so content row `row` is in sight.
    fn show_row(&self, metrics: &Metrics, row: u64) {
        if let Some(adjustment) = self.vadjustment.borrow().as_ref() {
            let top = metrics.look.padding_y + row as f64 * metrics.line_height;
            let page = adjustment.page_size();
            let margin = metrics.line_height;
            if top - margin < adjustment.value() {
                adjustment.set_value((top - margin).max(0.0));
            } else if top + metrics.line_height + margin > adjustment.value() + page {
                adjustment.set_value(top + metrics.line_height + margin - page);
            }
        }
    }

    /// Where a column of a line is when the line wraps at `columns`:
    /// across, and the row of the line it is on. With the line's layout.
    fn wrapped_place(
        &self,
        metrics: &Metrics,
        columns: u32,
        line: u64,
        column: u32,
    ) -> Option<(f64, u64)> {
        let (engine, view) = self
            .state
            .borrow()
            .as_ref()
            .map(|state| (state.engine.clone(), state.view))?;
        let engine = engine.borrow();
        let viewport = engine.viewport(view, line, 1)?;
        let first = viewport
            .lines
            .first()
            .filter(|first| first.number == line)?;
        if first.long {
            let columns = f64::from(columns);
            let row = (f64::from(column) / columns).floor();
            return Some((
                (f64::from(column) - row * columns) * metrics.char_width,
                row as u64,
            ));
        }
        let text = viewport.text(first);
        let layout = self.line_layout(metrics, text, Some(columns));
        Some(self.place_of(metrics, &layout, text, column))
    }

    /// The column of a line at a point of it: `x` across, on the line's
    /// row `row`, wrapped at `columns`; the row is kept to the line's.
    fn wrapped_column_at(
        &self,
        metrics: &Metrics,
        columns: u32,
        line: u64,
        row: Option<u64>,
        x: f64,
    ) -> Option<(u64, u32, u64)> {
        let (engine, view) = self
            .state
            .borrow()
            .as_ref()
            .map(|state| (state.engine.clone(), state.view))?;
        let engine = engine.borrow();
        let viewport = engine.viewport(view, line, 1)?;
        let first = viewport.lines.first()?;
        if first.long {
            let rows = first.length.div_ceil(u64::from(columns)).max(1);
            let row = row.unwrap_or(rows - 1).min(rows - 1);
            let column =
                row * u64::from(columns) + (x / metrics.char_width).round().max(0.0) as u64;
            return Some((
                first.number,
                u32::try_from(column.min(first.length)).unwrap_or(u32::MAX),
                rows,
            ));
        }
        let text = viewport.text(first);
        let layout = self.line_layout(metrics, text, Some(columns));
        let rows = u64::try_from(layout.line_count()).unwrap_or(1).max(1);
        let row = row.unwrap_or(rows - 1).min(rows - 1);
        let scale = f64::from(pango::SCALE);
        let y = (row as f64 + 0.5) * metrics.line_height;
        let (_, index, trailing) = layout.xy_to_index((x * scale) as i32, (y * scale) as i32);
        let mut byte = usize::try_from(index).unwrap_or(0);
        if trailing > 0 {
            byte += text[byte..]
                .chars()
                .take(usize::try_from(trailing).unwrap_or(0))
                .map(char::len_utf8)
                .sum::<usize>();
        }
        Some((first.number, column_of_byte(text, byte), rows))
    }

    /// Moves the caret a row up (`-1`) or down (`1`) through wrapped
    /// lines, keeping across where it is. False when the view does not
    /// wrap, which leaves it to the engine's line motion.
    pub(crate) fn move_by_row(&self, by: i64, extend: bool) -> bool {
        let metrics = self.metrics();
        let Some(columns) = self.wrap_columns(&metrics) else {
            return false;
        };
        let (line, column, total, folds) = {
            let state = self.state.borrow();
            let Some(state) = state.as_ref() else {
                return false;
            };
            (
                state.caret.0,
                state.caret.1,
                self.total_lines(),
                state.folds.clone(),
            )
        };
        let Some((x, row)) = self.wrapped_place(&metrics, columns, line, column) else {
            return false;
        };
        let Some((_, _, rows)) = self.wrapped_column_at(&metrics, columns, line, Some(row), x)
        else {
            return false;
        };
        let target = if by < 0 && row > 0 {
            self.wrapped_column_at(&metrics, columns, line, Some(row - 1), x)
        } else if by > 0 && row + 1 < rows {
            self.wrapped_column_at(&metrics, columns, line, Some(row + 1), x)
        } else {
            let here = folds.row_of(line);
            let next = if by < 0 {
                here.checked_sub(1).map(|row| folds.line_at(row))
            } else {
                Some(folds.line_at(here + 1)).filter(|next| *next < total)
            };
            match next {
                Some(next) => self.wrapped_column_at(
                    &metrics,
                    columns,
                    next,
                    if by < 0 { None } else { Some(0) },
                    x,
                ),
                None => return false,
            }
        };
        let Some((line, column, _)) = target else {
            return false;
        };
        let _ = self.obj().command(
            "cursor.set",
            serde_json::json!({ "line": line, "column": column, "extend": extend }),
        );
        true
    }

    /// Starts the caret's blink over, on.
    pub(crate) fn restart_blink(&self) {
        if let Some(source) = self.blink.take() {
            source.remove();
        }
        self.caret_on.set(true);
        let editor = self.obj();
        if !editor.has_focus() {
            return;
        }
        let weak = editor.downgrade();
        let source =
            glib::timeout_add_local(std::time::Duration::from_millis(BLINK_MS), move || {
                let Some(editor) = weak.upgrade() else {
                    return glib::ControlFlow::Break;
                };
                let imp = editor.imp();
                imp.caret_on.set(!imp.caret_on.get());
                editor.queue_draw();
                glib::ControlFlow::Continue
            });
        self.blink.replace(Some(source));
    }

    fn book_redraw(&self) {
        if self.pending_redraw.replace(true) {
            return;
        }
        let weak = self.obj().downgrade();
        glib::timeout_add_local_once(std::time::Duration::from_millis(40), move || {
            if let Some(editor) = weak.upgrade() {
                editor.imp().pending_redraw.set(false);
                editor.queue_draw();
            }
        });
    }

    /// The line of the document at the top of the view, with the part of
    /// it scrolled past as a fraction: what a Markdown preview follows.
    pub(crate) fn top_line(&self) -> f64 {
        let metrics = self.metrics();
        let (_, scroll_y) = self.scroll_offsets();
        let row = ((scroll_y - metrics.look.padding_y) / metrics.line_height).max(0.0);
        let whole = row.floor() as u64;
        if let Some(blocks) = self
            .wrap_columns(&metrics)
            .and_then(|columns| self.blocks(columns))
            && !blocks.is_empty()
        {
            // A block's lines share its rows: its first line, as far
            // through as its rows are.
            let block = blocks.at_row(whole);
            let first = blocks.first_row(block);
            let next = if block + 1 < blocks.len() {
                blocks.first_row(block + 1)
            } else {
                blocks.total()
            };
            let lines = if block + 1 < blocks.len() {
                blocks.first_line(block + 1) - blocks.first_line(block)
            } else {
                self.total_lines().saturating_sub(blocks.first_line(block))
            };
            let through = if next > first {
                (row - first as f64) / (next - first) as f64
            } else {
                0.0
            };
            return blocks.first_line(block) as f64 + through.clamp(0.0, 1.0) * lines as f64;
        }
        let line = self
            .state
            .borrow()
            .as_ref()
            .map_or(whole, |state| state.folds.line_at(whole));
        line as f64 + (row - whole as f64)
    }

    /// The first row in sight, and the lines on the rows from it.
    fn rows_in_sight(&self, metrics: &Metrics, height: f64) -> (u64, u64, u32) {
        let (_, scroll_y) = self.scroll_offsets();
        let first_row = ((scroll_y - metrics.look.padding_y) / metrics.line_height)
            .floor()
            .max(0.0) as u64;
        let rows = (height / metrics.line_height).ceil() as u32 + 2;
        let first_line = self
            .state
            .borrow()
            .as_ref()
            .map_or(first_row, |state| state.folds.line_at(first_row));
        (first_row, first_line, rows)
    }

    /// Forgets soft wrap's estimate: the text is other text now, which
    /// may have the revision the old text had.
    pub(crate) fn forget_lines(&self) {
        self.blocks.replace(None);
    }

    /// Soft wrap's estimate for `columns`, made again when the text, the
    /// columns or the folds change. None if the text is too large to
    /// count quickly, which then does not wrap.
    pub(crate) fn blocks(&self, columns: u32) -> Option<Blocks> {
        let (engine, view, folds) = {
            let state = self.state.borrow();
            let state = state.as_ref()?;
            (
                state.engine.clone(),
                state.view,
                state.folds.hidden().to_vec(),
            )
        };
        let revision = engine.borrow().viewport(view, 0, 0)?.revision;
        if let Some((made, made_columns, made_folds, blocks)) = self.blocks.borrow().as_ref()
            && *made == revision
            && *made_columns == columns
            && *made_folds == folds
        {
            return Some(blocks.clone());
        }
        let estimate = engine.borrow().row_estimate(view, columns, WRAP_BLOCK)?;
        let blocks = Blocks::new(estimate.block, &estimate.rows);
        self.blocks
            .replace(Some((revision, columns, folds, blocks.clone())));
        Some(blocks)
    }

    /// How many rows a line takes, wrapped at `columns`.
    fn rows_of(
        &self,
        metrics: &Metrics,
        viewport: &Viewport,
        line: &ViewLine,
        columns: u32,
    ) -> u64 {
        if line.long {
            return line.length.div_ceil(u64::from(columns)).max(1);
        }
        let layout = self.line_layout(metrics, viewport.text(line), Some(columns));
        u64::try_from(layout.line_count()).unwrap_or(1).max(1)
    }

    /// The wrapped lines from the one that holds content row `row` on:
    /// each line's number and the row it starts on, until `rows` rows
    /// are covered.
    fn wrapped_from(
        &self,
        metrics: &Metrics,
        columns: u32,
        blocks: &Blocks,
        row: u64,
        rows: u64,
    ) -> Vec<(u64, u64, u64)> {
        let Some((engine, view)) = self
            .state
            .borrow()
            .as_ref()
            .map(|state| (state.engine.clone(), state.view))
        else {
            return Vec::new();
        };
        let mut block = blocks.at_row(row);
        let mut placed = Vec::new();
        let engine = engine.borrow();
        while block < blocks.len() {
            let first = blocks.first_line(block);
            let mut at = blocks.first_row(block);
            let Some(viewport) = engine.viewport(view, first, blocks.block) else {
                break;
            };
            for line in viewport
                .lines
                .iter()
                .take_while(|line| line.number < first + u64::from(blocks.block))
            {
                let taken = self.rows_of(metrics, &viewport, line, columns);
                if at + taken > row {
                    placed.push((line.number, at, taken));
                }
                at += taken;
                if at >= row + rows {
                    return placed;
                }
            }
            block += 1;
        }
        placed
    }

    /// The content row a line starts on, wrapped at `columns`.
    fn wrapped_row_of(&self, metrics: &Metrics, columns: u32, blocks: &Blocks, line: u64) -> u64 {
        let Some((engine, view)) = self
            .state
            .borrow()
            .as_ref()
            .map(|state| (state.engine.clone(), state.view))
        else {
            return 0;
        };
        let block = blocks.of_line(line);
        let first = blocks.first_line(block);
        let mut at = blocks.first_row(block);
        let engine = engine.borrow();
        if let Some(viewport) = engine.viewport(view, first, blocks.block) {
            for shown in viewport
                .lines
                .iter()
                .take_while(|shown| shown.number < line)
            {
                at += self.rows_of(metrics, &viewport, shown, columns);
            }
        }
        at
    }

    fn draw_wrapped(
        &self,
        snapshot: &gtk::Snapshot,
        metrics: &Metrics,
        columns: u32,
        blocks: &Blocks,
    ) {
        let editor = self.obj();
        let height = f64::from(editor.height());
        let (_, scroll_y) = self.scroll_offsets();
        let first_row = ((scroll_y - metrics.look.padding_y) / metrics.line_height)
            .floor()
            .max(0.0) as u64;
        let rows = (height / metrics.line_height).ceil() as u64 + 2;
        let placed = self.wrapped_from(metrics, columns, blocks, first_row, rows);
        let guard = self.state.borrow();
        let Some(state) = guard.as_ref() else { return };
        let engine = state.engine.borrow();
        let Some(&(first_line, _, _)) = placed.first() else {
            return;
        };
        let Some(viewport) = engine.viewport_for(
            state.scope,
            state.view,
            first_line,
            u32::try_from(placed.len()).unwrap_or(u32::MAX),
        ) else {
            return;
        };
        if viewport.pending {
            self.book_redraw();
        }
        let gutter = metrics.gutter_width(viewport.total_lines);
        let left = gutter + metrics.look.padding_x;
        let width = f64::from(editor.width());
        snapshot.push_clip(&rect(gutter, 0.0, (width - gutter).max(0.0), height));
        let mut gutter_rows = Vec::with_capacity(placed.len());
        for (line, &(number, at, taken)) in viewport.lines.iter().zip(&placed) {
            debug_assert_eq!(line.number, number);
            let top = metrics.look.padding_y + at as f64 * metrics.line_height - scroll_y;
            gutter_rows.push(top);
            if line.long {
                // A screen's worth of slices, a row each.
                for piece_row in 0..taken {
                    let y = top + piece_row as f64 * metrics.line_height;
                    if y + metrics.line_height < 0.0 || y > height {
                        continue;
                    }
                    let Some(slice) = engine.line_slice(
                        state.view,
                        line.number,
                        piece_row * u64::from(columns),
                        columns,
                    ) else {
                        continue;
                    };
                    let Some(piece) = slice.lines.first() else {
                        continue;
                    };
                    let row = Row {
                        top: y,
                        left,
                        text: slice.text(piece),
                        start: piece.start,
                        viewport: &slice,
                        line: piece,
                        columns: None,
                    };
                    self.draw_line(snapshot, state, metrics, &row);
                }
                continue;
            }
            let row = Row {
                top,
                left,
                text: viewport.text(line),
                start: 0,
                viewport: &viewport,
                line,
                columns: Some(columns),
            };
            self.draw_line(snapshot, state, metrics, &row);
        }
        snapshot.pop();
        self.draw_gutter_rows(snapshot, state, metrics, &viewport, &gutter_rows, height);
    }

    /// Asks the engine for flow's marks again, if they have moved on.
    fn refresh_tints(&self) {
        let Some((engine, doc)) = self
            .state
            .borrow()
            .as_ref()
            .map(|state| (state.engine.clone(), state.doc))
        else {
            return;
        };
        let since = self.tints.borrow().revision;
        let Ok(listed) = engine.run(
            "marks.list",
            serde_json::json!({ "doc": doc, "since": since }),
        ) else {
            return;
        };
        if listed.get("unchanged").and_then(serde_json::Value::as_bool) == Some(true) {
            return;
        }
        let mut tints = self.tints.borrow_mut();
        tints.revision = listed.get("revision").and_then(serde_json::Value::as_u64);
        tints.lines.clear();
        tints.features = drift_shell::features::marks_by_line(&listed, crate::flow::OWNER);
        for mark in listed
            .get("marks")
            .and_then(serde_json::Value::as_array)
            .into_iter()
            .flatten()
        {
            if mark.get("owner").and_then(serde_json::Value::as_str) != Some(crate::flow::OWNER) {
                continue;
            }
            let Some(line) = mark.get("line").and_then(serde_json::Value::as_u64) else {
                continue;
            };
            let note = mark
                .get("note")
                .and_then(serde_json::Value::as_str)
                .unwrap_or("");
            let mut words = note.split(' ');
            let Some(kind) = words.next().and_then(StepKind::from_word) else {
                continue;
            };
            let now = words.next() == Some("now");
            let entry = tints.lines.entry(line).or_insert((kind, now));
            entry.1 |= now;
        }
    }

    /// A feature's mark of `line`, if it has one.
    pub(crate) fn feature_mark(&self, line: u64) -> Option<drift_shell::features::Mark> {
        self.tints.borrow().features.get(&line).cloned()
    }

    /// Flow's step on `line`, if its open path passes through it.
    fn tint(&self, line: u64) -> Option<(StepKind, bool)> {
        self.tints.borrow().lines.get(&line).copied()
    }

    fn draw(&self, snapshot: &gtk::Snapshot) {
        let editor = self.obj();
        let width = f64::from(editor.width());
        let height = f64::from(editor.height());
        let metrics = self.metrics();
        if let Some(columns) = self.wrap_columns(&metrics)
            && let Some(blocks) = self.blocks(columns)
        {
            self.draw_wrapped(snapshot, &metrics, columns, &blocks);
            return;
        }
        let (first_row, first_line, rows) = self.rows_in_sight(&metrics, height);
        let (scroll_x, scroll_y) = self.scroll_offsets();
        let guard = self.state.borrow();
        let Some(state) = guard.as_ref() else { return };
        // The window draws the background under every pane, as clear as
        // `appearance.background_opacity` says.
        let engine = state.engine.borrow();
        let Some(viewport) = engine.viewport_for(state.scope, state.view, first_line, rows) else {
            return;
        };
        if viewport.pending {
            self.book_redraw();
        }
        let gutter = metrics.gutter_width(viewport.total_lines);
        let text_left = gutter + metrics.look.padding_x;
        let mut widest = state.widest;
        // How many characters fit across, for slicing long lines.
        let columns_in_sight =
            ((width - text_left) / metrics.char_width).ceil().max(1.0) as u32 + 2;
        let first_column = ((scroll_x / metrics.char_width).floor().max(0.0)) as u64;

        // The text, clipped to the right of the line numbers.
        snapshot.push_clip(&rect(gutter, 0.0, (width - gutter).max(0.0), height));
        for (index, line) in viewport.lines.iter().enumerate() {
            let top = metrics.look.padding_y
                + (first_row + index as u64) as f64 * metrics.line_height
                - scroll_y;
            if line.long {
                widest = widest.max(line.length as f64 * metrics.char_width);
                let Some(slice) =
                    engine.line_slice(state.view, line.number, first_column, columns_in_sight)
                else {
                    continue;
                };
                let Some(piece) = slice.lines.first() else {
                    continue;
                };
                let row = Row {
                    top,
                    left: text_left - scroll_x + piece.start as f64 * metrics.char_width,
                    text: slice.text(piece),
                    start: piece.start,
                    viewport: &slice,
                    line: piece,
                    columns: None,
                };
                self.draw_line(snapshot, state, &metrics, &row);
            } else {
                let row = Row {
                    top,
                    left: text_left - scroll_x,
                    text: viewport.text(line),
                    start: 0,
                    viewport: &viewport,
                    line,
                    columns: None,
                };
                let drawn = self.draw_line(snapshot, state, &metrics, &row);
                widest = widest.max(drawn);
            }
        }
        snapshot.pop();

        self.draw_gutter(snapshot, state, &metrics, &viewport, first_row, height);
        drop(engine);
        let grew = widest > state.widest;
        drop(guard);
        if grew {
            if let Some(state) = self.state.borrow_mut().as_mut() {
                state.widest = widest;
            }
            let weak = editor.downgrade();
            glib::idle_add_local_once(move || {
                if let Some(editor) = weak.upgrade() {
                    editor.imp().configure_adjustments();
                }
            });
        }
    }

    /// Draws one line, or one slice of one: marks, selections, text,
    /// squiggles, carets. Answers how wide the text is.
    fn draw_line(
        &self,
        snapshot: &gtk::Snapshot,
        state: &State,
        metrics: &Metrics,
        row: &Row<'_>,
    ) -> f64 {
        let theme = &state.theme;
        let overlay = theme.color(Accent::Overlay.source());
        let (top, left, text) = (row.top, row.left, row.text);
        let layout = self.line_layout(metrics, text, row.columns);
        let attributes = pango::AttrList::new();
        for style in row.viewport.styles(row.line) {
            let role = state.engine.role(style.role);
            let start = byte_of_column(text, style.start) as u32;
            let end = byte_of_column(text, style.end) as u32;
            let color = theme.role_color(role);
            let mut attribute = pango::AttrColor::new_foreground(
                u16::from(color.r) * 257,
                u16::from(color.g) * 257,
                u16::from(color.b) * 257,
            );
            attribute.set_start_index(start);
            attribute.set_end_index(end);
            attributes.insert(attribute);
            if role_is_bold(role) {
                let mut bold = pango::AttrInt::new_weight(pango::Weight::Bold);
                bold.set_start_index(start);
                bold.set_end_index(end);
                attributes.insert(bold);
            }
            if theme.role_is_italic(role) {
                let mut italic = pango::AttrInt::new_style(pango::Style::Italic);
                italic.set_start_index(start);
                italic.set_end_index(end);
                attributes.insert(italic);
            }
        }
        // The name a click with Ctrl goes to the definition of: in the
        // link color, underlined.
        if let Some((line, start, end)) = self.link.get()
            && line == row.line.number
            && end > row.start
        {
            let start = byte_of_column(
                text,
                u32::try_from(start.saturating_sub(row.start)).unwrap_or(u32::MAX),
            ) as u32;
            let end =
                byte_of_column(text, u32::try_from(end - row.start).unwrap_or(u32::MAX)) as u32;
            let color = theme.role_color("link");
            let (r, g, b) = (
                u16::from(color.r) * 257,
                u16::from(color.g) * 257,
                u16::from(color.b) * 257,
            );
            let mut foreground = pango::AttrColor::new_foreground(r, g, b);
            let mut under = pango::AttrInt::new_underline(pango::Underline::Single);
            let mut under_color = pango::AttrColor::new_underline_color(r, g, b);
            for attribute in [&mut foreground, &mut under_color] {
                attribute.set_start_index(start);
                attribute.set_end_index(end);
            }
            under.set_start_index(start);
            under.set_end_index(end);
            attributes.insert(foreground);
            attributes.insert(under);
            attributes.insert(under_color);
        }
        layout.set_attributes(Some(&attributes));
        let line_height = metrics.line_height;
        let pieces = |start: u32, end: u32| {
            self.pieces(&layout, text, start, end)
                .into_iter()
                .map(move |(x0, x1, at)| (left + x0, left + x1, top + at as f64 * line_height))
        };

        // Flow's open path: the line tinted across in the color of what
        // its step is, the step the list is on more strongly.
        if row.start == 0
            && let Some((kind, now)) = self.tint(row.line.number)
        {
            let rows = f64::from(layout.pixel_size().1.max(1)) / line_height;
            let tall = rows.round().max(1.0) * line_height;
            let width = f64::from(self.obj().width());
            fill_alpha(
                snapshot,
                step_color(theme, kind),
                if now { 0.22 } else { 0.09 },
                0.0,
                top,
                width,
                tall,
            );
        }
        // Marks under the text: what is being looked for, the bracket.
        for mark in row.viewport.marks(row.line) {
            for (x0, x1, y) in pieces(mark.start, mark.end) {
                match mark.kind {
                    MARK_BRACKET => outline(snapshot, overlay, x0, y, x1 - x0, line_height),
                    MARK_KEPT => {
                        fill_alpha(
                            snapshot,
                            theme.palette[4],
                            0.10,
                            x0,
                            y,
                            x1 - x0,
                            line_height,
                        );
                    }
                    kind if (MARK_FOUND..MARK_ERROR).contains(&kind) => {
                        let color = if kind == MARK_FOUND {
                            theme.palette[3]
                        } else {
                            theme.palette[usize::from(kind % 6) + 1]
                        };
                        fill_alpha(snapshot, color, 0.30, x0, y, x1 - x0, line_height);
                    }
                    // What servers found is drawn over the text, below.
                    _ => {}
                }
            }
        }
        // Selections.
        for span in row.viewport.selections(row.line) {
            let all: Vec<_> = pieces(span.start, span.end).collect();
            let count = all.len();
            for (index, (x0, mut x1, y)) in all.into_iter().enumerate() {
                if span.through_line_end && index + 1 == count {
                    x1 += metrics.char_width * 0.6;
                }
                fill(
                    snapshot,
                    theme.selection_background,
                    x0,
                    y,
                    (x1 - x0).max(0.0),
                    line_height,
                );
            }
        }
        // The text.
        snapshot.save();
        snapshot.translate(&graphene::Point::new(
            left as f32,
            (top + metrics.text_offset) as f32,
        ));
        snapshot.append_layout(&layout, &rgba(theme.foreground, 1.0));
        snapshot.restore();
        let width = f64::from(layout.pixel_size().0);
        // A folded line ends in dots, which unfold it when clicked.
        if row.line.fold == FOLD_FOLDED && row.start == 0 {
            let dots = self.layout(metrics, " \u{22ef} ");
            let end = u32::try_from(row.line.length).unwrap_or(u32::MAX);
            let (end_x, end_row) = self.place_of(metrics, &layout, text, end);
            let top = top + end_row as f64 * line_height;
            let x = left + end_x + metrics.char_width;
            let (dots_width, _) = dots.pixel_size();
            let bounds = gtk::gsk::RoundedRect::from_rect(
                rect(x, top + 2.0, f64::from(dots_width), line_height - 4.0),
                3.0,
            );
            snapshot.push_rounded_clip(&bounds);
            fill(
                snapshot,
                theme.foreground.mixed(theme.background, 0.8),
                x,
                top,
                f64::from(dots_width),
                line_height,
            );
            snapshot.pop();
            snapshot.save();
            snapshot.translate(&graphene::Point::new(
                x as f32,
                (top + metrics.text_offset) as f32,
            ));
            snapshot.append_layout(&dots, &rgba(theme.foreground, 0.8));
            snapshot.restore();
        }
        // Squiggles for what language servers found.
        for mark in row.viewport.marks(row.line) {
            let color = match mark.kind {
                MARK_ERROR => theme.palette[1],
                MARK_WARNING => theme.palette[3],
                MARK_INFO | MARK_HINT => theme.palette[4],
                _ => continue,
            };
            for (x0, x1, y) in pieces(mark.start, mark.end) {
                fill(
                    snapshot,
                    color,
                    x0,
                    y + line_height - 2.0,
                    (x1 - x0).max(metrics.char_width),
                    1.5,
                );
            }
        }
        // Carets.
        let focused = self.obj().has_focus();
        if self.caret_on.get() || !focused {
            let alpha = if focused { 1.0 } else { 0.45 };
            let cell = metrics.char_width.max(1.0);
            for caret in row.viewport.carets(row.line) {
                let (x, at) = self.place_of(metrics, &layout, text, caret.column);
                let (x, top) = (left + x, top + at as f64 * line_height);
                match metrics.look.cursor {
                    Cursor::Bar => {
                        fill_alpha(
                            snapshot,
                            theme.cursor,
                            alpha,
                            x - 1.0,
                            top,
                            2.0,
                            line_height,
                        );
                    }
                    Cursor::Block => fill_alpha(
                        snapshot,
                        theme.cursor,
                        alpha * 0.45,
                        x,
                        top,
                        cell,
                        line_height,
                    ),
                    Cursor::Underline => fill_alpha(
                        snapshot,
                        theme.cursor,
                        alpha,
                        x,
                        top + line_height - 2.0,
                        cell,
                        2.0,
                    ),
                    Cursor::BlockHollow => {
                        outline(snapshot, theme.cursor, x, top, cell, line_height)
                    }
                }
            }
        }
        width
    }

    /// The line numbers, the fold marks, and git's marks beside lines.
    fn draw_gutter(
        &self,
        snapshot: &gtk::Snapshot,
        state: &State,
        metrics: &Metrics,
        viewport: &Viewport,
        first_row: u64,
        height: f64,
    ) {
        let (_, scroll_y) = self.scroll_offsets();
        let tops: Vec<f64> = (0..viewport.lines.len())
            .map(|index| {
                metrics.look.padding_y + (first_row + index as u64) as f64 * metrics.line_height
                    - scroll_y
            })
            .collect();
        self.draw_gutter_rows(snapshot, state, metrics, viewport, &tops, height);
    }

    /// The margin, for lines whose rows start at `tops`.
    fn draw_gutter_rows(
        &self,
        snapshot: &gtk::Snapshot,
        state: &State,
        metrics: &Metrics,
        viewport: &Viewport,
        tops: &[f64],
        _height: f64,
    ) {
        let theme = &state.theme;
        let gutter = metrics.gutter_width(viewport.total_lines);
        let subtext = theme.color(Accent::Subtext.source());
        let hovering = self.hover_gutter.get();
        for (line, &top) in viewport.lines.iter().zip(tops) {
            let current = line.number == viewport.primary_line;
            let number = self.layout(metrics, &(line.number + 1).to_string());
            let number_width = f64::from(number.pixel_size().0);
            let x = metrics.numbers_right() - number_width;
            snapshot.save();
            snapshot.translate(&graphene::Point::new(
                x as f32,
                (top + metrics.text_offset) as f32,
            ));
            let color = if current {
                theme.foreground
            } else {
                subtext.mixed(theme.background, 0.35)
            };
            snapshot.append_layout(&number, &rgba(color, 1.0));
            snapshot.restore();
            // The fold mark: always for a fold, and for what could be
            // folded while the pointer is over the margin.
            let mark = match line.fold {
                FOLD_FOLDED => Some("\u{203a}"),
                FOLD_CAN if hovering => Some("\u{2335}"),
                _ => None,
            };
            if let Some(mark) = mark {
                let glyph = self.layout(metrics, mark);
                let (glyph_width, _) = glyph.pixel_size();
                let x = metrics.fold_center() - f64::from(glyph_width) / 2.0;
                snapshot.save();
                snapshot.translate(&graphene::Point::new(
                    x as f32,
                    (top + metrics.text_offset) as f32,
                ));
                snapshot.append_layout(&glyph, &rgba(subtext, 1.0));
                snapshot.restore();
            }
            // Flow's dot beside a line its open path passes through.
            if let Some((kind, now)) = self.tint(line.number) {
                let size = if now { 7.0 } else { 5.0 };
                let bounds = gtk::gsk::RoundedRect::from_rect(
                    rect(3.0, top + (metrics.line_height - size) / 2.0, size, size),
                    (size / 2.0) as f32,
                );
                snapshot.push_rounded_clip(&bounds);
                fill(
                    snapshot,
                    step_color(theme, kind),
                    3.0,
                    top,
                    size,
                    metrics.line_height,
                );
                snapshot.pop();
            } else if let Some(mark) = self.feature_mark(line.number) {
                // A feature's dot, in the first row of the line.
                let size = 6.0;
                let bounds = gtk::gsk::RoundedRect::from_rect(
                    rect(3.0, top + (metrics.line_height - size) / 2.0, size, size),
                    (size / 2.0) as f32,
                );
                snapshot.push_rounded_clip(&bounds);
                fill(
                    snapshot,
                    drift_shell::theme::Rgb::parse(mark.drawn()).unwrap_or(theme.foreground),
                    3.0,
                    top,
                    size,
                    metrics.line_height,
                );
                snapshot.pop();
            }
            // Git's mark beside the line.
            let change = match line.change {
                drift_kernel::CHANGE_ADDED => Some(theme.palette[2]),
                drift_kernel::CHANGE_MODIFIED => Some(theme.palette[4]),
                drift_kernel::CHANGE_REMOVED => Some(theme.palette[1]),
                _ => None,
            };
            if let Some(color) = change {
                let (y, tall) = if line.change == drift_kernel::CHANGE_REMOVED {
                    (top - 1.5, 3.0)
                } else {
                    (top, metrics.line_height)
                };
                fill(
                    snapshot,
                    color,
                    gutter - metrics.char_width * 0.6,
                    y,
                    2.0,
                    tall,
                );
            }
        }
    }

    /// The line beside a point in the margin, if the point is in it.
    pub(crate) fn gutter_line_at(&self, x: f64, y: f64) -> Option<u64> {
        let metrics = self.metrics();
        if x >= metrics.gutter_width(self.total_lines()) {
            return None;
        }
        self.place_at(metrics.gutter_width(self.total_lines()), y)
            .map(|(line, _)| line)
    }

    /// Whether the pointer is over the margin, which shows what can fold.
    pub(crate) fn set_hover_gutter(&self, over: bool) {
        if self.hover_gutter.replace(over) != over {
            self.obj().queue_draw();
        }
    }

    /// The place in the document at a point in the widget: line and column.
    pub(crate) fn place_at(&self, x: f64, y: f64) -> Option<(u64, u32)> {
        let metrics = self.metrics();
        let (scroll_x, scroll_y) = self.scroll_offsets();
        let (view, engine) = {
            let state = self.state.borrow();
            let state = state.as_ref()?;
            (state.view, state.engine.clone())
        };
        let across = (x + scroll_x - self.text_left(&metrics)).max(0.0);
        if let Some(columns) = self.wrap_columns(&metrics)
            && let Some(blocks) = self.blocks(columns)
        {
            let row = ((y + scroll_y - metrics.look.padding_y) / metrics.line_height)
                .floor()
                .max(0.0) as u64;
            let row = row.min(blocks.total().saturating_sub(1));
            let (line, at, _) = *self
                .wrapped_from(&metrics, columns, &blocks, row, 1)
                .first()?;
            return self
                .wrapped_column_at(&metrics, columns, line, Some(row - at), across)
                .map(|(line, column, _)| (line, column));
        }
        let rows = self.total_rows();
        let row = ((y + scroll_y - metrics.look.padding_y) / metrics.line_height).floor();
        let row = (row.max(0.0) as u64).min(rows.saturating_sub(1));
        let line = self
            .state
            .borrow()
            .as_ref()
            .map_or(row, |state| state.folds.line_at(row));
        let across = (x + scroll_x - self.text_left(&metrics)).max(0.0);
        let (line, long, text) = {
            let engine = engine.borrow();
            let viewport = engine.viewport(view, line, 1)?;
            let first = viewport.lines.first()?;
            (first.number, first.long, viewport.text(first).to_owned())
        };
        if long {
            let column = (across / metrics.char_width).round() as u64;
            return Some((line, u32::try_from(column).unwrap_or(u32::MAX)));
        }
        let layout = self.layout(&metrics, &text);
        let (_, index, trailing) = layout.xy_to_index((across * f64::from(pango::SCALE)) as i32, 0);
        let mut byte = usize::try_from(index).unwrap_or(0);
        if trailing > 0 {
            byte += text[byte..]
                .chars()
                .take(usize::try_from(trailing).unwrap_or(0))
                .map(char::len_utf8)
                .sum::<usize>();
        }
        Some((line, column_of_byte(&text, byte)))
    }
}

/// The color of a flow step of `kind`: as the Mac's, a source in the
/// warning color, a hop in the caret's, a sink in the error color.
pub(crate) fn step_color(theme: &drift_shell::theme::ThemeColors, kind: StepKind) -> Rgb {
    match kind {
        StepKind::Source => theme.palette[3],
        StepKind::Hop => theme.cursor,
        StepKind::Sink => theme.palette[1],
    }
}

fn rect(x: f64, y: f64, width: f64, height: f64) -> graphene::Rect {
    graphene::Rect::new(x as f32, y as f32, width as f32, height as f32)
}

pub(crate) fn rgba(color: Rgb, alpha: f32) -> gdk::RGBA {
    let (r, g, b) = color.fractions();
    gdk::RGBA::new(r, g, b, alpha)
}

fn fill(snapshot: &gtk::Snapshot, color: Rgb, x: f64, y: f64, width: f64, height: f64) {
    fill_alpha(snapshot, color, 1.0, x, y, width, height);
}

fn fill_alpha(
    snapshot: &gtk::Snapshot,
    color: Rgb,
    alpha: f32,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
) {
    snapshot.append_color(&rgba(color, alpha), &rect(x, y, width, height));
}

fn outline(snapshot: &gtk::Snapshot, color: Rgb, x: f64, y: f64, width: f64, height: f64) {
    let bounds = gtk::gsk::RoundedRect::from_rect(rect(x, y, width, height), 2.0);
    let color = rgba(color, 1.0);
    snapshot.append_border(&bounds, &[1.0; 4], &[color, color, color, color]);
}
