//! The Linux protocol and feature registry, shared by all connections to
//! this editor. Native transports supply stable, unique connection IDs.
use super::*;
use drift_shell::features::{Field, FieldKind, Kind, Panel};

// Bind the prompt to the actual form it came from, including the
// defaults and options. A refreshed form must never inherit stale input.
pub struct EditField {
    generation: u64,
    index: usize,
    pub field: Field,
}
struct Form {
    original: Panel,
    fields: Vec<Field>,
}

use drift_shell::{
    control::{Changed, Failure},
    control_server::{Ran, Server, Shell, ShellCommand, TabInfo, Timer, WindowInfo},
};
use std::{
    cell::{Cell, RefCell},
    time::{Duration, Instant},
};

#[derive(Clone, PartialEq)]
pub struct FeatureSetting {
    pub name: String,
    pub base: Value,
    pub value: Value,
}
impl FeatureSetting {
    pub fn text(v: &Value) -> String {
        v.as_str().map_or_else(|| v.to_string(), str::to_owned)
    }
    fn valid(&self, v: &Value) -> bool {
        matches!(
            (&self.base, v),
            (Value::Bool(_), Value::Bool(_))
                | (Value::Number(_), Value::Number(_))
                | (Value::String(_), Value::String(_))
                | (Value::Array(_), Value::Array(_))
        ) && v.to_string().len() <= 16384
    }
}

pub struct LocalControl {
    pub settings: Vec<FeatureSetting>,
    pub server: Server,
    showing: Option<String>,
    form: Option<Form>,
    generation: u64,
    timers: Vec<(Instant, Timer)>,
    previous: Vec<TabInfo>,
    caret: Option<(u64, u64, u64)>,
}

struct Adapter<'a> {
    editor: RefCell<&'a mut Editor>,
    panel: RefCell<Option<String>>,
    update: Cell<bool>,
}
impl<'a> Adapter<'a> {
    fn new(e: &'a mut Editor) -> Self {
        Self {
            editor: RefCell::new(e),
            panel: RefCell::new(None),
            update: Cell::new(false),
        }
    }
}
fn tabs(e: &Editor) -> Vec<TabInfo> {
    e.tabs
        .iter()
        .enumerate()
        .map(|(i, t)| TabInfo {
            doc: t.document,
            title: t.name.clone(),
            path: t.path.as_ref().map(|p| p.to_string_lossy().into_owned()),
            current: i == e.current,
            edited: t.dirty,
        })
        .collect()
}
const MENU: &[(&str, &str)] = &[
    ("file.new", "New File"),
    ("edit.undo", "Undo"),
    ("edit.redo", "Redo"),
    ("edit.select_all", "Select All"),
    ("tab.next", "Next Tab"),
    ("tab.previous", "Previous Tab"),
    ("pane.next", "Focus Next Pane"),
    ("pane.right", "Split Editor Right"),
    ("pane.down", "Split Editor Down"),
    ("pane.left", "Split Editor Left"),
    ("pane.up", "Split Editor Up"),
    ("pane.zoom", "Zoom Pane"),
    ("pane.merge", "Merge All Panes"),
];
fn supported(name: &str) -> bool {
    if matches!(name, "edit.snapshot" | "edit.reviewed") {
        return false;
    }
    matches!(
        name,
        "doc.new"
            | "doc.text"
            | "doc.info"
            | "doc.selected_text"
            | "doc.list"
            | "doc.outline"
            | "marks.set"
            | "marks.list"
            | "syntax.languages"
            | "workspace.profile"
            | "workspace.children"
            | "workspace.files"
            | "syntax.roles"
            | "workspace.symbols"
    ) || ["edit.", "selection.", "cursor.", "highlight.", "fold."]
        .iter()
        .any(|prefix| name.starts_with(prefix))
}
impl Shell for Adapter<'_> {
    fn windows(&self) -> Vec<WindowInfo> {
        let e = self.editor.borrow();
        vec![WindowInfo {
            front: true,
            folder: e.workspace.map(|_| e.root.to_string_lossy().into_owned()),
            workspace: e.workspace,
            tabs: tabs(&e),
        }]
    }
    fn open(&self, path: &Path, waiter: bool) -> bool {
        !waiter && self.editor.borrow_mut().open(path).is_ok()
    }
    fn add_folder(&self, path: &Path) -> bool {
        self.editor.borrow_mut().add_folder(path).is_ok()
    }
    fn say(&self, text: &str) {
        self.editor.borrow_mut().notice = text.into();
    }
    fn key(&self, command: &str) -> Option<String> {
        self.editor
            .borrow()
            .options
            .keys
            .get(&format!("feature.{command}"))
            .filter(|k| !k.is_empty())
            .cloned()
    }
    fn commands(&self) -> Vec<ShellCommand> {
        MENU.iter()
            .map(|&(id, title)| ShellCommand {
                id: id.into(),
                title: title.into(),
                key: None,
            })
            .collect()
    }
    fn run(&self, command: &str, _: u64) -> Ran {
        let mut e = self.editor.borrow_mut();
        let result = match command {
            "file.new" => e.blank(),
            "pane.next" => e.cycle_pane(),
            "pane.right" => e.divide(drift_shell::panes::Direction::Right),
            "pane.left" => e.divide(drift_shell::panes::Direction::Left),
            "pane.up" => e.divide(drift_shell::panes::Direction::Up),
            "pane.down" => e.divide(drift_shell::panes::Direction::Down),
            "pane.zoom" => e.zoom_pane(),
            "pane.merge" => e.merge_panes(),
            "edit.undo" | "edit.redo" => e.action(command, json!({})).map(|_| ()),
            "edit.select_all" => e.action("cursor.select_all", json!({})).map(|_| ()),
            "tab.next" | "tab.previous" => {
                e.cycle_tab(command == "tab.previous");

                Ok(())
            }
            _ => return Ran::NoSuchCommand,
        };
        if result.is_ok() {
            Ran::Ran
        } else {
            Ran::NotNow
        }
    }
    fn show_panel(&self, panel: &str) {
        *self.panel.borrow_mut() = Some(panel.into());
    }
    fn engine(&self, name: &str, args: Value) -> Result<Value, Failure> {
        if !supported(name) {
            return Err(Failure::new(
                "not_allowed",
                "Local control supports document reads, in-memory edits and feature commands.",
            ));
        }
        let mut e = self.editor.borrow_mut();
        let result = e
            .engine
            .run(name, args)
            .map_err(|err| Failure::new(err.code, err.message))?;
        if name == "marks.set" {
            for t in &mut e.tabs {
                t.annotation_revision = None;
            }
        }
        if name == "doc.new" {
            e.add(result.clone())
                .map_err(|why| Failure::new("not_opened", why))?;
        }
        Ok(result)
    }
    fn engine_asked(&self, _: Changed) {
        let mut e = self.editor.borrow_mut();
        if let Err(err) = e.sync_tabs() {
            e.notice = err;
        }
    }
    fn features_changed(&self) {
        self.update.set(true);
    }
}

impl LocalControl {
    pub fn new(e: &mut Editor) -> Answer<Self> {
        let mut commands = e.run("commands.describe", json!({}))?;
        if let Some(rows) = commands["commands"].as_array_mut() {
            rows.retain(|rule| rule["name"].as_str().is_some_and(supported));
        }
        e.saved_events = Some(vec![]);
        Ok(Self {
            server: Server::new(&commands),
            settings: vec![],
            showing: None,
            form: None,
            generation: 0,
            timers: vec![],
            previous: tabs(e),
            caret: None,
        })
    }
    #[cfg(test)]
    pub fn receive(&mut self, e: &mut Editor, line: &[u8]) {
        self.message(e, 1, line)
    }
    pub fn message(&mut self, e: &mut Editor, id: u64, line: &[u8]) {
        let host = Adapter::new(e);
        self.server.received(line, id, &host);
        let request = host.panel.into_inner();
        let changed = host.update.get();
        if changed {
            self.status(e);
        }
        if let Some(id) = request {
            self.show(e, &id);
        } else if changed && let Some(id) = self.showing.clone() {
            if e.show_results && e.heading.starts_with("Feature · ") {
                self.show(e, &id);
            } else {
                self.showing = None;
            }
        }
    }
    fn status(&self, e: &mut Editor) {
        e.feature_status = self
            .server
            .features
            .statuses()
            .into_iter()
            .map(|s| s.text)
            .collect::<Vec<_>>()
            .join(" · ");
    }
    pub fn show(&mut self, e: &mut Editor, id: &str) {
        let Some(panel) = self.server.features.panel(id) else {
            self.showing = None;
            self.form = None;
            e.show_results = false;
            return;
        };
        self.showing = Some(panel.id.clone());
        if panel.kind == Kind::Form {
            if self.form.as_ref().is_none_or(|f| &f.original != panel) {
                self.generation += 1;
                self.form = Some(Form {
                    original: panel.clone(),
                    fields: panel.fields.clone(),
                });
            }
            self.draw_form(e);
            return;
        }
        self.form = None;
        let mut rows: Vec<_> = panel.text.lines().map(|s| Row::new(s, "")).collect();
        if panel.kind == Kind::Table && !panel.columns.is_empty() {
            rows.push(Row::new(panel.columns.join(" · "), ""));
        }
        let mut stack = panel
            .items
            .iter()
            .rev()
            .map(|item| (0, item))
            .collect::<Vec<_>>();
        while let Some((level, item)) = stack.pop() {
            let title = if item.cells.is_empty() {
                item.title.clone()
            } else {
                item.cells.join(" · ")
            };
            rows.push(
                Row::new(format!("{}{title}", "  ".repeat(level)), &item.detail)
                    .with(Effect::Feature(panel.id.clone(), item.id.clone())),
            );
            stack.extend(item.children.iter().rev().map(|child| (level + 1, child)));
        }
        e.panel(format!("Feature · {}", panel.title), rows);
    }
    pub fn observe(&mut self, e: &mut Editor) {
        let current = tabs(e);
        for t in &current {
            if !self.previous.iter().any(|prior| prior.doc == t.doc) {
                self.server.document_opened(t.doc, t.path.as_deref());
            }
        }
        if let Some(queue) = e.saved_events.as_mut() {
            for (doc, path) in queue.drain(..) {
                self.server.document_saved(doc, Some(&path));
            }
        }
        for i in 0..e.tabs.len() {
            let t = &e.tabs[i];
            if !self.server.has_marks() {
                e.tabs[i].annotations.clear();
                continue;
            }
            if t.annotation_revision != Some(t.revision) {
                let doc = t.document;
                if let Ok(list) = e.run("marks.list", json!({"doc":doc})) {
                    e.tabs[i].annotations = drift_shell::features::marks_by_line(&list, "");
                    e.tabs[i].annotation_revision = Some(e.tabs[i].revision);
                }
            }
        }
        for t in &self.previous {
            if !current.iter().any(|item| item.doc == t.doc) {
                self.server.document_closed(t.doc, t.path.as_deref());
            }
        }
        self.previous = current;
        let t = e.tab();
        let position = (t.document, t.line, t.column);
        if self.caret != Some(position) {
            self.caret = Some(position);
            self.server.caret_moved(
                t.document,
                t.path.as_ref().and_then(|p| p.to_str()),
                t.line,
                t.column,
            );
        }
        if let Some((panel, item)) = e.feature_choice.take() {
            self.server.choose(&item, &panel);
        }
        let now = Instant::now();
        self.timers.extend(
            self.server
                .take_timers()
                .into_iter()
                .map(|timer| (now + Duration::from_millis(timer.delay_ms()), timer)),
        );
        self.timers.retain(|(deadline, timer)| {
            if *deadline > now {
                return true;
            }
            self.server.fire(timer);
            false
        });
    }
    #[cfg(test)]
    pub fn outbox(&mut self) -> Vec<String> {
        self.server
            .take_outbox()
            .into_iter()
            .map(|(_, line)| line)
            .collect()
    }
    pub fn close(&mut self, e: &mut Editor) {
        self.form = None;
        self.server.stop(&Adapter::new(e));
        e.feature_status.clear();
        if e.heading.starts_with("Feature · ") {
            e.show_results = false;
        }
        e.feature_choice = None;
        e.saved_events = None;
        for t in &mut e.tabs {
            t.annotations.clear();
            t.annotation_revision = None;
        }
    }
}

impl LocalControl {
    fn draw_form(&self, e: &mut Editor) {
        let Some(form) = &self.form else {
            return;
        };
        let mut rows: Vec<_> = form
            .fields
            .iter()
            .map(|f| {
                let value = match f.kind {
                    FieldKind::Check => {
                        if f.value == true {
                            "Checked"
                        } else {
                            "Unchecked"
                        }
                    }
                    _ => f.value.as_str().unwrap_or_default(),
                };
                Row::new(
                    &f.label,
                    if value.is_empty() {
                        "Enter text…"
                    } else {
                        value
                    },
                )
            })
            .collect();
        rows.push(Row::new(&form.original.submit, "Send form to feature"));
        e.panel(format!("Feature · {}", form.original.title), rows);
    }
    pub fn form_len(&self, e: &Editor) -> Option<usize> {
        let f = self.form.as_ref()?;
        (e.show_results
            && self.showing.as_ref() == Some(&f.original.id)
            && e.heading == format!("Feature · {}", f.original.title)
            && self.server.features.panel(&f.original.id) == Some(&f.original))
        .then_some(f.fields.len())
    }
    pub fn form_field(&self, e: &Editor, index: usize) -> Answer<EditField> {
        if self.form_len(e).is_none_or(|len| index >= len) {
            return Err("This field is no longer available.".into());
        }
        Ok(EditField {
            generation: self.generation,
            index,
            field: self.form.as_ref().unwrap().fields[index].clone(),
        })
    }
    pub fn fill(&mut self, e: &mut Editor, edit: &EditField, value: Value) -> Answer {
        let active = self.form_field(e, edit.index)?;
        if active.generation != edit.generation || active.field != edit.field {
            return Err("The form changed. Open this field again.".into());
        }
        let valid = match edit.field.kind {
            FieldKind::Check => value.is_boolean(),
            FieldKind::Choice => edit.field.options.iter().any(|v| value == *v),
            FieldKind::Text => value
                .as_str()
                .is_some_and(|v| v.len() <= 16384 && !v.contains(['\n', '\r', '\0'])),
        };
        if !valid {
            return Err("Choose a valid field value.".into());
        }
        self.form.as_mut().unwrap().fields[edit.index].value = value;
        self.draw_form(e);
        Ok(())
    }
    pub fn send_form(&mut self, e: &mut Editor) -> Answer {
        self.form_len(e).ok_or("The form has changed.")?;
        let form = self.form.as_ref().unwrap();
        let values = form
            .fields
            .iter()
            .map(|f| (f.id.clone(), f.value.clone()))
            .collect();
        if !self.server.submit(values, &form.original.id) {
            return Err("The form is no longer connected.".into());
        }
        e.notice = format!("Sent to {}", form.original.feature);
        Ok(())
    }
}
use drift_shell::{
    control::{Identity, new_token},
    feature_programs::{self, Program},
};
impl LocalControl {
    pub fn discover(
        &mut self,
        e: &mut Editor,
        dir: &Path,
        settings: &Path,
    ) -> (Vec<Program>, Vec<String>) {
        self.server.requires_token = true;
        let (mut programs, problems) = feature_programs::programs(dir);
        let mut warnings: Vec<_> = problems
            .into_iter()
            .map(|p| format!("{} · {}", p.name, p.message))
            .collect();
        let mut seen = std::collections::BTreeSet::new();
        programs.retain(|p| {
            let valid = dir.is_absolute()
                && p.folder.symlink_metadata().is_ok_and(|v| v.is_dir())
                && p.folder
                    .join("feature.toml")
                    .symlink_metadata()
                    .is_ok_and(|v| v.is_file())
                && p.id.starts_with(|c: char| c.is_ascii_lowercase())
                && p.id.chars().all(|c| {
                    c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '-' | '_')
                })
                && seen.insert(p.id.clone());
            if !valid {
                warnings.push(format!(
                    "{} · Invalid feature path or duplicate identifier",
                    p.name
                ));
            }
            valid
        });
        let config = settings
            .symlink_metadata()
            .ok()
            .filter(|v| v.is_file() && v.len() < 1024 * 1024)
            .and_then(|_| std::fs::read_to_string(settings).ok())
            .map(|text| drift_shell::toml::Document::parse(&text));
        let (mut values, errors) = feature_programs::settings(&programs, config.as_ref());
        if let Some(file) = config {
            warnings.extend(
                file.diagnostics
                    .into_iter()
                    .map(|d| format!("{} · {}", d.line, d.message)),
            );
        }
        warnings.extend(
            errors
                .into_iter()
                .map(|p| format!("{} · {}", p.line, p.message)),
        );
        // Apply only declared settings of installed programs. A feature never
        // receives another program's preferences or a stale value of a new type.
        self.settings.clear();
        let saved = if e.config {
            match e.run("config.list", json!({"kind":"windows_feature"})) {
                Ok(data) => data,
                Err(why) => {
                    warnings.push(why);
                    Value::Null
                }
            }
        } else {
            Value::Null
        };
        let overrides: std::collections::HashMap<_, _> = items(&saved["entries"])
            .iter()
            .map(|v| (word(&v["name"]), &v["value"]))
            .collect();
        for program in &programs {
            let Some(map) = values.get_mut(&program.id) else {
                continue;
            };
            for key in program.settings.keys() {
                let Some(base) = map.get_mut(key) else {
                    continue;
                };
                let name = format!("{}.{key}", program.id);
                let mut setting = FeatureSetting {
                    name,
                    base: base.clone(),
                    value: base.clone(),
                };
                if let Some(&value) = overrides.get(setting.name.as_str()) {
                    if setting.valid(value) {
                        *base = value.clone();
                        setting.value = value.clone();
                    } else {
                        warnings.push(format!(
                            "{} · Wrong type for feature setting. Restore it in Settings.",
                            setting.name
                        ));
                    }
                }
                self.settings.push(setting);
            }
        }
        self.server.set_feature_settings(values);
        (programs, warnings)
    }
    pub fn configure_feature(
        &self,
        e: &mut Editor,
        f: &FeatureSetting,
        input: Option<&str>,
    ) -> Answer {
        if !self.settings.contains(f) || !e.options.features {
            return Err("Feature settings changed. Reopen Settings.".into());
        }
        if let Some(text) = input {
            let value = if f.base.is_string() {
                json!(text)
            } else {
                serde_json::from_str(text).map_err(|_| "Enter a valid value.")?
            };
            if !f.valid(&value) {
                return Err("Enter a value of the same type as the feature default.".into());
            }
            e.run(
                "config.set",
                json!({"kind":"windows_feature","name":f.name,"value":value}),
            )?;
        } else {
            e.run(
                "config.reset",
                json!({"kind":"windows_feature","name":f.name}),
            )?;
        }
        Ok(())
    }
    pub fn allow(&mut self, p: &Program) -> String {
        let token = new_token();
        self.server.admit(
            &token,
            Identity {
                name: p.name.clone(),
                permissions: p.permissions.clone(),
            },
        );
        token
    }
    pub fn drop_peer(&mut self, e: &mut Editor, id: u64) {
        self.server.closed(id, &Adapter::new(e));
        self.status(e);
        if let Some(panel) = self.showing.clone()
            && self.server.features.panel(&panel).is_none()
        {
            self.form = None;
            self.showing = None;
            if e.heading.starts_with("Feature · ") {
                e.show_results = false;
            }
        }
        for t in &mut e.tabs {
            t.annotation_revision = None;
        }
    }
}
