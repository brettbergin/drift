//! The folders of one window, as far as that is a matter of their
//! paths: what the tree calls each, whether a folder chosen is new to
//! the window, how they are put in another order, and where each row of
//! a tree of several folders comes from. A port of the Mac's
//! `WindowFolders` (Sources/DriftCore/WindowFolders.swift).
//!
//! A tree of one folder has no top row, and its paths are from the
//! folder. In a tree of several, each folder's top row has the path of
//! its place among the window's folders (`0`, `1`), and what is under it
//! that number, a slash, and its path from the folder (`1/src/main.rs`).

use std::path::{Path, PathBuf};

/// What a folder's top row in the tree says.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Label {
    /// The folder's own name.
    pub name: String,
    /// The name of the folder it is in, when another of the window's
    /// folders has the same name; shown after it.
    pub parent: Option<String>,
}

impl Label {
    /// The two together, as plain text: `api - work`.
    #[must_use]
    pub fn text(&self) -> String {
        match &self.parent {
            Some(parent) => format!("{} - {parent}", self.name),
            None => self.name.clone(),
        }
    }
}

/// What adding a folder to a window would be.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Placement {
    /// A folder of its own: it is added.
    New,
    /// The window has it already, at this place.
    Already(usize),
    /// It is inside the window's folder at this place, at this path
    /// from it.
    Inside(usize, String),
    /// It holds the window's folders at these places.
    Holds(Vec<usize>),
}

fn name(path: &Path) -> String {
    path.file_name().map_or_else(
        || "/".to_owned(),
        |name| name.to_string_lossy().into_owned(),
    )
}

/// The labels of the folders at `roots`, in their order.
#[must_use]
pub fn labels(roots: &[PathBuf]) -> Vec<Label> {
    let names: Vec<String> = roots.iter().map(|root| name(root)).collect();
    roots
        .iter()
        .enumerate()
        .map(|(index, root)| {
            let clashes = names
                .iter()
                .enumerate()
                .any(|(other, each)| other != index && *each == names[index]);
            Label {
                name: names[index].clone(),
                parent: clashes.then(|| {
                    let parent = root.parent().unwrap_or(Path::new("/"));
                    let mut suffix = PathBuf::new();
                    for part in parent.iter().rev() {
                        suffix = Path::new(part).join(suffix);
                        if !roots.iter().enumerate().any(|(i, p)| {
                            i != index
                                && names[i] == names[index]
                                && p.parent().is_some_and(|dir| dir.ends_with(&suffix))
                        }) {
                            break;
                        }
                    }
                    suffix
                        .components()
                        .collect::<PathBuf>()
                        .to_string_lossy()
                        .into_owned()
                }),
            }
        })
        .collect()
}

/// `path` as a path from `folder`, if it is under it and not it.
fn relative(path: &Path, folder: &Path) -> Option<String> {
    let rest = path.strip_prefix(folder).ok()?;
    (!rest.as_os_str().is_empty()).then(|| rest.to_string_lossy().into_owned())
}

/// What adding the folder at `path` to a window on `roots` would be.
#[must_use]
pub fn placement(path: &Path, roots: &[PathBuf]) -> Placement {
    if let Some(index) = roots.iter().position(|root| root == path) {
        return Placement::Already(index);
    }
    for (index, root) in roots.iter().enumerate() {
        if let Some(inside) = relative(path, root) {
            return Placement::Inside(index, inside);
        }
    }
    let held: Vec<usize> = (0..roots.len())
        .filter(|index| relative(&roots[*index], path).is_some())
        .collect();
    if held.is_empty() {
        Placement::New
    } else {
        Placement::Holds(held)
    }
}

/// `items` with the one at `from` moved to `to`: what is between moves
/// up or down one to make room. Past the end is the end; nothing at
/// `from`, nothing moves.
#[must_use]
pub fn moving<T: Clone>(items: &[T], from: usize, to: usize) -> Vec<T> {
    let mut moved = items.to_vec();
    if from >= moved.len() {
        return moved;
    }
    let item = moved.remove(from);
    let to = to.min(moved.len());
    moved.insert(to, item);
    moved
}

/// The path in a tree of several folders of `relative`, a path from the
/// folder at place `folder`; the empty path is its top row.
#[must_use]
pub fn tree_path(folder: usize, relative: &str) -> String {
    if relative.is_empty() {
        folder.to_string()
    } else {
        format!("{folder}/{relative}")
    }
}

/// Which folder the row at `tree_path`, in a tree of several folders, is
/// of, and its path from that folder. `None` for a path that is no row's.
#[must_use]
pub fn split(tree_path: &str) -> Option<(usize, String)> {
    let (head, rest) = match tree_path.split_once('/') {
        Some((head, rest)) => (head, rest),
        None => (tree_path, ""),
    };
    if head.is_empty() || !head.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    Some((head.parse().ok()?, rest.to_owned()))
}

/// What is open in a tree, by its paths (`tree_path`s with several
/// folders), as what is open in each of `count` folders, by paths from
/// it. A folder's own path, the empty one, is in its list when its top
/// row is open; a tree of one folder has no top row, and is always open.
#[must_use]
pub fn open_by_folder(tree_paths: &[String], count: usize) -> Vec<Vec<String>> {
    let mut open = vec![Vec::new(); count];
    if count == 1 {
        open[0].push(String::new());
        open[0].extend(tree_paths.iter().filter(|path| !path.is_empty()).cloned());
        return open;
    }
    for path in tree_paths {
        if let Some((folder, relative)) = split(path)
            && folder < count
        {
            open[folder].push(relative);
        }
    }
    open
}

/// Which of the folders at `roots` the whole path `path` is in, or is:
/// the first that holds it (the Mac's `folder(of:)`).
#[must_use]
pub fn holding(path: &Path, roots: &[PathBuf]) -> Option<usize> {
    roots
        .iter()
        .position(|root| path == root || relative(path, root).is_some())
}

/// The folder in front of a window on `roots`: the one the file in front
/// (`front_file`) is in, or the first. What works on one folder (git's
/// commands, Flow) works on it, as on the Mac. `None` with no folders.
#[must_use]
pub fn in_front(roots: &[PathBuf], front_file: Option<&Path>) -> Option<usize> {
    if roots.is_empty() {
        return None;
    }
    Some(
        front_file
            .and_then(|file| holding(file, roots))
            .unwrap_or(0),
    )
}

/// What Open Folder asks before it puts a window of several folders on
/// the one chosen, all the others going (the Mac's `askToCloseFolders`):
/// the question, what is said under it, and the button that goes on.
pub const CLOSE_FOLDERS: (&str, &str, &str) = (
    "Close every folder of this window?",
    "Open Folder puts the window on the one folder chosen. The tabs stay open.",
    "Open Folder",
);

/// The other way: the tree's paths of what is open in each folder.
#[must_use]
pub fn open_in_tree(by_folder: &[Vec<String>]) -> Vec<String> {
    if let [only] = by_folder {
        return only
            .iter()
            .filter(|path| !path.is_empty())
            .cloned()
            .collect();
    }
    by_folder
        .iter()
        .enumerate()
        .flat_map(|(folder, open)| open.iter().map(move |path| tree_path(folder, path)))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn paths(all: &[&str]) -> Vec<PathBuf> {
        all.iter().map(PathBuf::from).collect()
    }

    #[test]
    fn shared_suffixes_show_the_shortest_unique_parent() {
        let roots = [
            PathBuf::from("/one/src/api"),
            PathBuf::from("/two/src/api"),
            PathBuf::from("/two/dev/api"),
        ];
        for n in [2, 3] {
            let labels = labels(&roots[..n]);
            assert_eq!(
                labels.iter().map(Label::text).collect::<Vec<_>>(),
                ["api - one/src", "api - two/src", "api - dev"][..n]
            );
        }
    }

    #[test]
    fn labels_name_the_parent_only_where_names_clash() {
        let labels = labels(&paths(&["/work/api", "/home/api", "/work/web"]));
        assert_eq!(labels[0].text(), "api - work");
        assert_eq!(labels[1].text(), "api - home");
        assert_eq!(labels[2].text(), "web");
        assert_eq!(labels[2].parent, None);
    }

    #[test]
    fn placement_says_what_adding_would_be() {
        let roots = paths(&["/a/one", "/a/two"]);
        assert_eq!(placement(Path::new("/b"), &roots), Placement::New);
        assert_eq!(
            placement(Path::new("/a/two"), &roots),
            Placement::Already(1)
        );
        assert_eq!(
            placement(Path::new("/a/one/src/x"), &roots),
            Placement::Inside(0, "src/x".into())
        );
        assert_eq!(
            placement(Path::new("/a"), &roots),
            Placement::Holds(vec![0, 1])
        );
        // By whole names.
        assert_eq!(placement(Path::new("/a/one2"), &roots), Placement::New);
    }

    #[test]
    fn moving_makes_room() {
        let items = [0, 1, 2, 3];
        assert_eq!(moving(&items, 0, 2), vec![1, 2, 0, 3]);
        assert_eq!(moving(&items, 3, 0), vec![3, 0, 1, 2]);
        assert_eq!(moving(&items, 1, 9), vec![0, 2, 3, 1]);
        assert_eq!(moving(&items, 7, 0), vec![0, 1, 2, 3]);
    }

    #[test]
    fn what_is_open_is_kept_by_folder() {
        let tree: Vec<String> = ["0", "0/src", "1/docs"].map(str::to_owned).to_vec();
        let by_folder = open_by_folder(&tree, 2);
        assert_eq!(
            by_folder,
            vec![
                vec![String::new(), "src".to_owned()],
                vec!["docs".to_owned()]
            ]
        );
        assert_eq!(open_in_tree(&by_folder), tree);
        let one: Vec<String> = vec!["src".to_owned()];
        let by_folder = open_by_folder(&one, 1);
        assert_eq!(by_folder, vec![vec![String::new(), "src".to_owned()]]);
        assert_eq!(open_in_tree(&by_folder), one);
    }

    #[test]
    fn the_folder_in_front_is_the_file_in_fronts() {
        let roots = paths(&["/a/one", "/a/two"]);
        assert_eq!(holding(Path::new("/a/two/src/x.rs"), &roots), Some(1));
        assert_eq!(holding(Path::new("/a/two"), &roots), Some(1));
        assert_eq!(holding(Path::new("/a/twofold/x.rs"), &roots), None);
        assert_eq!(in_front(&roots, Some(Path::new("/a/two/x.rs"))), Some(1));
        // A file in none of them, or none, leaves the first in front.
        assert_eq!(in_front(&roots, Some(Path::new("/b/x.rs"))), Some(0));
        assert_eq!(in_front(&roots, None), Some(0));
        assert_eq!(in_front(&[], None), None);
    }

    #[test]
    fn tree_paths_go_both_ways() {
        assert_eq!(tree_path(1, ""), "1");
        assert_eq!(tree_path(1, "src/a.rs"), "1/src/a.rs");
        assert_eq!(split("1/src/a.rs"), Some((1, "src/a.rs".into())));
        assert_eq!(split("12"), Some((12, String::new())));
        assert_eq!(split("src/a.rs"), None);
        assert_eq!(split(""), None);
    }
}
