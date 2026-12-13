//! What a folder's tree does to the folder's files: a new file, a new
//! folder, a new name, a move, a copy beside itself, a copy in from
//! elsewhere, and the Trash. A port of
//! the Mac's `TreeFiles` (Sources/DriftCore/TreeFiles.swift).
//!
//! Paths are from the folder's root, with `/` between folders, as the
//! tree has them; the root itself is the empty path. Before anything is
//! touched the name is checked, and so is where it would go: nothing is
//! made or renamed outside the folder, and nothing that is there already
//! is written over. Where something is in the way the answer is
//! [`Problem::Exists`], which is a question to ask; asked again with
//! `replacing`, what was in the way goes to the Trash first. Nothing is
//! ever simply removed.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// Why something was not done. Nothing was changed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Problem {
    /// The name is empty, or all spaces.
    EmptyName,
    /// The name cannot be one: it has a slash in it, or is `.` or `..`.
    BadName(String),
    /// Something is there already, at this path from the root. Asking
    /// again with `replacing` moves it to the Trash first.
    Exists(String),
    /// It is, or would be, outside the folder.
    Outside,
    /// The folder at this path was to go into itself.
    IntoItself(String),
    /// There is nothing at this path, or what is there is not a folder
    /// to put something in.
    Missing(String),
    /// The system would not: what it said.
    Failed(String),
}

impl Problem {
    /// What is wrong, for a person to read.
    #[must_use]
    pub fn message(&self) -> String {
        match self {
            Self::EmptyName => "A name cannot be empty.".to_owned(),
            Self::BadName(name) => format!(
                "\"{name}\" cannot be a name: a name has no slash in it, and is not \".\" or \"..\"."
            ),
            Self::Exists(path) => format!(
                "There is already something named \"{}\" there.",
                name_of(path)
            ),
            Self::Outside => "That is outside the folder this window is on.".to_owned(),
            Self::IntoItself(path) => {
                format!("\"{}\" cannot be moved into itself.", name_of(path))
            }
            Self::Missing(path) => format!("\"{}\" is not there any more.", name_of(path)),
            Self::Failed(said) => said.clone(),
        }
    }
}

impl From<io::Error> for Problem {
    fn from(error: io::Error) -> Self {
        Self::Failed(error.to_string())
    }
}

/// Something that is now somewhere else: where it was and where it is,
/// from the root. A folder's change is everything in it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Change {
    /// Where it was.
    pub from: String,
    /// Where it is.
    pub to: String,
}

// MARK: Names and paths, which touch nothing

/// What is wrong with `name` as the name of a file or a folder, if
/// anything is.
#[must_use]
pub fn name_problem(name: &str) -> Option<Problem> {
    if name.chars().all(char::is_whitespace) {
        return Some(Problem::EmptyName);
    }
    let bad = name == "." || name == ".." || name.contains(['/', '\0', '\n', '\r']);
    bad.then(|| Problem::BadName(name.to_owned()))
}

/// The folder `path` is in: the empty path for what is in the root.
#[must_use]
pub fn folder_of(path: &str) -> &str {
    path.rfind('/').map_or("", |slash| &path[..slash])
}

/// The last name of `path`.
#[must_use]
pub fn name_of(path: &str) -> &str {
    path.rfind('/').map_or(path, |slash| &path[slash + 1..])
}

/// The path of `name` in `folder`.
#[must_use]
pub fn path_in(folder: &str, name: &str) -> String {
    if folder.is_empty() {
        name.to_owned()
    } else {
        format!("{folder}/{name}")
    }
}

/// Whether `path` is `folder` or something in it. By whole names:
/// `srcs/a` is not in `src`.
#[must_use]
pub fn is_inside(path: &str, folder: &str) -> bool {
    folder.is_empty() || path == folder || path.starts_with(&format!("{folder}/"))
}

/// Those of `paths` that are in none of the others, each once, in the
/// order they came: what to trash when a folder was picked along with
/// things in it.
#[must_use]
pub fn outermost(paths: &[String]) -> Vec<String> {
    let mut kept: Vec<String> = Vec::new();
    for path in paths {
        if kept.contains(path) {
            continue;
        }
        let in_another = paths
            .iter()
            .any(|other| other != path && !other.is_empty() && is_inside(path, other));
        if !in_another {
            kept.push(path.clone());
        }
    }
    kept
}

/// Where `path` is now that what was at `from` is at `to`: `None` if it
/// was neither `from` nor in it. For whole paths and paths from the root
/// alike.
#[must_use]
pub fn path_after_moving(path: &str, from: &str, to: &str) -> Option<String> {
    if path == from {
        return Some(to.to_owned());
    }
    if from.is_empty() {
        return None;
    }
    path.strip_prefix(from)
        .filter(|rest| rest.starts_with('/'))
        .map(|rest| format!("{to}{rest}"))
}

/// A name's stem and its extension with the dot, as the Mac splits
/// them: a name that starts with its only dot has no extension.
fn split_extension(name: &str) -> (&str, &str) {
    match name.rfind('.') {
        Some(dot) if dot > 0 && dot + 1 < name.len() => (&name[..dot], &name[dot..]),
        _ => (name, ""),
    }
}

/// `name`, or if `taken` says that is in use, the first of `name 2`,
/// `name 3`, and so on that is not. The number goes before the
/// extension: `notes 2.txt`.
pub fn free_name(name: &str, taken: impl Fn(&str) -> bool) -> String {
    if !taken(name) {
        return name.to_owned();
    }
    let (base, ending) = split_extension(name);
    let mut number = 2;
    loop {
        let candidate = format!("{base} {number}{ending}");
        if !taken(&candidate) {
            return candidate;
        }
        number += 1;
    }
}

/// The name of a copy of `name`: `name copy`, or if `taken` says that is
/// in use, the first of `name copy 2`, `name copy 3`, and so on that is
/// not. It goes before a file's extension (`notes copy.txt`); a folder
/// has none.
pub fn copy_name(name: &str, is_folder: bool, taken: impl Fn(&str) -> bool) -> String {
    let (base, ending) = if is_folder {
        (name, "")
    } else {
        split_extension(name)
    };
    let mut copy = format!("{base} copy{ending}");
    let mut number = 2;
    while taken(&copy) {
        copy = format!("{base} copy {number}{ending}");
        number += 1;
    }
    copy
}

/// What is asked before things go to the Trash, as the Mac asks it: a
/// heading and the words under it. `name` is the first's, `count` how
/// many, `folder` whether one is a folder, and `unsaved` how many
/// documents open on them have changes that are not saved (those stay
/// open).
#[must_use]
pub fn trash_question(name: &str, folder: bool, unsaved: usize, count: usize) -> (String, String) {
    let several = count > 1;
    let heading = if several {
        format!("Move {count} items to the Trash?")
    } else {
        format!("Move \"{name}\" to the Trash?")
    };
    let mut detail = match (several, folder) {
        (true, true) => "They, and everything in the folders, can be put back from the Trash.",
        (true, false) => "They can be put back from the Trash.",
        (false, true) => "The folder and everything in it can be put back from the Trash.",
        (false, false) => "It can be put back from the Trash.",
    }
    .to_owned();
    let on = if several { "them" } else { "it" };
    if unsaved == 1 {
        detail.push_str(&format!(
            " One document open on {on} has changes that are not saved; it stays open, with its text."
        ));
    } else if unsaved > 1 {
        detail.push_str(&format!(
            " {unsaved} documents open on {on} have changes that are not saved; they stay open, with their text."
        ));
    }
    (heading, detail)
}

// MARK: The files of a folder

/// Moves what is at a whole path to the Trash.
pub type Trash = Box<dyn Fn(&Path) -> Result<(), String>>;

/// What is done with something dropped on the tree: what is the folder's
/// own (by its path from the root) is moved; what comes from anywhere
/// else (by its whole path) is copied in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Dropped {
    /// Moved, from this path in the folder.
    Move(String),
    /// Copied in, from this whole path.
    Copy(PathBuf),
}

/// What each of `paths`, whole paths dropped on the tree of the folder at
/// `root`, is to have done to it.
#[must_use]
pub fn dropped(paths: &[PathBuf], root: &Path) -> Vec<Dropped> {
    paths
        .iter()
        .map(|whole| match whole.strip_prefix(root) {
            Ok(relative) if !relative.as_os_str().is_empty() => {
                Dropped::Move(relative.to_string_lossy().into_owned())
            }
            _ => Dropped::Copy(whole.clone()),
        })
        .collect()
}

/// What is asked before what was dropped replaces what is in its way:
/// the question and what it goes on to say. One name is asked about by
/// itself, several together.
#[must_use]
pub fn replace_question(names: &[String]) -> (String, String) {
    const TRASH: &str = "What is there now goes to the Trash, from where it can be put back.";
    if let [name] = names {
        return (
            format!("There is already something named \"{name}\" there. Replace it?"),
            TRASH.to_owned(),
        );
    }
    let listed: Vec<String> = names.iter().map(|name| format!("\"{name}\"")).collect();
    (
        format!(
            "There are already {} things with these names there. Replace them?",
            names.len()
        ),
        format!("{}. {TRASH}", listed.join(", ")),
    )
}

/// The files of one folder, to do things to.
pub struct TreeFiles {
    root: PathBuf,
    trash: Trash,
}

impl TreeFiles {
    /// The files of the folder at `root`. `trash` moves what is at a
    /// whole path to the Trash: the system's, unless a test gives
    /// another.
    #[must_use]
    pub fn new(root: &Path, trash: Trash) -> Self {
        Self {
            root: root.to_path_buf(),
            trash,
        }
    }

    /// The folder, by its whole path.
    #[must_use]
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// The whole path of `path`, a path from the root.
    #[must_use]
    pub fn whole(&self, path: &str) -> PathBuf {
        if path.is_empty() {
            self.root.clone()
        } else {
            self.root.join(path)
        }
    }

    /// Whether something is at `path`, and whether it is a folder. A
    /// link counts as what it is, not as what it leads to.
    fn kind(&self, path: &str) -> (bool, bool) {
        match fs::symlink_metadata(self.whole(path)) {
            Ok(meta) => (true, meta.is_dir()),
            Err(_) => (false, false),
        }
    }

    fn exists(&self, path: &str) -> bool {
        self.kind(path).0
    }

    /// Checks that `path` is written as a path from the root to
    /// something under it: not the root, not a whole path, and with no
    /// step back up.
    fn check_written(path: &str, allowing_root: bool) -> Result<(), Problem> {
        if path.is_empty() {
            return if allowing_root {
                Ok(())
            } else {
                Err(Problem::Outside)
            };
        }
        if path.starts_with('/')
            || path
                .split('/')
                .any(|step| step.is_empty() || step == "." || step == "..")
        {
            return Err(Problem::Outside);
        }
        Ok(())
    }

    /// Checks that `folder` is a folder there is, and that it really is
    /// in the root: a link in the tree may lead anywhere.
    fn check_folder(&self, folder: &str) -> Result<(), Problem> {
        Self::check_written(folder, true)?;
        let whole = self.whole(folder);
        if !whole.is_dir() {
            return Err(Problem::Missing(folder.to_owned()));
        }
        let resolved = whole
            .canonicalize()
            .map_err(|_| Problem::Missing(folder.to_owned()))?;
        let root = self
            .root
            .canonicalize()
            .map_err(|_| Problem::Missing(String::new()))?;
        if resolved.starts_with(&root) {
            Ok(())
        } else {
            Err(Problem::Outside)
        }
    }

    /// Checks that something is at `path`, under the root.
    fn check_there(&self, path: &str) -> Result<(), Problem> {
        Self::check_written(path, false)?;
        if !self.exists(path) {
            return Err(Problem::Missing(path.to_owned()));
        }
        self.check_folder(folder_of(path))
    }

    /// Makes way at `path` for something to go there: nothing to do if
    /// nothing is there; if something is, a question to ask, or with
    /// `replacing` its move to the Trash.
    fn clear(&self, path: &str, replacing: bool) -> Result<(), Problem> {
        if !self.exists(path) {
            return Ok(());
        }
        if !replacing {
            return Err(Problem::Exists(path.to_owned()));
        }
        (self.trash)(&self.whole(path)).map_err(Problem::Failed)?;
        // If the Trash did not take it, it is not to be written over.
        if self.exists(path) {
            return Err(Problem::Exists(path.to_owned()));
        }
        Ok(())
    }

    /// Where something new goes in `folder`: under `name` if that is
    /// given and free, or under the first free name like `fallback`.
    fn place(&self, folder: &str, name: Option<&str>, fallback: &str) -> Result<String, Problem> {
        if let Some(problem) = name.and_then(name_problem) {
            return Err(problem);
        }
        self.check_folder(folder)?;
        let Some(name) = name else {
            let free = free_name(fallback, |name| self.exists(&path_in(folder, name)));
            return Ok(path_in(folder, &free));
        };
        let path = path_in(folder, name);
        if self.exists(&path) {
            return Err(Problem::Exists(path));
        }
        Ok(path)
    }

    /// Makes an empty file in `folder`, and answers with its path. With
    /// no name it is `untitled`, or `untitled 2` and so on. A name that
    /// is taken is [`Problem::Exists`]: a new file never takes the place
    /// of one that is there.
    ///
    /// # Errors
    /// Why nothing was made.
    pub fn new_file(&self, folder: &str, name: Option<&str>) -> Result<String, Problem> {
        let path = self.place(folder, name, "untitled")?;
        // Fails, rather than writing over, if one appeared since.
        fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(self.whole(&path))?;
        Ok(path)
    }

    /// Makes a folder in `folder`, as `new_file` makes a file: `untitled
    /// folder` with no name.
    ///
    /// # Errors
    /// Why nothing was made.
    pub fn new_folder(&self, folder: &str, name: Option<&str>) -> Result<String, Problem> {
        let path = self.place(folder, name, "untitled folder")?;
        fs::create_dir(self.whole(&path))?;
        Ok(path)
    }

    /// Gives what is at `path` the name `name`, where it is. `None` if
    /// that is its name already. If something else has the name, that is
    /// [`Problem::Exists`], and with `replacing` it goes to the Trash
    /// first.
    ///
    /// # Errors
    /// Why nothing was renamed.
    pub fn rename(
        &self,
        path: &str,
        name: &str,
        replacing: bool,
    ) -> Result<Option<Change>, Problem> {
        if let Some(problem) = name_problem(name) {
            return Err(problem);
        }
        self.check_there(path)?;
        let to = path_in(folder_of(path), name);
        if to == path {
            return Ok(None);
        }
        // The same file under another spelling is not in its own way.
        if !self.same_file(path, &to) {
            self.clear(&to, replacing)?;
        }
        fs::rename(self.whole(path), self.whole(&to))?;
        Ok(Some(Change {
            from: path.to_owned(),
            to,
        }))
    }

    /// Moves what is at `path` into `folder`, under the name it has.
    /// `None` if that is where it is. If something of that name is there,
    /// that is [`Problem::Exists`], and with `replacing` it goes to the
    /// Trash first.
    ///
    /// # Errors
    /// Why nothing was moved.
    pub fn move_into(
        &self,
        path: &str,
        folder: &str,
        replacing: bool,
    ) -> Result<Option<Change>, Problem> {
        self.check_there(path)?;
        Self::check_written(folder, true)?;
        if self.kind(path).1 && is_inside(folder, path) {
            return Err(Problem::IntoItself(path.to_owned()));
        }
        self.check_folder(folder)?;
        let to = path_in(folder, name_of(path));
        if to == path {
            return Ok(None);
        }
        // Reject before offering Replace: clearing an ancestor would
        // trash the source as well. Check aliases of its parent too.
        let destination = self.whole(&to);
        if is_inside(path, &to)
            || (destination.is_dir()
                && self
                    .whole(folder_of(path))
                    .canonicalize()?
                    .starts_with(destination.canonicalize()?))
        {
            return Err(Problem::IntoItself(path.to_owned()));
        }
        if !self.same_file(path, &to) {
            self.clear(&to, replacing)?;
        }
        fs::rename(self.whole(path), self.whole(&to))?;
        Ok(Some(Change {
            from: path.to_owned(),
            to,
        }))
    }

    /// Copies the file or folder at `source`, a whole path that may be
    /// anywhere, into `folder` under the name it has, and answers with
    /// where the copy is. What it was copied from stays. Something of that
    /// name there already is [`Problem::Exists`], and with `replacing`
    /// goes to the Trash first.
    ///
    /// # Errors
    /// Why nothing was copied.
    pub fn copy_in(&self, source: &Path, folder: &str, replacing: bool) -> Result<String, Problem> {
        if fs::symlink_metadata(source).is_err() {
            return Err(Problem::Missing(source.to_string_lossy().into_owned()));
        }
        let name = source
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
        if let Some(problem) = name_problem(&name) {
            return Err(problem);
        }
        self.check_folder(folder)?;
        let path = path_in(folder, &name);
        // A folder copied into itself would never end.
        if let (Ok(from), Ok(into)) = (source.canonicalize(), self.whole(folder).canonicalize())
            && source.is_dir()
            && into.starts_with(&from)
        {
            return Err(Problem::IntoItself(path));
        }
        self.clear(&path, replacing)?;
        copy_item(source, &self.whole(&path))?;
        Ok(path)
    }

    /// Whether the two paths are one file.
    fn same_file(&self, one: &str, other: &str) -> bool {
        use std::os::unix::fs::MetadataExt;
        match (
            fs::symlink_metadata(self.whole(one)),
            fs::symlink_metadata(self.whole(other)),
        ) {
            (Ok(first), Ok(second)) => first.dev() == second.dev() && first.ino() == second.ino(),
            _ => false,
        }
    }

    /// Moves what is at `path` to the Trash, from where it can be put
    /// back. Whoever calls this has asked first.
    ///
    /// # Errors
    /// Why it was not moved.
    pub fn move_to_trash(&self, path: &str) -> Result<(), Problem> {
        self.check_there(path)?;
        (self.trash)(&self.whole(path)).map_err(Problem::Failed)
    }

    /// Copies what is at `path`, a file or a folder with everything in
    /// it, beside itself under a copy's name ([`copy_name`]), and answers
    /// with where the copy is. Nothing is written over: the name is one
    /// that is free.
    ///
    /// # Errors
    /// Why nothing was copied.
    pub fn duplicate(&self, path: &str) -> Result<String, Problem> {
        self.check_there(path)?;
        let folder = folder_of(path);
        let is_folder = self.kind(path).1;
        let name = copy_name(name_of(path), is_folder, |name| {
            self.exists(&path_in(folder, name))
        });
        let copy = path_in(folder, &name);
        copy_item(&self.whole(path), &self.whole(&copy))?;
        Ok(copy)
    }
}

/// Copies the file, link or folder at `from` to `to`, where nothing is:
/// fails rather than write over anything.
fn copy_item(from: &Path, to: &Path) -> io::Result<()> {
    let meta = fs::symlink_metadata(from)?;
    if meta.file_type().is_symlink() {
        let target = fs::read_link(from)?;
        return std::os::unix::fs::symlink(target, to);
    }
    if meta.is_dir() {
        fs::create_dir(to)?;
        fs::set_permissions(to, meta.permissions())?;
        for entry in fs::read_dir(from)? {
            let entry = entry?;
            copy_item(&entry.path(), &to.join(entry.file_name()))?;
        }
        return Ok(());
    }
    let mut source = fs::File::open(from)?;
    let mut target = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(to)?;
    io::copy(&mut source, &mut target)?;
    target.set_permissions(meta.permissions())?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::rc::Rc;

    /// A folder of its own for one test, gone at its end.
    struct Scratch(PathBuf);

    impl Scratch {
        fn new(name: &str) -> Self {
            let path = std::env::temp_dir()
                .join(format!("drift-tree-files-{}-{name}", std::process::id()));
            let _ = fs::remove_dir_all(&path);
            fs::create_dir_all(&path).unwrap();
            Self(path)
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    /// Files whose Trash is a list of what went there (and goes, so
    /// that it is no longer in the way).
    fn files(root: &Path) -> (TreeFiles, Rc<RefCell<Vec<PathBuf>>>) {
        let trashed = Rc::new(RefCell::new(Vec::new()));
        let seen = Rc::clone(&trashed);
        let trash: Trash = Box::new(move |path: &Path| {
            seen.borrow_mut().push(path.to_path_buf());
            if path.is_dir() {
                fs::remove_dir_all(path)
            } else {
                fs::remove_file(path)
            }
            .map_err(|error| error.to_string())
        });
        (TreeFiles::new(root, trash), trashed)
    }

    #[test]
    fn names_are_checked() {
        assert_eq!(name_problem(""), Some(Problem::EmptyName));
        assert_eq!(name_problem("  "), Some(Problem::EmptyName));
        assert_eq!(name_problem("a/b"), Some(Problem::BadName("a/b".into())));
        assert_eq!(name_problem(".."), Some(Problem::BadName("..".into())));
        assert_eq!(name_problem("notes.txt"), None);
        assert_eq!(name_problem(".env"), None);
    }

    #[test]
    fn paths_are_split_and_joined() {
        assert_eq!(folder_of("src/main.rs"), "src");
        assert_eq!(folder_of("main.rs"), "");
        assert_eq!(name_of("src/main.rs"), "main.rs");
        assert_eq!(path_in("", "a"), "a");
        assert_eq!(path_in("src", "a"), "src/a");
        assert!(is_inside("src/a", "src"));
        assert!(is_inside("src", "src"));
        assert!(!is_inside("srcs/a", "src"));
        assert!(is_inside("anything", ""));
    }

    #[test]
    fn the_outermost_paths_are_kept_once_in_order() {
        let paths: Vec<String> = ["src/a", "src", "b", "b", "src/c/d"]
            .iter()
            .map(|path| (*path).to_owned())
            .collect();
        assert_eq!(outermost(&paths), vec!["src".to_owned(), "b".to_owned()]);
    }

    #[test]
    fn a_path_follows_what_moved() {
        assert_eq!(path_after_moving("a", "a", "b").as_deref(), Some("b"));
        assert_eq!(path_after_moving("a/x", "a", "b").as_deref(), Some("b/x"));
        assert_eq!(path_after_moving("ab/x", "a", "b"), None);
        assert_eq!(
            path_after_moving("/r/a/x", "/r/a", "/r/c").as_deref(),
            Some("/r/c/x")
        );
    }

    #[test]
    fn free_names_and_copy_names_number_before_the_extension() {
        let taken = ["notes.txt", "notes 2.txt"];
        assert_eq!(free_name("other", |name| taken.contains(&name)), "other");
        assert_eq!(
            free_name("notes.txt", |name| taken.contains(&name)),
            "notes 3.txt"
        );
        assert_eq!(copy_name("notes.txt", false, |_| false), "notes copy.txt");
        let taken = ["notes copy.txt"];
        assert_eq!(
            copy_name("notes.txt", false, |name| taken.contains(&name)),
            "notes copy 2.txt"
        );
        assert_eq!(copy_name("src.d", true, |_| false), "src.d copy");
        assert_eq!(copy_name(".env", false, |_| false), ".env copy");
    }

    #[test]
    fn new_files_and_folders_take_free_names_and_never_write_over() {
        let scratch = Scratch::new("new");
        let (files, _) = files(&scratch.0);
        assert_eq!(files.new_file("", None).unwrap(), "untitled");
        assert_eq!(files.new_file("", None).unwrap(), "untitled 2");
        assert_eq!(files.new_folder("", None).unwrap(), "untitled folder");
        assert_eq!(
            files.new_file("untitled folder", Some("a.txt")).unwrap(),
            "untitled folder/a.txt"
        );
        assert_eq!(
            files.new_file("untitled folder", Some("a.txt")),
            Err(Problem::Exists("untitled folder/a.txt".into()))
        );
        assert_eq!(
            files.new_file("nowhere", None),
            Err(Problem::Missing("nowhere".into()))
        );
        assert_eq!(files.new_file("../x", None), Err(Problem::Outside));
        assert!(scratch.0.join("untitled folder/a.txt").is_file());
    }

    #[test]
    fn moving_over_an_ancestor_never_calls_trash() {
        let scratch = Scratch::new("ancestor");
        fs::create_dir(scratch.0.join("A")).unwrap();
        fs::write(scratch.0.join("A/A"), "keep").unwrap();
        fs::write(scratch.0.join("A/sibling"), "also").unwrap();
        std::os::unix::fs::symlink("A", scratch.0.join("alias")).unwrap();
        let (files, trashed) = files(&scratch.0);
        for path in ["A/A", "alias/A"] {
            for replace in [true, false] {
                let result = files.move_into(path, "", replace);
                assert!(trashed.borrow().is_empty());
                assert_eq!(result, Err(Problem::IntoItself(path.to_string())));
                assert_eq!(fs::read(scratch.0.join("A/A")).unwrap(), b"keep");
                assert_eq!(fs::read(scratch.0.join("A/sibling")).unwrap(), b"also");
            }
        }
    }

    #[test]
    fn a_rename_asks_before_replacing_and_trashes_what_was_there() {
        let scratch = Scratch::new("rename");
        fs::write(scratch.0.join("a.txt"), "a").unwrap();
        fs::write(scratch.0.join("b.txt"), "b").unwrap();
        let (files, trashed) = files(&scratch.0);
        assert_eq!(files.rename("a.txt", "a.txt", false), Ok(None));
        assert_eq!(
            files.rename("a.txt", "b.txt", false),
            Err(Problem::Exists("b.txt".into()))
        );
        // Asking changed nothing.
        assert_eq!(fs::read_to_string(scratch.0.join("b.txt")).unwrap(), "b");
        assert!(trashed.borrow().is_empty());
        assert_eq!(
            files.rename("a.txt", "b.txt", true),
            Ok(Some(Change {
                from: "a.txt".into(),
                to: "b.txt".into()
            }))
        );
        assert_eq!(fs::read_to_string(scratch.0.join("b.txt")).unwrap(), "a");
        assert_eq!(trashed.borrow().as_slice(), &[scratch.0.join("b.txt")]);
        assert_eq!(
            files.rename("gone.txt", "c.txt", false),
            Err(Problem::Missing("gone.txt".into()))
        );
        assert_eq!(
            files.rename("b.txt", "x/y", false),
            Err(Problem::BadName("x/y".into()))
        );
    }

    #[test]
    fn a_duplicate_is_a_copy_beside_itself_folders_whole() {
        let scratch = Scratch::new("duplicate");
        fs::write(scratch.0.join("notes.txt"), "hello").unwrap();
        fs::create_dir(scratch.0.join("src")).unwrap();
        fs::write(scratch.0.join("src/main.rs"), "fn main() {}").unwrap();
        let (files, _) = files(&scratch.0);
        assert_eq!(files.duplicate("notes.txt").unwrap(), "notes copy.txt");
        assert_eq!(files.duplicate("notes.txt").unwrap(), "notes copy 2.txt");
        assert_eq!(
            fs::read_to_string(scratch.0.join("notes copy 2.txt")).unwrap(),
            "hello"
        );
        assert_eq!(files.duplicate("src").unwrap(), "src copy");
        assert_eq!(
            fs::read_to_string(scratch.0.join("src copy/main.rs")).unwrap(),
            "fn main() {}"
        );
    }

    #[test]
    fn the_trash_takes_what_is_there_and_nothing_outside() {
        let scratch = Scratch::new("trash");
        fs::write(scratch.0.join("a.txt"), "a").unwrap();
        let (files, trashed) = files(&scratch.0);
        assert_eq!(files.move_to_trash(""), Err(Problem::Outside));
        assert_eq!(files.move_to_trash("../a.txt"), Err(Problem::Outside));
        assert_eq!(files.move_to_trash("a.txt"), Ok(()));
        assert_eq!(trashed.borrow().as_slice(), &[scratch.0.join("a.txt")]);
        assert_eq!(
            files.move_to_trash("a.txt"),
            Err(Problem::Missing("a.txt".into()))
        );
    }

    #[test]
    fn the_trash_question_is_asked_once_for_several() {
        assert_eq!(
            trash_question("a.txt", false, 0, 1),
            (
                "Move \"a.txt\" to the Trash?".to_owned(),
                "It can be put back from the Trash.".to_owned()
            )
        );
        let (heading, detail) = trash_question("a.txt", true, 2, 3);
        assert_eq!(heading, "Move 3 items to the Trash?");
        assert!(detail.starts_with("They, and everything in the folders,"));
        assert!(detail.ends_with("2 documents open on them have changes that are not saved; they stay open, with their text."));
    }

    #[test]
    fn problems_read_as_the_mac_says_them() {
        assert_eq!(
            Problem::Exists("src/b.txt".into()).message(),
            "There is already something named \"b.txt\" there."
        );
        assert_eq!(
            Problem::Outside.message(),
            "That is outside the folder this window is on."
        );
    }

    #[test]
    fn a_move_goes_into_a_folder() {
        let scratch = Scratch::new("move-into");
        let (files, _) = files(&scratch.0);
        fs::create_dir_all(scratch.0.join("src/deep")).unwrap();
        fs::write(scratch.0.join("a.txt"), "a").unwrap();
        let change = files.move_into("a.txt", "src", false).unwrap().unwrap();
        assert_eq!(change.from, "a.txt");
        assert_eq!(change.to, "src/a.txt");
        assert!(scratch.0.join("src/a.txt").exists());
        // Where it is already: nothing.
        assert_eq!(files.move_into("src/a.txt", "src", false).unwrap(), None);
        // To the root.
        let back = files.move_into("src/a.txt", "", false).unwrap().unwrap();
        assert_eq!(back.to, "a.txt");
    }

    #[test]
    fn a_folder_does_not_go_into_itself() {
        let scratch = Scratch::new("move-itself");
        let (files, _) = files(&scratch.0);
        fs::create_dir_all(scratch.0.join("src/deep")).unwrap();
        assert_eq!(
            files.move_into("src", "src/deep", false),
            Err(Problem::IntoItself("src".to_owned()))
        );
        assert_eq!(
            Problem::IntoItself("src".to_owned()).message(),
            "\"src\" cannot be moved into itself."
        );
        assert_eq!(files.move_into("src", "../x", false), Err(Problem::Outside));
    }

    #[test]
    fn a_move_asks_before_it_replaces() {
        let scratch = Scratch::new("move-replace");
        let (files, trashed) = files(&scratch.0);
        fs::create_dir_all(scratch.0.join("src")).unwrap();
        fs::write(scratch.0.join("a.txt"), "new").unwrap();
        fs::write(scratch.0.join("src/a.txt"), "old").unwrap();
        assert_eq!(
            files.move_into("a.txt", "src", false),
            Err(Problem::Exists("src/a.txt".to_owned()))
        );
        files.move_into("a.txt", "src", true).unwrap();
        assert_eq!(
            fs::read_to_string(scratch.0.join("src/a.txt")).unwrap(),
            "new"
        );
        assert_eq!(trashed.borrow().as_slice(), [scratch.0.join("src/a.txt")]);
    }

    #[test]
    fn a_copy_in_leaves_the_source() {
        let scratch = Scratch::new("copy-in");
        let outside = Scratch::new("copy-in-outside");
        let (files, trashed) = files(&scratch.0);
        fs::create_dir_all(scratch.0.join("src")).unwrap();
        fs::create_dir_all(outside.0.join("pics")).unwrap();
        fs::write(outside.0.join("pics/a.png"), "png").unwrap();
        fs::write(outside.0.join("note.txt"), "note").unwrap();
        assert_eq!(
            files.copy_in(&outside.0.join("note.txt"), "src", false),
            Ok("src/note.txt".to_owned())
        );
        assert_eq!(
            files.copy_in(&outside.0.join("pics"), "", false),
            Ok("pics".to_owned())
        );
        assert!(scratch.0.join("pics/a.png").exists());
        assert!(outside.0.join("note.txt").exists());
        assert_eq!(
            files.copy_in(&outside.0.join("note.txt"), "src", false),
            Err(Problem::Exists("src/note.txt".to_owned()))
        );
        files
            .copy_in(&outside.0.join("note.txt"), "src", true)
            .unwrap();
        assert_eq!(trashed.borrow().len(), 1);
        assert!(matches!(
            files.copy_in(&outside.0.join("gone"), "src", false),
            Err(Problem::Missing(_))
        ));
        // The folder itself, into one of its own.
        assert!(matches!(
            files.copy_in(&scratch.0, "src", false),
            Err(Problem::IntoItself(_))
        ));
    }

    #[test]
    fn what_is_the_folder_s_own_is_moved() {
        let root = Path::new("/p/proj");
        assert_eq!(
            dropped(
                &[
                    PathBuf::from("/p/proj/src/a.rs"),
                    PathBuf::from("/elsewhere/b.rs"),
                    PathBuf::from("/p/projx/c.rs"),
                    PathBuf::from("/p/proj"),
                ],
                root
            ),
            vec![
                Dropped::Move("src/a.rs".to_owned()),
                Dropped::Copy(PathBuf::from("/elsewhere/b.rs")),
                Dropped::Copy(PathBuf::from("/p/projx/c.rs")),
                Dropped::Copy(PathBuf::from("/p/proj")),
            ]
        );
    }

    #[test]
    fn replacing_is_asked_once() {
        let (one, said) = replace_question(&["a.txt".to_owned()]);
        assert_eq!(
            one,
            "There is already something named \"a.txt\" there. Replace it?"
        );
        assert_eq!(
            said,
            "What is there now goes to the Trash, from where it can be put back."
        );
        let (many, said) = replace_question(&["a".to_owned(), "b".to_owned()]);
        assert_eq!(
            many,
            "There are already 2 things with these names there. Replace them?"
        );
        assert!(said.starts_with("\"a\", \"b\". What is there now"));
    }
}
