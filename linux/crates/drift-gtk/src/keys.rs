//! The keys of drift's commands: `keys.toml` over the defaults
//! (`drift_shell::keys`), given to GTK as accelerators of the commands'
//! actions, and read again the moment the file is saved.
//!
//! A command is the action named after it (`commands::action_name`): in
//! the app's group for what needs no window, in the window's for the rest.

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

use adw::prelude::*;
use gtk::gio;

use drift_shell::commands::{self, Command};
use drift_shell::keys::Keymap;
use drift_shell::places;

/// Commands that are the app's, not a window's, besides `app.*`.
const APP_COMMANDS: &[&str] = &["file.new", "file.open", "file.open_folder"];

/// The detailed action of `command`: `win.file.save-as`, `app.app.quit`.
pub fn detailed_action(command: &str) -> String {
    let group = if command.starts_with("app.") || APP_COMMANDS.contains(&command) {
        "app"
    } else {
        "win"
    };
    format!("{group}.{}", commands::action_name(command))
}

/// The detailed action of a feature's command `id`, as the Features menu
/// has it: `app.feature-run::todo.add`.
pub fn feature_action(id: &str) -> String {
    format!("{}::{id}", crate::menus::FEATURE_RUN)
}

thread_local! {
    static SHARED: RefCell<Option<Rc<Keys>>> = const { RefCell::new(None) };
}

/// The app's keys, once `Keys::install` has run.
pub fn shared() -> Option<Rc<Keys>> {
    SHARED.with(|shared| shared.borrow().clone())
}

/// The settings were read again: the keys are too, when they are kept
/// with them in the database.
pub fn settings_changed() {
    if !crate::config::kept() {
        return;
    }
    let app = gio::Application::default().and_downcast::<adw::Application>();
    if let (Some(keys), Some(app)) = (shared(), app) {
        keys.reload(&app);
    }
}

/// The commands and their keys, kept up with the keys file.
pub struct Keys {
    catalog: Vec<Command>,
    keymap: RefCell<Keymap>,
    file: Option<PathBuf>,
    /// What the file held when it was last read, so that one save,
    /// which a watcher hears of more than once, is taken in once.
    read: RefCell<Option<Option<String>>>,
    monitor: RefCell<Option<gio::FileMonitor>>,
}

impl Keys {
    /// Reads the keys file, gives `app` its keys, and watches the file.
    pub fn install(app: &adw::Application) -> Rc<Self> {
        let file =
            places::config_dir(|name| std::env::var(name).ok()).map(|dir| dir.join("keys.toml"));
        let keys = Rc::new(Self {
            catalog: commands::catalog(),
            keymap: RefCell::new(Keymap::default()),
            file,
            read: RefCell::new(None),
            monitor: RefCell::new(None),
        });
        // The keys the commands come with, kept beside the person's.
        crate::config::seed(
            "key",
            keys.catalog
                .iter()
                .map(|command| {
                    let key = drift_shell::keys::default_key(command).unwrap_or_default();
                    (command.id.clone(), serde_json::Value::from(key))
                })
                .collect(),
        );
        keys.reload(app);
        SHARED.with(|shared| shared.replace(Some(Rc::clone(&keys))));
        if let Some(path) = keys.file.as_ref().filter(|_| !crate::config::kept()) {
            match gio::File::for_path(path)
                .monitor_file(gio::FileMonitorFlags::NONE, None::<&gio::Cancellable>)
            {
                Ok(monitor) => {
                    let weak = Rc::downgrade(&keys);
                    let app = app.clone();
                    monitor.connect_changed(move |_, _, _, event| {
                        if matches!(
                            event,
                            gio::FileMonitorEvent::ChangesDoneHint
                                | gio::FileMonitorEvent::Created
                                | gio::FileMonitorEvent::Deleted
                        ) && let Some(keys) = weak.upgrade()
                        {
                            keys.reload(&app);
                        }
                    });
                    keys.monitor.replace(Some(monitor));
                }
                Err(error) => {
                    crate::log::problem("the keys file cannot be watched", &error.to_string());
                }
            }
        }
        keys
    }

    /// Reads the keys file again and gives every command its key.
    fn reload(&self, app: &adw::Application) {
        // From the settings database when the settings are kept there,
        // written as keys.toml would be; otherwise from the file.
        let text = match crate::config::store().filter(drift_shell::settings::Store::is_kept) {
            Some(store) => Some(store.read(&drift_shell::settings::SettingsFile::Keys))
                .filter(|text| !text.is_empty()),
            None => self
                .file
                .as_ref()
                .and_then(|path| std::fs::read_to_string(path).ok()),
        };
        if self.read.borrow().as_ref() == Some(&text) {
            return;
        }
        self.read.replace(Some(text.clone()));
        let keymap = Keymap::new(&self.catalog, text.as_deref());
        for diagnostic in &keymap.diagnostics {
            let line = diagnostic
                .line
                .map_or(String::new(), |line| format!("line {line}: "));
            crate::log::problem(
                "a key in keys.toml was not taken",
                &format!("{line}{}", diagnostic.message),
            );
        }
        for command in &self.catalog {
            let accelerator = keymap.key(&command.id).map(|chord| chord.accelerator());
            let accelerators: Vec<&str> = accelerator.as_deref().into_iter().collect();
            app.set_accels_for_action(&detailed_action(&command.id), &accelerators);
        }
        // A feature's command has the key the file gives its id, on the
        // Features menu's item for it, whether or not its feature is there
        // yet; one the file no longer gives loses it.
        let had: Vec<String> = self
            .keymap
            .borrow()
            .bindings()
            .map(|(id, _)| id.to_owned())
            .filter(|id| !self.is_drift_s(id))
            .collect();
        for id in had {
            if keymap.key(&id).is_none() {
                app.set_accels_for_action(&feature_action(&id), &[]);
            }
        }
        for (id, chord) in keymap.bindings() {
            if !self.is_drift_s(id) {
                app.set_accels_for_action(&feature_action(id), &[&chord.accelerator()]);
            }
        }
        self.keymap.replace(keymap);
    }

    /// Whether `id` is one of drift's own commands, not a feature's.
    fn is_drift_s(&self, id: &str) -> bool {
        self.catalog.iter().any(|command| command.id == id)
    }

    /// Every command, in the order of docs/keys.md.
    pub fn catalog(&self) -> &[Command] {
        &self.catalog
    }

    /// The key of `command` as keys.toml writes keys (`ctrl+shift+p`),
    /// as the file set it; None for a command with none.
    pub fn key_text(&self, command: &str) -> Option<String> {
        self.keymap.borrow().key(command).map(ToString::to_string)
    }

    /// How the key of `command` is shown: `Shift+Ctrl+P`. Empty for none.
    pub fn label(&self, command: &str) -> String {
        self.keymap
            .borrow()
            .key(command)
            .and_then(|chord| gtk::accelerator_parse(chord.accelerator()))
            .map(|(key, modifiers)| gtk::accelerator_get_label(key, modifiers).to_string())
            .unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn app_commands_are_the_app_s() {
        assert_eq!(detailed_action("app.quit"), "app.app.quit");
        assert_eq!(detailed_action("file.open"), "app.file.open");
        assert_eq!(detailed_action("file.save_as"), "win.file.save-as");
    }

    #[test]
    fn every_default_key_is_one_gtk_reads() {
        // GTK reads an accelerator only once it has a display; its key is
        // GDK's, which needs none.
        let keymap = Keymap::new(&commands::catalog(), None);
        for (command, chord) in keymap.bindings() {
            let accelerator = chord.accelerator();
            let key = accelerator.rsplit('>').next().unwrap_or_default();
            assert!(
                gtk::gdk::Key::from_name(key).is_some(),
                "{command}: {accelerator}"
            );
        }
    }

    #[test]
    fn every_action_name_is_one_gio_takes() {
        for command in commands::catalog() {
            let name = commands::action_name(&command.id);
            assert!(gio::Action::name_is_valid(&name), "{name}");
        }
    }
}
