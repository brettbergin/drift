//! `DRIFT_SCREENSHOT=out.png`: once the first window has drawn, write it
//! to a picture and quit. The smoke run (`make linux-smoke`) and the
//! pictures in pull requests use it; nothing else does.

use adw::prelude::*;
use gtk::{gdk, glib, graphene};

// Booked once: later windows do not book it again.
thread_local! {
    static BOOKED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Books the picture, if `DRIFT_SCREENSHOT` asks for one.
pub fn maybe(app: adw::Application) {
    let Some(path) = std::env::var_os("DRIFT_SCREENSHOT").filter(|path| !path.is_empty()) else {
        return;
    };
    if BOOKED.with(|booked| booked.replace(true)) {
        return;
    }
    let delay = std::env::var("DRIFT_SCREENSHOT_DELAY_MS")
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(1500);
    glib::timeout_add_local_once(std::time::Duration::from_millis(delay), move || {
        let written = app
            .active_window()
            .is_some_and(|window| write(&window, &path));
        if !written {
            crate::log::problem("the screenshot could not be written", "");
        }
        app.quit();
    });
}

fn write(window: &gtk::Window, path: &std::ffi::OsStr) -> bool {
    let width = window.width();
    let height = window.height();
    let paintable = gtk::WidgetPaintable::new(Some(window));
    let snapshot = gtk::Snapshot::new();
    paintable.snapshot(&snapshot, f64::from(width), f64::from(height));
    let Some(node) = snapshot.to_node() else {
        return false;
    };
    let Some(renderer) = window.renderer() else {
        return false;
    };
    let bounds = graphene::Rect::new(0.0, 0.0, width as f32, height as f32);
    let texture: gdk::Texture = renderer.render_texture(&node, Some(&bounds));
    texture.save_to_png(path).is_ok()
}
