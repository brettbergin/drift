//! A folder's tree: its entries as `workspace.children` gives them, and
//! which rows have changed as git sees it (the Mac's `TreeMarks`,
//! Sources/DriftCore/TreeMarks.swift).

use std::collections::HashMap;

use serde::Deserialize;
use serde_json::Value;

/// What an entry is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    /// A folder, which has entries of its own.
    Folder,
    /// Anything else.
    File,
}

/// One row of a folder's tree.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Entry {
    /// Its name.
    pub name: String,
    /// Where it is, from the folder's root, with `/` between names.
    pub path: String,
    /// A folder or a file.
    pub kind: Kind,
    /// Whether git ignores it.
    #[serde(default)]
    pub ignored: bool,
    /// The language pack that knows it, if one does.
    #[serde(default)]
    pub language: Option<String>,
}

/// The entries of `workspace.children`'s answer, in its order: folders
/// first, then files, each by name. Nothing for an answer that is not one.
#[must_use]
pub fn entries(answer: &Value) -> Vec<Entry> {
    answer
        .get("entries")
        .and_then(Value::as_array)
        .map(|entries| {
            entries
                .iter()
                .filter_map(|entry| Entry::deserialize(entry).ok())
                .collect()
        })
        .unwrap_or_default()
}

/// How a row of a folder's tree has changed, as git sees it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mark {
    /// New to the repository: git does not know it, or it is only staged.
    Added,
    /// Changed, renamed, or in a conflict; and a folder that holds
    /// changes of more than one kind.
    Modified,
    /// Gone, or going from the next commit.
    Deleted,
}

impl Mark {
    /// What two changes in one row come to: the same if they are, and
    /// changed if not.
    fn with(self, other: Option<Self>) -> Self {
        match other {
            None => self,
            Some(other) if other == self => self,
            Some(_) => Self::Modified,
        }
    }

    /// Which of a theme's 16 colors it is drawn in: green, blue, red, as
    /// the Mac's change marks are (palette 2, 4 and 1).
    #[must_use]
    pub fn palette(self) -> usize {
        match self {
            Self::Added => 2,
            Self::Modified => 4,
            Self::Deleted => 1,
        }
    }
}

/// Which rows of a folder's tree have changed, and how, from how git
/// says the repository the folder is in stands.
///
/// A file is marked as it has changed. A folder is marked if anything in
/// it, however deep, has: as what is in it has, all one way, or as
/// changed if not. A file that is gone has no row, so only its folders
/// say so.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Marks {
    files: HashMap<String, Mark>,
    folders: HashMap<String, Mark>,
}

impl Marks {
    /// The marks for the tree of `folder`, a full path, from `status`
    /// (the result of `git.status`), whose paths are from the
    /// repository's top folder. Nothing is marked for a status of no
    /// repository, or a folder outside it.
    #[must_use]
    pub fn new(status: &Value, folder: &str) -> Self {
        let mut marks = Self::default();
        if !status
            .get("repository")
            .and_then(Value::as_bool)
            .unwrap_or(false)
        {
            return marks;
        }
        let root = status.get("root").and_then(Value::as_str).unwrap_or("");
        let folder = folder.trim_end_matches('/');
        let root = root.trim_end_matches('/');
        let prefix = if folder == root {
            String::new()
        } else if let Some(rest) = folder.strip_prefix(&format!("{root}/")) {
            format!("{rest}/")
        } else {
            return marks;
        };
        for entry in status
            .get("entries")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            let Some(path) = entry.get("path").and_then(Value::as_str) else {
                continue;
            };
            let Some(mark) = mark_of(entry) else { continue };
            marks.add(mark, path, &prefix, true);
            // What was renamed is gone from where it was.
            if let Some(from) = entry.get("from").and_then(Value::as_str) {
                marks.add(Mark::Deleted, from, &prefix, false);
            }
        }
        marks
    }

    /// The mark of the row at `path`, a folder or a file; none if it has
    /// not changed.
    #[must_use]
    pub fn mark(&self, path: &str, folder: bool) -> Option<Mark> {
        if folder {
            self.folders.get(path).copied()
        } else {
            self.files.get(path).copied()
        }
    }

    /// The mark of the folder itself, as its top row in a tree of
    /// several folders has it: as any folder that holds a change is
    /// marked. None if nothing in it has changed.
    #[must_use]
    pub fn whole(&self) -> Option<Mark> {
        self.files
            .values()
            .chain(self.folders.values())
            .fold(None, |was, mark| Some(mark.with(was)))
    }

    /// Whether nothing is marked.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.files.is_empty() && self.folders.is_empty()
    }

    fn add(&mut self, mark: Mark, path: &str, prefix: &str, file: bool) {
        let Some(in_tree) = path.strip_prefix(prefix) else {
            return;
        };
        if file {
            let was = self.files.get(in_tree).copied();
            self.files.insert(in_tree.to_owned(), mark.with(was));
        }
        let mut folder = in_tree;
        while let Some(slash) = folder.rfind('/') {
            folder = &folder[..slash];
            let was = self.folders.get(folder).copied();
            self.folders.insert(folder.to_owned(), mark.with(was));
        }
    }
}

/// How one file of git's status has changed, staged and not.
fn mark_of(entry: &Value) -> Option<Mark> {
    if entry
        .get("conflicted")
        .and_then(Value::as_bool)
        .unwrap_or(false)
    {
        return Some(Mark::Modified);
    }
    let side = |name: &str| entry.get(name).and_then(Value::as_str).unwrap_or("none");
    let sides = [side("index"), side("worktree")];
    if sides.contains(&"deleted") {
        return Some(Mark::Deleted);
    }
    if sides.contains(&"added") || sides.contains(&"untracked") {
        return Some(Mark::Added);
    }
    if sides
        .iter()
        .all(|side| *side == "none" || *side == "ignored")
    {
        return None;
    }
    Some(Mark::Modified)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn entries_are_read_from_the_engines_answer() {
        let answer = json!({"entries": [
            {"name": "src", "path": "src", "kind": "folder", "ignored": false},
            {"name": "run", "path": "run", "kind": "file", "ignored": true, "language": "bash"},
            {"name": "odd", "kind": "file"},
        ]});
        let read = entries(&answer);
        assert_eq!(read.len(), 2);
        assert_eq!(read[0].kind, Kind::Folder);
        assert!(read[1].ignored);
        assert_eq!(read[1].language.as_deref(), Some("bash"));
        assert!(entries(&json!(null)).is_empty());
    }

    fn status(entries: Value) -> Value {
        json!({"repository": true, "root": "/r", "head": {}, "entries": entries})
    }

    #[test]
    fn a_file_is_marked_as_it_has_changed_and_its_folders_with_it() {
        let marks = Marks::new(
            &status(json!([
                {"path": "a/b/new.rs", "index": "none", "worktree": "untracked", "conflicted": false},
                {"path": "a/old.rs", "index": "deleted", "worktree": "none", "conflicted": false},
                {"path": "c.rs", "index": "modified", "worktree": "none", "conflicted": false},
                {"path": "d.rs", "index": "none", "worktree": "none", "conflicted": true},
            ])),
            "/r",
        );
        assert_eq!(marks.mark("a/b/new.rs", false), Some(Mark::Added));
        assert_eq!(marks.mark("a/b", true), Some(Mark::Added));
        // Added and deleted inside it: a folder of mixed changes is changed.
        assert_eq!(marks.mark("a", true), Some(Mark::Modified));
        assert_eq!(marks.mark("c.rs", false), Some(Mark::Modified));
        assert_eq!(marks.mark("d.rs", false), Some(Mark::Modified));
        assert_eq!(marks.mark("a", false), None);
    }

    #[test]
    fn a_rename_leaves_its_old_folder_marked_as_gone() {
        let marks = Marks::new(
            &status(json!([
                {"path": "new/x.rs", "from": "old/x.rs", "index": "renamed", "worktree": "none", "conflicted": false},
            ])),
            "/r",
        );
        assert_eq!(marks.mark("new/x.rs", false), Some(Mark::Modified));
        assert_eq!(marks.mark("old", true), Some(Mark::Deleted));
        assert_eq!(marks.mark("old/x.rs", false), None);
    }

    #[test]
    fn a_folder_inside_the_repository_sees_its_own_part() {
        let marks = Marks::new(
            &status(json!([
                {"path": "sub/x.rs", "index": "modified", "worktree": "none", "conflicted": false},
                {"path": "elsewhere.rs", "index": "modified", "worktree": "none", "conflicted": false},
            ])),
            "/r/sub",
        );
        assert_eq!(marks.mark("x.rs", false), Some(Mark::Modified));
        assert_eq!(marks.mark("elsewhere.rs", false), None);
        assert!(Marks::new(&status(json!([])), "/other").is_empty());
    }

    #[test]
    fn a_folder_as_a_whole_is_marked_as_what_it_holds() {
        let added = Marks::new(
            &status(json!([
                {"path": "a/new.rs", "index": "none", "worktree": "untracked", "conflicted": false},
            ])),
            "/r",
        );
        assert_eq!(added.whole(), Some(Mark::Added));
        let mixed = Marks::new(
            &status(json!([
                {"path": "a/new.rs", "index": "none", "worktree": "untracked", "conflicted": false},
                {"path": "gone.rs", "index": "deleted", "worktree": "none", "conflicted": false},
            ])),
            "/r",
        );
        assert_eq!(mixed.whole(), Some(Mark::Modified));
        assert_eq!(Marks::default().whole(), None);
    }

    #[test]
    fn no_repository_marks_nothing() {
        assert!(Marks::new(&json!({"repository": false}), "/r").is_empty());
    }

    #[test]
    fn ignored_files_are_not_marked() {
        let marks = Marks::new(
            &status(json!([
                {"path": "x", "index": "none", "worktree": "ignored", "conflicted": false},
            ])),
            "/r",
        );
        assert!(marks.is_empty());
    }
}
