//! The editor widget's GObject half: scrolling, drawing, the caret's blink.

use std::cell::{Cell, RefCell};

use drift_kernel::{
    MARK_BRACKET, MARK_ERROR, MARK_FOUND, MARK_HINT, MARK_INFO, MARK_KEPT, MARK_WARNING,
};
use drift_shell::columns::{byte_of_column, column_of_byte};
use drift_shell::theme::{Accent, Rgb, role_is_bold, role_is_italic};
use gtk::glib::Properties;
use gtk::prelude::*;
use gtk::subclass::prelude::*;
use gtk::{gdk, glib, graphene, pango};

use super::metrics::{Look, Metrics};
use super::{Listeners, State};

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
    pub(crate) im: RefCell<Option<gtk::IMMulticontext>>,
    metrics: RefCell<Option<Metrics>>,
    /// Whether the caret is drawn in this half of its blink.
    caret_on: Cell<bool>,
    blink: RefCell<Option<glib::SourceId>>,
    /// A redraw is booked because the colors were still coming.
    pending_redraw: Cell<bool>,
    /// Lines last drawn: their numbers and text, for turning a point into a place.
    pub(crate) drawn: RefCell<Vec<(u64, String)>>,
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
            im: RefCell::default(),
            metrics: RefCell::default(),
            caret_on: Cell::new(true),
            blink: RefCell::default(),
            pending_redraw: Cell::new(false),
            drawn: RefCell::default(),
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
    }

    fn snapshot(&self, snapshot: &gtk::Snapshot) {
        self.draw(snapshot);
    }
}

impl ScrollableImpl for EditorView {}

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

    pub(crate) fn metrics(&self) -> Metrics {
        if let Some(metrics) = self.metrics.borrow().as_ref() {
            return metrics.clone();
        }
        let metrics = Metrics::measure(&self.obj().pango_context(), &Look::default());
        self.metrics.replace(Some(metrics.clone()));
        metrics
    }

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

    /// Sets the scroll bars' ranges from the document's size and the view's.
    pub(crate) fn configure_adjustments(&self) {
        let editor = self.obj();
        let width = f64::from(editor.width());
        let height = f64::from(editor.height());
        if self.state.borrow().is_none() {
            return;
        }
        let metrics = self.metrics();
        let lines = self.total_lines();
        if let Some(adjustment) = self.vadjustment.borrow().as_ref() {
            // The last line can be scrolled up to the top, less a few rows.
            let content = metrics.look.padding_y * 2.0
                + lines as f64 * metrics.line_height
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
            let gutter = metrics.gutter_width(lines);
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

    /// The caret's place on the screen of `column` in `text`, before scrolling.
    pub(crate) fn x_of(&self, layout: &pango::Layout, text: &str, column: u32) -> f64 {
        let byte = byte_of_column(text, column);
        let position = layout.index_to_pos(i32::try_from(byte).unwrap_or(i32::MAX));
        f64::from(position.x()) / f64::from(pango::SCALE)
    }

    /// Scrolls so the primary caret is in sight.
    pub(crate) fn scroll_to_caret(&self) {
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
        if let Some(adjustment) = self.vadjustment.borrow().as_ref() {
            let top = metrics.look.padding_y + line as f64 * metrics.line_height;
            let page = adjustment.page_size();
            let margin = metrics.line_height;
            if top - margin < adjustment.value() {
                adjustment.set_value((top - margin).max(0.0));
            } else if top + metrics.line_height + margin > adjustment.value() + page {
                adjustment.set_value(top + metrics.line_height + margin - page);
            }
        }
        let text = {
            let engine = engine.borrow();
            engine.viewport(view, line, 1).and_then(|viewport| {
                viewport
                    .lines
                    .first()
                    .filter(|first| first.number == line && !first.long)
                    .map(|first| viewport.text(first).to_owned())
            })
        };
        if let (Some(text), Some(adjustment)) = (text, self.hadjustment.borrow().as_ref()) {
            let layout = self.layout(&metrics, &text);
            let x = self.x_of(&layout, &text, column);
            let width = f64::from(layout.pixel_size().0);
            if let Some(state) = self.state.borrow_mut().as_mut() {
                state.widest = state.widest.max(width);
            }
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

    fn draw(&self, snapshot: &gtk::Snapshot) {
        let editor = self.obj();
        let width = f64::from(editor.width());
        let height = f64::from(editor.height());
        let guard = self.state.borrow();
        let Some(state) = guard.as_ref() else { return };
        let theme = &state.theme;
        let metrics = self.metrics();
        let (scroll_x, scroll_y) = self.scroll_offsets();
        fill(snapshot, theme.background, 0.0, 0.0, width, height);

        let first_row = ((scroll_y - metrics.look.padding_y) / metrics.line_height)
            .floor()
            .max(0.0) as u64;
        let rows = (height / metrics.line_height).ceil() as u32 + 2;
        let engine = state.engine.borrow();
        let Some(viewport) = engine.viewport(state.view, first_row, rows) else {
            return;
        };
        if viewport.pending {
            self.book_redraw();
        }
        let gutter = metrics.gutter_width(viewport.total_lines);
        let text_left = gutter + metrics.look.padding_x;
        let focused = editor.has_focus();
        let subtext = theme.color(Accent::Subtext.source());
        let overlay = theme.color(Accent::Overlay.source());
        let mut drawn = Vec::with_capacity(viewport.lines.len());
        let mut widest = state.widest;

        // The text, clipped to the right of the line numbers.
        snapshot.push_clip(&rect(gutter, 0.0, (width - gutter).max(0.0), height));
        for (index, line) in viewport.lines.iter().enumerate() {
            let top = metrics.look.padding_y
                + (first_row + index as u64) as f64 * metrics.line_height
                - scroll_y;
            let text = if line.long { "" } else { viewport.text(line) };
            let layout = self.layout(&metrics, text);
            let attributes = pango::AttrList::new();
            for style in viewport.styles(line) {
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
                if role_is_italic(role) {
                    let mut italic = pango::AttrInt::new_style(pango::Style::Italic);
                    italic.set_start_index(start);
                    italic.set_end_index(end);
                    attributes.insert(italic);
                }
            }
            layout.set_attributes(Some(&attributes));
            let left = text_left - scroll_x;

            // Marks under the text: what is being looked for, the bracket.
            for mark in viewport.marks(line) {
                let x0 = left + self.x_of(&layout, text, mark.start);
                let x1 = left + self.x_of(&layout, text, mark.end);
                match mark.kind {
                    MARK_BRACKET => {
                        outline(snapshot, overlay, x0, top, x1 - x0, metrics.line_height)
                    }
                    MARK_KEPT => {}
                    kind if (MARK_FOUND..MARK_ERROR).contains(&kind) => {
                        fill_alpha(
                            snapshot,
                            theme.palette[3],
                            0.30,
                            x0,
                            top,
                            x1 - x0,
                            metrics.line_height,
                        );
                    }
                    // What servers found is drawn over the text, below.
                    _ => {}
                }
            }
            // Selections.
            for span in viewport.selections(line) {
                let x0 = left + self.x_of(&layout, text, span.start);
                let mut x1 = left + self.x_of(&layout, text, span.end);
                if span.through_line_end {
                    x1 += metrics.char_width * 0.6;
                }
                fill(
                    snapshot,
                    theme.selection_background,
                    x0,
                    top,
                    (x1 - x0).max(0.0),
                    metrics.line_height,
                );
            }
            // The text.
            snapshot.save();
            snapshot.translate(&graphene::Point::new(
                left as f32,
                (top + metrics.text_offset) as f32,
            ));
            snapshot.append_layout(&layout, &rgba(theme.foreground, 1.0));
            snapshot.restore();
            // Squiggles for what language servers found.
            for mark in viewport.marks(line) {
                let color = match mark.kind {
                    MARK_ERROR => theme.palette[1],
                    MARK_WARNING => theme.palette[3],
                    MARK_INFO | MARK_HINT => theme.palette[4],
                    _ => continue,
                };
                let x0 = left + self.x_of(&layout, text, mark.start);
                let x1 = left + self.x_of(&layout, text, mark.end);
                fill(
                    snapshot,
                    color,
                    x0,
                    top + metrics.line_height - 2.0,
                    (x1 - x0).max(metrics.char_width),
                    1.5,
                );
            }
            // Carets.
            if self.caret_on.get() || !focused {
                for caret in viewport.carets(line) {
                    let x = left + self.x_of(&layout, text, caret.column);
                    let alpha = if focused { 1.0 } else { 0.45 };
                    fill_alpha(
                        snapshot,
                        theme.cursor,
                        alpha,
                        x - 1.0,
                        top,
                        2.0,
                        metrics.line_height,
                    );
                }
            }
            if line.long {
                let note = self.layout(&metrics, "(a long line: L1 draws it in slices)");
                snapshot.save();
                snapshot.translate(&graphene::Point::new(
                    left as f32,
                    (top + metrics.text_offset) as f32,
                ));
                snapshot.append_layout(&note, &rgba(overlay, 1.0));
                snapshot.restore();
            }
            widest = widest.max(f64::from(layout.pixel_size().0));
            drawn.push((line.number, text.to_owned()));
        }
        snapshot.pop();

        // The line numbers.
        fill(snapshot, theme.background, 0.0, 0.0, gutter, height);
        for (index, line) in viewport.lines.iter().enumerate() {
            let top = metrics.look.padding_y
                + (first_row + index as u64) as f64 * metrics.line_height
                - scroll_y;
            let current = line.number == viewport.primary_line;
            let number = self.layout(&metrics, &(line.number + 1).to_string());
            let number_width = f64::from(number.pixel_size().0);
            let x = gutter - metrics.char_width * 1.5 - number_width;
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
            // Git's mark beside the line.
            let change = match line.change {
                drift_kernel::CHANGE_ADDED => Some(theme.palette[2]),
                drift_kernel::CHANGE_MODIFIED => Some(theme.palette[4]),
                drift_kernel::CHANGE_REMOVED => Some(theme.palette[1]),
                _ => None,
            };
            if let Some(color) = change {
                fill(
                    snapshot,
                    color,
                    gutter - metrics.char_width * 0.6,
                    top,
                    2.0,
                    metrics.line_height,
                );
            }
        }
        drop(engine);
        let grew = widest > state.widest;
        drop(guard);
        self.drawn.replace(drawn);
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

    /// The place in the document at a point in the widget: line and column.
    pub(crate) fn place_at(&self, x: f64, y: f64) -> Option<(u64, u32)> {
        let metrics = self.metrics();
        let (scroll_x, scroll_y) = self.scroll_offsets();
        let (view, engine) = {
            let state = self.state.borrow();
            let state = state.as_ref()?;
            (state.view, state.engine.clone())
        };
        let total = self.total_lines();
        let row = ((y + scroll_y - metrics.look.padding_y) / metrics.line_height).floor();
        let row = (row.max(0.0) as u64).min(total.saturating_sub(1));
        let (line, text) = {
            let engine = engine.borrow();
            let viewport = engine.viewport(view, row, 1)?;
            let first = viewport.lines.first()?;
            (first.number, viewport.text(first).to_owned())
        };
        let layout = self.layout(&metrics, &text);
        let across = (x + scroll_x - self.text_left(&metrics)).max(0.0);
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
