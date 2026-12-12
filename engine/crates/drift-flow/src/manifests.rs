//! New packages: what a folder's manifests say it depends on directly,
//! and which of those its effects lock does not record
//! (docs/flow.md, "New packages").
//!
//! It is a lookup, and only that: the manifests' text and the lock's.
//! Nothing installed is looked at and nothing of any package is read,
//! so a commit has one answer on every machine, and what drift reads
//! of a package has no say in whether a new one blocks. Where a folder
//! says `[packages] unrecorded = "block"`, each dependency the lock
//! does not record (as read, as declared, or as reaching nothing)
//! breaks "New packages are recorded" at its line in the manifest.
//!
//! The manifests are those whose packages drift's locators read
//! (`crate::packages`), and of each what the program needs to build
//! and run, not what only its development and tests do:
//!
//! - **JavaScript**: each `package.json` at the folder's top and up
//!   to three folders in: `dependencies` and `optionalDependencies`
//!   (not `devDependencies` or `peerDependencies`), but what names a
//!   folder (`file:`, `link:`, `workspace:`, `portal:`, a path).
//! - **Python**: at the folder's top, `pyproject.toml`'s `[project]
//!   dependencies` and `[tool.poetry.dependencies]` (not optional
//!   ones, groups, or extras), and each `requirements*.txt` and
//!   `requirements/*.txt` whose name does not say it is for
//!   development, tests, linting, typing or docs. A Python package is
//!   matched by the name its distribution is listed by, as Python
//!   matches one, and the lock records what a package imported by
//!   another name was installed as (`distributions`).
//! - **Go**: each `go.mod` at the top and up to three folders in, as
//!   the Go locator finds them: what it requires, but what it says is
//!   `// indirect`, a module the folder holds, and one replaced by a
//!   folder.
//! - **Rust**: the top's `Cargo.toml`, its workspace's members, and
//!   the crates of the folder its path dependencies name:
//!   `[dependencies]`, `[build-dependencies]` and those of each
//!   `[target.*]` (not `[dev-dependencies]`), by the name code writes
//!   (`serde-json` as `serde_json`), but a crate of the folder.
//! - **Ruby**: the top's `Gemfile.lock` (`DEPENDENCIES`) and `Gemfile`,
//!   but a gem only in the development or test group or in an
//!   optional one, one from a folder (`path:`, `PATH`), and one that
//!   is Ruby's own (a default or a bundled gem: `json`, `net-http`). A gem is
//!   placed at its line of the `Gemfile`, else of the lock.
//!
//! What a manifest names beside that is not listed, and is a new
//! package only where a commit adds it ([`Named`], [`added_packages`];
//! docs/flow.md, "What a commit adds"): what stood when a folder was
//! adopted is not held against it. These are a development
//! requirements file, optional dependencies and groups, what builds a
//! Python project, `setup.py`, `setup.cfg`, a `Pipfile`, a Python
//! manifest up to three folders in, `devDependencies` and
//! `peerDependencies`, `[dev-dependencies]`, and a gem of a
//! development, test or optional group.
//!
//! A manifest under what the folder leaves out ([`Left`]), under a
//! folder whose name says it holds tests, fixtures, examples or what
//! a build made, or under a hidden one, is not the folder's.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use serde::Serialize;

use crate::graph::End;
use crate::lock::Lock;
use crate::{Breaks, Broken, By, Left, Place};

/// The requirement a package the lock does not record breaks, where
/// the folder holds them (`[packages] unrecorded = "block"`).
pub const NEW_PACKAGES: &str = "New packages are recorded";

/// The names of folders whose manifests are not the program's.
const NOT_THE_PROGRAMS: &[&str] = &[
    "test",
    "tests",
    "__tests__",
    "testdata",
    "fixtures",
    "__fixtures__",
    "spec",
    "examples",
    "example",
    "target",
    "dist",
    "build",
    "out",
    "site-packages",
    "venv",
];

/// The words of a requirements file's name that say it is for the
/// program's development and not the program.
const NOT_FOR_RUNNING: &[&str] = &[
    "dev",
    "devel",
    "develop",
    "development",
    "test",
    "tests",
    "testing",
    "lint",
    "linting",
    "docs",
    "doc",
    "ci",
    "typing",
    "mypy",
];

/// The groups of a `Gemfile` that are the program's development and
/// tests.
const DEVELOPMENT_GROUPS: &[&str] = &["development", "test", "dev"];

/// One package a manifest lists.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Dependency {
    /// The language whose packages it is of, as a lock names it.
    pub language: String,
    /// Its name, as the lock names a package of the language: as
    /// written, and Rust's with each dash as `_`.
    pub name: String,
    /// The manifest, from the folder.
    pub file: String,
    /// Where its name is written there.
    pub at: Place,
    /// Its line, to show.
    pub text: String,
    /// Where `text` starts on the line, in UTF-16 units.
    pub indent: u32,
}

impl Dependency {
    /// Whether it is the package `name`, as a person may write it: by
    /// its name, and of Python by the name written either way (`PyYAML`,
    /// `pyyaml`), as Python matches one.
    #[must_use]
    pub fn named(&self, name: &str) -> bool {
        let name = name.trim();
        self.name == name
            || (self.language == "python"
                && crate::lock::python_normal(&self.name) == crate::lock::python_normal(name))
    }
}

/// What breaks "New packages are recorded": a package a manifest lists
/// that the lock does not record.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct NewPackage {
    /// Where it is listed, as the end of a path says a place.
    pub site: End,
    /// Its language.
    pub language: String,
    /// Its name, as the manifest lists it.
    pub name: String,
}

impl NewPackage {
    /// What is said of it, with what records it.
    #[must_use]
    pub fn said(&self) -> String {
        format!(
            "new package not recorded: {}:{} adds {}: run drift capabilities sync, or drift \
             capabilities record {} --none",
            self.site.file,
            self.site.at.line + 1,
            self.name,
            self.name
        )
    }
}

/// The last part of `path`, its file's name.
fn file_name(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

/// The folders `path` is in, from the top.
fn folders(path: &str) -> Vec<&str> {
    let mut parts: Vec<&str> = path.split('/').collect();
    parts.pop();
    parts
}

/// Whether `name`, a requirements file's (`requirements-dev.txt`, or
/// `dev.txt` in `requirements/`), says it is for development.
fn for_development(name: &str) -> bool {
    let stem = name.strip_suffix(".txt").unwrap_or(name);
    stem.split(['-', '_', '.'])
        .any(|word| NOT_FOR_RUNNING.contains(&word.to_ascii_lowercase().as_str()))
}

/// Whether `path`, a file of a folder from its top, is a requirements
/// file: `requirements*.txt`, or a `.txt` in a folder `requirements`.
fn requirements_file(path: &str) -> bool {
    let name = file_name(path);
    let in_folder = folders(path).last() == Some(&"requirements");
    name.ends_with(".txt") && (name.starts_with("requirements") || in_folder)
}

/// Whether `path` is named as a manifest drift reads the packages of
/// is, wherever it is: for whoever writes out part of a tree to check
/// it.
#[must_use]
pub fn is_manifest(path: &str) -> bool {
    matches!(
        file_name(path),
        "package.json"
            | "go.mod"
            | "Cargo.toml"
            | "Gemfile"
            | "Gemfile.lock"
            | "pyproject.toml"
            | "setup.py"
            | "setup.cfg"
            | "Pipfile"
    ) || requirements_file(path)
}

/// `text` from `start` to `end`, bytes of line `line`, as a place.
fn place(line_text: &str, line: usize, start: usize, end: usize) -> Place {
    let units = |bytes: usize| -> u32 {
        line_text
            .get(..bytes.min(line_text.len()))
            .map_or(0, |before| before.encode_utf16().count() as u32)
    };
    Place {
        line: line as u32,
        column: units(start),
        end_line: line as u32,
        end_column: units(end),
    }
}

/// A dependency named `name`, written on line `line` (from 0) of
/// `text` from byte `start` of the line to `end`.
fn listed(
    language: &str,
    name: &str,
    file: &str,
    text: &str,
    line: usize,
    (start, end): (usize, usize),
) -> Dependency {
    let line_text = text.lines().nth(line).unwrap_or("");
    let line_text = line_text.strip_suffix('\r').unwrap_or(line_text);
    Dependency {
        language: language.to_string(),
        name: name.to_string(),
        file: file.to_string(),
        at: place(line_text, line, start, end),
        text: crate::shown(line_text),
        indent: crate::indent(line_text),
    }
}

/// Where `needle` is first written in `text` at or after line `from`:
/// its line, and its bytes on the line.
fn find_from(text: &str, needle: &str, from: usize) -> Option<(usize, usize, usize)> {
    text.lines()
        .enumerate()
        .skip(from)
        .find_map(|(line, said)| {
            said.find(needle)
                .map(|start| (line, start, start + needle.len()))
        })
}

/// What a folder's manifests name: what they list, and what they name
/// beside it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Named {
    /// What the program needs to build and run, as [`dependencies`]
    /// gives it: each breaks "New packages are recorded" for as long
    /// as the lock does not record it.
    pub listed: Vec<Dependency>,
    /// What the manifests name that is not listed: what only
    /// development needs, what is optional, and what a manifest drift
    /// did not always read says. It is a new package only where a
    /// commit adds it ([`added_packages`]).
    pub also: Vec<Dependency>,
}

impl Named {
    /// What the folder at `folder` names in its manifests, found on
    /// disk as [`dependencies_on_disk`] finds them.
    #[must_use]
    pub fn on_disk(folder: &std::path::Path, left: &Left) -> Self {
        named(manifests_on_disk(folder).as_slice(), left, &|path| {
            std::fs::read_to_string(folder.join(path)).ok()
        })
    }
}

/// What the folder whose files are at `paths` (from its top, with
/// `/`) lists in its manifests, each read by `read`, in the order of
/// the manifests' paths and lines. What `left` leaves out is not the
/// folder's.
#[must_use]
pub fn dependencies(
    paths: &[String],
    left: &Left,
    read: &dyn Fn(&str) -> Option<String>,
) -> Vec<Dependency> {
    named(paths, left, read).listed
}

/// What the folder whose files are at `paths` names in its manifests:
/// what it lists ([`dependencies`]), and what it names beside that.
#[must_use]
pub fn named(paths: &[String], left: &Left, read: &dyn Fn(&str) -> Option<String>) -> Named {
    let held = |path: &str| {
        !left.out(path)
            && folders(path)
                .iter()
                .all(|folder| !folder.starts_with('.') && !NOT_THE_PROGRAMS.contains(folder))
    };
    let mut found: Vec<Dependency> = Vec::new();
    let mut also: Vec<Dependency> = Vec::new();
    let have: BTreeSet<&str> = paths.iter().map(String::as_str).collect();
    // The modules the folder's own `go.mod` files are.
    let mut go_mods: Vec<(&str, String)> = Vec::new();
    for path in paths {
        let path = path.as_str();
        let depth = folders(path).len();
        match file_name(path) {
            "package.json" if depth <= 3 && held(path) => {
                if let Some(text) = read(path) {
                    let (listed, beside) = package_json(path, &text);
                    found.extend(listed);
                    also.extend(beside);
                }
            }
            "go.mod"
                if depth <= 3
                    && held(path)
                    && folders(path).iter().all(|folder| {
                        !folder.starts_with('_')
                            && !matches!(*folder, "vendor" | "node_modules" | "testdata")
                    }) =>
            {
                if let Some(text) = read(path) {
                    go_mods.push((path, text));
                }
            }
            "pyproject.toml" if depth == 0 => {
                if let Some(text) = read(path) {
                    let (listed, beside) = pyproject(path, &text);
                    found.extend(listed);
                    also.extend(beside);
                }
            }
            // Below the top, a Python manifest is some part's: named.
            "pyproject.toml" if depth <= 3 && held(path) => {
                if let Some(text) = read(path) {
                    let (listed, beside) = pyproject(path, &text);
                    also.extend(listed);
                    also.extend(beside);
                }
            }
            "setup.py" if depth <= 3 && held(path) => {
                if let Some(text) = read(path) {
                    also.extend(setup_py(path, &text));
                }
            }
            "setup.cfg" if depth <= 3 && held(path) => {
                if let Some(text) = read(path) {
                    also.extend(setup_cfg(path, &text));
                }
            }
            "Pipfile" if depth <= 3 && held(path) => {
                if let Some(text) = read(path) {
                    also.extend(pipfile(path, &text));
                }
            }
            name if requirements_file(path) && depth <= 3 && held(path) => {
                let top = depth == 0 || (depth == 1 && folders(path) == ["requirements"]);
                if let Some(text) = read(path) {
                    if top && !for_development(name) {
                        found.extend(requirements(path, &text));
                    } else {
                        also.extend(requirements(path, &text));
                    }
                }
            }
            _ => {}
        }
    }
    let own_modules: BTreeSet<String> = go_mods
        .iter()
        .filter_map(|(_, text)| go_module(text))
        .collect();
    for (path, text) in &go_mods {
        found.extend(
            go_mod(path, text)
                .into_iter()
                .filter(|one| !own_modules.contains(&one.name)),
        );
    }
    if have.contains("Cargo.toml") {
        let (listed, beside) = cargo(&have, left, read);
        found.extend(listed);
        also.extend(beside);
    }
    if have.contains("Gemfile") || have.contains("Gemfile.lock") {
        let (listed, beside) = gems(
            have.contains("Gemfile").then(|| read("Gemfile")).flatten(),
            have.contains("Gemfile.lock")
                .then(|| read("Gemfile.lock"))
                .flatten(),
        );
        found.extend(listed);
        also.extend(beside);
    }
    let in_order = |a: &Dependency, b: &Dependency| {
        (&a.file, a.at.line, a.at.column, &a.name).cmp(&(&b.file, b.at.line, b.at.column, &b.name))
    };
    found.sort_by(in_order);
    also.sort_by(in_order);
    Named {
        listed: found,
        also,
    }
}

/// What the folder at `folder` lists in its manifests, found on disk
/// as [`dependencies`] finds them: as far in as a manifest is read,
/// and not under what holds someone else's code or a hidden folder.
#[must_use]
pub fn dependencies_on_disk(folder: &std::path::Path, left: &Left) -> Vec<Dependency> {
    Named::on_disk(folder, left).listed
}

/// The manifests of the folder at `folder`, from its top, as far in
/// as one is read, and not under what holds someone else's code or a
/// hidden folder.
fn manifests_on_disk(folder: &std::path::Path) -> Vec<String> {
    let mut paths: Vec<String> = Vec::new();
    let mut level: Vec<(std::path::PathBuf, String)> = vec![(folder.to_path_buf(), String::new())];
    // The deepest a manifest is read (a `Cargo.toml` of a member may
    // be further in), and the most folders looked in.
    for _ in 0..6 {
        let mut next = Vec::new();
        for (dir, from) in level {
            let Ok(entries) = std::fs::read_dir(&dir) else {
                continue;
            };
            let mut entries: Vec<_> = entries.flatten().collect();
            entries.sort_by_key(std::fs::DirEntry::file_name);
            for entry in entries {
                let name = entry.file_name().to_string_lossy().into_owned();
                let path = if from.is_empty() {
                    name.clone()
                } else {
                    format!("{from}/{name}")
                };
                let Ok(kind) = entry.file_type() else {
                    continue;
                };
                if kind.is_dir() {
                    if !name.starts_with('.')
                        && !crate::KEPT_FOR_OTHERS.contains(&name.as_str())
                        && !NOT_THE_PROGRAMS.contains(&name.as_str())
                    {
                        next.push((entry.path(), path));
                    }
                } else if is_manifest(&path) {
                    paths.push(path);
                }
            }
        }
        if next.len() > 4000 {
            break;
        }
        level = next;
    }
    paths.sort();
    paths
}

/// Those of `found` that `lock` does not record, as read, as declared,
/// or as reaching nothing: all of them where there is no lock.
#[must_use]
pub fn unrecorded_dependencies(found: &[Dependency], lock: Option<&Lock>) -> Vec<Dependency> {
    found
        .iter()
        .filter(|one| !lock.is_some_and(|lock| lock.records(&one.language, &one.name)))
        .cloned()
        .collect()
}

/// What breaks "New packages are recorded": each of `found` that
/// `lock` does not record, at its line, known by its manifest and its
/// name and not by where it is.
#[must_use]
pub fn new_package_breaks(found: &[Dependency], lock: Option<&Lock>) -> Vec<Broken> {
    breaks_of(unrecorded_dependencies(found, lock))
}

/// What a commit adds that breaks "New packages are recorded" though
/// no manifest lists it: each package the folder's manifests name
/// beside what they list (`now.also`) that no manifest named at the
/// commit before (`before`, listed or not, by its language and its
/// name, wherever it stood) and `lock` does not record. A name said
/// twice is one break, at the first place; one that is listed too is
/// left to [`new_package_breaks`]. Each is known by its manifest and
/// its name.
///
/// What stood at the commit before is not held against the folder: a
/// development group as it was adopted breaks nothing, and a name
/// moved from one manifest to another is not added.
#[must_use]
pub fn added_packages(now: &Named, before: &Named, lock: Option<&Lock>) -> Vec<Broken> {
    let same = |a: &Dependency, b: &Dependency| a.language == b.language && a.named(&b.name);
    let mut added: Vec<Dependency> = Vec::new();
    for one in &now.also {
        if lock.is_some_and(|lock| lock.records(&one.language, &one.name))
            || now.listed.iter().any(|listed| same(listed, one))
            || before
                .listed
                .iter()
                .chain(&before.also)
                .any(|stood| same(stood, one))
            || added.iter().any(|said| same(said, one))
        {
            continue;
        }
        added.push(one.clone());
    }
    breaks_of(added)
}

/// Each of `new` as a break of "New packages are recorded".
fn breaks_of(new: Vec<Dependency>) -> Vec<Broken> {
    new.into_iter()
        .map(|one| {
            let said = format!(
                "{NEW_PACKAGES}\npackage\n{}\n{}\n{}",
                one.language, one.file, one.name
            );
            Broken {
                requirement: NEW_PACKAGES.to_string(),
                through: None,
                message: None,
                fingerprint: format!("{:016x}", crate::review::fnv(&said)),
                also: Vec::new(),
                breaks: Breaks::Package(Box::new(NewPackage {
                    site: End {
                        rule: String::new(),
                        kind: "package".to_string(),
                        file: one.file.clone(),
                        function: None,
                        function_at: None,
                        at: one.at,
                        text: one.text.clone(),
                        indent: one.indent,
                    },
                    language: one.language.clone(),
                    name: one.name.clone(),
                })),
                by: By::Call,
                uncertain: false,
            }
        })
        .collect()
}

// ---- JavaScript ----

/// Whether `spec`, what a `package.json` says of a dependency, names a
/// folder and not a package.
fn names_a_folder(spec: &str) -> bool {
    let spec = spec.trim();
    [
        "file:",
        "link:",
        "workspace:",
        "portal:",
        "./",
        "../",
        "/",
        "~/",
    ]
    .iter()
    .any(|start| spec.starts_with(start))
}

/// The keys of the objects `wanted` at the top of `text`, a JSON
/// object, each with its line and its bytes on the line (the name
/// between its quotes).
fn json_keys(text: &str, wanted: &[&str]) -> Vec<(String, String, usize, usize, usize)> {
    let bytes = text.as_bytes();
    let mut found = Vec::new();
    let mut depth = 0usize;
    let mut top: Option<String> = None;
    let (mut line, mut line_start) = (0usize, 0usize);
    let mut at = 0usize;
    while at < bytes.len() {
        match bytes[at] {
            b'\n' => {
                line += 1;
                line_start = at + 1;
            }
            b'{' | b'[' => depth += 1,
            b'}' | b']' => depth = depth.saturating_sub(1),
            b'"' => {
                let start = at + 1;
                let mut end = start;
                while end < bytes.len() && bytes[end] != b'"' {
                    end += if bytes[end] == b'\\' { 2 } else { 1 };
                }
                let end = end.min(bytes.len());
                let said = text.get(start..end).unwrap_or("").to_string();
                let mut next = end + 1;
                while next < bytes.len() && bytes[next].is_ascii_whitespace() {
                    next += 1;
                }
                let key = next < bytes.len() && bytes[next] == b':';
                if key && depth == 1 {
                    top = Some(said.clone());
                } else if key
                    && depth == 2
                    && let Some(top) = top.as_deref().filter(|top| wanted.contains(top))
                {
                    found.push((
                        top.to_string(),
                        said,
                        line,
                        start - line_start,
                        end - line_start,
                    ));
                }
                // A string holds no new line of the file.
                at = end;
            }
            _ => {}
        }
        at += 1;
    }
    found
}

/// What a `package.json` lists, and what it names beside that: what
/// only its development needs and what it expects beside it.
fn package_json(path: &str, text: &str) -> (Vec<Dependency>, Vec<Dependency>) {
    let parsed: Option<serde_json::Value> = serde_json::from_str(text).ok();
    let wanted = [
        "dependencies",
        "optionalDependencies",
        "devDependencies",
        "peerDependencies",
    ];
    let (mut found, mut also) = (Vec::new(), Vec::new());
    for (top, name, line, start, end) in json_keys(text, &wanted) {
        let spec = parsed
            .as_ref()
            .and_then(|json| json[top.as_str()][name.as_str()].as_str())
            .unwrap_or("");
        if names_a_folder(spec) {
            continue;
        }
        let one = listed("javascript", &name, path, text, line, (start, end));
        if matches!(top.as_str(), "dependencies" | "optionalDependencies") {
            found.push(one);
        } else {
            also.push(one);
        }
    }
    (found, also)
}

// ---- Python ----

/// The name a requirement (`Flask==2`, `name @ url`, a URL with
/// `#egg=name`) is of, and where it starts in `said`. None for what
/// names a folder, an option, or no name.
fn requirement_name(said: &str) -> Option<(String, usize)> {
    let mut rest = said.trim_start();
    for editable in ["--editable", "-e"] {
        if let Some(after) = rest.strip_prefix(editable)
            && after.starts_with([' ', '=', '\t'])
        {
            rest = after.trim_start_matches(['=', ' ', '\t']);
        }
    }
    let offset = |part: &str| part.as_ptr() as usize - said.as_ptr() as usize;
    if rest.is_empty() || rest.starts_with(['-', '.', '/', '~']) || rest.starts_with("file:") {
        return None;
    }
    let name: String = rest
        .chars()
        .take_while(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
        .collect();
    let after = &rest[name.len()..];
    if name.is_empty() || after.starts_with([':', '+']) {
        // A URL: the name it says it is, if it says one.
        let at = rest.find("egg=")?;
        let egg = &rest[at + 4..];
        let name: String = egg
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
            .collect();
        return (!name.is_empty()).then(|| (name, offset(egg)));
    }
    // `name @ file:...` is a folder too.
    let after = after.trim_start();
    let after = after
        .strip_prefix('[')
        .and_then(|extras| extras.split_once(']'))
        .map_or(after, |(_, rest)| rest.trim_start());
    if let Some(url) = after.strip_prefix('@')
        && url.trim_start().starts_with("file:")
    {
        return None;
    }
    Some((name, offset(rest)))
}

/// `line` without what a `#` that starts it or follows a space says.
fn uncommented(line: &str) -> &str {
    let bytes = line.as_bytes();
    for (at, byte) in bytes.iter().enumerate() {
        if *byte == b'#' && (at == 0 || bytes[at - 1].is_ascii_whitespace()) {
            return &line[..at];
        }
    }
    line
}

fn requirements(path: &str, text: &str) -> Vec<Dependency> {
    let mut found = Vec::new();
    for (line, said) in text.lines().enumerate() {
        let said = uncommented(said);
        let said = said.trim_end().trim_end_matches('\\');
        if let Some((name, start)) = requirement_name(said) {
            found.push(listed(
                "python",
                &name,
                path,
                text,
                line,
                (start, start + name.len()),
            ));
        }
    }
    found
}

/// The requirements `value` holds: a string, the strings of an
/// array, and those of each array of a table (a group's, an extra's).
/// A table in an array (a group that takes in another) is none.
fn specs_in(value: &toml::Value, into: &mut Vec<String>) {
    match value {
        toml::Value::String(spec) => into.push(spec.clone()),
        toml::Value::Array(items) => {
            into.extend(
                items
                    .iter()
                    .filter_map(toml::Value::as_str)
                    .map(str::to_string),
            );
        }
        toml::Value::Table(table) => {
            for inner in table.values() {
                specs_in(inner, into);
            }
        }
        _ => {}
    }
}

/// What `table` says at `names`, one inside the other.
fn toml_at<'a>(table: &'a toml::Table, names: &[&str]) -> Option<&'a toml::Value> {
    let mut at = table.get(*names.first()?)?;
    for name in &names[1..] {
        at = at.get(name)?;
    }
    Some(at)
}

/// The tables of a `pyproject.toml` that hold requirements beside the
/// project's own: what builds it, what is optional, and the groups of
/// its development.
const PYPROJECT_BESIDE: &[&[&str]] = &[
    &["build-system", "requires"],
    &["project", "optional-dependencies"],
    &["dependency-groups"],
    &["tool", "uv", "dev-dependencies"],
    &["tool", "pdm", "dev-dependencies"],
];

/// What a `pyproject.toml` lists (`[project] dependencies`,
/// `[tool.poetry.dependencies]`), and what it names beside that.
fn pyproject(path: &str, text: &str) -> (Vec<Dependency>, Vec<Dependency>) {
    let Ok(table) = toml::from_str::<toml::Table>(text) else {
        return (Vec::new(), Vec::new());
    };
    // The project itself, which an extra may name for its others
    // (`shop[http]`): no package.
    let own: Vec<String> = [&["project", "name"][..], &["tool", "poetry", "name"]]
        .iter()
        .filter_map(|names| toml_at(&table, names)?.as_str())
        .map(crate::lock::python_normal)
        .collect();
    // The line the table `names` starts at, or the one it is in.
    let starts = |names: &[&str]| -> usize {
        (1..=names.len())
            .rev()
            .find_map(|upto| {
                let header = format!("[{}", names[..upto].join("."));
                text.lines().position(|line| {
                    line.trim()
                        .strip_prefix(header.as_str())
                        .is_some_and(|rest| rest.starts_with([']', '.']))
                })
            })
            .unwrap_or(0)
    };
    let placed = |names: &[&str], into: &mut Vec<Dependency>| {
        let mut specs = Vec::new();
        if let Some(value) = toml_at(&table, names) {
            specs_in(value, &mut specs);
        }
        let from = starts(names);
        for spec in specs {
            let Some((name, offset)) = requirement_name(&spec) else {
                continue;
            };
            if own.contains(&crate::lock::python_normal(&name)) {
                continue;
            }
            let at = find_from(text, &format!("\"{spec}\""), from)
                .or_else(|| find_from(text, &format!("'{spec}'"), from));
            let (line, start) = at.map_or((from, 0), |(line, start, _)| (line, start + 1));
            into.push(listed(
                "python",
                &name,
                path,
                text,
                line,
                (start + offset, start + offset + name.len()),
            ));
        }
    };
    let (mut found, mut also) = (Vec::new(), Vec::new());
    placed(&["project", "dependencies"], &mut found);
    for names in PYPROJECT_BESIDE {
        placed(names, &mut also);
    }
    // Poetry's: tables of names, but Python itself and a folder.
    for key in toml_keys(text) {
        let names: Vec<&str> = key.table.iter().map(String::as_str).collect();
        let into = match names.as_slice() {
            ["tool", "poetry", "dependencies"] => &mut found,
            ["tool", "poetry", "dev-dependencies"]
            | ["tool", "poetry", "group", _, "dependencies"] => &mut also,
            _ => continue,
        };
        if key.key == "python" {
            continue;
        }
        let Some(value) = toml_at(&table, &names).and_then(|table| table.get(&key.key)) else {
            continue;
        };
        if value.get("path").is_some() {
            continue;
        }
        into.push(listed(
            "python",
            &key.key,
            path,
            text,
            key.line,
            (key.start, key.end),
        ));
    }
    (found, also)
}

/// What a `Pipfile` asks for, `[packages]` and `[dev-packages]`, but
/// a folder.
fn pipfile(path: &str, text: &str) -> Vec<Dependency> {
    let Ok(table) = toml::from_str::<toml::Table>(text) else {
        return Vec::new();
    };
    let mut found = Vec::new();
    for key in toml_keys(text) {
        let [section] = key.table.as_slice() else {
            continue;
        };
        if !matches!(section.as_str(), "packages" | "dev-packages") {
            continue;
        }
        let Some(value) = table.get(section).and_then(|table| table.get(&key.key)) else {
            continue;
        };
        if value.get("path").is_some() {
            continue;
        }
        found.push(listed(
            "python",
            &key.key,
            path,
            text,
            key.line,
            (key.start, key.end),
        ));
    }
    found
}

/// The arguments of `setup()` that say what a package requires.
const SETUP_REQUIRES: &[&str] = &[
    "install_requires",
    "extras_require",
    "setup_requires",
    "tests_require",
];

/// A part of a `setup.py`, read as text.
enum Written {
    /// A string: what it holds, its line, and its byte on the line.
    Text(String, usize, usize),
    /// A name or a number.
    Word(String),
    /// Anything else, a character at a time.
    Mark(char),
}

/// The parts of `text`, Python: its strings, words and marks, without
/// its comments. Nothing of it is run.
fn written(text: &str) -> Vec<Written> {
    let bytes = text.as_bytes();
    let mut parts = Vec::new();
    let (mut line, mut line_start) = (0usize, 0usize);
    let mut at = 0usize;
    while at < bytes.len() {
        let byte = bytes[at];
        match byte {
            b'\n' => {
                line += 1;
                line_start = at + 1;
                at += 1;
            }
            b'#' => {
                while at < bytes.len() && bytes[at] != b'\n' {
                    at += 1;
                }
            }
            b'"' | b'\'' => {
                let long = bytes.get(at + 1) == Some(&byte) && bytes.get(at + 2) == Some(&byte);
                let start = at + if long { 3 } else { 1 };
                let (from_line, from_start) = (line, line_start);
                let mut end = start;
                loop {
                    match bytes.get(end) {
                        None => break,
                        Some(b'\\') => end += 2,
                        Some(b'\n') if !long => break,
                        Some(b'\n') => {
                            line += 1;
                            line_start = end + 1;
                            end += 1;
                        }
                        Some(close)
                            if *close == byte
                                && (!long
                                    || (bytes.get(end + 1) == Some(&byte)
                                        && bytes.get(end + 2) == Some(&byte))) =>
                        {
                            break;
                        }
                        Some(_) => end += 1,
                    }
                }
                let end = end.min(bytes.len());
                parts.push(Written::Text(
                    text.get(start..end).unwrap_or("").to_string(),
                    from_line,
                    start - from_start,
                ));
                at = end + if long { 3 } else { 1 };
            }
            _ if byte.is_ascii_alphanumeric() || byte == b'_' => {
                let start = at;
                while at < bytes.len() && (bytes[at].is_ascii_alphanumeric() || bytes[at] == b'_') {
                    at += 1;
                }
                parts.push(Written::Word(text[start..at].to_string()));
            }
            _ if byte.is_ascii() => {
                if !byte.is_ascii_whitespace() {
                    parts.push(Written::Mark(byte as char));
                }
                at += 1;
            }
            _ => at += 1,
        }
    }
    parts
}

/// What a `setup.py` says it requires, where it writes it out: the
/// strings of `install_requires=`, `extras_require=`,
/// `setup_requires=` and `tests_require=`, but a table's keys. What
/// it works out (a name, a file it reads) is not read: nothing is run.
fn setup_py(path: &str, text: &str) -> Vec<Dependency> {
    let parts = written(text);
    let mut found = Vec::new();
    let mut take = |said: &str, line: usize, start: usize| {
        if let Some((name, offset)) = requirement_name(said) {
            found.push(listed(
                "python",
                &name,
                path,
                text,
                line,
                (start + offset, start + offset + name.len()),
            ));
        }
    };
    let mut at = 0;
    while at < parts.len() {
        let is_argument = matches!(&parts[at], Written::Word(word) if SETUP_REQUIRES.contains(&word.as_str()))
            && matches!(parts.get(at + 1), Some(Written::Mark('=')))
            && !matches!(parts.get(at + 2), Some(Written::Mark('=')));
        if !is_argument {
            at += 1;
            continue;
        }
        at += 2;
        let mut depth = 0usize;
        while at < parts.len() {
            match &parts[at] {
                Written::Mark('[' | '(' | '{') => depth += 1,
                Written::Mark(']' | ')' | '}') => {
                    if depth <= 1 {
                        break;
                    }
                    depth -= 1;
                }
                Written::Text(said, line, start) => {
                    if !matches!(parts.get(at + 1), Some(Written::Mark(':'))) {
                        take(said, *line, *start);
                    }
                    if depth == 0 {
                        break;
                    }
                }
                // Not written out: a name, a call.
                _ if depth == 0 => break,
                _ => {}
            }
            at += 1;
        }
        at += 1;
    }
    found
}

/// What a `setup.cfg` says it requires: `install_requires`,
/// `setup_requires` and `tests_require` of `[options]`, and each extra
/// of `[options.extras_require]`, a requirement a line.
fn setup_cfg(path: &str, text: &str) -> Vec<Dependency> {
    let mut found = Vec::new();
    let mut section = String::new();
    let mut taking = false;
    for (line, raw) in text.lines().enumerate() {
        let first = raw.trim_start();
        if first.is_empty() || first.starts_with(['#', ';']) {
            continue;
        }
        let code = uncommented(raw).trim_end();
        let mut value = code;
        if !raw.starts_with([' ', '\t']) {
            if let Some(header) = first.strip_prefix('[') {
                section = header
                    .split(']')
                    .next()
                    .unwrap_or("")
                    .trim()
                    .to_ascii_lowercase();
                taking = false;
                continue;
            }
            let Some(split) = code.find(['=', ':']) else {
                taking = false;
                continue;
            };
            let key = code[..split].trim().to_ascii_lowercase();
            taking = match section.as_str() {
                "options" => SETUP_REQUIRES.contains(&key.as_str()) && key != "extras_require",
                "options.extras_require" => true,
                _ => false,
            };
            value = &code[split + 1..];
        }
        if !taking {
            continue;
        }
        let before = value.as_ptr() as usize - raw.as_ptr() as usize;
        if let Some((name, offset)) = requirement_name(value) {
            found.push(listed(
                "python",
                &name,
                path,
                text,
                line,
                (before + offset, before + offset + name.len()),
            ));
        }
    }
    found
}

// ---- TOML, line by line ----

/// A key written in a TOML file: the table it is in (by its dotted
/// names), its first name, its line, and its bytes on the line. A
/// table's header `[a.b]` is also the key `b` of the table `a`.
#[derive(Debug)]
struct TomlKey {
    table: Vec<String>,
    key: String,
    line: usize,
    start: usize,
    end: usize,
}

/// The dotted names of `said` (`target.'cfg(unix)'.dependencies`),
/// each with its bytes in `said`, unquoted.
fn dotted(said: &str) -> Vec<(String, usize, usize)> {
    let mut parts = Vec::new();
    let bytes = said.as_bytes();
    let mut at = 0;
    while at < bytes.len() {
        match bytes[at] {
            b' ' | b'\t' | b'.' => at += 1,
            quote @ (b'"' | b'\'') => {
                let start = at + 1;
                let mut end = start;
                while end < bytes.len() && bytes[end] != quote {
                    end += 1;
                }
                parts.push((said[start..end.min(said.len())].to_string(), start, end));
                at = end + 1;
            }
            _ => {
                let start = at;
                while at < bytes.len() && !matches!(bytes[at], b'.' | b' ' | b'\t') {
                    at += 1;
                }
                parts.push((said[start..at].to_string(), start, at));
            }
        }
    }
    parts
}

/// The keys `text`, a TOML file, writes at the top of each table, in
/// order. What a value written over several lines holds is not a key.
fn toml_keys(text: &str) -> Vec<TomlKey> {
    let mut found = Vec::new();
    let mut table: Vec<String> = Vec::new();
    let mut open = 0i32;
    for (line, said) in text.lines().enumerate() {
        let code = uncommented(said);
        if open > 0 {
            open += brackets(code);
            continue;
        }
        let trimmed = code.trim_start();
        let lead = code.len() - trimmed.len();
        if let Some(rest) = trimmed.strip_prefix('[') {
            if rest.starts_with('[') {
                // An array of tables: its keys are no table's here.
                table = vec!["[[]]".to_string()];
                continue;
            }
            let Some(close) = rest.rfind(']') else {
                continue;
            };
            let names = dotted(&rest[..close]);
            table = names.iter().map(|(name, ..)| name.clone()).collect();
            if let Some((last, start, end)) = names.last() {
                let base = lead + 1;
                found.push(TomlKey {
                    table: table[..table.len() - 1].to_vec(),
                    key: last.clone(),
                    line,
                    start: base + start,
                    end: base + end,
                });
            }
            continue;
        }
        let Some(equals) = key_end(trimmed) else {
            continue;
        };
        let names = dotted(&trimmed[..equals]);
        if let Some((first, start, end)) = names.first() {
            found.push(TomlKey {
                table: table.clone(),
                key: first.clone(),
                line,
                start: lead + start,
                end: lead + end,
            });
        }
        open = brackets(&trimmed[equals + 1..]);
    }
    found
}

/// Where the `=` after a key is in `line`, if it starts with one.
fn key_end(line: &str) -> Option<usize> {
    let mut quote: Option<char> = None;
    for (at, character) in line.char_indices() {
        match (quote, character) {
            (Some(open), close) if open == close => quote = None,
            (Some(_), _) => {}
            (None, '"' | '\'') => quote = Some(character),
            (None, '=') => return (at > 0).then_some(at),
            (None, c) if c.is_alphanumeric() || matches!(c, '_' | '-' | '.' | ' ' | '\t') => {}
            (None, _) => return None,
        }
    }
    None
}

/// How many more brackets `code` opens than it closes, outside its
/// strings.
fn brackets(code: &str) -> i32 {
    let mut count = 0;
    let mut quote: Option<char> = None;
    for character in code.chars() {
        match (quote, character) {
            (Some(open), close) if open == close => quote = None,
            (Some(_), _) => {}
            (None, '"' | '\'') => quote = Some(character),
            (None, '[' | '{') => count += 1,
            (None, ']' | '}') => count -= 1,
            _ => {}
        }
    }
    count
}

// ---- Go ----

/// The module `text`, a `go.mod`, is.
fn go_module(text: &str) -> Option<String> {
    text.lines().find_map(|line| {
        let words: Vec<&str> = line.split("//").next()?.split_whitespace().collect();
        (words.first() == Some(&"module"))
            .then(|| words.get(1).map(|word| word.trim_matches('"').to_string()))
            .flatten()
    })
}

fn go_mod(path: &str, text: &str) -> Vec<Dependency> {
    let mut required: Vec<(String, usize, usize, usize)> = Vec::new();
    let mut local: BTreeSet<String> = BTreeSet::new();
    let mut block: Option<String> = None;
    for (line, said) in text.lines().enumerate() {
        let (code, comment) = said.split_once("//").unwrap_or((said, ""));
        let mut words: Vec<&str> = code.split_whitespace().collect();
        if words.is_empty() {
            continue;
        }
        if block.is_some() && words[0] == ")" {
            block = None;
            continue;
        }
        let verb = match &block {
            Some(verb) => verb.clone(),
            None => {
                let verb = words.remove(0).to_string();
                if words.first() == Some(&"(") {
                    block = Some(verb);
                    continue;
                }
                verb
            }
        };
        match verb.as_str() {
            "require" if !words.is_empty() => {
                let module = words[0].trim_matches(['"', '`']);
                let indirect = comment
                    .split([' ', '\t', ';'])
                    .any(|word| word == "indirect");
                if !indirect && let Some(start) = said.find(module) {
                    required.push((module.to_string(), line, start, start + module.len()));
                }
            }
            "replace" => {
                if let Some(arrow) = words.iter().position(|word| *word == "=>")
                    && let (Some(old), Some(new)) = (words.first(), words.get(arrow + 1))
                    && (new.starts_with("./")
                        || new.starts_with("../")
                        || new.starts_with('/')
                        || *new == "."
                        || *new == "..")
                {
                    local.insert(old.trim_matches('"').to_string());
                }
            }
            _ => {}
        }
    }
    required
        .into_iter()
        .filter(|(module, ..)| !local.contains(module))
        .map(|(module, line, start, end)| listed("go", &module, path, text, line, (start, end)))
        .collect()
}

// ---- Rust ----

/// `path` with each `.` and `..` worked out, from the folder's top;
/// None where it leaves the folder.
fn inside(path: &str) -> Option<String> {
    let mut parts: Vec<&str> = Vec::new();
    for part in path.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            part => parts.push(part),
        }
    }
    Some(parts.join("/"))
}

/// The folder `path` is in, from the top, with a `/` after it where
/// it is not the top.
fn folder_of(path: &str) -> String {
    match path.rsplit_once('/') {
        Some((folder, _)) => format!("{folder}/"),
        None => String::new(),
    }
}

/// Whether `path` is what `pattern`, with `*` for any part of one
/// name, names.
fn globbed(pattern: &str, path: &str) -> bool {
    let (wanted, have): (Vec<&str>, Vec<&str>) =
        (pattern.split('/').collect(), path.split('/').collect());
    wanted.len() == have.len()
        && wanted.iter().zip(&have).all(|(wanted, have)| {
            let parts: Vec<&str> = wanted.split('*').collect();
            if parts.len() == 1 {
                return wanted == have;
            }
            let mut rest = *have;
            for (index, part) in parts.iter().enumerate() {
                if index == 0 {
                    let Some(after) = rest.strip_prefix(part) else {
                        return false;
                    };
                    rest = after;
                } else if index == parts.len() - 1 {
                    return rest.ends_with(part);
                } else if let Some(at) = rest.find(part) {
                    rest = &rest[at + part.len()..];
                } else {
                    return false;
                }
            }
            true
        })
}

/// Whether `table`, of a `Cargo.toml` by its dotted names, lists what
/// the crate depends on: to build and run (false), or only for its
/// tests (true). None for any other table.
fn dependency_table(table: &[String]) -> Option<bool> {
    let kind = match table {
        [one] => one,
        [target, _, kind] if target == "target" => kind,
        _ => return None,
    };
    match kind.as_str() {
        "dependencies" | "build-dependencies" => Some(false),
        "dev-dependencies" => Some(true),
        _ => None,
    }
}

fn cargo(
    have: &BTreeSet<&str>,
    left: &Left,
    read: &dyn Fn(&str) -> Option<String>,
) -> (Vec<Dependency>, Vec<Dependency>) {
    let Some(root_text) = read("Cargo.toml") else {
        return (Vec::new(), Vec::new());
    };
    let root: toml::Table = toml::from_str(&root_text).unwrap_or_default();
    let workspace_deps = root
        .get("workspace")
        .and_then(|workspace| workspace.get("dependencies"))
        .and_then(toml::Value::as_table)
        .cloned()
        .unwrap_or_default();
    let excluded: Vec<String> = root
        .get("workspace")
        .and_then(|workspace| workspace.get("exclude"))
        .and_then(toml::Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(toml::Value::as_str)
        .filter_map(inside)
        .collect();
    let mut found = Vec::new();
    let mut also = Vec::new();
    let mut queue: VecDeque<String> = VecDeque::from(["Cargo.toml".to_string()]);
    let mut seen: BTreeSet<String> = BTreeSet::new();
    // A path dependency's crate, from the folder's top, if it is one
    // of the folder's.
    let path_of = |folder: &str, value: &toml::Value| -> Option<Option<String>> {
        let path = value.get("path")?.as_str()?;
        Some(inside(&format!("{folder}{path}")))
    };
    while let Some(manifest) = queue.pop_front() {
        if !seen.insert(manifest.clone()) || seen.len() > 200 {
            continue;
        }
        if manifest != "Cargo.toml" && left.out(&manifest) {
            continue;
        }
        let Some(text) = (if manifest == "Cargo.toml" {
            Some(root_text.clone())
        } else {
            read(&manifest)
        }) else {
            continue;
        };
        let Ok(table) = toml::from_str::<toml::Table>(&text) else {
            continue;
        };
        let folder = folder_of(&manifest);
        if let Some(members) = table
            .get("workspace")
            .and_then(|workspace| workspace.get("members"))
            .and_then(toml::Value::as_array)
        {
            for member in members.iter().filter_map(toml::Value::as_str) {
                let Some(member) = inside(&format!("{folder}{member}")) else {
                    continue;
                };
                let pattern = format!("{member}/Cargo.toml");
                for path in have.iter().filter(|path| globbed(&pattern, path)) {
                    let crate_folder = folder_of(path);
                    let crate_folder = crate_folder.trim_end_matches('/');
                    if !excluded.iter().any(|out| out == crate_folder) {
                        queue.push_back((*path).to_string());
                    }
                }
            }
        }
        // What a table of it says of `key`.
        let value_of = |names: &[String], key: &str| -> Option<toml::Value> {
            let mut at: &toml::Value = table.get(names.first()?)?;
            for name in &names[1..] {
                at = at.get(name)?;
            }
            at.get(key).cloned()
        };
        for key in toml_keys(&text) {
            let Some(for_tests) = dependency_table(&key.table) else {
                continue;
            };
            let value = value_of(&key.table, &key.key);
            let mut crate_path = value.as_ref().and_then(|value| path_of(&folder, value));
            if value
                .as_ref()
                .and_then(|value| value.get("workspace"))
                .and_then(toml::Value::as_bool)
                == Some(true)
            {
                crate_path = workspace_deps
                    .get(&key.key)
                    .and_then(|value| path_of("", value));
            }
            match crate_path {
                // A crate of the folder's that only tests use: what it
                // depends on is not the program's.
                Some(Some(_)) if for_tests => {}
                Some(None) | None if for_tests => also.push(listed(
                    "rust",
                    &key.key.replace('-', "_"),
                    &manifest,
                    &text,
                    key.line,
                    (key.start, key.end),
                )),
                // A crate of the folder's: its own dependencies count.
                Some(Some(inner)) => {
                    let manifest = if inner.is_empty() {
                        "Cargo.toml".to_string()
                    } else {
                        format!("{inner}/Cargo.toml")
                    };
                    if have.contains(manifest.as_str()) {
                        queue.push_back(manifest);
                    }
                }
                // Someone else's, beside the folder.
                Some(None) | None => found.push(listed(
                    "rust",
                    &key.key.replace('-', "_"),
                    &manifest,
                    &text,
                    key.line,
                    (key.start, key.end),
                )),
            }
        }
    }
    (found, also)
}

// ---- Ruby ----

/// What a `Gemfile` says of one gem.
struct GemLine {
    name: String,
    line: usize,
    start: usize,
    end: usize,
    /// Only in the development or test group, or in an optional one.
    left_out: bool,
    /// From a folder (`path:`).
    local: bool,
}

/// The first quoted string of `said`, and where it is.
fn first_quoted(said: &str) -> Option<(String, usize, usize)> {
    let start = said.find(['\'', '"'])?;
    let quote = said[start..].chars().next()?;
    let end = said[start + 1..].find(quote)? + start + 1;
    Some((said[start + 1..end].to_string(), start + 1, end))
}

/// The groups `said` names: symbols (`:test`) and quoted names, but
/// those that are options' (`optional: true`).
fn groups_in(said: &str) -> Vec<String> {
    let mut found = Vec::new();
    for word in said.split([',', ' ', '[', ']', '(', ')']) {
        let word = word.trim();
        if let Some(symbol) = word.strip_prefix(':')
            && !symbol.is_empty()
            && !symbol.contains(':')
        {
            found.push(symbol.trim_matches(['"', '\'']).to_string());
        } else if word.len() > 2
            && (word.starts_with('"') || word.starts_with('\''))
            && !word.ends_with(':')
        {
            found.push(word.trim_matches(['"', '\'']).to_string());
        }
    }
    found
}

/// What `text`, a `Gemfile` read as text, says of each gem. Nothing of
/// it is run.
fn gemfile(text: &str) -> Vec<GemLine> {
    struct Block {
        groups: Vec<String>,
        optional: bool,
        local: bool,
    }
    let mut stack: Vec<Block> = Vec::new();
    let mut found = Vec::new();
    for (line, said) in text.lines().enumerate() {
        let code = uncommented(said);
        let trimmed = code.trim();
        if trimmed == "end" || trimmed.starts_with("end ") || trimmed.starts_with("end.") {
            stack.pop();
            continue;
        }
        let opens = trimmed.ends_with(" do") || trimmed.contains(" do |");
        if let Some(rest) = trimmed
            .strip_prefix("gem ")
            .or_else(|| trimmed.strip_prefix("gem("))
        {
            let Some((name, start, end)) = first_quoted(rest) else {
                continue;
            };
            let offset = code.len() - code.trim_start().len() + (trimmed.len() - rest.len());
            let options = &rest[end..];
            let mut groups: Vec<String> = stack
                .iter()
                .flat_map(|block| block.groups.iter().cloned())
                .collect();
            if let Some(at) = options.find("group:").or_else(|| options.find("groups:")) {
                let after = &options[at..];
                let after = after.split_once(':').map_or("", |(_, rest)| rest);
                let upto = after
                    .find(']')
                    .map_or_else(|| after.find(',').unwrap_or(after.len()), |close| close + 1);
                groups.extend(groups_in(&after[..upto]));
            }
            let optional = stack.iter().any(|block| block.optional);
            found.push(GemLine {
                name,
                line,
                start: offset + start,
                end: offset + end,
                left_out: optional
                    || (!groups.is_empty()
                        && groups
                            .iter()
                            .all(|group| DEVELOPMENT_GROUPS.contains(&group.as_str()))),
                local: options.contains("path:")
                    || options.contains(":path")
                    || stack.iter().any(|block| block.local),
            });
            if opens {
                stack.push(Block {
                    groups: Vec::new(),
                    optional: false,
                    local: false,
                });
            }
            continue;
        }
        let first = trimmed.split([' ', '(']).next().unwrap_or("");
        if opens {
            let args = trimmed
                .strip_prefix(first)
                .unwrap_or("")
                .trim_end_matches(" do");
            stack.push(match first {
                "group" | "groups" => Block {
                    groups: groups_in(args.split("optional").next().unwrap_or(args)),
                    optional: args.contains("optional: true") || args.contains(":optional => true"),
                    local: false,
                },
                "path" => Block {
                    groups: Vec::new(),
                    optional: false,
                    local: true,
                },
                _ => Block {
                    groups: Vec::new(),
                    optional: false,
                    local: false,
                },
            });
        } else if matches!(
            first,
            "if" | "unless" | "case" | "begin" | "while" | "until" | "def" | "class" | "module"
        ) && !trimmed.ends_with(" end")
        {
            stack.push(Block {
                groups: Vec::new(),
                optional: false,
                local: false,
            });
        }
    }
    found
}

/// A gem a `Gemfile.lock` lists under `DEPENDENCIES`: its name, its
/// line, and the bytes of its name there.
type Listed = (String, usize, usize, usize);

/// What a `Gemfile.lock` lists: the gems of its `PATH` sections (from
/// a folder), and each of its `DEPENDENCIES` with its line and bytes.
fn gemfile_lock(text: &str) -> (BTreeSet<String>, Vec<Listed>) {
    let mut from_folders = BTreeSet::new();
    let mut in_dependencies = Vec::new();
    let mut section = "";
    for (line, said) in text.lines().enumerate() {
        let said = said.trim_end();
        if said.is_empty() {
            continue;
        }
        if !said.starts_with(' ') {
            section = match said {
                "PATH" => "path",
                "DEPENDENCIES" => "dependencies",
                _ => "",
            };
            continue;
        }
        let indent = said.len() - said.trim_start().len();
        let word = said.trim_start();
        let name = word.split([' ', '!', '(']).next().unwrap_or("").to_string();
        if name.is_empty() {
            continue;
        }
        match section {
            "path" if indent == 4 => {
                from_folders.insert(name);
            }
            "dependencies" if indent == 2 => {
                in_dependencies.push((name.clone(), line, indent, indent + name.len()));
            }
            _ => {}
        }
    }
    (from_folders, in_dependencies)
}

/// The gems a folder lists, and beside them those only of its
/// development or tests, or of an optional group.
fn gems(
    gemfile_text: Option<String>,
    lock_text: Option<String>,
) -> (Vec<Dependency>, Vec<Dependency>) {
    let said: Vec<GemLine> = gemfile_text.as_deref().map(gemfile).unwrap_or_default();
    let by_name: BTreeMap<&str, &GemLine> = said
        .iter()
        .rev()
        .map(|gem| (gem.name.as_str(), gem))
        .collect();
    let (from_folders, locked) = lock_text.as_deref().map(gemfile_lock).unwrap_or_default();
    let mut found = Vec::new();
    let mut also = Vec::new();
    // Ruby's own, a default or a bundled gem: what it defines is the
    // runtime's whatever the lock says, so it is no new package.
    let mut placed: BTreeSet<String> = crate::packages::RUBY_RUNTIME_GEMS
        .iter()
        .map(|gem| (*gem).to_string())
        .collect();
    let at_gemfile = |gem: &GemLine| {
        listed(
            "ruby",
            &gem.name,
            "Gemfile",
            gemfile_text.as_deref().unwrap_or(""),
            gem.line,
            (gem.start, gem.end),
        )
    };
    for (name, line, start, end) in &locked {
        if from_folders.contains(name) || !placed.insert(name.clone()) {
            continue;
        }
        match by_name.get(name.as_str()) {
            Some(gem) if gem.local => {}
            Some(gem) if gem.left_out => also.push(at_gemfile(gem)),
            Some(gem) => found.push(at_gemfile(gem)),
            None => found.push(listed(
                "ruby",
                name,
                "Gemfile.lock",
                lock_text.as_deref().unwrap_or(""),
                *line,
                (*start, *end),
            )),
        }
    }
    // What the Gemfile asks for that the lock does not list yet.
    for gem in &said {
        if gem.local || from_folders.contains(&gem.name) {
            continue;
        }
        if placed.insert(gem.name.clone()) {
            if gem.left_out {
                also.push(at_gemfile(gem));
            } else {
                found.push(at_gemfile(gem));
            }
        }
    }
    (found, also)
}
