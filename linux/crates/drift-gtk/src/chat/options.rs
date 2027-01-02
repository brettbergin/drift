//! Workspace task choices. Keep the summary and helper request in sync
//! without interpreting the visible labels as command or permission tokens.
use super::{Panel, Rc};
use drift_shell::agent_options::{self, ACCESS, TARGETS};
use gtk::{accessible::Property, prelude::*};

#[derive(Default)]
pub(super) struct Options {
    pub(super) controls: gtk::Box,
    pub(super) scope: gtk::Entry,
    files: gtk::Expander,
    files_value: gtk::Label,
    access: [gtk::CheckButton; ACCESS.len()],
    checks: gtk::Expander,
    checks_value: gtk::Label,
    recipe: gtk::DropDown,
    repair: gtk::CheckButton,
    command_help: gtk::Label,
    pub(super) approval: gtk::Label,
}

fn caption(label: &gtk::Label) {
    label.set_wrap(true);
    label.set_xalign(0.);
    label.add_css_class("caption");
    label.add_css_class("dim-label");
}

fn disclosure(
    expander: &gtk::Expander,
    name: &str,
    value: &gtk::Label,
    other: &gtk::Expander,
) -> gtk::Box {
    let header = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    header.set_height_request(28);
    header.append(&gtk::Label::new(Some(name)));
    value.add_css_class("dim-label");
    value.set_wrap(true);
    value.set_xalign(1.);
    value.set_hexpand(true);
    header.append(value);
    expander.set_label_widget(Some(&header));
    let content = gtk::Box::new(gtk::Orientation::Vertical, 5);
    content.set_margin_start(18);
    content.set_margin_bottom(6);
    expander.set_child(Some(&content));
    let other = other.downgrade();
    expander.connect_expanded_notify(move |e| {
        if e.is_expanded()
            && let Some(other) = other.upgrade()
        {
            other.set_expanded(false);
        }
    });
    content
}

fn choice(button: &gtk::CheckButton, title: &str, help: &str) {
    let content = gtk::Box::new(gtk::Orientation::Vertical, 2);
    let heading = gtk::Label::new(Some(title));
    heading.set_xalign(0.);
    heading.set_wrap(true);
    let note = gtk::Label::new(Some(help));
    caption(&note);
    content.append(&heading);
    content.append(&note);
    button.set_child(Some(&content));
    button.update_property(&[Property::Label(title), Property::Description(help)]);
}

impl Options {
    pub(super) fn build(&self, panel: &Rc<Panel>) {
        self.controls.set_orientation(gtk::Orientation::Vertical);
        self.controls.set_spacing(4);
        let scope = crate::wrap::row(6);
        crate::wrap::add(&scope, &gtk::Label::new(Some("Scope")));
        self.scope.set_placeholder_text(Some("Open folder"));
        self.scope.set_hexpand(true);
        self.scope.set_width_chars(6);
        let help = "Use a relative path to narrow the open folder or / for the entire checkout. Checks can span the project.";
        self.scope.set_tooltip_text(Some(help));
        self.scope
            .update_property(&[Property::Label("Agent scope"), Property::Description(help)]);
        crate::wrap::add(&scope, &self.scope);
        let undo = gtk::Button::with_label("Undo Task…");
        undo.add_css_class("flat");
        undo.set_tooltip_text(Some(
            "Review the last task for this checkout before restoring files.",
        ));
        let weak = Rc::downgrade(panel);
        undo.connect_clicked(move |_| {
            if let Some(panel) = weak.upgrade() {
                panel.start_task(true);
            }
        });
        crate::wrap::add(&scope, &undo);
        self.controls.append(&scope);
        let scope_help = gtk::Label::new(Some(help));
        caption(&scope_help);
        let focus = gtk::EventControllerFocus::new();
        focus
            .bind_property("contains-focus", &scope_help, "visible")
            .sync_create()
            .build();
        self.scope.add_controller(focus);
        self.controls.append(&scope_help);

        let group = gtk::Box::new(gtk::Orientation::Vertical, 2);
        group.set_margin_start(8);
        group.set_margin_end(8);
        let frame = gtk::Frame::new(None);
        frame.set_child(Some(&group));
        self.controls.append(&frame);
        let files = disclosure(&self.files, "File changes", &self.files_value, &self.checks);
        let note = gtk::Label::new(Some(
            "Agent can propose changes within scope. Project and personal restrictions still apply.",
        ));
        caption(&note);
        files.append(&note);
        for (index, button) in self.access.iter().enumerate() {
            if index != 0 {
                button.set_group(Some(&self.access[0]));
            }
            let (_, title, help) = ACCESS[index];
            choice(button, title, help);
            files.append(button);
        }
        group.append(&self.files);
        group.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
        let checks = disclosure(&self.checks, "Checks", &self.checks_value, &self.files);
        let rules = gtk::Label::new(Some(
            "Drift rules must pass before applying. Drift checks the whole proposal against project rules on the latest commit. Policy may require approval first.",
        ));
        caption(&rules);
        checks.append(&rules);
        let command = crate::wrap::row(6);
        let label = gtk::Label::new(Some("After Drift passes"));
        label.set_wrap(true);
        label.set_xalign(0.);
        label.set_hexpand(true);
        crate::wrap::add(&command, &label);
        self.recipe
            .set_model(Some(&gtk::StringList::new(&TARGETS.map(|t| t.1))));
        self.recipe
            .update_property(&[Property::Label("After Drift passes")]);
        crate::wrap::add(&command, &self.recipe);
        checks.append(&command);
        caption(&self.command_help);
        checks.append(&self.command_help);
        choice(
            &self.repair,
            "Offer revisions if checks fail",
            "Ask for up to two revised proposals. Each request can share the previous proposal, findings and command output. You review each one before sending.",
        );
        checks.append(&self.repair);
        group.append(&self.checks);
        caption(&self.approval);
        self.approval.set_hexpand(true);
        self.reset();

        for button in self.access.iter().chain([&self.repair]) {
            let weak = Rc::downgrade(panel);
            button.connect_toggled(move |_| {
                if let Some(p) = weak.upgrade() {
                    p.task.options.refresh();
                }
            });
        }
        let weak = Rc::downgrade(panel);
        self.recipe.connect_selected_notify(move |_| {
            if let Some(p) = weak.upgrade() {
                p.task.options.refresh();
            }
        });
    }

    pub(super) fn reset(&self) {
        self.collapse(false);
        self.scope.set_text("");
        self.access[1].set_active(true);
        self.recipe.set_selected(0);
        self.repair.set_active(true);
        self.refresh();
    }

    pub(super) fn configure(&self, visible: bool, enabled: bool) {
        if !visible || !enabled {
            self.collapse(false);
        }
        self.controls.set_visible(visible);
        self.controls.set_sensitive(enabled);
        self.approval.set_visible(visible && enabled);
    }

    pub(super) fn collapse(&self, focus: bool) -> bool {
        for row in [&self.files, &self.checks] {
            if row.is_expanded() {
                row.set_expanded(false);
                if focus {
                    row.grab_focus();
                }
                return true;
            }
        }
        false
    }

    pub(super) fn selection(&self) -> agent_options::Selection {
        agent_options::selection(
            self.access.iter().position(|b| b.is_active()).unwrap_or(0),
            self.recipe.selected() as usize,
            self.repair.is_active(),
        )
    }

    fn refresh(&self) {
        let state = self.selection();
        self.files_value.set_text(state.files);
        self.files
            .update_property(&[Property::Label(&format!("File changes, {}", state.files))]);
        self.checks.set_sensitive(state.settings().0 != "read");
        self.checks_value.set_text(&state.checks);
        self.checks
            .update_property(&[Property::Label(&format!("Checks, {}", state.checks))]);
        self.approval.set_text(state.approval);
        self.command_help.set_text(&state.command_help);
        self.recipe
            .update_property(&[Property::Description(&state.command_help)]);
    }
}

#[cfg(test)]
impl Panel {
    // Run inside the chat test's single GTK session.
    pub(super) fn check_workspace_options(&self) {
        let t = &self.task.options;
        assert!(t.controls.get_visible());
        assert_eq!(t.selection().settings(), ("edit", "", true));
        assert_eq!(t.files_value.text(), "Create & edit");
        assert_eq!(t.checks_value.text(), "Drift rules · Offer revisions");
        assert!(!t.files.is_expanded() && !t.checks.is_expanded());
        t.scope.set_text("src");
        t.files.set_expanded(true);
        t.access[2].set_active(true);
        assert!(t.files_value.text().contains("delete"));
        // Allow the dock's 350 px minimum, minus the body's two margins.
        assert!(t.controls.measure(gtk::Orientation::Horizontal, -1).0 <= 326);
        t.checks.set_expanded(true);
        assert!(!t.files.is_expanded() && t.checks.is_expanded());
        t.recipe.set_selected(2);
        assert!(t.controls.measure(gtk::Orientation::Horizontal, -1).0 <= 326);
        assert_eq!(t.selection().settings(), ("manage", "test", true));
        assert!(t.command_help.text().contains("Makefile"));
        t.repair.set_active(false);
        assert_eq!(t.checks_value.text(), "Drift + make test · Stop on failure");
        t.files.set_expanded(true);
        t.access[0].set_active(true);
        assert!(!t.checks.is_expanded() && !t.checks.is_sensitive());
        assert_eq!(t.checks_value.text(), "No changes to check");
        assert_eq!(t.selection().settings(), ("read", "", false));
        t.access[1].set_active(true);
        assert_eq!(t.selection().settings(), ("edit", "test", false));
        assert!(t.collapse(true));
        assert!(!t.files.is_expanded());
        t.checks.set_expanded(true);
        self.busy(true);
        assert!(!t.controls.is_sensitive() && !t.checks.is_expanded());
        self.busy(false);
        self.file.set_text("a.py");
        assert!(!t.controls.get_visible());
        self.file.set_text("");
        self.handoff.replace(serde_json::json!({"scope":"a.py"}));
        self.actions();
        assert!(!t.controls.get_visible());
        self.clear();
        assert!(t.scope.text().is_empty());
        assert_eq!(t.selection().settings(), ("edit", "", true));
    }
}
