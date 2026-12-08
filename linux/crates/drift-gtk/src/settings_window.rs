//! The Settings window (Ctrl+,): libadwaita's look over the files
//! docs/config.md and docs/theme.md describe. Pick a kind of setting in the
//! side, change what is on the right, and press Apply: nothing takes effect,
//! and no file is touched, until then. Revert drops what is not applied, and
//! Restore Defaults puts the page in sight back to how drift comes. The
//! files keep their comments and every other line (`drift_shell::toml_edit`),
//! as the Mac's window keeps them. What is shown and written is
//! `drift_shell::settings`; this only draws it.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use adw::prelude::*;
use gtk::{gdk, gio, glib, pango};

use crate::config;
use crate::settings_more as more;
use crate::settings_rules::Rules;
use crate::window::Window;
use drift_shell::settings::{CATEGORIES, Category, Draft, FieldKind, SettingsFile, Store, named};
use drift_shell::theme::{self, Rgb, Source, role_is_italic, role_source};
use drift_shell::toml::{Document, Value};

/// Shows a page of the window by its name.
pub(crate) type SelectPage = Box<dyn Fn(&str)>;

/// The Settings window that is open, its Architecture Rules page, and
/// what it holds.
type Open = (adw::Window, Rc<Rules>, Rc<Ui>);

thread_local! {
    static OPEN: RefCell<Option<Open>> = const { RefCell::new(None) };
}

/// Shows a control's value as the draft gives it.
pub(crate) type Refresher = Box<dyn Fn(&Ui)>;

/// What the window holds: the draft, and how to show it again.
pub(crate) struct Ui {
    pub(crate) store: Store,
    pub(crate) draft: RefCell<Draft>,
    /// Each control's way of showing the value the draft gives it.
    refreshers: RefCell<Vec<Refresher>>,
    /// While controls are being set from the draft, their changes are not
    /// changes.
    updating: Cell<bool>,
    apply: gtk::Button,
    revert: gtk::Button,
    stack: gtk::Stack,
    pub(crate) window: adw::Window,
    /// The Architecture Rules page, whose changes wait apart.
    rules: Rc<Rules>,
    /// The drift window in front when the window was last shown: whose
    /// folders the Project page is of, and whose engine lists servers.
    pub(crate) front: RefCell<Option<Window>>,
    /// The folder the Project page shows.
    pub(crate) project: RefCell<Option<std::path::PathBuf>>,
    /// Shows a page by its name in the side.
    pub(crate) select_page: RefCell<Option<SelectPage>>,
}

impl Ui {
    pub(crate) fn document(&self, file: &SettingsFile) -> Document {
        self.store.document(file, &self.draft.borrow())
    }

    /// The value `name` has in config.toml with the draft made, or its
    /// standard value.
    pub(crate) fn value(&self, name: &str) -> Value {
        let standard = named(name).map(|setting| setting.standard_value());
        let document = self.document(&SettingsFile::Config);
        match (document.get(name), standard) {
            (Some(value), Some(standard))
                if std::mem::discriminant(value) == std::mem::discriminant(&standard)
                    || value.number().is_some() && standard.number().is_some() =>
            {
                value.clone()
            }
            (Some(value @ Value::Array(_)), Some(_)) if name == "appearance.font_family" => {
                value.clone()
            }
            (_, standard) => standard.unwrap_or(Value::Boolean(false)),
        }
    }

    pub(crate) fn set(&self, file: SettingsFile, path: &str, value: Option<Value>) {
        if self.updating.get() {
            return;
        }
        self.draft.borrow_mut().set(file, path, value);
        self.refresh();
    }

    pub(crate) fn refresh(&self) {
        self.updating.set(true);
        for refresher in self.refreshers.borrow().iter() {
            refresher(self);
        }
        self.updating.set(false);
        let draft = self.draft.borrow();
        let changes = draft.files().iter().any(|file| {
            let disk = self.store.read(file);
            draft.text_of(file, &disk) != disk
        });
        // A rule the engine would refuse the folder's whole file for is
        // not written.
        let refused = self.rules.refused();
        self.apply
            .set_sensitive((changes || self.rules.has_changes()) && refused.is_none());
        self.apply.set_tooltip_text(Some(
            refused
                .as_deref()
                .unwrap_or("Write the changes to the settings files"),
        ));
        self.revert
            .set_sensitive(!draft.is_empty() || !self.rules.draft.borrow().is_empty());
    }

    pub(crate) fn on_refresh(&self, refresher: impl Fn(&Self) + 'static) {
        self.refreshers.borrow_mut().push(Box::new(refresher));
    }

    fn apply_draft(&self) {
        if self.rules.refused().is_some() {
            self.refresh();
            return;
        }
        let outcome = self
            .store
            .apply(&self.draft.borrow())
            .and_then(|written| self.rules.apply().map(|()| written));
        match outcome {
            Ok(written) => {
                self.draft.borrow_mut().discard();
                config::reload();
                // A folder's flow rules are checked again by the window
                // that checks them.
                if written
                    .iter()
                    .any(|file| matches!(file, SettingsFile::ProjectFlow(_)))
                    && let Some(front) = self.front.borrow().clone()
                {
                    crate::flow::saved(&front);
                }
            }
            Err(error) => {
                crate::log::problem("the settings could not be written", &error.to_string());
                let alert = adw::AlertDialog::new(
                    Some("The settings could not be written"),
                    Some(&error.to_string()),
                );
                alert.add_response("ok", "OK");
                alert.present(Some(&self.window));
            }
        }
        self.refresh();
    }

    /// Puts the page in sight back to how drift comes.
    fn restore_defaults(&self) {
        let page = self.stack.visible_child_name().unwrap_or_default();
        let mut draft = self.draft.borrow_mut();
        if page == "syntax" || page == "keys" {
            let file = if page == "keys" {
                SettingsFile::Keys
            } else {
                SettingsFile::Theme
            };
            for entry in self.store.document(&file, &draft).entries {
                draft.set(file.clone(), &entry.path, None);
            }
        } else if let Some(category) = CATEGORIES.iter().find(|category| category.id == page) {
            for field in category.fields {
                draft.set(SettingsFile::Config, field.setting, None);
            }
        }
        drop(draft);
        self.refresh();
    }
}

/// Opens the Settings window, or brings the open one forward. `front` is
/// the drift window in front, whose folder's architecture rules are shown.
pub fn present(parent: Option<&gtk::Window>, front: Option<Window>) {
    if let Some((window, rules, ui)) = OPEN.with(|open| open.borrow().clone()) {
        ui.set_front(front.clone());
        rules.set_front(front);
        window.present();
        return;
    }
    let Some(store) = config::store() else {
        crate::log::problem("there is no settings folder: HOME is not set", "");
        return;
    };
    let rules = Rules::new();
    let (window, ui) = build(store, Rc::clone(&rules), front.clone());
    if let Some(parent) = parent {
        window.set_transient_for(Some(parent));
        window.set_application(parent.application().as_ref());
    }
    rules.set_front(front);
    window.connect_destroy(|_| {
        if let Some((_, rules, _)) = OPEN.with(|open| open.replace(None)) {
            rules.stop();
        }
    });
    OPEN.with(|open| open.replace(Some((window.clone(), rules, ui))));
    window.present();
}

fn build(store: Store, rules: Rc<Rules>, front: Option<Window>) -> (adw::Window, Rc<Ui>) {
    let window = adw::Window::new();
    window.set_title(Some("Settings"));
    window.set_default_size(900, 640);
    window.add_css_class("drift-settings");

    let apply = gtk::Button::with_label("Apply");
    apply.add_css_class("suggested-action");
    apply.set_tooltip_text(Some("Write the changes to the settings files"));
    let revert = gtk::Button::with_label("Revert");
    revert.set_tooltip_text(Some("Drop the changes not yet applied"));
    let restore = gtk::Button::with_label("Restore Defaults");
    restore.set_tooltip_text(Some("Put this page back to how drift comes"));
    let stack = gtk::Stack::new();
    stack.set_transition_type(gtk::StackTransitionType::Crossfade);

    let ui = Rc::new(Ui {
        store,
        draft: RefCell::new(Draft::default()),
        refreshers: RefCell::new(Vec::new()),
        updating: Cell::new(false),
        apply: apply.clone(),
        revert: revert.clone(),
        stack: stack.clone(),
        window: window.clone(),
        rules: Rc::clone(&rules),
        front: RefCell::new(None),
        project: RefCell::new(None),
        select_page: RefCell::new(None),
    });
    ui.set_front(front);
    let weak = Rc::downgrade(&ui);
    rules.on_change(move || {
        if let Some(ui) = weak.upgrade() {
            ui.refresh();
        }
    });

    // The pages, and the side that picks one.
    let side = gtk::ListBox::new();
    side.add_css_class("navigation-sidebar");
    let mut pages: Vec<(&str, &str, &str)> = vec![("general", "General", "emblem-system-symbolic")];
    stack.add_named(&general_page(&ui), Some("general"));
    for category in CATEGORIES {
        let page = if category.id == "syntax" {
            syntax_page(&ui, category)
        } else {
            fields_page(&ui, category)
        };
        // The Mac's Languages and Extensions pages say more than their
        // settings: each server, and what each feature declares.
        match category.id {
            "languages" => {
                page.add(&more::servers_group(&ui));
                page.add(&more::entries_group(&ui, more::List::servers()));
            }
            "extensions" => page.add(&more::entries_group(&ui, more::List::features())),
            "flow" => page.add(&console_group()),
            _ => {}
        }
        stack.add_named(&page, Some(category.id));
        pages.push((category.id, category.title, category.icon));
        // Keys comes after Editor, as on the Mac.
        if category.id == "editor" {
            stack.add_named(&more::keys_page(&ui), Some("keys"));
            pages.push(("keys", "Keys", "input-keyboard-symbolic"));
        }
    }
    stack.add_named(&more::project_page(&ui), Some("project"));
    pages.push(("project", "Project", "folder-symbolic"));
    stack.add_named(&rules.page, Some("architecture"));
    pages.push((
        "architecture",
        "Architecture Rules",
        "security-high-symbolic",
    ));
    for (id, title, icon) in &pages {
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 12);
        row.append(&gtk::Image::from_icon_name(icon));
        row.append(&gtk::Label::new(Some(title)));
        let item = gtk::ListBoxRow::new();
        item.set_child(Some(&row));
        item.set_widget_name(id);
        side.append(&item);
    }
    let content_title = adw::WindowTitle::new("General", "");
    {
        let stack = stack.clone();
        let content_title = content_title.clone();
        let restore = restore.clone();
        side.connect_row_selected(move |_, row| {
            if let Some(row) = row {
                let id = row.widget_name();
                stack.set_visible_child_name(&id);
                // A folder's rules have no defaults to go back to.
                restore.set_sensitive(id != "architecture" && id != "project");
                let title = pages
                    .iter()
                    .find(|(page, _, _)| *page == id.as_str())
                    .map_or("", |(_, title, _)| *title);
                content_title.set_title(title);
            }
        });
    }
    side.select_row(side.row_at_index(0).as_ref());
    {
        let side = side.clone();
        ui.select_page.replace(Some(Box::new(move |id: &str| {
            let mut index = 0;
            while let Some(row) = side.row_at_index(index) {
                if row.widget_name() == id {
                    side.select_row(Some(&row));
                    return;
                }
                index += 1;
            }
        })));
    }

    let side_view = adw::ToolbarView::new();
    side_view.add_top_bar(&adw::HeaderBar::new());
    let side_scroll = gtk::ScrolledWindow::new();
    side_scroll.set_child(Some(&side));
    side_view.set_content(Some(&side_scroll));
    let side_page = adw::NavigationPage::new(&side_view, "Settings");

    let header = adw::HeaderBar::new();
    header.set_title_widget(Some(&content_title));
    header.pack_start(&revert);
    header.pack_start(&restore);
    header.pack_end(&apply);
    let content_view = adw::ToolbarView::new();
    content_view.add_top_bar(&header);
    content_view.set_content(Some(&stack));
    let content_page = adw::NavigationPage::new(&content_view, "Settings");

    let split = adw::NavigationSplitView::new();
    split.set_sidebar(Some(&side_page));
    split.set_content(Some(&content_page));
    split.set_min_sidebar_width(200.0);
    window.set_content(Some(&split));

    let this = Rc::clone(&ui);
    apply.connect_clicked(move |_| this.apply_draft());
    let this = Rc::clone(&ui);
    revert.connect_clicked(move |_| {
        this.draft.borrow_mut().discard();
        this.rules.discard();
        this.refresh();
    });
    let this = Rc::clone(&ui);
    restore.connect_clicked(move |_| this.restore_defaults());

    let keys = gtk::EventControllerKey::new();
    let this = Rc::clone(&ui);
    keys.connect_key_pressed(move |_, key, _, state| {
        if key == gdk::Key::Escape {
            this.window.close();
            return glib::Propagation::Stop;
        }
        if state.contains(gdk::ModifierType::CONTROL_MASK)
            && matches!(key, gdk::Key::Return | gdk::Key::KP_Enter)
            && this.apply.is_sensitive()
        {
            this.apply_draft();
            return glib::Propagation::Stop;
        }
        glib::Propagation::Proceed
    });
    window.add_controller(keys);

    ui.refresh();
    (window, ui)
}

/// Where the files are, and what is wrong in them.
fn general_page(ui: &Rc<Ui>) -> adw::PreferencesPage {
    let page = adw::PreferencesPage::new();
    let files = adw::PreferencesGroup::new();
    files.set_title("Settings files");
    files.set_description(Some(
        "drift reads these the moment they are saved, and this window writes them. Edit them by hand as well: your comments stay.",
    ));
    let folder = adw::ActionRow::new();
    folder.set_title("Folder");
    folder.set_subtitle(&ui.store.folder.display().to_string());
    folder.set_subtitle_selectable(true);
    let open = gtk::Button::with_label("Open");
    open.set_valign(gtk::Align::Center);
    let path = ui.store.folder.clone();
    open.connect_clicked(move |button| {
        let _ = std::fs::create_dir_all(&path);
        let launcher = gtk::FileLauncher::new(Some(&gio::File::for_path(&path)));
        let parent = button.root().and_downcast::<gtk::Window>();
        launcher.launch(parent.as_ref(), gio::Cancellable::NONE, |_| {});
    });
    folder.add_suffix(&open);
    files.add(&folder);
    for (name, what) in [
        ("config.toml", "drift's settings"),
        ("theme.toml", "the colors of syntax roles"),
        ("keys.toml", "which key each command has"),
        ("themes/", "themes of your own, a file each"),
    ] {
        let row = adw::ActionRow::new();
        row.set_title(name);
        row.set_subtitle(what);
        files.add(&row);
    }
    page.add(&files);

    let problems = adw::PreferencesGroup::new();
    problems.set_title("Mistakes in the files");
    problems.set_description(Some(
        "A line drift cannot read changes nothing else. These are also on standard error.",
    ));
    let list = gtk::ListBox::new();
    list.add_css_class("boxed-list");
    list.set_selection_mode(gtk::SelectionMode::None);
    problems.add(&list);
    page.add(&problems);
    ui.on_refresh(move |_| {
        while let Some(child) = list.first_child() {
            list.remove(&child);
        }
        let found = config::loaded().problems;
        if found.is_empty() {
            let row = adw::ActionRow::new();
            row.set_title("None");
            list.append(&row);
        }
        for (file, problem) in found {
            let row = adw::ActionRow::new();
            row.set_title(&format!("{file}, line {}", problem.line));
            row.set_subtitle(&glib::markup_escape_text(&problem.message));
            list.append(&row);
        }
    });
    page
}

/// A page of config.toml's settings.
fn fields_page(ui: &Rc<Ui>, category: &Category) -> adw::PreferencesPage {
    let page = adw::PreferencesPage::new();
    let group = adw::PreferencesGroup::new();
    group.set_title(category.title);
    group.set_description(Some(category.summary));
    for field in category.fields {
        let name = field.setting;
        let row: adw::PreferencesRow = match field.kind {
            FieldKind::Toggle => {
                let row = adw::SwitchRow::new();
                let this = Rc::clone(ui);
                row.connect_active_notify(move |row| {
                    this.set(
                        SettingsFile::Config,
                        name,
                        Some(Value::Boolean(row.is_active())),
                    );
                });
                let shown = row.clone();
                ui.on_refresh(move |ui| {
                    shown.set_active(matches!(ui.value(name), Value::Boolean(true)));
                });
                row.upcast()
            }
            FieldKind::Number {
                min,
                max,
                step,
                whole,
            } => {
                let row = adw::SpinRow::with_range(min, max, step);
                row.set_digits(if whole || step >= 1.0 { 0 } else { 2 });
                let this = Rc::clone(ui);
                row.connect_value_notify(move |row| {
                    let value = row.value();
                    let value = if whole || value.fract() == 0.0 {
                        Value::Integer(value.round() as i64)
                    } else {
                        Value::Float((value * 100.0).round() / 100.0)
                    };
                    this.set(SettingsFile::Config, name, Some(value));
                });
                let shown = row.clone();
                ui.on_refresh(move |ui| {
                    if let Some(value) = ui.value(name).number() {
                        shown.set_value(value);
                    }
                });
                row.upcast()
            }
            FieldKind::Choice(choices) => {
                let titles: Vec<&str> = choices.iter().map(|(_, title)| *title).collect();
                let row = adw::ComboRow::new();
                row.set_model(Some(&gtk::StringList::new(&titles)));
                let this = Rc::clone(ui);
                row.connect_selected_notify(move |row| {
                    if let Some((value, _)) = choices.get(row.selected() as usize) {
                        this.set(
                            SettingsFile::Config,
                            name,
                            Some(Value::String((*value).to_owned())),
                        );
                    }
                });
                let shown = row.clone();
                ui.on_refresh(move |ui| {
                    if let Value::String(current) = ui.value(name)
                        && let Some(index) = choices.iter().position(|(value, _)| *value == current)
                    {
                        shown.set_selected(index as u32);
                    }
                });
                row.upcast()
            }
            FieldKind::Theme => theme_row(ui, name),
            FieldKind::Font => font_row(ui, name),
            FieldKind::Color => color_row(ui, name),
        };
        row.set_title(field.title);
        if let Some(row) = row.downcast_ref::<adw::ActionRow>() {
            row.set_subtitle(field.help);
        }
        group.add(&row);
    }
    page.add(&group);
    page
}

/// A theme, by name: drift's and yours, read when the page is shown.
fn theme_row(ui: &Rc<Ui>, name: &'static str) -> adw::PreferencesRow {
    let row = adw::ComboRow::new();
    row.set_model(Some(&gtk::StringList::new(&[])));
    let names = Rc::new(RefCell::new(Vec::<String>::new()));
    let this = Rc::clone(ui);
    let chosen = Rc::clone(&names);
    row.connect_selected_notify(move |row| {
        if let Some(theme) = chosen.borrow().get(row.selected() as usize) {
            this.set(
                SettingsFile::Config,
                name,
                Some(Value::String(theme.clone())),
            );
        }
    });
    let shown = row.clone();
    ui.on_refresh(move |ui| {
        let current = match ui.value(name) {
            Value::String(current) => current,
            _ => theme::STANDARD.to_owned(),
        };
        let mut list: Vec<String> = config::loaded()
            .themes
            .iter()
            .map(|theme| theme.name.clone())
            .collect();
        if !list.contains(&current) {
            list.push(current.clone());
        }
        if *names.borrow() != list {
            let titles: Vec<&str> = list.iter().map(String::as_str).collect();
            shown.set_model(Some(&gtk::StringList::new(&titles)));
            names.replace(list.clone());
        }
        if let Some(index) = list.iter().position(|theme| *theme == current) {
            shown.set_selected(index as u32);
        }
    });
    row.upcast()
}

/// A font's family, picked from the ones installed. The name the file
/// gives is shown whether or not it is installed.
fn font_row(ui: &Rc<Ui>, name: &'static str) -> adw::PreferencesRow {
    let row = adw::ActionRow::new();
    let label = gtk::Label::new(None);
    label.add_css_class("dim-label");
    let choose = gtk::Button::with_label("Choose...");
    choose.set_valign(gtk::Align::Center);
    let this = Rc::clone(ui);
    choose.connect_clicked(move |button| {
        let dialog = gtk::FontDialog::new();
        dialog.set_title("Font");
        let parent = button.root().and_downcast::<gtk::Window>();
        let this = Rc::clone(&this);
        dialog.choose_family(
            parent.as_ref(),
            None::<&pango::FontFamily>,
            gio::Cancellable::NONE,
            move |chosen| {
                if let Ok(family) = chosen {
                    this.set(
                        SettingsFile::Config,
                        name,
                        Some(Value::String(family.name().to_string())),
                    );
                }
            },
        );
    });
    let shown = label.clone();
    ui.on_refresh(move |ui| {
        let families: Vec<String> = match ui.value(name) {
            Value::String(family) => vec![family],
            Value::Array(families) => families
                .iter()
                .filter_map(|family| match family {
                    Value::String(family) => Some(family.clone()),
                    _ => None,
                })
                .collect(),
            _ => Vec::new(),
        };
        shown.set_text(&if families.is_empty() {
            "The system's monospaced font".to_owned()
        } else {
            families.join(", ")
        });
    });
    row.add_suffix(&label);
    row.add_suffix(&choose);
    row.upcast()
}

/// A color, or none, which leaves it to drift.
fn color_row(ui: &Rc<Ui>, name: &'static str) -> adw::PreferencesRow {
    let row = adw::ActionRow::new();
    let dialog = gtk::ColorDialog::new();
    dialog.set_with_alpha(false);
    let button = gtk::ColorDialogButton::new(Some(dialog));
    button.set_valign(gtk::Align::Center);
    let clear = gtk::Button::from_icon_name("edit-clear-symbolic");
    clear.set_tooltip_text(Some("None: one that suits the theme"));
    clear.set_valign(gtk::Align::Center);
    clear.add_css_class("flat");
    let this = Rc::clone(ui);
    button.connect_rgba_notify(move |button| {
        this.set(
            SettingsFile::Config,
            name,
            Some(Value::String(rgb_of(&button.rgba()).written())),
        );
    });
    let this = Rc::clone(ui);
    clear.connect_clicked(move |_| {
        this.set(
            SettingsFile::Config,
            name,
            Some(Value::String(String::new())),
        );
    });
    let shown = button.clone();
    let shown_clear = clear.clone();
    ui.on_refresh(move |ui| {
        let color = match ui.value(name) {
            Value::String(text) => Rgb::parse(&text),
            _ => None,
        };
        shown_clear.set_visible(color.is_some());
        let colors = config::colors();
        let color = color.unwrap_or_else(|| colors.foreground.mixed(colors.background, 0.85));
        shown.set_rgba(&rgba_of(color));
    });
    row.add_suffix(&clear);
    row.add_suffix(&button);
    row.upcast()
}

/// theme.toml: each role's color and slant, over the theme in use.
fn syntax_page(ui: &Rc<Ui>, category: &Category) -> adw::PreferencesPage {
    let page = adw::PreferencesPage::new();
    let group = adw::PreferencesGroup::new();
    group.set_title(category.title);
    group.set_description(Some(
        "A color you pick stays when the theme changes. Shown over the theme drift is in now.",
    ));
    for &role in theme::ROLES {
        let row = adw::ActionRow::new();
        row.set_title(role);
        let dialog = gtk::ColorDialog::new();
        dialog.set_with_alpha(false);
        let color = gtk::ColorDialogButton::new(Some(dialog));
        color.set_valign(gtk::Align::Center);
        let italic = gtk::ToggleButton::new();
        italic.set_icon_name("format-text-italic-symbolic");
        italic.set_tooltip_text(Some("Slanted"));
        italic.set_valign(gtk::Align::Center);
        italic.add_css_class("flat");
        let reset = gtk::Button::from_icon_name("edit-undo-symbolic");
        reset.set_tooltip_text(Some("As the theme has it"));
        reset.set_valign(gtk::Align::Center);
        reset.add_css_class("flat");
        let syntax = format!("syntax.{role}");
        let slant = format!("italic.{role}");

        let this = Rc::clone(ui);
        let path = syntax.clone();
        color.connect_rgba_notify(move |button| {
            this.set(
                SettingsFile::Theme,
                &path,
                Some(Value::String(rgb_of(&button.rgba()).written())),
            );
        });
        let this = Rc::clone(ui);
        let path = slant.clone();
        italic.connect_toggled(move |button| {
            let whether = button.is_active();
            let value = (whether != role_is_italic(role)).then_some(Value::Boolean(whether));
            this.set(SettingsFile::Theme, &path, value);
        });
        let this = Rc::clone(ui);
        let (path, slant_path) = (syntax.clone(), slant.clone());
        reset.connect_clicked(move |_| {
            this.draft
                .borrow_mut()
                .set(SettingsFile::Theme, &slant_path, None);
            this.set(SettingsFile::Theme, &path, None);
        });

        let (shown, shown_italic, shown_reset, shown_row) =
            (color.clone(), italic.clone(), reset.clone(), row.clone());
        ui.on_refresh(move |ui| {
            let document = ui.document(&SettingsFile::Theme);
            let (roles, _) = theme::RoleOverrides::read(&document);
            let mut colors = config::colors();
            colors.roles = roles;
            shown.set_rgba(&rgba_of(colors.role_color(role)));
            shown_italic.set_active(colors.role_is_italic(role));
            let set = document.get(&syntax).is_some() || document.get(&slant).is_some();
            shown_reset.set_visible(set);
            let source = colors
                .roles
                .syntax
                .get(role)
                .copied()
                .unwrap_or_else(|| role_source(role));
            shown_row.set_subtitle(&describe(source, colors.roles.syntax.contains_key(role)));
        });
        row.add_suffix(&reset);
        row.add_suffix(&italic);
        row.add_suffix(&color);
        group.add(&row);
    }
    page.add(&group);
    page
}

/// Where a role's color comes from, in words.
fn describe(source: Source, yours: bool) -> String {
    let from = match source {
        Source::Foreground => "the foreground".to_owned(),
        Source::Background => "the background".to_owned(),
        Source::Palette(index) => format!("palette color {index}"),
        Source::Dimmed(ninths) => {
            format!("the foreground, {ninths}/9 of the way to the background")
        }
        Source::Fixed(color) => color.written(),
    };
    if yours {
        format!("Yours: {from}")
    } else {
        format!("From the theme: {from}")
    }
}

fn rgb_of(color: &gdk::RGBA) -> Rgb {
    let channel = |value: f32| (value.clamp(0.0, 1.0) * 255.0).round() as u8;
    Rgb {
        r: channel(color.red()),
        g: channel(color.green()),
        b: channel(color.blue()),
    }
}

fn rgba_of(color: Rgb) -> gdk::RGBA {
    let (r, g, b) = color.fractions();
    gdk::RGBA::new(r, g, b, 1.0)
}

/// The Flow page's way to the folder's own settings: the Flow Console of
/// the window this one was opened over.
fn console_group() -> adw::PreferencesGroup {
    let group = adw::PreferencesGroup::new();
    group.set_title("In each folder");
    group.set_description(Some(
        "What Flow looks for in a folder, what the folder requires of its paths, and how far a look goes are kept in its .drift/flow.toml, and set in its Flow Console.",
    ));
    let open = gtk::Button::with_label("Open Flow Console");
    open.set_halign(gtk::Align::Start);
    open.connect_clicked(|button| {
        let over = button
            .root()
            .and_then(|root| root.downcast::<gtk::Window>().ok())
            .and_then(|window| window.transient_for());
        if let Some(over) = over {
            let _ = WidgetExt::activate_action(&over, "win.flow.console", None);
            over.present();
        }
    });
    group.add(&open);
    group
}
