//! Python's packages: where they are installed, which files of one
//! are read, and what a file says beyond its calls (its classes, what
//! it takes in whole from another module, the names its top puts
//! values in). No interpreter is run: a virtualenv is a folder with a
//! `pyvenv.cfg`, a package is a folder or a file in its
//! `site-packages`, and its version is in the `*.dist-info` beside it.

use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use super::{
    ClassOutline, Environment, Held, Located, Locator, Outline, PackageBounds, Source, Sources,
    Typed, ValueOutline,
};

/// The modules of Python's own: its standard library, as
/// `sys.stdlib_module_names` has had them from 2.7 on, and the stubs a
/// type checker alone can import (`_typeshed`). An import of one is
/// no package to find.
const RUNTIME: &[&str] = &[
    "BaseHTTPServer",
    "ConfigParser",
    "Cookie",
    "HTMLParser",
    "Queue",
    "SimpleHTTPServer",
    "SocketServer",
    "StringIO",
    "Tkinter",
    "UserDict",
    "__builtin__",
    "__future__",
    "__main__",
    "_thread",
    "_typeshed",
    "abc",
    "aifc",
    "antigravity",
    "argparse",
    "array",
    "ast",
    "asynchat",
    "asyncio",
    "asyncore",
    "atexit",
    "audioop",
    "base64",
    "bdb",
    "binascii",
    "binhex",
    "bisect",
    "builtins",
    "bz2",
    "cPickle",
    "cProfile",
    "cStringIO",
    "calendar",
    "cgi",
    "cgitb",
    "chunk",
    "cmath",
    "cmd",
    "code",
    "codecs",
    "codeop",
    "collections",
    "colorsys",
    "commands",
    "compileall",
    "compression",
    "concurrent",
    "configparser",
    "contextlib",
    "contextvars",
    "cookielib",
    "copy",
    "copy_reg",
    "copyreg",
    "crypt",
    "csv",
    "ctypes",
    "curses",
    "dataclasses",
    "datetime",
    "dbm",
    "decimal",
    "difflib",
    "dis",
    "distutils",
    "doctest",
    "dummy_threading",
    "email",
    "encodings",
    "ensurepip",
    "enum",
    "errno",
    "exceptions",
    "faulthandler",
    "fcntl",
    "filecmp",
    "fileinput",
    "fnmatch",
    "fractions",
    "ftplib",
    "functools",
    "gc",
    "genericpath",
    "getopt",
    "getpass",
    "gettext",
    "glob",
    "graphlib",
    "grp",
    "gzip",
    "hashlib",
    "heapq",
    "hmac",
    "html",
    "htmlentitydefs",
    "htmllib",
    "http",
    "httplib",
    "idlelib",
    "imaplib",
    "imghdr",
    "imp",
    "importlib",
    "inspect",
    "io",
    "ipaddress",
    "itertools",
    "json",
    "keyword",
    "lib2to3",
    "linecache",
    "locale",
    "logging",
    "lzma",
    "mailbox",
    "mailcap",
    "markupbase",
    "marshal",
    "math",
    "md5",
    "mimetypes",
    "mmap",
    "modulefinder",
    "msilib",
    "msvcrt",
    "multiprocessing",
    "netrc",
    "nis",
    "nntplib",
    "nt",
    "ntpath",
    "nturl2path",
    "numbers",
    "opcode",
    "operator",
    "optparse",
    "os",
    "ossaudiodev",
    "pathlib",
    "pdb",
    "pickle",
    "pickletools",
    "pipes",
    "pkgutil",
    "platform",
    "plistlib",
    "poplib",
    "posix",
    "posixpath",
    "pprint",
    "profile",
    "pstats",
    "pty",
    "pwd",
    "py_compile",
    "pyclbr",
    "pydoc",
    "pydoc_data",
    "pyexpat",
    "queue",
    "quopri",
    "random",
    "re",
    "readline",
    "repr",
    "reprlib",
    "resource",
    "rlcompleter",
    "robotparser",
    "runpy",
    "sched",
    "secrets",
    "select",
    "selectors",
    "sets",
    "sha",
    "shelve",
    "shlex",
    "shutil",
    "signal",
    "site",
    "smtpd",
    "smtplib",
    "sndhdr",
    "socket",
    "socketserver",
    "spwd",
    "sqlite3",
    "sre_compile",
    "sre_constants",
    "sre_parse",
    "ssl",
    "stat",
    "statistics",
    "string",
    "stringprep",
    "struct",
    "subprocess",
    "sunau",
    "symbol",
    "symtable",
    "sys",
    "sysconfig",
    "syslog",
    "tabnanny",
    "tarfile",
    "telnetlib",
    "tempfile",
    "termios",
    "test",
    "textwrap",
    "this",
    "thread",
    "threading",
    "time",
    "timeit",
    "tkinter",
    "token",
    "tokenize",
    "tomllib",
    "trace",
    "traceback",
    "tracemalloc",
    "tty",
    "turtle",
    "turtledemo",
    "types",
    "typing",
    "unicodedata",
    "unittest",
    "urllib",
    "urllib2",
    "urlparse",
    "user",
    "uu",
    "uuid",
    "venv",
    "warnings",
    "wave",
    "weakref",
    "webbrowser",
    "winreg",
    "winsound",
    "wsgiref",
    "xdrlib",
    "xml",
    "xmlrpc",
    "xmlrpclib",
    "zipapp",
    "zipfile",
    "zipimport",
    "zlib",
    "zoneinfo",
];

/// The folders of a package that are not read: its own tests, and
/// what an interpreter leaves.
const LEFT_OUT: &[&str] = &["tests", "test", "__pycache__"];

/// What one `*.dist-info` (or `*.egg-info`) says.
#[derive(Clone, Debug)]
struct Distribution {
    name: String,
    version: Option<String>,
}

/// What one `site-packages` holds.
#[derive(Default)]
struct Installed {
    /// The distribution each import name is of: the first, where
    /// several install into one namespace.
    by_name: BTreeMap<String, Distribution>,
    /// Each distribution's name, with the import names it installed.
    provides: Vec<(String, Vec<String>)>,
}

/// Python's packages.
#[derive(Default)]
pub(crate) struct Python {
    /// For each `site-packages` looked in, what it holds.
    installed: Mutex<HashMap<PathBuf, Installed>>,
}

/// The `site-packages` of the virtualenv at `venv`, if it is one.
fn site_packages(venv: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    if !venv.join("pyvenv.cfg").is_file() {
        return found;
    }
    let mut pythons: Vec<PathBuf> = fs::read_dir(venv.join("lib"))
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| {
            path.file_name()
                .is_some_and(|name| name.to_string_lossy().starts_with("python"))
        })
        .collect();
    pythons.sort();
    for python in pythons {
        let site = python.join("site-packages");
        if site.is_dir() {
            found.push(site);
        }
    }
    // As Windows lays one out.
    let site = venv.join("Lib").join("site-packages");
    if site.is_dir() {
        found.push(site);
    }
    found
}

/// The module a compiled file is, by its name: `_speedups` of
/// `_speedups.cpython-313-x86_64-linux-gnu.so`. None if it is none.
fn compiled(file: &str) -> Option<&str> {
    let lower = file.to_ascii_lowercase();
    if !(lower.ends_with(".so") || lower.ends_with(".pyd") || lower.ends_with(".dylib")) {
        return None;
    }
    let name = file.split('.').next()?;
    (!name.is_empty()).then_some(name)
}

/// `Name: value` of a METADATA or a PKG-INFO.
fn header<'a>(text: &'a str, name: &str) -> Option<&'a str> {
    text.lines()
        .take_while(|line| !line.is_empty())
        .find_map(|line| line.strip_prefix(name)?.strip_prefix(':'))
        .map(str::trim)
}

/// A distribution's name as an import would write it.
fn normal(name: &str) -> String {
    name.to_ascii_lowercase().replace(['-', '.'], "_")
}

impl Python {
    /// The distribution each import name found in `root` is of, and
    /// what each distribution installed.
    fn distributions(root: &Path) -> Installed {
        let mut by_name: BTreeMap<String, Distribution> = BTreeMap::new();
        let mut provides: Vec<(String, Vec<String>)> = Vec::new();
        let mut infos: Vec<PathBuf> = fs::read_dir(root)
            .into_iter()
            .flatten()
            .flatten()
            .map(|entry| entry.path())
            .filter(|path| {
                path.extension()
                    .is_some_and(|ending| ending == "dist-info" || ending == "egg-info")
            })
            .collect();
        infos.sort();
        for info in infos {
            let stem = info
                .file_stem()
                .map(|stem| stem.to_string_lossy().into_owned())
                .unwrap_or_default();
            let metadata = fs::read_to_string(info.join("METADATA"))
                .or_else(|_| fs::read_to_string(info.join("PKG-INFO")))
                .unwrap_or_default();
            // `requests-2.32.3`: the name, then the version.
            let (stem_name, stem_version) = match stem.split_once('-') {
                Some((name, version)) => (name.to_string(), Some(version.to_string())),
                None => (stem.clone(), None),
            };
            let distribution = Distribution {
                name: header(&metadata, "Name").map_or(stem_name.clone(), str::to_string),
                version: header(&metadata, "Version")
                    .map(str::to_string)
                    .or(stem_version),
            };
            let mut names: Vec<String> = fs::read_to_string(info.join("top_level.txt"))
                .map(|text| {
                    text.lines()
                        .map(|line| line.trim().to_string())
                        .filter(|line| !line.is_empty())
                        .collect()
                })
                .unwrap_or_default();
            if names.is_empty() {
                // What it installed, by the first part of each path.
                if let Ok(record) = fs::read_to_string(info.join("RECORD")) {
                    for line in record.lines() {
                        let path = line.split(',').next().unwrap_or("");
                        let first = path.split('/').next().unwrap_or("");
                        let name = if path.contains('/') {
                            first
                        } else {
                            match first.strip_suffix(".py") {
                                Some(module) => module,
                                None => compiled(first).unwrap_or(""),
                            }
                        };
                        if !name.is_empty()
                            && !name.contains('.')
                            && !name.starts_with("__")
                            && !names.iter().any(|had| had == name)
                        {
                            names.push(name.to_string());
                        }
                    }
                }
            }
            if names.is_empty() {
                names.push(normal(&stem_name));
            }
            for name in &names {
                by_name
                    .entry(name.clone())
                    .or_insert_with(|| distribution.clone());
            }
            provides.push((distribution.name.clone(), names));
        }
        Installed { by_name, provides }
    }

    fn distribution(&self, root: &Path, name: &str) -> Option<Distribution> {
        let mut installed = self
            .installed
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let found = installed
            .entry(root.to_path_buf())
            .or_insert_with(|| Self::distributions(root));
        found.by_name.get(name).cloned().or_else(|| {
            // By the same name, written another way.
            found
                .by_name
                .iter()
                .find(|(import, distribution)| {
                    normal(import) == normal(name) || normal(&distribution.name) == normal(name)
                })
                .map(|(_, distribution)| distribution.clone())
        })
    }
}

/// Whether `folder` holds a Python file, itself or further in.
fn holds_python(folder: &Path, depth: usize) -> bool {
    let Ok(entries) = fs::read_dir(folder) else {
        return false;
    };
    let mut folders = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().is_some_and(|ending| ending == "py") {
            return true;
        }
        if path.is_dir() {
            folders.push(path);
        }
    }
    depth > 0 && folders.iter().any(|path| holds_python(path, depth - 1))
}

/// The compiled files straight in `folder`, by name.
fn compiled_in(folder: &Path) -> Vec<PathBuf> {
    let mut found: Vec<PathBuf> = fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| {
            path.is_file()
                && path
                    .file_name()
                    .is_some_and(|name| compiled(&name.to_string_lossy()).is_some())
        })
        .collect();
    found.sort();
    found
}

impl Locator for Python {
    fn language(&self) -> &'static str {
        "python"
    }

    fn family(&self) -> &'static str {
        "python"
    }

    fn roots(&self, folder: &Path, listed: &[String], environment: &Environment) -> Vec<PathBuf> {
        let mut roots: Vec<PathBuf> = Vec::new();
        let mut add = |root: PathBuf| {
            if !roots.contains(&root) {
                roots.push(root);
            }
        };
        // A virtualenv in the folder, by any name.
        let mut inside: Vec<PathBuf> = fs::read_dir(folder)
            .into_iter()
            .flatten()
            .flatten()
            .map(|entry| entry.path())
            .filter(|path| path.is_dir())
            .collect();
        inside.sort();
        for venv in inside {
            for site in site_packages(&venv) {
                add(site);
            }
        }
        // What the folder lists: a virtualenv, or a folder of packages.
        for path in listed {
            let path = folder.join(path);
            let sites = site_packages(&path);
            if sites.is_empty() {
                if path.is_dir() {
                    add(path);
                }
            } else {
                for site in sites {
                    add(site);
                }
            }
        }
        if let Some(venv) = &environment.virtual_env {
            for site in site_packages(venv) {
                add(site);
            }
        }
        roots
    }

    fn listed_as(&self, roots: &[PathBuf], listed: &str) -> Vec<String> {
        // What the distribution installed, in the first root that has
        // it: `yaml` of `PyYAML`.
        let wanted = crate::lock::python_normal(listed);
        for root in roots {
            let mut installed = self
                .installed
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            let found = installed
                .entry(root.clone())
                .or_insert_with(|| Self::distributions(root));
            // Every name it installed, though another distribution
            // installed into it first (a namespace: `zope`).
            let names: Vec<String> = found
                .provides
                .iter()
                .filter(|(distribution, _)| crate::lock::python_normal(distribution) == wanted)
                .flat_map(|(_, names)| names.iter().cloned())
                .collect();
            if !names.is_empty() {
                return names;
            }
        }
        vec![normal(listed)]
    }

    fn locate(&self, roots: &[PathBuf], name: &str) -> Option<Located> {
        if name.is_empty() || name.contains(['/', '\\', '.']) {
            return None;
        }
        for root in roots {
            let folder = root.join(name);
            let held = if folder.is_dir() && holds_python(&folder, 3) {
                Some(Held::Folder(folder))
            } else if root.join(format!("{name}.py")).is_file() {
                Some(Held::File(root.join(format!("{name}.py"))))
            } else {
                let mut natives = if folder.is_dir() {
                    compiled_in(&folder)
                } else {
                    Vec::new()
                };
                natives.extend(compiled_in(root).into_iter().filter(|path| {
                    path.file_name()
                        .is_some_and(|file| compiled(&file.to_string_lossy()) == Some(name))
                }));
                (!natives.is_empty()).then_some(Held::Native(natives))
            };
            let Some(held) = held else {
                continue;
            };
            let distribution = self.distribution(root, name);
            return Some(Located {
                name: name.to_string(),
                version: distribution
                    .as_ref()
                    .and_then(|distribution| distribution.version.clone()),
                distribution: distribution.map(|distribution| distribution.name),
                root: root.clone(),
                held,
            });
        }
        None
    }

    fn package_of(&self, module: &str) -> Option<String> {
        if module.starts_with('.') {
            return None;
        }
        let first = module.split('.').next()?.trim();
        (!first.is_empty()).then(|| first.to_string())
    }

    fn runtime(&self, name: &str) -> bool {
        RUNTIME.binary_search(&name).is_ok()
            || name.starts_with('_') && RUNTIME.contains(&&name[1..])
    }

    fn own(&self, name: &str, paths: &mut dyn Iterator<Item = &str>) -> (bool, bool) {
        let (mut top, mut deep) = (false, false);
        let (folder, file) = (format!("{name}/"), format!("{name}.py"));
        for path in paths {
            let from_top = path.strip_prefix("src/").unwrap_or(path);
            if from_top.starts_with(&folder) || from_top == file {
                top = true;
            }
            if path.rsplit_once('/').is_some_and(|(_, last)| last == file)
                || path.contains(&format!("/{folder}"))
            {
                deep = true;
            }
        }
        (top, deep)
    }

    fn sources(&self, located: &Located, bounds: &PackageBounds) -> Sources {
        let mut sources = Sources::default();
        let module_of = |inside: &str| -> (String, bool) {
            let dotted = inside.trim_end_matches(".py").replace('/', ".");
            match dotted.strip_suffix(".__init__") {
                Some(package) => (package.to_string(), true),
                None => (dotted, false),
            }
        };
        match &located.held {
            Held::File(file) => {
                sources.files.push(Source {
                    path: format!("{}.py", located.name),
                    module: located.name.clone(),
                    package: false,
                    file: file.clone(),
                });
            }
            Held::Native(files) => {
                for file in files {
                    let inside = file
                        .strip_prefix(&located.root)
                        .unwrap_or(file)
                        .to_string_lossy()
                        .replace('\\', "/");
                    let (folder, last) = inside.rsplit_once('/').unwrap_or(("", &inside));
                    let Some(module) = compiled(last) else {
                        continue;
                    };
                    sources.natives.push(if folder.is_empty() {
                        module.to_string()
                    } else {
                        format!("{}.{module}", folder.replace('/', "."))
                    });
                }
            }
            Held::Folder(top) => {
                // The nearest first, so that what is cut off is the
                // furthest in.
                let mut level: Vec<PathBuf> = vec![top.clone()];
                let (mut bytes, mut left_out) = (0u64, 0usize);
                while !level.is_empty() {
                    let mut next: Vec<PathBuf> = Vec::new();
                    for folder in &level {
                        let mut entries: Vec<PathBuf> = fs::read_dir(folder)
                            .into_iter()
                            .flatten()
                            .flatten()
                            .map(|entry| entry.path())
                            .collect();
                        entries.sort();
                        for path in entries {
                            let Some(last) = path.file_name().map(|name| name.to_string_lossy())
                            else {
                                continue;
                            };
                            let inside = path
                                .strip_prefix(&located.root)
                                .unwrap_or(&path)
                                .to_string_lossy()
                                .replace('\\', "/");
                            if path.is_dir() {
                                if !LEFT_OUT.contains(&last.as_ref()) && !last.starts_with('.') {
                                    next.push(path);
                                }
                            } else if last.ends_with(".py") {
                                let size = fs::metadata(&path).map_or(0, |data| data.len());
                                if sources.files.len() >= bounds.files
                                    || bytes + size > bounds.bytes
                                {
                                    left_out += 1;
                                    continue;
                                }
                                bytes += size;
                                let (module, package) = module_of(&inside);
                                sources.files.push(Source {
                                    path: inside,
                                    module,
                                    package,
                                    file: path,
                                });
                            } else if let Some(module) = compiled(&last) {
                                let folder =
                                    inside.rsplit_once('/').map_or("", |(folder, _)| folder);
                                sources
                                    .natives
                                    .push(format!("{}.{module}", folder.replace('/', ".")));
                            }
                        }
                    }
                    level = next;
                }
                if left_out > 0 {
                    sources.cut = Some(format!(
                        "{left_out} of its files were not read: a package is read up to {} files \
                         and {} bytes",
                        bounds.files, bounds.bytes
                    ));
                }
            }
        }
        sources.natives.sort();
        sources.natives.dedup();
        sources
    }

    fn absolute(&self, from: &str, package: bool, module: &str) -> Option<String> {
        let dots = module.bytes().take_while(|byte| *byte == b'.').count();
        if dots == 0 {
            return Some(module.to_string());
        }
        let mut parts: Vec<&str> = from.split('.').collect();
        if !package {
            parts.pop();
        }
        for _ in 1..dots {
            parts.pop()?;
        }
        if parts.is_empty() {
            return None;
        }
        let rest = &module[dots..];
        let mut whole = parts.join(".");
        if !rest.is_empty() {
            whole.push('.');
            whole.push_str(rest);
        }
        Some(whole)
    }

    fn outline(&self, text: &str) -> Outline {
        outline(text)
    }

    fn typed(&self, body: &str) -> Vec<Typed> {
        let mut found = Vec::new();
        for line in logical(body) {
            let written = body[line.bytes.clone()].trim();
            // `with Session() as session:`, each of several.
            if let Some(rest) = written
                .strip_prefix("async with ")
                .or_else(|| written.strip_prefix("with "))
            {
                for piece in rest.trim_end_matches(':').split(", ") {
                    if let Some((made, name)) = piece.rsplit_once(" as ")
                        && let Some(class) = made_by(made.trim())
                        && is_name(name.trim())
                    {
                        found.push(Typed {
                            name: name.trim().to_string(),
                            on_self: false,
                            made: class.to_string(),
                        });
                    }
                }
                continue;
            }
            let Some((target, value)) = assignment(written) else {
                continue;
            };
            let Some(made) = made_by(value) else {
                continue;
            };
            let (name, on_self) = match target.strip_prefix("self.") {
                Some(attribute) => (attribute, true),
                None => (target, false),
            };
            if is_name(name) {
                found.push(Typed {
                    name: name.to_string(),
                    on_self,
                    made: made.to_string(),
                });
            }
        }
        found
    }
}

fn is_name(text: &str) -> bool {
    !text.is_empty()
        && text
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
        && !text.as_bytes()[0].is_ascii_digit()
}

fn is_dotted(text: &str) -> bool {
    !text.is_empty() && text.split('.').all(is_name)
}

/// What `value` is a call of, if it is all one call of a dotted name:
/// `sessions.Session` of `sessions.Session(timeout=3)`.
fn made_by(value: &str) -> Option<&str> {
    let value = value.trim();
    let open = value.find('(')?;
    let callee = value[..open].trim_end();
    if !is_dotted(callee) || !value.ends_with(')') {
        return None;
    }
    // The bracket that opens after the name closes at the end.
    let mut depth = 0usize;
    for (at, byte) in value.bytes().enumerate().skip(open) {
        match byte {
            b'(' | b'[' | b'{' => depth += 1,
            b')' | b']' | b'}' => {
                depth = depth.checked_sub(1)?;
                if depth == 0 && at + 1 != value.len() {
                    return None;
                }
            }
            _ => {}
        }
    }
    Some(callee)
}

/// `target = value` of a statement that puts one value in one name:
/// the two sides. A type said of the name is left out (`x: T = v`).
fn assignment(statement: &str) -> Option<(&str, &str)> {
    let bytes = statement.as_bytes();
    let mut at = 0;
    while at < bytes.len() {
        match bytes[at] {
            b'(' | b'[' | b'{' | b'"' | b'\'' | b'#' => return None,
            b'=' => {
                if bytes.get(at + 1) == Some(&b'=') {
                    return None;
                }
                if at > 0 && b"!<>+-*/%&|^:@".contains(&bytes[at - 1]) {
                    return None;
                }
                let target = statement[..at].trim();
                let target = target
                    .split_once(':')
                    .map_or(target, |(name, _)| name)
                    .trim();
                let value = statement[at + 1..].trim();
                return (!target.is_empty() && !value.is_empty()).then_some((target, value));
            }
            b':' => {
                // A type said of the name: up to the `=` that follows
                // it outside any bracket.
                let mut depth = 0usize;
                let mut end = at + 1;
                while end < bytes.len() {
                    match bytes[end] {
                        b'(' | b'[' | b'{' => depth += 1,
                        b')' | b']' | b'}' => depth = depth.saturating_sub(1),
                        b'=' if depth == 0 => break,
                        _ => {}
                    }
                    end += 1;
                }
                if end >= bytes.len() || bytes.get(end + 1) == Some(&b'=') {
                    return None;
                }
                let target = statement[..at].trim();
                let value = statement[end + 1..].trim();
                return (!target.is_empty() && !value.is_empty()).then_some((target, value));
            }
            _ => at += 1,
        }
    }
    None
}

/// One statement of a text, as it starts: its bytes, all its lines
/// together, and how far its first line is indented.
struct Logical {
    bytes: Range<usize>,
    indent: usize,
}

/// The statements of `text`, each from where its first line starts to
/// the end of its last: a line goes on while a bracket is open or a
/// string of three quotes is. Blank lines, comments, and lines wholly
/// inside a string are in none.
fn logical(text: &str) -> Vec<Logical> {
    let bytes = text.as_bytes();
    let mut found: Vec<Logical> = Vec::new();
    let mut at = 0;
    while at < bytes.len() {
        // The line's indent.
        let line_start = at;
        let mut indent = 0;
        while at < bytes.len() && (bytes[at] == b' ' || bytes[at] == b'\t') {
            indent += if bytes[at] == b'\t' { 4 } else { 1 };
            at += 1;
        }
        if at >= bytes.len() {
            break;
        }
        if bytes[at] == b'\n' || bytes[at] == b'\r' || bytes[at] == b'#' {
            while at < bytes.len() && bytes[at] != b'\n' {
                at += 1;
            }
            at += 1;
            continue;
        }
        let start = at;
        let mut depth = 0usize;
        let mut end = at;
        // To the end of the statement.
        while at < bytes.len() {
            match bytes[at] {
                b'#' => {
                    while at < bytes.len() && bytes[at] != b'\n' {
                        at += 1;
                    }
                    continue;
                }
                quote @ (b'"' | b'\'') => {
                    let triple =
                        bytes.get(at + 1) == Some(&quote) && bytes.get(at + 2) == Some(&quote);
                    at += if triple { 3 } else { 1 };
                    while at < bytes.len() {
                        if bytes[at] == b'\\' {
                            at += 2;
                            continue;
                        }
                        if triple {
                            if bytes[at] == quote
                                && bytes.get(at + 1) == Some(&quote)
                                && bytes.get(at + 2) == Some(&quote)
                            {
                                at += 3;
                                break;
                            }
                        } else if bytes[at] == quote || bytes[at] == b'\n' {
                            at += usize::from(bytes[at] == quote);
                            break;
                        }
                        at += 1;
                    }
                    end = at.min(bytes.len());
                    continue;
                }
                b'(' | b'[' | b'{' => depth += 1,
                b')' | b']' | b'}' => depth = depth.saturating_sub(1),
                b'\\' if bytes.get(at + 1) == Some(&b'\n') => {
                    at += 2;
                    continue;
                }
                b'\n' if depth == 0 => break,
                _ => {}
            }
            if !bytes[at].is_ascii_whitespace() {
                end = at + 1;
            }
            at += 1;
        }
        let _ = line_start;
        let end = end.max(start).min(bytes.len());
        if text.is_char_boundary(start) && text.is_char_boundary(end) {
            found.push(Logical {
                bytes: start..end,
                indent,
            });
        }
        at += 1;
    }
    found
}

/// The pieces of `inside`, what is between a call's brackets, that
/// commas outside any bracket part.
fn parted(inside: &str) -> Vec<&str> {
    let mut pieces = Vec::new();
    let (mut depth, mut start) = (0usize, 0usize);
    for (at, byte) in inside.bytes().enumerate() {
        match byte {
            b'(' | b'[' | b'{' => depth += 1,
            b')' | b']' | b'}' => depth = depth.saturating_sub(1),
            b',' if depth == 0 => {
                pieces.push(inside[start..at].trim());
                start = at + 1;
            }
            _ => {}
        }
    }
    pieces.push(inside[start..].trim());
    pieces.retain(|piece| !piece.is_empty());
    pieces
}

fn outline(text: &str) -> Outline {
    let mut found = Outline::default();
    let statements = logical(text);
    for (index, statement) in statements.iter().enumerate() {
        let written = &text[statement.bytes.clone()];
        if let Some(rest) = written.strip_prefix("class ")
            && rest.trim_end().ends_with(':')
        {
            let rest = rest.trim_end().trim_end_matches(':').trim();
            let (name, bases) = match rest.split_once('(') {
                Some((name, bases)) => (name.trim(), bases.trim_end_matches(')')),
                None => (rest, ""),
            };
            // A type handed to it is no part of its name.
            let name = name.split('[').next().unwrap_or(name).trim();
            if !is_name(name) {
                continue;
            }
            let bases: Vec<String> = parted(bases)
                .into_iter()
                .filter(|base| !base.contains('='))
                .map(|base| base.split('[').next().unwrap_or(base).trim())
                .filter(|base| is_dotted(base))
                .map(str::to_string)
                .collect();
            // All that is indented under it.
            let end = statements[index + 1..]
                .iter()
                .find(|after| after.indent <= statement.indent)
                .map_or(text.len(), |after| after.bytes.start);
            // What its body puts another name for: the statements
            // straight in it, indented as its first is.
            let inside = statements[index + 1..]
                .iter()
                .take_while(|after| after.indent > statement.indent);
            let body = statements
                .get(index + 1)
                .map_or(usize::MAX, |first| first.indent);
            let aliases: Vec<(String, String)> = inside
                .filter(|after| after.indent == body)
                .filter_map(|after| assignment(&text[after.bytes.clone()]))
                .filter(|(name, value)| is_name(name) && is_dotted(value))
                .map(|(name, value)| (name.to_string(), value.to_string()))
                .collect();
            found.classes.push(ClassOutline {
                name: name.to_string(),
                bytes: statement.bytes.start..end,
                bases,
                aliases,
            });
            continue;
        }
        if let Some(rest) = written.strip_prefix("from ")
            && let Some((module, names)) = rest.split_once(" import ")
            && names.trim().trim_matches(['(', ')']).trim() == "*"
        {
            found.stars.push(module.trim().to_string());
            continue;
        }
        if statement.indent != 0 {
            continue;
        }
        let Some((name, value)) = assignment(written) else {
            continue;
        };
        if !is_name(name) {
            continue;
        }
        found.values.push(ValueOutline {
            name: name.to_string(),
            bytes: statement.bytes.clone(),
            alias: is_dotted(value).then(|| value.to_string()),
            made: made_by(value).map(str::to_string),
        });
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_is_outlined_by_its_statements() {
        let text = "\"\"\"\nclass NotOne:\n    x = 1\n\"\"\"\nfrom .loader import *\n\n\
                    class Session(\n    Base,\n    mixins.Redirect[T],\n    metaclass=Meta,\n):\n    \
                    def get(self):\n        pass\n\nget = api.get\npool: Pool = Pool(\n    size=3,\n)\n\
                    if x == 1:\n    y = 2\n";
        let outline = outline(text);
        let classes: Vec<(&str, Vec<String>)> = outline
            .classes
            .iter()
            .map(|class| (class.name.as_str(), class.bases.clone()))
            .collect();
        assert_eq!(
            classes,
            vec![(
                "Session",
                vec!["Base".to_string(), "mixins.Redirect".to_string()]
            )]
        );
        assert!(text[outline.classes[0].bytes.clone()].ends_with("pass\n\n"));
        let pooled = super::outline(
            "class Pool(Base):\n    scheme = \"http\"\n    ConnectionCls = conn.HTTPConnection\n\n    \
             def get(self):\n        other = thing\n",
        );
        assert_eq!(
            pooled.classes[0].aliases,
            vec![(
                "ConnectionCls".to_string(),
                "conn.HTTPConnection".to_string()
            )]
        );
        assert_eq!(outline.stars, vec![".loader"]);
        let values: Vec<(&str, Option<&str>, Option<&str>)> = outline
            .values
            .iter()
            .map(|value| {
                (
                    value.name.as_str(),
                    value.alias.as_deref(),
                    value.made.as_deref(),
                )
            })
            .collect();
        assert_eq!(
            values,
            vec![("get", Some("api.get"), None), ("pool", None, Some("Pool"))]
        );
    }

    #[test]
    fn what_a_name_is_made_by_is_read_from_a_function() {
        let python = Python::default();
        let typed = python.typed(
            "def f(self):\n    conn = client.HTTPConnection(host)\n    self.pool = Pool()\n    \
             with sessions.Session() as session:\n        x = y\n    z = a() + b()\n",
        );
        let said: Vec<(String, bool, String)> = typed
            .into_iter()
            .map(|typed| (typed.name, typed.on_self, typed.made))
            .collect();
        assert_eq!(
            said,
            vec![
                (
                    "conn".to_string(),
                    false,
                    "client.HTTPConnection".to_string()
                ),
                ("pool".to_string(), true, "Pool".to_string()),
                ("session".to_string(), false, "sessions.Session".to_string()),
            ]
        );
    }

    #[test]
    fn an_import_from_beside_is_written_out() {
        let python = Python::default();
        assert_eq!(
            python
                .absolute("requests.api", false, ".sessions")
                .as_deref(),
            Some("requests.sessions")
        );
        assert_eq!(
            python.absolute("requests", true, ".").as_deref(),
            Some("requests")
        );
        assert_eq!(
            python.absolute("a.b.c", false, "..d").as_deref(),
            Some("a.d")
        );
        assert_eq!(python.absolute("a", false, "..d"), None);
        assert_eq!(
            python.absolute("a.b", true, "os.path").as_deref(),
            Some("os.path")
        );
    }

    #[test]
    fn the_runtime_is_in_order() {
        assert!(RUNTIME.windows(2).all(|pair| pair[0] < pair[1]));
        let python = Python::default();
        assert!(python.runtime("os") && python.runtime("_socket") && !python.runtime("requests"));
    }
}
