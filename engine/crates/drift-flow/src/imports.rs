//! Which file a module's name is: what `import store.db` and
//! `require('./lib/db')` name, among the files that were read.

use std::collections::HashMap;

use crate::Modules;

/// What a JavaScript or TypeScript file's name may end in, in the
/// order they are tried for a module named without one.
const NODE_ENDINGS: &[&str] = &["js", "mjs", "cjs", "jsx", "ts", "tsx", "mts", "cts"];

/// What TypeScript may be written under each ending a module is named
/// with: `./db.js` is `db.ts` until it is built.
const NODE_BUILT_FROM: &[(&str, &[&str])] = &[
    (".js", &["ts", "tsx"]),
    (".jsx", &["tsx"]),
    (".mjs", &["mts"]),
    (".cjs", &["cts"]),
];

/// The folder the file at `path` is in: empty for the top.
fn folder(path: &str) -> &str {
    path.rsplit_once('/').map_or("", |(folder, _)| folder)
}

/// `inside`, a path, from `folder`.
fn joined(folder: &str, inside: &str) -> String {
    if folder.is_empty() {
        inside.to_string()
    } else if inside.is_empty() {
        folder.to_string()
    } else {
        format!("{folder}/{inside}")
    }
}

/// `module`, a Python module's name, with `part` under it.
pub(crate) fn under(module: &str, part: &str) -> String {
    if module.is_empty() || module.ends_with('.') {
        format!("{module}{part}")
    } else {
        format!("{module}.{part}")
    }
}

/// The files that were read, by path, to find a module's among.
pub(crate) struct Files<'a> {
    by_path: HashMap<&'a str, usize>,
}

impl<'a> Files<'a> {
    pub(crate) fn new(paths: impl Iterator<Item = &'a str>) -> Self {
        Self {
            by_path: paths
                .enumerate()
                .map(|(index, path)| (path, index))
                .collect(),
        }
    }

    fn at(&self, path: &str) -> Option<usize> {
        self.by_path.get(path).copied()
    }

    /// Which file the module `module` is, imported by the file at
    /// `importer`. None if it is none of them, or cannot be told.
    pub(crate) fn module(&self, how: Modules, importer: &str, module: &str) -> Option<usize> {
        match how {
            Modules::Python => self.python(importer, module),
            Modules::Node => self.node(importer, module),
        }
    }

    fn python(&self, importer: &str, module: &str) -> Option<usize> {
        let dots = module
            .chars()
            .take_while(|character| *character == '.')
            .count();
        let parts: Vec<&str> = module[dots..]
            .split('.')
            .filter(|part| !part.is_empty())
            .collect();
        let inside = parts.join("/");
        let from = |folder: &str| {
            if inside.is_empty() {
                // The package itself.
                return self.at(&joined(folder, "__init__.py"));
            }
            let whole = joined(folder, &inside);
            self.at(&format!("{whole}.py"))
                .or_else(|| self.at(&format!("{whole}/__init__.py")))
        };
        let mut here = folder(importer);
        if dots > 0 {
            // One dot is the package the file is in, and each more is
            // one further up.
            for _ in 1..dots {
                if here.is_empty() {
                    return None;
                }
                here = folder(here);
            }
            return from(here);
        }
        if inside.is_empty() {
            return None;
        }
        // From the file's own folder, as a script finds its
        // neighbours, and then from each above it, the nearest first:
        // one of them is where the program is run from.
        loop {
            if let Some(found) = from(here) {
                return Some(found);
            }
            if here.is_empty() {
                return None;
            }
            here = folder(here);
        }
    }

    fn node(&self, importer: &str, module: &str) -> Option<usize> {
        if !(module == "."
            || module == ".."
            || module.starts_with("./")
            || module.starts_with("../"))
        {
            // A package: not a file of this folder.
            return None;
        }
        let mut parts: Vec<&str> = folder(importer)
            .split('/')
            .filter(|part| !part.is_empty())
            .collect();
        for part in module.split('/') {
            match part {
                "" | "." => {}
                ".." => {
                    parts.pop()?;
                }
                part => parts.push(part),
            }
        }
        let whole = parts.join("/");
        if let Some(found) = self.at(&whole) {
            return Some(found);
        }
        let with = |endings: &[&str], stem: &str| {
            endings
                .iter()
                .find_map(|ending| self.at(&format!("{stem}.{ending}")))
        };
        if let Some(found) = with(NODE_ENDINGS, &whole) {
            return Some(found);
        }
        for (built, from) in NODE_BUILT_FROM {
            if let Some(stem) = whole.strip_suffix(built)
                && let Some(found) = with(from, stem)
            {
                return Some(found);
            }
        }
        with(NODE_ENDINGS, &joined(&whole, "index"))
    }
}
