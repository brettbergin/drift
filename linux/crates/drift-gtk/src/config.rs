//! The settings folder, read live (docs/config.md, docs/theme.md):
//! `config.toml`, `theme.toml` and `themes/` are read when drift starts and
//! again the moment one is saved, and the theme follows the system's dark
//! and light mode. Reading is `drift_shell::settings::Loaded`; this is what
//! takes it in: the editors' colors and look, and the chrome's.

use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::time::Duration;

use adw::prelude::*;
use gtk::{gdk, gio, glib};

use crate::editor::{EditorView, metrics};
use drift_shell::settings::{Loaded, Settings, Store};
use drift_shell::theme::{self, Accent, ThemeColors};
use drift_shell::{places, toml::Diagnostic};

struct Live {
    store: Option<Store>,
    loaded: Loaded,
    colors: ThemeColors,
    /// The look the settings last gave, so that a save that leaves it alone
    /// does not undo the font size keys.
    look: Option<metrics::Look>,
    /// What was last reported, so a save reports only what is new.
    reported: Vec<(String, Diagnostic)>,
    css: gtk::CssProvider,
    /// Kept alive: a monitor dropped stops watching. With the folders
    /// they watch.
    monitors: Vec<(PathBuf, gio::FileMonitor)>,
}

thread_local! {
    static LIVE: RefCell<Option<Live>> = const { RefCell::new(None) };
    static BOOKED: Cell<bool> = const { Cell::new(false) };
}

/// Reads the settings, takes them in, and watches for changes and for the
/// system's dark and light mode. Called once, at startup.
pub fn start() {
    let store = places::config_dir(|name| std::env::var(name).ok()).map(|dir| Store::new(&dir));
    let css = gtk::CssProvider::new();
    if let Some(display) = gdk::Display::default() {
        gtk::style_context_add_provider_for_display(
            &display,
            &css,
            gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
        );
    }
    LIVE.with(|live| {
        live.replace(Some(Live {
            store,
            loaded: Loaded::read(None),
            colors: theme::named(theme::STANDARD).unwrap_or_else(ThemeColors::plain),
            look: None,
            reported: Vec::new(),
            css,
            monitors: Vec::new(),
        }));
    });
    adw::StyleManager::default().connect_dark_notify(|_| apply());
    reload();
}

/// How opaque a pane without the keyboard is drawn, from 0.15 to 1
/// (`appearance.unfocused_pane_opacity`).
pub fn unfocused_pane_opacity() -> f64 {
    LIVE.with(|live| {
        live.borrow()
            .as_ref()
            .map_or(1.0, |live| live.loaded.settings.unfocused_pane_opacity)
    })
}

/// The colors to draw in now.
pub fn colors() -> ThemeColors {
    LIVE.with(|live| {
        live.borrow()
            .as_ref()
            .map(|live| live.colors.clone())
            .unwrap_or_else(|| theme::named(theme::STANDARD).unwrap_or_else(ThemeColors::plain))
    })
}

/// The settings folder, if there is one.
pub fn store() -> Option<Store> {
    LIVE.with(|live| live.borrow().as_ref().and_then(|live| live.store.clone()))
}

/// What the folder said when it was last read.
pub fn loaded() -> Loaded {
    LIVE.with(|live| {
        live.borrow()
            .as_ref()
            .map_or_else(|| Loaded::read(None), |live| live.loaded.clone())
    })
}

/// A save comes as several events (a file written beside, then moved):
/// they are read once, a moment after the first.
fn book_reload() {
    if BOOKED.with(|booked| booked.replace(true)) {
        return;
    }
    glib::timeout_add_local_once(Duration::from_millis(120), || {
        BOOKED.with(|booked| booked.set(false));
        reload();
    });
}

/// The folders to watch for `store`: the settings folder and its themes,
/// or for one that is not there yet, the nearest folder above it that is,
/// so that making it is seen.
fn folders_to_watch(store: &Store) -> Vec<PathBuf> {
    let mut folders: Vec<PathBuf> = Vec::new();
    for wanted in [store.folder.clone(), store.themes()] {
        let found = wanted
            .ancestors()
            .find(|folder| folder.is_dir())
            .map(Path::to_path_buf);
        if let Some(found) = found
            && !folders.contains(&found)
        {
            folders.push(found);
        }
    }
    folders
}

/// Watches what `folders_to_watch` names now, if that is not what is watched.
fn watch(live: &mut Live) {
    let Some(store) = &live.store else { return };
    let folders = folders_to_watch(store);
    if live
        .monitors
        .iter()
        .map(|(folder, _)| folder)
        .eq(folders.iter())
    {
        return;
    }
    for (_, monitor) in live.monitors.drain(..) {
        monitor.cancel();
    }
    for folder in folders {
        match gio::File::for_path(&folder)
            .monitor_directory(gio::FileMonitorFlags::WATCH_MOVES, gio::Cancellable::NONE)
        {
            Ok(monitor) => {
                monitor.connect_changed(|_, _, _, _| book_reload());
                live.monitors.push((folder, monitor));
            }
            Err(error) => {
                crate::log::problem("the settings folder cannot be watched", &error.to_string());
            }
        }
    }
}

/// Reads the folder again and takes in what it says.
pub fn reload() {
    let store = store();
    let loaded = Loaded::read(store.as_ref());
    LIVE.with(|live| {
        if let Some(live) = live.borrow_mut().as_mut() {
            let new: Vec<_> = loaded
                .problems
                .iter()
                .filter(|problem| !live.reported.contains(problem))
                .cloned()
                .collect();
            for (file, problem) in &new {
                crate::log::problem(
                    &format!("{file}, line {}: {}", problem.line, problem.message),
                    "",
                );
            }
            live.reported.clone_from(&loaded.problems);
            live.loaded = loaded;
            watch(live);
        }
    });
    apply();
    let uses_git = self::loaded().settings.uses_git;
    if uses_git != crate::git::enabled() {
        crate::git::set_enabled(uses_git);
        for window in crate::window::all() {
            window.git_turned();
        }
    }
    crate::lsp::settings_changed();
    crate::control::settings_changed();
}

/// Styles the chrome again: the font size keys changed how big it is.
pub fn restyle() {
    LIVE.with(|live| {
        if let Some(live) = live.borrow().as_ref() {
            live.css
                .load_from_string(&css(&live.colors, &live.loaded.settings));
        }
    });
}

/// Whether the system is in dark mode. Without a system preference (no
/// settings portal) it is light, as libadwaita has it.
fn system_is_dark() -> bool {
    let manager = adw::StyleManager::default();
    manager.system_supports_color_schemes() && manager.is_dark()
}

/// Takes in the settings last read, for the mode the system is in.
fn apply() {
    let dark = system_is_dark();
    let Some((colors, note, look)) = LIVE.with(|live| {
        let mut live = live.borrow_mut();
        let live = live.as_mut()?;
        let (colors, note) = live.loaded.colors(dark);
        live.colors = colors.clone();
        let look = look_of(&live.loaded.settings);
        let changed = live.look.as_ref().is_none_or(|old| !same_look(old, &look));
        live.look = Some(look.clone());
        if changed {
            // Before the chrome is styled, which scales with it.
            metrics::set_look(look.clone());
        }
        live.css
            .load_from_string(&css(&colors, &live.loaded.settings));
        Some((colors, note, changed.then_some(look)))
    }) else {
        return;
    };
    if let Some(note) = note {
        crate::log::problem(&note, "");
    }
    // Without a system preference, the chrome that libadwaita draws (menus,
    // dialogs) takes the theme's side.
    let manager = adw::StyleManager::default();
    if !manager.system_supports_color_schemes() {
        let scheme = if colors.is_dark() {
            adw::ColorScheme::ForceDark
        } else {
            adw::ColorScheme::ForceLight
        };
        if manager.color_scheme() != scheme {
            manager.set_color_scheme(scheme);
        }
    }
    let _ = look;
    for window in gtk::Window::list_toplevels() {
        if let Ok(window) = window.downcast::<gtk::Window>() {
            each_editor(window.upcast_ref(), &|editor| {
                editor.set_theme(colors.clone());
            });
            window.queue_resize();
        }
    }
    crate::preview::redraw_all();
    for window in crate::window::all() {
        window.restyle();
    }
}

fn each_editor(widget: &gtk::Widget, run: &dyn Fn(&EditorView)) {
    if let Some(editor) = widget.downcast_ref::<EditorView>() {
        run(editor);
    }
    let mut child = widget.first_child();
    while let Some(widget) = child {
        each_editor(&widget, run);
        child = widget.next_sibling();
    }
}

/// The editor's look as the settings give it. The fonts named come first,
/// then the ones drift falls back on.
fn look_of(settings: &Settings) -> metrics::Look {
    let standard = metrics::Look::default();
    let mut families = settings.font_families.clone();
    families.push(standard.font_family);
    metrics::Look {
        font_family: families.join(", "),
        font_size: settings.font_size,
        line_height: settings.line_height,
        padding_x: settings.padding_x as f64,
        padding_y: settings.padding_y as f64,
        cursor: settings.cursor,
    }
}

fn same_look(one: &metrics::Look, other: &metrics::Look) -> bool {
    one.font_family == other.font_family
        && one.font_size == other.font_size
        && one.line_height == other.line_height
        && one.padding_x == other.padding_x
        && one.padding_y == other.padding_y
        && one.cursor == other.cursor
}

/// The chrome in the theme's colors, as the Mac's windows are.
fn css(theme: &ThemeColors, settings: &Settings) -> String {
    let hex = |color: theme::Rgb| color.written();
    // The window's background, as clear as the setting says: the panes
    // draw none of their own, so it is behind every one of them.
    // Without a compositor nothing shows through, and a clear background
    // would only be drawn darker.
    let composited = gdk::Display::default().is_some_and(|display| display.is_composited());
    let opacity = if composited {
        settings.background_opacity.clamp(0.0, 1.0)
    } else {
        1.0
    };
    let background = format!("alpha({}, {opacity:.3})", hex(theme.background));
    let divider = settings
        .divider_color
        .map_or_else(|| hex(theme.foreground.mixed(theme.background, 0.7)), hex);
    let foreground = hex(theme.foreground);
    let subtext = hex(theme.color(Accent::Subtext.source()));
    let rule = hex(theme.foreground.mixed(theme.background, 0.85));
    let focus = hex(theme.color(Accent::Focus.source()));
    let raised = hex(theme.foreground.mixed(theme.background, 0.93));
    let selection = hex(theme.selection_background);
    let selected = hex(theme.selection_foreground);
    format!(
        "window.drift-window {{ background-color: {background}; color: {foreground}; }}
         window.drift-window headerbar, window.drift-window .bottom-bar {{
            background-color: transparent; color: {foreground}; box-shadow: none; }}
         window.drift-window headerbar {{ border-bottom: 1px solid {rule}; }}
         window.drift-window .bottom-bar {{ border-top: 1px solid {rule}; }}
         window.drift-window headerbar .subtitle {{ color: {subtext}; }}
         label.drift-status {{ color: {subtext}; padding: 3px 14px; font-size: 0.85em; }}
         drifteditor:focus-visible {{ outline: none; }}
         textview.drift-preview, textview.drift-preview text {{ background-color: transparent; color: {foreground}; }}
         paned.drift-panes > separator {{ background: none; }}
         paned.drift-panes.horizontal > separator {{ box-shadow: inset 1px 0 {divider}; }}
         paned.drift-panes.vertical > separator {{ box-shadow: inset 0 1px {divider}; }}
         box.drift-tab-drop-before {{ box-shadow: inset 2px 0 0 0 {focus}; }}
         box.drift-tab-drop-after {{ box-shadow: inset -2px 0 0 0 {focus}; }}
         box.drift-pane-drop-left {{ box-shadow: inset 6px 0 0 0 {focus}; }}
         box.drift-pane-drop-right {{ box-shadow: inset -6px 0 0 0 {focus}; }}
         box.drift-pane-drop-up {{ box-shadow: inset 0 6px 0 0 {focus}; }}
         box.drift-pane-drop-down {{ box-shadow: inset 0 -6px 0 0 {focus}; }}
         textview.drift-preview text selection {{ background-color: {selection}; color: {selected}; }}
         box.drift-tabbar {{ border-bottom: 1px solid {rule}; min-height: 30px; }}
         box.drift-tab {{ padding: 0 2px 0 4px; border-right: 1px solid {rule};
            border-top: 2px solid transparent; color: {subtext}; }}
         box.drift-tab-showing {{ background-color: {raised}; color: {foreground}; }}
         box.drift-tabbar-focused box.drift-tab-showing {{ border-top-color: {focus}; }}
         label.drift-tab-looked {{ font-style: italic; }}
         button.drift-tab-name {{ padding: 2px 6px; min-height: 0; font-size: 0.9em; color: inherit; }}
         button.drift-tab-close {{ min-width: 18px; min-height: 18px; padding: 0; opacity: 0.6; }}
         button.drift-tab-close:hover {{ opacity: 1; }}
         box.drift-pins {{ padding-left: 8px; }}
         button.drift-pin {{ min-height: 0; padding: 0 6px; margin: 2px 0; border-radius: 4px;
            font-size: 0.8em; color: {foreground}; }}
         {pin_colors}
         .drift-picker {{ background-color: {background}; color: {foreground}; }}
         .drift-picker-entry {{ margin: 10px; }}
         .drift-picker-list {{ background: none; }}
         .drift-picker-row {{ padding: 5px 14px; }}
         .drift-picker-key {{ font-size: 0.9em; }}
         @define-color accent_bg_color {focus};
         @define-color accent_color {focus};
         {crumbs}
         {outline}
         {tasks}
         {sidebar}
         {git}
         {flow}
         {chrome}
         .drift-chrome popover.drift-lsp-note label, .drift-chrome popover.drift-lsp-signature label, .drift-chrome label.drift-lsp-prose {{ font-family: {prose}; }}",
        pin_colors = (1..=drift_shell::pins::SLOTS)
            .map(|slot| {
                let color = theme.palette[drift_shell::pins::palette_index(slot)];
                format!(
                    "button.drift-pin-{slot} {{ background: alpha({}, 0.45); }}",
                    color.written()
                )
            })
            .collect::<Vec<_>>()
            .join("\n"),
        crumbs = crate::crumbs::style(&rule),
        outline = crate::outline::style(&subtext),
        tasks = crate::tasks::style(&rule, &subtext),
        sidebar = crate::sidebar::style(theme),
        git = crate::gitview::style(theme),
        flow = crate::flow::style(theme),
        // What a server says is prose in the system's font, its code in
        // drift's (markup), as the Mac's panels have it.
        prose = gtk::Settings::default()
            .and_then(|settings| settings.gtk_font_name())
            .and_then(|name| gtk::pango::FontDescription::from_string(&name).family())
            .map_or_else(|| "sans-serif".to_owned(), |family| format!("\"{family}\"")),
        chrome = drift_shell::chrome::css(
            &settings.font_families,
            drift_shell::chrome::scale(metrics::look().font_size, metrics::settled_size()),
        ),
    )
}
