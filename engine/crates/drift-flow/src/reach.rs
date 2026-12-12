//! Which of the files a folder leaves out by a name alone its own
//! code reaches (`crate::left`, "a name alone is no free pass").
//!
//! A file under a directory of a usual name (`vendor`, `node_modules`,
//! `.github`, `benches`, ...), or one its pack calls a test, is left
//! out by nothing a person signed. It is **reached** when a file of
//! the folder's own code, or a file reached so, imports it (the import
//! names that one file), takes it in some other way that is written
//! out (`Map::taken_in_files`: an import that gives it no name, a call
//! the runtime's table says takes a module in by its name or a file
//! in by its path, a Go package imported for what it does, a Rust
//! module declared), or makes a call worked out surely to be into
//! it (by an import, or by where its language says names are: Go's
//! packages, Rust's paths, a constant in Ruby; what
//! `crate::census::sure` says of such a call, and never a call told
//! by its name alone). A file reached is held as
//! the folder's own, whole. In Go a package is a folder, so the files
//! beside one reached are reached with it.
//!
//! Three kinds of file are never reached, whatever calls them:
//!
//! - one the folder's rules list in `ignore`, which an owner sealed;
//! - a Go file under `vendor`: Go itself lets nothing import a path
//!   through `vendor`, so what is there is a package kept by
//!   `go mod vendor`, and is read as one (`crate::packages_go`);
//! - a Rust file of a crate of its own under the directory of the
//!   usual name (a `Cargo.toml` between that directory and the file):
//!   a crate as `cargo vendor` keeps it (`crate::packages_rust`).
//!
//! A package under `node_modules` asked for by its name is never
//! worked out to be a file of the folder's at all, so it stays a
//! package too; one asked for by a path (`./node_modules/x/index.js`)
//! is a file like any other.
//!
//! A name or a path worked out as the program runs, text that is run
//! (`exec`), and a path that is only written (`open("vendor/x.py")`)
//! reach nothing: none is a lookup.
//!
//! This is a lookup of who imports what, and nothing is inferred of
//! what the file does: what blocks in a file reached is what blocks in
//! any file.

use std::collections::{BTreeMap, BTreeSet, HashSet, VecDeque};

use crate::graph::{Bounds, File, MANIFEST, Map, Resolved};
use crate::left::Left;

/// Whether the file at `path`, of `family`, under the directory of a
/// usual name `named`, is a package's as its language keeps packages
/// in a folder.
fn kept_as_package(path: &str, family: &str, named: &str, manifests: &HashSet<&str>) -> bool {
    match family {
        "go" => path.split('/').any(|part| part == "vendor"),
        "rust" => {
            let mut dir = String::new();
            let mut under = false;
            let mut parts: Vec<&str> = path.split('/').collect();
            parts.pop();
            for part in parts {
                if !dir.is_empty() {
                    dir.push('/');
                }
                dir.push_str(part);
                under |= part == named;
                if under && manifests.contains(format!("{dir}/Cargo.toml").as_str()) {
                    return true;
                }
            }
            false
        }
        _ => false,
    }
}

/// The files of `files` that `left` leaves out by a name alone, or
/// that `tests` says a pack calls tests, and that the folder's own
/// code reaches: each by its path, with the path of the file that
/// reaches it. For [`Left::judging`].
#[must_use]
pub fn left_reach(
    files: &[File],
    left: &Left,
    tests: &BTreeSet<String>,
    bounds: &Bounds,
) -> BTreeMap<String, String> {
    let manifests: HashSet<&str> = files
        .iter()
        .filter(|file| file.family == MANIFEST)
        .map(|file| file.path.as_str())
        .collect();
    // What could be reached, and what reaches: the folder's own code.
    let mut could = vec![false; files.len()];
    let mut own = vec![false; files.len()];
    for (index, file) in files.iter().enumerate() {
        if file.family == MANIFEST || left.listed(&file.path) {
            continue;
        }
        if left.says_own(&file.path) {
            own[index] = true;
            continue;
        }
        let named = left.named(&file.path);
        let test = tests.contains(&file.path);
        if named.is_none() && !test {
            own[index] = true;
        } else if !named
            .is_some_and(|named| kept_as_package(&file.path, &file.family, named, &manifests))
        {
            could[index] = true;
        }
    }
    let mut reached: BTreeMap<String, String> = BTreeMap::new();
    if !could.iter().any(|could| *could) {
        return reached;
    }
    let map = Map::new(files, bounds, &[]);
    // Who reaches whom: by an import that names one file, and by a
    // call surely into one.
    let mut to: Vec<BTreeSet<usize>> = vec![BTreeSet::new(); files.len()];
    for (index, into) in to.iter_mut().enumerate() {
        into.extend(map.imported_files(index).filter(|file| could[*file]));
        into.extend(
            map.taken_in_files(index)
                .into_iter()
                .filter(|file| could[*file]),
        );
    }
    for (target, callers) in &map.callers {
        if !could[target.file] {
            continue;
        }
        for (from, call, target) in callers {
            if from.file == target.node.file {
                continue;
            }
            let read = &files[from.file];
            // By an import or by where the language says names are,
            // and never by a name alone: a bare name only one function
            // of the folder has is as likely a helper of the tests
            // that happens to be called what a library's is.
            let told = target.exact || matches!(target.resolved, Resolved::Import { .. });
            if told && crate::census::sure(target, &read.facts.calls[*call], &read.family) {
                to[from.file].insert(target.node.file);
            }
        }
    }
    // In Go a package is a folder: the files beside one, its tests
    // apart.
    let folder = |path: &str| {
        path.rfind('/')
            .map_or("", |slash| &path[..slash])
            .to_string()
    };
    let mut beside: BTreeMap<String, Vec<usize>> = BTreeMap::new();
    for (index, file) in files.iter().enumerate() {
        if could[index] && file.family == "go" && !file.path.ends_with("_test.go") {
            beside.entry(folder(&file.path)).or_default().push(index);
        }
    }
    let mut seen = own.clone();
    let mut next: VecDeque<usize> = (0..files.len()).filter(|index| own[*index]).collect();
    while let Some(from) = next.pop_front() {
        let mut found: Vec<usize> = to[from].iter().copied().collect();
        let mut at = 0;
        while at < found.len() {
            let file = &files[found[at]];
            if file.family == "go" && !file.path.ends_with("_test.go") {
                for other in beside.get(&folder(&file.path)).into_iter().flatten() {
                    if !found.contains(other) {
                        found.push(*other);
                    }
                }
            }
            at += 1;
        }
        for file in found {
            if could[file] && !seen[file] {
                seen[file] = true;
                reached.insert(files[file].path.clone(), files[from].path.clone());
                next.push_back(file);
            }
        }
    }
    reached
}
