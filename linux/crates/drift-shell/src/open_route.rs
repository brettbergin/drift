//! Where a file that was asked for opens: a port of the Mac's `OpenRoute`
//! (Sources/DriftCore/OpenRoute.swift), less Quick Edit, which Linux has
//! no file manager's preview to come from.
//!
//! A file already open is shown where it is. One something waits on
//! (`drift --wait`) gets a window of its own, so that closing it says the
//! waiting is over. Any other goes to the window whose folder holds it,
//! then to the window in front, then to a window of its own.

use std::path::{Path, PathBuf};

use crate::window_folders;

/// Where a file opens.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Route {
    /// It is open already: the window that has it shows it.
    WhereItIs,
    /// A tab of the window whose folder it is in.
    FolderWindow,
    /// A tab of the window in front.
    FrontWindow,
    /// A window of its own.
    OwnWindow,
}

/// Where a file opens, given whether something waits on it, whether a
/// window has it open already, whether a window is on a folder it is in,
/// and whether there is a window in front to add a tab to.
#[must_use]
pub fn route(
    waiter: bool,
    is_open: bool,
    has_folder_window: bool,
    has_front_window: bool,
) -> Route {
    if is_open {
        return Route::WhereItIs;
    }
    // Closing its window is how a waiter is told: nothing else may be in
    // that window.
    if waiter {
        return Route::OwnWindow;
    }
    if has_folder_window {
        return Route::FolderWindow;
    }
    if has_front_window {
        Route::FrontWindow
    } else {
        Route::OwnWindow
    }
}

/// Which of the windows, each by its folders, is the file at `path`'s
/// home: the first with a folder it is in.
#[must_use]
pub fn home(path: &Path, windows: &[Vec<PathBuf>]) -> Option<usize> {
    windows
        .iter()
        .position(|folders| window_folders::holding(path, folders).is_some())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_goes_where_it_is_then_to_its_folders_window() {
        assert_eq!(route(false, true, true, true), Route::WhereItIs);
        assert_eq!(route(true, true, true, true), Route::WhereItIs);
        assert_eq!(route(true, false, true, true), Route::OwnWindow);
        assert_eq!(route(false, false, true, true), Route::FolderWindow);
        assert_eq!(route(false, false, true, false), Route::FolderWindow);
        assert_eq!(route(false, false, false, true), Route::FrontWindow);
        assert_eq!(route(false, false, false, false), Route::OwnWindow);
    }

    #[test]
    fn home_is_the_first_window_with_a_folder_holding_the_file() {
        let windows = vec![
            vec![],
            vec![PathBuf::from("/w/api"), PathBuf::from("/w/web")],
            vec![PathBuf::from("/w/web")],
        ];
        assert_eq!(home(Path::new("/w/web/src/a.ts"), &windows), Some(1));
        assert_eq!(home(Path::new("/w/api/x"), &windows), Some(1));
        assert_eq!(home(Path::new("/w/other/x"), &windows), None);
        assert_eq!(home(Path::new("/w/webby/x"), &windows), None);
    }
}
