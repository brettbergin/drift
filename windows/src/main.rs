//! Native Windows editor. The model runs against the real kernel on any host.
#![cfg_attr(all(windows, not(test)), windows_subsystem = "windows")]
#![cfg_attr(not(windows), allow(dead_code))]
mod assistant;
mod editor;
#[cfg(windows)]
mod native;
mod session;
#[cfg(test)]
mod tests;
#[cfg(windows)]
fn main() {
    native::run()
}
#[cfg(not(windows))]
fn main() {
    eprintln!("Use make windows to build the Windows executable.");
}
