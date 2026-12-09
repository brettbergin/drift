//! Check for Updates on Linux (`drift_shell::updates`): asks the feed by
//! itself as `updates.check` and `updates.interval_minutes` say, shows a
//! newer version at the end of the status line, and on Check for Updates
//! says what it found and offers what fits how drift was installed: apt
//! (through `pkexec`, or the command to type) or the tarball's own
//! update, which restarts drift.

use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};

use adw::prelude::*;
use gtk::{gio, glib};

use drift_shell::places;
use drift_shell::updates::{self, Answer, Install, Kind, Manifest};

thread_local! {
    /// How this drift was installed, if it is a release build that says.
    static INSTALL: RefCell<Option<Install>> = const { RefCell::new(None) };
    /// The newer version found, if any: what the status line shows.
    static OFFER: RefCell<Option<Manifest>> = const { RefCell::new(None) };
    /// Every window's notice button.
    static BUTTONS: RefCell<Vec<glib::WeakRef<gtk::Button>>> = const { RefCell::new(Vec::new()) };
    /// A check is running.
    static CHECKING: Cell<bool> = const { Cell::new(false) };
    /// The drift to start once this one has quit: an update put it there.
    static RESTART: RefCell<Option<PathBuf>> = const { RefCell::new(None) };
}

/// This build's version.
fn installed() -> &'static str {
    drift_kernel::version()
}

/// Finds how drift was installed and starts asking by itself.
pub fn start(app: &adw::Application) {
    let install = std::env::current_exe()
        .ok()
        .and_then(|exe| Install::find(&exe));
    INSTALL.with(|kept| kept.replace(install));
    let action = gio::SimpleAction::new("app.check-for-updates", None);
    let shown = app.clone();
    action.connect_activate(move |_, _| check_now(&shown));
    app.add_action(&action);
    // Asked once a minute whether a check is due: the first soon after
    // starting, then as often as the settings say.
    glib::timeout_add_seconds_local(60, || {
        check_if_due();
        glib::ControlFlow::Continue
    });
    glib::timeout_add_seconds_local_once(5, check_if_due);
}

/// The drift an update put in place, to start after this one quits.
pub fn restart_with() -> Option<PathBuf> {
    RESTART.with(RefCell::take)
}

/// A button for the end of a window's status line: hidden until a newer
/// version is found, then naming it; pressing it is Check for Updates.
pub fn notice_button() -> gtk::Button {
    let button = gtk::Button::new();
    button.add_css_class("flat");
    button.add_css_class("drift-status");
    button.set_action_name(Some("app.app.check-for-updates"));
    BUTTONS.with(|buttons| {
        let mut buttons = buttons.borrow_mut();
        buttons.retain(|weak| weak.upgrade().is_some());
        buttons.push(button.downgrade());
    });
    show_offer(&button);
    button
}

fn show_offer(button: &gtk::Button) {
    let label = OFFER.with(|offer| {
        offer
            .borrow()
            .as_ref()
            .map(|manifest| format!("New version {} available", manifest.version))
    });
    button.set_visible(label.is_some());
    button.set_label(label.as_deref().unwrap_or(""));
}

fn set_offer(manifest: Option<Manifest>) {
    OFFER.with(|offer| offer.replace(manifest));
    BUTTONS.with(|buttons| {
        for button in buttons.borrow().iter().filter_map(glib::WeakRef::upgrade) {
            show_offer(&button);
        }
    });
}

/// The file the time of the last check is kept in.
fn last_check_file() -> Option<PathBuf> {
    places::state_dir(|name| std::env::var(name).ok()).map(|dir| dir.join("update-checked"))
}

fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs())
}

fn check_if_due() {
    let settings = crate::config::loaded().settings;
    if !settings.checks_for_updates || CHECKING.with(Cell::get) {
        return;
    }
    let Some(install) = INSTALL.with(|install| install.borrow().clone()) else {
        return;
    };
    let file = last_check_file();
    let last = file
        .as_ref()
        .and_then(|file| std::fs::read_to_string(file).ok())
        .and_then(|text| text.trim().parse().ok());
    if !updates::due(last, now(), settings.update_interval_minutes) {
        return;
    }
    if let Some(file) = &file {
        if let Some(dir) = file.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let _ = std::fs::write(file, now().to_string());
    }
    ask(install, |answer| {
        match answer {
            Ok(Answer::Available(manifest)) => set_offer(Some(manifest)),
            Ok(Answer::UpToDate) => set_offer(None),
            // Asking by itself, drift says nothing of a failure: the
            // next check may reach the feed.
            Err(why) => crate::log::problem("the update feed could not be read", &why),
        }
    });
}

/// Asks the feed off the main thread; `then` has the answer on it.
fn ask(install: Install, then: impl FnOnce(Result<Answer, String>) + 'static) {
    CHECKING.with(|checking| checking.set(true));
    glib::spawn_future_local(async move {
        let answer = gio::spawn_blocking(move || updates::check(&install, installed()))
            .await
            .unwrap_or_else(|_| Err("the check stopped".to_owned()));
        CHECKING.with(|checking| checking.set(false));
        then(answer);
    });
}

/// Check for Updates: asks now and says what came of it.
fn check_now(app: &adw::Application) {
    let window = app.active_window();
    let Some(install) = INSTALL.with(|install| install.borrow().clone()) else {
        alert(
            window.as_ref(),
            "This build does not update itself",
            &format!(
                "drift {} was built from its source, not installed from a release. Releases are at \
                 https://github.com/brettbergin/drift/releases, and the apt repository is in the README.",
                installed()
            ),
        );
        return;
    };
    if CHECKING.with(Cell::get) {
        return;
    }
    let app = app.clone();
    ask(install.clone(), move |answer| {
        let window = app.active_window();
        match answer {
            Ok(Answer::UpToDate) => {
                set_offer(None);
                alert(
                    window.as_ref(),
                    &format!("drift {} is up to date", installed()),
                    "There is no newer release.",
                );
            }
            Ok(Answer::Available(manifest)) => {
                set_offer(Some(manifest.clone()));
                offer(&app, window.as_ref(), &install, manifest);
            }
            Err(why) => alert(window.as_ref(), "drift could not check for updates", &why),
        }
    });
}

fn alert(over: Option<&gtk::Window>, title: &str, detail: &str) {
    let alert = adw::AlertDialog::new(Some(title), Some(detail));
    alert.add_response("ok", "OK");
    alert.present(over);
}

/// The dialog for a newer version: apt's way or the tarball's.
fn offer(
    app: &adw::Application,
    over: Option<&gtk::Window>,
    install: &Install,
    manifest: Manifest,
) {
    let (title, detail, notes) = updates::describe(install.kind, &manifest, installed());
    let dialog = adw::AlertDialog::new(Some(&title), Some(&detail));
    if !notes.is_empty() {
        dialog.set_extra_child(Some(&notes_view(&notes)));
    }
    dialog.add_response("later", "Later");
    match install.kind {
        Kind::Apt => {
            dialog.add_response("copy", "Copy Command");
            dialog.add_response("install", "Update with apt");
        }
        Kind::Tarball => dialog.add_response("install", "Install and Restart"),
    }
    dialog.set_response_appearance("install", adw::ResponseAppearance::Suggested);
    dialog.set_default_response(Some("install"));
    dialog.set_close_response("later");
    let app = app.clone();
    let install = install.clone();
    dialog.connect_response(None, move |_, response| match response {
        "copy" => copy_command(),
        "install" if install.kind == Kind::Apt => {
            update_with_apt(&app, &install, &manifest.version)
        }
        "install" => update_tarball(&app, &install, manifest.clone()),
        _ => {}
    });
    dialog.present(over);
}

/// The tallest the notes box grows before it scrolls. Long notes once
/// made the dialog taller than the window, hiding its buttons.
const NOTES_MAX_HEIGHT: i32 = 240;

/// A release's notes in a box that scrolls past `NOTES_MAX_HEIGHT`.
fn notes_view(notes: &str) -> gtk::ScrolledWindow {
    let label = gtk::Label::new(Some(notes));
    label.set_wrap(true);
    label.set_wrap_mode(gtk::pango::WrapMode::WordChar);
    label.set_xalign(0.0);
    label.set_yalign(0.0);
    label.set_selectable(true);
    label.add_css_class("caption");
    label.set_margin_top(6);
    label.set_margin_bottom(6);
    label.set_margin_start(8);
    label.set_margin_end(8);
    let scroll = gtk::ScrolledWindow::new();
    scroll.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Automatic);
    scroll.set_propagate_natural_height(true);
    scroll.set_max_content_height(NOTES_MAX_HEIGHT);
    scroll.add_css_class("card");
    scroll.set_child(Some(&label));
    scroll
}

fn copy_command() {
    if let Some(display) = gtk::gdk::Display::default() {
        display.clipboard().set_text(updates::APT_COMMAND);
    }
}

/// Runs apt through pkexec; the system asks for the password.
fn update_with_apt(app: &adw::Application, install: &Install, version: &str) {
    let argv: Vec<std::ffi::OsString> = updates::apt_update_argv()
        .into_iter()
        .map(Into::into)
        .collect();
    let argv: Vec<&std::ffi::OsStr> = argv.iter().map(std::ffi::OsString::as_os_str).collect();
    let fallback = format!(
        "Update drift from a terminal instead:\n\n{}",
        updates::APT_COMMAND
    );
    let process = match gio::Subprocess::newv(&argv, gio::SubprocessFlags::NONE) {
        Ok(process) => process,
        Err(error) => {
            crate::log::problem("pkexec could not be started", &error.to_string());
            alert(
                app.active_window().as_ref(),
                "drift could not run apt",
                &fallback,
            );
            return;
        }
    };
    let app = app.clone();
    let binary = install.root.join("bin/drift");
    let version = version.to_owned();
    process.wait_check_async(None::<&gio::Cancellable>, move |result| {
        let window = app.active_window();
        if result.is_ok() {
            set_offer(None);
            restart_dialog(&app, window.as_ref(), &version, binary.clone());
        } else {
            // 126 and 127: the password was not given, or pkexec is not
            // there. Either way, the command to type.
            alert(window.as_ref(), "drift was not updated", &fallback);
        }
    });
}

/// Updates a tarball install off the main thread, then restarts.
fn update_tarball(app: &adw::Application, install: &Install, manifest: Manifest) {
    let root = install.root.clone();
    let app = app.clone();
    glib::spawn_future_local(async move {
        let version = manifest.version.clone();
        let done = gio::spawn_blocking(move || updates::update_tarball(&root, &manifest))
            .await
            .unwrap_or_else(|_| Err("the update stopped".to_owned()));
        let window = app.active_window();
        match done {
            Ok(()) => {
                set_offer(None);
                restart(&app, binary());
            }
            Err(why) => {
                crate::log::problem("the update was not installed", &why);
                alert(
                    window.as_ref(),
                    &format!("drift {version} was not installed"),
                    &format!("{why}\n\nThis version of drift is unchanged."),
                );
            }
        }
    });
}

fn binary() -> PathBuf {
    INSTALL.with(|install| {
        install.borrow().as_ref().map_or_else(
            || PathBuf::from("drift"),
            |install| install.root.join("bin/drift"),
        )
    })
}

fn restart_dialog(
    app: &adw::Application,
    over: Option<&gtk::Window>,
    version: &str,
    binary: PathBuf,
) {
    let dialog = adw::AlertDialog::new(
        Some(&format!("drift {version} is installed")),
        Some("Restart drift to use it. Your windows and unsaved changes come back."),
    );
    dialog.add_response("later", "Later");
    dialog.add_response("restart", "Restart");
    dialog.set_response_appearance("restart", adw::ResponseAppearance::Suggested);
    dialog.set_close_response("later");
    let app = app.clone();
    dialog.connect_response(Some("restart"), move |_, _| restart(&app, binary.clone()));
    dialog.present(over);
}

/// Quits as Quit does (the session is kept), and starts `binary` once
/// this drift has let go of its name.
fn restart(app: &adw::Application, binary: PathBuf) {
    RESTART.with(|restart| restart.replace(Some(binary)));
    app.activate_action("app.quit", None);
}

/// Starts the drift an update put in place, after this one has quit.
pub fn start_again(binary: &Path) {
    use std::os::unix::process::CommandExt;
    let error = std::process::Command::new(binary).exec();
    crate::log::problem("the updated drift could not be started", &error.to_string());
}
