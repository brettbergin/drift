//! The flow list down the side: each path a row, the steps of each that is
//! open under it, source at the top and sink at the bottom, each with how
//! it was worked out and its line of code. The arrows move, Left and Right
//! close and open a path, Space opens or closes it, Return on a step goes
//! to it, and Escape gives the editor the keyboard. A right-click offers
//! what can be done to a path.

use std::cell::{Cell, RefCell};
use std::path::Path;

use adw::prelude::*;
use gtk::{gdk, gio, glib, graphene};

use drift_shell::arch;
use drift_shell::flow::{FlowList, Row, Section, StepKind, Verdict};

/// What the panel tells flow.
pub struct Handlers {
    /// The selection moved to this row.
    pub selected: Box<dyn Fn(usize)>,
    /// Return, or a click, on this row.
    pub activated: Box<dyn Fn(usize)>,
    /// Right opens the path the selection is in (true), Left closes it.
    pub open: Box<dyn Fn(bool)>,
    /// Space on this row: opens or closes its path.
    pub toggle: Box<dyn Fn(usize)>,
    /// Escape: the editor is to have the keyboard.
    pub leave: Box<dyn Fn()>,
}

/// The panel.
pub struct Panel {
    root: gtk::Box,
    folder: gtk::Label,
    status: gtk::Label,
    origin: gtk::Label,
    rules: gtk::Label,
    list: gtk::ListBox,
    scroller: gtk::ScrolledWindow,
    /// While the rows are being made or selected from here, the list's
    /// signals are not flow's.
    syncing: std::rc::Rc<Cell<bool>>,
    rows: RefCell<Vec<Row>>,
}

impl Panel {
    pub fn new(handlers: Handlers) -> Self {
        let title = gtk::Label::new(Some("FLOWS"));
        title.add_css_class("drift-flow-title");
        title.set_xalign(0.0);
        let folder = gtk::Label::new(None);
        folder.add_css_class("drift-flow-folder");
        folder.set_xalign(0.0);
        folder.set_hexpand(true);
        folder.set_ellipsize(gtk::pango::EllipsizeMode::Start);
        let button = |icon: &str, tip: &str, action: &str| {
            let button = gtk::Button::from_icon_name(icon);
            button.add_css_class("flat");
            button.set_tooltip_text(Some(tip));
            button.set_action_name(Some(action));
            button
        };
        let head = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        head.add_css_class("drift-flow-head");
        head.append(&title);
        head.append(&folder);
        head.append(&button(
            "view-refresh-symbolic",
            "Find Flows",
            "win.flow.find",
        ));
        head.append(&button(
            "view-grid-symbolic",
            "Show Flow Graph",
            "win.flow.graph",
        ));
        head.append(&button(
            "window-close-symbolic",
            "Put Away",
            "win.flow-hide",
        ));

        let status = gtk::Label::new(None);
        status.add_css_class("drift-flow-status");
        status.set_xalign(0.0);
        status.set_wrap(true);
        let origin = gtk::Label::new(None);
        origin.add_css_class("drift-flow-status");
        origin.set_xalign(0.0);
        origin.set_wrap(true);
        origin.set_visible(false);

        let list = gtk::ListBox::new();
        list.set_selection_mode(gtk::SelectionMode::Browse);
        list.set_activate_on_single_click(false);
        let scroller = gtk::ScrolledWindow::new();
        scroller.set_hscrollbar_policy(gtk::PolicyType::Never);
        scroller.set_vexpand(true);
        scroller.set_child(Some(&list));

        let rules = gtk::Label::new(None);
        rules.add_css_class("drift-flow-rules");
        rules.set_xalign(0.0);
        rules.set_wrap(true);
        rules.set_use_markup(true);
        rules.set_visible(false);

        let root = gtk::Box::new(gtk::Orientation::Vertical, 0);
        root.add_css_class("drift-flow");
        root.append(&head);
        root.append(&status);
        root.append(&origin);
        root.append(&scroller);
        root.append(&rules);

        let syncing = std::rc::Rc::new(Cell::new(false));
        let Handlers {
            selected,
            activated,
            open,
            toggle,
            leave,
        } = handlers;
        let quiet = std::rc::Rc::clone(&syncing);
        list.connect_row_selected(move |_, row| {
            if let Some(row) = row
                && !quiet.get()
            {
                selected(row.index().max(0) as usize);
            }
        });
        list.connect_row_activated(move |_, row| activated(row.index().max(0) as usize));
        let keys = gtk::EventControllerKey::new();
        let list_for_keys = list.clone();
        keys.connect_key_pressed(move |_, key, _, modifiers| {
            if !modifiers.is_empty() && modifiers != gdk::ModifierType::SHIFT_MASK {
                return glib::Propagation::Proceed;
            }
            match key {
                gdk::Key::Right => open(true),
                gdk::Key::Left => open(false),
                gdk::Key::space => {
                    if let Some(row) = list_for_keys.selected_row() {
                        toggle(row.index().max(0) as usize);
                    }
                }
                gdk::Key::Escape => leave(),
                _ => return glib::Propagation::Proceed,
            }
            glib::Propagation::Stop
        });
        list.add_controller(keys);

        // A right-click: what can be done to the path there.
        let menu = gio::Menu::new();
        let walk = gio::Menu::new();
        walk.append(Some("Open All Paths"), Some("win.flow-open-all"));
        walk.append(Some("Close All Paths"), Some("win.flow-close-all"));
        walk.append(Some("Go to Source"), Some("win.flow-go-source"));
        walk.append(Some("Go to Sink"), Some("win.flow-go-sink"));
        walk.append(Some("Show Flow Graph"), Some("win.flow.graph"));
        menu.append_section(None, &walk);
        let say = gio::Menu::new();
        say.append(
            Some("Mark Path Reviewed, Fine..."),
            Some("win.flow.review-fine"),
        );
        say.append(
            Some("Mark Path Needs Fixing..."),
            Some("win.flow.review-fix"),
        );
        say.append(Some("Clear Path Review"), Some("win.flow.review-clear"));
        say.append(Some("When Did This Path Come In?"), Some("win.flow.origin"));
        menu.append_section(None, &say);
        let out = gio::Menu::new();
        out.append(Some("Copy Path"), Some("win.flow-copy-path"));
        out.append(
            Some("Write Out as a Report"),
            Some("win.flow.export-report"),
        );
        out.append(Some("Write Out as SARIF"), Some("win.flow.export-sarif"));
        menu.append_section(None, &out);
        // Not the list's child: the list takes all of its children out
        // each time its rows are made again.
        let popover = gtk::PopoverMenu::from_model(Some(&menu));
        popover.set_parent(&root);
        popover.set_has_arrow(false);
        let click = gtk::GestureClick::new();
        click.set_button(gdk::BUTTON_SECONDARY);
        let list_for_click = list.clone();
        let root_for_click = root.clone();
        click.connect_pressed(move |_, _, x, y| {
            if let Some(row) = list_for_click.row_at_y(y as i32)
                && row.is_selectable()
            {
                list_for_click.select_row(Some(&row));
            }
            let point = list_for_click
                .compute_point(&root_for_click, &graphene::Point::new(x as f32, y as f32))
                .map_or((x, y), |point| (f64::from(point.x()), f64::from(point.y())));
            popover.set_pointing_to(Some(&gdk::Rectangle::new(
                point.0 as i32,
                point.1 as i32,
                1,
                1,
            )));
            popover.popup();
        });
        list.add_controller(click);

        Self {
            root,
            folder,
            status,
            origin,
            rules,
            list,
            scroller,
            syncing,
            rows: RefCell::new(Vec::new()),
        }
    }

    pub fn widget(&self) -> &gtk::Widget {
        self.root.upcast_ref()
    }

    /// Names the folder looked through.
    pub fn set_folder(&self, root: &Path) {
        let name = root
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
        self.folder.set_text(&name);
        self.folder.set_tooltip_text(Some(&root.to_string_lossy()));
    }

    /// Says how the look is getting on, or what it found.
    pub fn set_status(&self, text: &str) {
        self.status.set_text(text);
    }

    /// Says where a path came in.
    pub fn set_origin(&self, text: &str) {
        self.origin.set_text(text);
        self.origin.set_visible(!text.is_empty());
    }

    /// Shows how the folder's architecture rules stand, under the list.
    pub fn set_rules(&self, progress: &arch::Progress) {
        if progress.requirements.is_empty() {
            self.rules.set_visible(false);
            return;
        }
        let theme = crate::config::colors();
        let broken = super::hex(theme.palette[3]);
        let holds = super::hex(theme.palette[2]);
        let mut markup = format!(
            "<b>Architecture rules</b>  <small>{}</small>",
            glib::markup_escape_text(&arch::standing(progress))
        );
        for requirement in &progress.requirements {
            let (color, mark) = if requirement.broken > 0 {
                (&broken, "\u{25b2}")
            } else {
                (&holds, "\u{2713}")
            };
            markup.push_str(&format!(
                "\n<span foreground=\"{color}\">{mark}</span> {}  <small>{}: {}</small>",
                glib::markup_escape_text(&requirement.name),
                glib::markup_escape_text(&requirement.said()),
                glib::markup_escape_text(&arch::standing_of(requirement)),
            ));
        }
        self.rules.set_markup(&markup);
        self.rules.set_visible(true);
    }

    /// Gives the list the keyboard.
    pub fn focus(&self) {
        if let Some(row) = self.list.selected_row() {
            row.grab_focus();
        } else {
            self.list.grab_focus();
        }
    }

    /// Makes the rows again from `list`.
    pub fn rebuild(&self, list: &FlowList) {
        self.syncing.set(true);
        let had_focus = self
            .list
            .root()
            .and_then(|root| root.focus())
            .is_some_and(|focus| focus.is_ancestor(&self.list));
        self.list.remove_all();
        let rows = list.rows();
        let theme = crate::config::colors();
        let (new, reviewed) = list.counts();
        for row in &rows {
            let widget = match *row {
                Row::Heading(section) => heading(section, new, reviewed),
                Row::Path(index) => path_row(list, index),
                Row::Step { path, step } => step_row(list, path, step, &theme),
            };
            self.list.append(&widget);
        }
        self.rows.replace(rows);
        self.select(list.selection());
        self.syncing.set(false);
        if had_focus {
            self.focus();
        }
    }

    /// Selects row `index`, and scrolls it into sight.
    pub fn select(&self, index: usize) {
        self.syncing.set(true);
        if let Some(row) = self.list.row_at_index(index as i32) {
            self.list.select_row(Some(&row));
            let focused = self
                .list
                .root()
                .and_then(|root| root.focus())
                .is_some_and(|focus| focus.is_ancestor(&self.list));
            if focused {
                row.grab_focus();
            }
            // Into sight, once it has been laid out.
            let scroller = self.scroller.clone();
            glib::idle_add_local_once(move || {
                let adjustment = scroller.vadjustment();
                if let Some(bounds) = row.compute_bounds(&scroller) {
                    let top = f64::from(bounds.y());
                    let bottom = top + f64::from(bounds.height());
                    let page = adjustment.page_size();
                    if top < 0.0 {
                        adjustment.set_value(adjustment.value() + top);
                    } else if bottom > page {
                        adjustment.set_value(adjustment.value() + bottom - page);
                    }
                }
            });
        }
        self.syncing.set(false);
    }
}

fn label(text: &str, class: &str) -> gtk::Label {
    let label = gtk::Label::new(Some(text));
    label.set_xalign(0.0);
    label.add_css_class(class);
    label.set_ellipsize(gtk::pango::EllipsizeMode::End);
    label
}

fn heading(section: Section, new: usize, reviewed: usize) -> gtk::ListBoxRow {
    let text = match section {
        Section::New => format!("NEW  {new}"),
        Section::Reviewed => format!("REVIEWED  {reviewed}"),
    };
    let row = gtk::ListBoxRow::new();
    row.set_child(Some(&label(&text, "drift-flow-heading")));
    row.set_selectable(false);
    row.set_activatable(false);
    row.set_can_focus(false);
    row
}

fn path_row(list: &FlowList, index: usize) -> gtk::ListBoxRow {
    let path = &list.paths()[index];
    let arrow = gtk::Label::new(Some(if list.is_open(index) {
        "\u{25be}"
    } else {
        "\u{25b8}"
    }));
    arrow.add_css_class("drift-flow-arrow");
    arrow.set_valign(gtk::Align::Start);
    let title = label(&path.title(), "drift-flow-path");
    let summary = label(&path.listed_summary(), "drift-flow-small");
    let words = gtk::Box::new(gtk::Orientation::Vertical, 1);
    words.set_hexpand(true);
    words.append(&title);
    words.append(&summary);
    let line = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    line.append(&arrow);
    line.append(&words);
    if let Some(review) = &path.review {
        let theme = crate::config::colors();
        let (mark, color) = match review.verdict {
            Verdict::Fine => ("\u{2713}", theme.palette[2]),
            Verdict::Fix => ("!", theme.palette[1]),
        };
        let badge = gtk::Label::new(None);
        badge.set_markup(&format!(
            "<span foreground=\"{}\" weight=\"bold\">{mark}</span>",
            super::hex(color)
        ));
        badge.set_valign(gtk::Align::Start);
        line.append(&badge);
    }
    line.set_tooltip_text(Some(&format!(
        "{}\nBy calls, not values: calls lead from the source to the sink.",
        path.title()
    )));
    let row = gtk::ListBoxRow::new();
    row.set_child(Some(&line));
    row
}

fn step_row(
    list: &FlowList,
    path: usize,
    step: usize,
    theme: &drift_shell::theme::ThemeColors,
) -> gtk::ListBoxRow {
    let steps = list.paths()[path].steps();
    let step = &steps[step];
    let dot = gtk::Label::new(None);
    let glyph = match step.kind {
        StepKind::Source => "\u{25c9}",
        StepKind::Hop => "\u{25cf}",
        StepKind::Sink => "\u{25c6}",
    };
    dot.set_markup(&format!(
        "<span foreground=\"{}\">{glyph}</span>",
        super::hex(crate::editor::step_color(theme, step.kind))
    ));
    dot.set_valign(gtk::Align::Start);
    let title = label(&step.title, "drift-flow-step");
    let detail = label(
        &format!("{}   {}", step.place(), step.detail),
        "drift-flow-small",
    );
    let code = label(step.text.trim(), "drift-flow-code");
    let words = gtk::Box::new(gtk::Orientation::Vertical, 1);
    words.set_hexpand(true);
    words.append(&title);
    words.append(&detail);
    if !step.text.trim().is_empty() {
        words.append(&code);
    }
    let line = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    line.set_margin_start(18);
    line.append(&dot);
    line.append(&words);
    line.set_tooltip_text(Some(&format!("{}\n{}", step.place(), step.detail)));
    let row = gtk::ListBoxRow::new();
    row.set_child(Some(&line));
    row
}
