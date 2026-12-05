//! What kind of project a folder is.
//!
//! A project says what it is in a file at its top: `pyproject.toml`,
//! `package.json`, `Cargo.toml`, `go.mod`, `Package.swift`, a Makefile,
//! a compose file. Each kind has a detector here that reads its file
//! and answers with what the rest of drift goes by: the project's name,
//! what manages its packages, the interpreter or toolchain it asks for,
//! the frameworks and tools it uses, and what it can run.
//!
//! A kind with no code here can be declared by a language pack: a
//! [`Detector`] names the files that mark such a project and what it
//! can run. Code stays for the kinds whose files need reading (the
//! hard cases); a pack's detector of a kind the code already found in
//! a folder adds nothing there.
//!
//! Nothing is run to find any of this out, and nothing is guessed that
//! a file does not say. A file that cannot be read as what it is still
//! names the kind.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use serde::Serialize;
use serde_json::Value as Json;
use toml::Table;

/// Something a project can run.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Task {
    /// What it is called: `test`, or a script's own name.
    pub name: String,
    /// The command line, to be run in the project's folder.
    pub command: String,
}

/// One project in a folder. A folder that is several things at once (a
/// Python package with a Makefile) is a project of each kind.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Project {
    /// Where it is from the workspace's root; empty for the root.
    pub path: String,
    /// `python`, `node`, `rust`, `go`, `swift`, `make`, or `docker`.
    pub kind: String,
    /// What it calls itself.
    pub name: Option<String>,
    /// What manages its packages: `uv`, `npm`, `cargo`.
    pub manager: Option<String>,
    /// The interpreter or toolchain it asks for, as it says it.
    pub runtime: Option<String>,
    /// Its own environment, if it has one in its folder: `.venv`.
    pub environment: Option<String>,
    /// Whether it says other projects in the folder are its members.
    pub workspace: bool,
    /// The frameworks it depends on, by name.
    pub frameworks: Vec<String>,
    /// The tools it is set up to use: a formatter, a linter, a test
    /// runner.
    pub tools: Vec<String>,
    /// What it can run.
    pub tasks: Vec<Task>,
}

/// What a folder is.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Profile {
    /// The root's own projects first, then those in folders under it,
    /// by path.
    pub projects: Vec<Project>,
    /// Whether the folder's files were still being gathered, so that
    /// projects further down may be missing.
    pub indexing: bool,
}

/// The files that make a folder under the root a project of its own.
const MARKERS: &[&str] = &[
    "pyproject.toml",
    "setup.py",
    "package.json",
    "Cargo.toml",
    "go.mod",
    "Package.swift",
];

/// A kind of project declared as data, by a language pack.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Detector {
    /// The kind it is: `cmake`.
    pub kind: String,
    /// File names, any one of which in a folder makes it a project of
    /// this kind.
    pub markers: Vec<String>,
    /// What manages its packages, if the kind says.
    pub manager: Option<String>,
    /// Files whose first line that says anything is the interpreter or
    /// toolchain it asks for, the first there first.
    pub runtime: Vec<String>,
    /// Folders that are its own environment, the first there first.
    pub environment: Vec<String>,
    /// What it can run.
    pub tasks: Vec<DetectorTask>,
}

/// A task a [`Detector`] offers.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DetectorTask {
    /// What it is called.
    pub name: String,
    /// The command line, run in the project's folder.
    pub command: String,
    /// Files, one of which must be in the folder for it to be offered;
    /// empty for always.
    pub when: Vec<String>,
}

/// Folders that hold what a project depends on or builds, whose own
/// project files are not projects of this workspace, whether or not an
/// ignore file says so.
const NOT_OURS: &[&str] = &[
    "node_modules",
    "vendor",
    "target",
    ".venv",
    "venv",
    ".build",
    "Pods",
    "dist",
    "build",
    "site-packages",
    "__pycache__",
    ".tox",
];

/// The most folders under the root that are looked at as projects.
const MOST_PROJECTS: usize = 300;
/// No project file is read past this many bytes.
const MOST_BYTES: u64 = 1024 * 1024;
/// The most targets of a Makefile that become tasks.
const MOST_TARGETS: usize = 60;

/// The text of `name` in `folder`, if it is there and of a size a
/// project file is.
fn read(folder: &Path, name: &str) -> Option<String> {
    let path = folder.join(name);
    if fs::metadata(&path).ok()?.len() > MOST_BYTES {
        return None;
    }
    fs::read_to_string(path).ok()
}

fn exists(folder: &Path, name: &str) -> bool {
    folder.join(name).exists()
}

/// The first line of `name` in `folder` that says anything.
fn first_line(folder: &Path, name: &str) -> Option<String> {
    read(folder, name)?
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty() && !line.starts_with('#'))
        .map(str::to_string)
}

fn task(name: &str, command: impl Into<String>) -> Task {
    Task {
        name: name.to_string(),
        command: command.into(),
    }
}

/// A project of `kind` at `path` with nothing else known about it.
fn bare(path: &str, kind: &str) -> Project {
    Project {
        path: path.to_string(),
        kind: kind.to_string(),
        name: None,
        manager: None,
        runtime: None,
        environment: None,
        workspace: false,
        frameworks: Vec::new(),
        tools: Vec::new(),
        tasks: Vec::new(),
    }
}

/// The names in `wanted` that are among `have`, in order of name.
fn known(have: &BTreeSet<String>, wanted: &[(&str, &str)]) -> Vec<String> {
    let found: BTreeSet<&str> = wanted
        .iter()
        .filter(|(package, _)| have.contains(*package))
        .map(|(_, name)| *name)
        .collect();
    found.into_iter().map(str::to_string).collect()
}

fn text_at<'a>(table: &'a Table, path: &[&str]) -> Option<&'a str> {
    value_at(table, path)?.as_str()
}

fn value_at<'a>(table: &'a Table, path: &[&str]) -> Option<&'a toml::Value> {
    let (last, before) = path.split_last()?;
    let mut at = table;
    for key in before {
        at = at.get(*key)?.as_table()?;
    }
    at.get(*last)
}

// MARK: Python

/// The package a requirement names: `uvicorn[standard]>=0.30` is
/// `uvicorn`. Small letters, and `_` as `-`, as an index has it.
fn requirement_name(requirement: &str) -> Option<String> {
    let name: String = requirement
        .trim()
        .chars()
        .take_while(|character| {
            character.is_ascii_alphanumeric() || matches!(character, '-' | '_' | '.')
        })
        .collect();
    (!name.is_empty()).then(|| name.to_lowercase().replace('_', "-"))
}

/// Every package a Python project says it depends on, for any purpose.
fn python_dependencies(folder: &Path, manifest: Option<&Table>) -> BTreeSet<String> {
    let mut names = BTreeSet::new();
    let mut take = |value: &toml::Value| match value {
        toml::Value::Array(items) => {
            for item in items {
                if let Some(name) = item.as_str().and_then(requirement_name) {
                    names.insert(name);
                }
            }
        }
        toml::Value::Table(table) => {
            for key in table.keys() {
                if let Some(name) = requirement_name(key) {
                    names.insert(name);
                }
            }
        }
        _ => {}
    };
    if let Some(manifest) = manifest {
        for path in [
            &["project", "dependencies"][..],
            &["tool", "uv", "dev-dependencies"],
            &["tool", "poetry", "dependencies"],
            &["tool", "poetry", "dev-dependencies"],
        ] {
            if let Some(value) = value_at(manifest, path) {
                take(value);
            }
        }
        // Tables of lists: one list for each extra or group.
        for path in [
            &["project", "optional-dependencies"][..],
            &["dependency-groups"],
        ] {
            if let Some(groups) = value_at(manifest, path).and_then(toml::Value::as_table) {
                groups.values().for_each(&mut take);
            }
        }
        if let Some(groups) =
            value_at(manifest, &["tool", "poetry", "group"]).and_then(toml::Value::as_table)
        {
            for group in groups.values() {
                if let Some(value) = group.get("dependencies") {
                    take(value);
                }
            }
        }
    }
    if let Some(listed) = read(folder, "requirements.txt") {
        for line in listed.lines() {
            let line = line.trim();
            if !line.starts_with(['#', '-']) {
                names.extend(requirement_name(line));
            }
        }
    }
    // The interpreter is not a package.
    names.remove("python");
    names
}

fn python(folder: &Path, path: &str) -> Option<Project> {
    let manifest_text = read(folder, "pyproject.toml");
    let has_requirements = exists(folder, "requirements.txt");
    if manifest_text.is_none()
        && !has_requirements
        && !exists(folder, "setup.py")
        && !exists(folder, "Pipfile")
    {
        return None;
    }
    let manifest = manifest_text.and_then(|text| text.parse::<Table>().ok());
    let manifest = manifest.as_ref();
    let has = |keys: &[&str]| manifest.is_some_and(|table| value_at(table, keys).is_some());
    let mut project = bare(path, "python");
    project.name = manifest
        .and_then(|table| {
            text_at(table, &["project", "name"])
                .or_else(|| text_at(table, &["tool", "poetry", "name"]))
        })
        .map(str::to_string);

    let manager = if exists(folder, "uv.lock") || has(&["tool", "uv"]) {
        "uv"
    } else if exists(folder, "poetry.lock") || has(&["tool", "poetry"]) {
        "poetry"
    } else if exists(folder, "pdm.lock") || has(&["tool", "pdm"]) {
        "pdm"
    } else if exists(folder, "Pipfile") {
        "pipenv"
    } else {
        "pip"
    };
    project.manager = Some(manager.to_string());
    // How this manager runs a tool inside the project's environment.
    let run = match manager {
        "pip" => String::new(),
        other => format!("{other} run "),
    };

    project.runtime = first_line(folder, ".python-version").or_else(|| {
        manifest.and_then(|table| {
            text_at(table, &["project", "requires-python"])
                .or_else(|| text_at(table, &["tool", "poetry", "dependencies", "python"]))
                .map(str::to_string)
        })
    });
    project.environment = [".venv", "venv"]
        .into_iter()
        .find(|name| folder.join(name).join("pyvenv.cfg").exists())
        .map(str::to_string);

    let mut uses = python_dependencies(folder, manifest);
    // A tool with a section of its own in pyproject.toml is in use,
    // listed as a dependency or not.
    if let Some(tools) = manifest
        .and_then(|table| table.get("tool"))
        .and_then(toml::Value::as_table)
    {
        uses.extend(tools.keys().cloned());
    }
    project.frameworks = known(
        &uses,
        &[
            ("django", "django"),
            ("fastapi", "fastapi"),
            ("flask", "flask"),
        ],
    );
    project.tools = known(
        &uses,
        &[
            ("black", "black"),
            ("flake8", "flake8"),
            ("mypy", "mypy"),
            ("pylint", "pylint"),
            ("pyright", "pyright"),
            ("pytest", "pytest"),
            ("ruff", "ruff"),
        ],
    );
    let uses_tool = |name: &str| project.tools.iter().any(|tool| tool == name);

    let mut tasks = Vec::new();
    match manager {
        "uv" => tasks.push(task("install", "uv sync")),
        "pip" if has_requirements => {
            tasks.push(task("install", "pip install -r requirements.txt"));
        }
        "pip" => tasks.push(task("install", "pip install -e .")),
        other => tasks.push(task("install", format!("{other} install"))),
    }
    if uses_tool("pytest") {
        tasks.push(task("test", format!("{run}pytest")));
    }
    if uses_tool("ruff") {
        tasks.push(task("lint", format!("{run}ruff check")));
        tasks.push(task("format", format!("{run}ruff format")));
    } else {
        if uses_tool("flake8") {
            tasks.push(task("lint", format!("{run}flake8")));
        }
        if uses_tool("black") {
            tasks.push(task("format", format!("{run}black .")));
        }
    }
    if uses_tool("mypy") {
        tasks.push(task("typecheck", format!("{run}mypy .")));
    }
    // The commands the project itself installs.
    if run.is_empty() {
        // With pip they are on the path only once installed; not offered.
    } else if let Some(table) = manifest {
        for keys in [&["project", "scripts"][..], &["tool", "poetry", "scripts"]] {
            if let Some(scripts) = value_at(table, keys).and_then(toml::Value::as_table) {
                for name in scripts.keys() {
                    tasks.push(task(name, format!("{run}{name}")));
                }
            }
        }
    }
    if exists(folder, "manage.py") {
        tasks.push(task(
            "runserver",
            format!("{run}python manage.py runserver"),
        ));
    }
    project.tasks = tasks;
    Some(project)
}

// MARK: Node

fn node(folder: &Path, path: &str) -> Option<Project> {
    let text = read(folder, "package.json")?;
    let manifest: Json = serde_json::from_str(&text).unwrap_or(Json::Null);
    let mut project = bare(path, "node");
    project.name = manifest["name"].as_str().map(str::to_string);

    let by_lock = [
        ("pnpm-lock.yaml", "pnpm"),
        ("yarn.lock", "yarn"),
        ("bun.lock", "bun"),
        ("bun.lockb", "bun"),
        ("package-lock.json", "npm"),
    ]
    .into_iter()
    .find(|(lock, _)| exists(folder, lock))
    .map(|(_, manager)| manager.to_string());
    // `pnpm@9.1.0` is pnpm.
    let declared = manifest["packageManager"]
        .as_str()
        .and_then(|declared| declared.split('@').next())
        .filter(|name| !name.is_empty())
        .map(str::to_string);
    let manager = by_lock.or(declared).unwrap_or_else(|| "npm".to_string());

    project.runtime = [".nvmrc", ".node-version"]
        .into_iter()
        .find_map(|name| first_line(folder, name))
        .map(|version| version.trim_start_matches('v').to_string())
        .or_else(|| manifest["engines"]["node"].as_str().map(str::to_string));
    project.environment = folder
        .join("node_modules")
        .is_dir()
        .then(|| "node_modules".to_string());
    project.workspace = !manifest["workspaces"].is_null() || exists(folder, "pnpm-workspace.yaml");

    let mut uses = BTreeSet::new();
    for section in ["dependencies", "devDependencies", "peerDependencies"] {
        if let Some(packages) = manifest[section].as_object() {
            uses.extend(packages.keys().cloned());
        }
    }
    project.frameworks = known(
        &uses,
        &[
            ("@angular/core", "angular"),
            ("@nestjs/core", "nest"),
            ("@remix-run/react", "remix"),
            ("astro", "astro"),
            ("electron", "electron"),
            ("express", "express"),
            ("fastify", "fastify"),
            ("next", "next"),
            ("nuxt", "nuxt"),
            ("react", "react"),
            ("svelte", "svelte"),
            ("vue", "vue"),
        ],
    );
    project.tools = known(
        &uses,
        &[
            ("@biomejs/biome", "biome"),
            ("@playwright/test", "playwright"),
            ("eslint", "eslint"),
            ("jest", "jest"),
            ("mocha", "mocha"),
            ("prettier", "prettier"),
            ("typescript", "typescript"),
            ("vitest", "vitest"),
        ],
    );

    project
        .tasks
        .push(task("install", format!("{manager} install")));
    if let Some(scripts) = manifest["scripts"].as_object() {
        for name in scripts.keys() {
            project
                .tasks
                .push(task(name, format!("{manager} run {name}")));
        }
    }
    project.manager = Some(manager);
    Some(project)
}

// MARK: Rust

/// `member` says the project is in a folder under a Cargo workspace.
fn rust(folder: &Path, path: &str, member: bool) -> Option<Project> {
    let text = read(folder, "Cargo.toml")?;
    let manifest = text.parse::<Table>().ok();
    let manifest = manifest.as_ref();
    let mut project = bare(path, "rust");
    project.manager = Some("cargo".to_string());
    project.name = manifest
        .and_then(|table| text_at(table, &["package", "name"]))
        .map(str::to_string);
    project.workspace = manifest.is_some_and(|table| table.contains_key("workspace"));
    project.runtime = read(folder, "rust-toolchain.toml")
        .and_then(|text| text.parse::<Table>().ok())
        .and_then(|table| text_at(&table, &["toolchain", "channel"]).map(str::to_string))
        .or_else(|| first_line(folder, "rust-toolchain"))
        .or_else(|| {
            manifest.and_then(|table| {
                text_at(table, &["package", "rust-version"])
                    .or_else(|| text_at(table, &["workspace", "package", "rust-version"]))
                    .map(str::to_string)
            })
        });
    if exists(folder, "rustfmt.toml") || exists(folder, ".rustfmt.toml") {
        project.tools.push("rustfmt".to_string());
    }
    if exists(folder, "clippy.toml") || exists(folder, ".clippy.toml") {
        project.tools.insert(0, "clippy".to_string());
    }
    let runs = project.name.is_some()
        && (exists(folder, "src/main.rs")
            || manifest.is_some_and(|table| table.contains_key("bin")));
    match (&project.name, member) {
        // One of a workspace's packages: what is its own.
        (Some(name), true) => {
            project
                .tasks
                .push(task("test", format!("cargo test -p {name}")));
            if runs {
                project
                    .tasks
                    .push(task("run", format!("cargo run -p {name}")));
            }
        }
        _ => {
            project.tasks = vec![
                task("build", "cargo build"),
                task("test", "cargo test"),
                task("clippy", "cargo clippy"),
                task("format", "cargo fmt"),
            ];
            if runs {
                project.tasks.push(task("run", "cargo run"));
            }
        }
    }
    Some(project)
}

// MARK: Go

fn go(folder: &Path, path: &str) -> Option<Project> {
    let text = read(folder, "go.mod")?;
    let mut project = bare(path, "go");
    project.manager = Some("go".to_string());
    let mut uses = BTreeSet::new();
    for line in text.lines() {
        let mut words = line.split_whitespace();
        match words.next() {
            Some("module") => project.name = words.next().map(str::to_string),
            Some("go") => project.runtime = words.next().map(str::to_string),
            // `require x v1` and the lines of a `require (` block alike.
            Some("require") => uses.extend(words.next().map(str::to_string)),
            Some(module) if module.contains('/') => {
                uses.insert(module.to_string());
            }
            _ => {}
        }
    }
    project.frameworks = known(
        &uses,
        &[
            ("github.com/gin-gonic/gin", "gin"),
            ("github.com/go-chi/chi", "chi"),
            ("github.com/go-chi/chi/v5", "chi"),
            ("github.com/gofiber/fiber/v2", "fiber"),
            ("github.com/labstack/echo/v4", "echo"),
        ],
    );
    project.workspace = exists(folder, "go.work");
    project.tasks = vec![
        task("build", "go build ./..."),
        task("test", "go test ./..."),
        task("vet", "go vet ./..."),
    ];
    if read(folder, "main.go").is_some_and(|text| {
        text.lines()
            .any(|line| line.trim_start().starts_with("package main"))
    }) {
        project.tasks.push(task("run", "go run ."));
    }
    Some(project)
}

// MARK: Swift

/// The string that follows the first `name:` at or after `from`.
fn name_after(text: &str, from: usize) -> Option<&str> {
    let rest = &text[from..];
    let rest = &rest[rest.find("name:")? + "name:".len()..];
    let rest = rest.trim_start().strip_prefix('"')?;
    Some(&rest[..rest.find('"')?])
}

fn swift(folder: &Path, path: &str) -> Option<Project> {
    let text = read(folder, "Package.swift")?;
    let mut project = bare(path, "swift");
    project.manager = Some("swiftpm".to_string());
    project.name = text
        .find("Package(")
        .and_then(|at| name_after(&text, at))
        .map(str::to_string);
    // `// swift-tools-version: 6.0`, with or without the space.
    project.runtime = text.lines().next().and_then(|line| {
        let version = line.split("swift-tools-version").nth(1)?;
        let version = version.trim_start_matches(':').trim();
        let version = version.split([';', ' ']).next()?;
        (!version.is_empty()).then(|| version.to_string())
    });
    project.tasks.push(task("build", "swift build"));
    if text.contains(".testTarget(") {
        project.tasks.push(task("test", "swift test"));
    }
    let mut from = 0;
    let mut first = true;
    while let Some(at) = text[from..].find(".executableTarget(") {
        from += at + ".executableTarget(".len();
        if let Some(name) = name_after(&text, from) {
            let called = if first {
                "run".to_string()
            } else {
                format!("run {name}")
            };
            project
                .tasks
                .push(task(&called, format!("swift run {name}")));
            first = false;
        }
    }
    Some(project)
}

// MARK: Make and Docker

/// The targets of a Makefile that are things to run: names at the start
/// of a line before a colon. Not variables, not pattern rules, not the
/// special targets that start with a dot, and not files (a name with a
/// dot in it).
fn make_targets(text: &str) -> Vec<String> {
    let mut targets: Vec<String> = Vec::new();
    for line in text.lines() {
        if line.starts_with(['\t', ' ', '#', '.']) {
            continue;
        }
        let Some(colon) = line.find(':') else {
            continue;
        };
        // `NAME := value` and `NAME ::= value` are variables.
        let after = &line[colon + 1..];
        if after.starts_with('=') || after.starts_with(":=") {
            continue;
        }
        let before = &line[..colon];
        if before.is_empty()
            || !before.chars().all(|character| {
                character.is_ascii_alphanumeric() || matches!(character, '_' | '-' | ' ' | '/')
            })
        {
            continue;
        }
        for name in before.split_whitespace() {
            if !targets.iter().any(|known| known == name) && targets.len() < MOST_TARGETS {
                targets.push(name.to_string());
            }
        }
    }
    targets
}

fn make(folder: &Path, path: &str) -> Option<Project> {
    let text = ["Makefile", "makefile", "GNUmakefile"]
        .into_iter()
        .find_map(|name| read(folder, name))?;
    let mut project = bare(path, "make");
    project.tasks = make_targets(&text)
        .iter()
        .map(|target| task(target, format!("make {target}")))
        .collect();
    Some(project)
}

fn docker(folder: &Path, path: &str) -> Option<Project> {
    let composes = [
        "compose.yaml",
        "compose.yml",
        "docker-compose.yaml",
        "docker-compose.yml",
    ]
    .into_iter()
    .any(|name| exists(folder, name));
    let builds = exists(folder, "Dockerfile");
    if !composes && !builds {
        return None;
    }
    let mut project = bare(path, "docker");
    if composes {
        project.tasks.push(task("up", "docker compose up"));
    }
    if builds {
        project.tasks.push(task("build", "docker build ."));
    }
    Some(project)
}

// MARK: Declared by packs

/// The project `detector` says the folder at `folder` is, if one of its
/// markers is there.
fn declared(folder: &Path, path: &str, detector: &Detector) -> Option<Project> {
    if !detector.markers.iter().any(|name| exists(folder, name)) {
        return None;
    }
    let mut project = bare(path, &detector.kind);
    project.manager.clone_from(&detector.manager);
    project.runtime = detector
        .runtime
        .iter()
        .find_map(|name| first_line(folder, name));
    project.environment = detector
        .environment
        .iter()
        .find(|name| folder.join(name).is_dir())
        .cloned();
    project.tasks = detector
        .tasks
        .iter()
        .filter(|offered| {
            offered.when.is_empty() || offered.when.iter().any(|name| exists(folder, name))
        })
        .map(|offered| task(&offered.name, offered.command.clone()))
        .collect();
    Some(project)
}

/// Every kind of project the folder at `folder` is. `path` is where it
/// is from the root, and `in_cargo_workspace` says a folder above it is
/// a Cargo workspace. The kinds code reads come first, then those
/// `detectors` declare, in their order, less any the code found.
fn detect(
    folder: &Path,
    path: &str,
    in_cargo_workspace: bool,
    detectors: &[Detector],
) -> Vec<Project> {
    let mut found: Vec<Project> = [
        python(folder, path),
        node(folder, path),
        rust(folder, path, in_cargo_workspace),
        go(folder, path),
        swift(folder, path),
        make(folder, path),
        docker(folder, path),
    ]
    .into_iter()
    .flatten()
    .collect();
    for detector in detectors {
        if found.iter().any(|project| project.kind == detector.kind) {
            continue;
        }
        found.extend(declared(folder, path, detector));
    }
    found
}

/// The profile of the folder at `root`, whose files, by path from it,
/// are `files`.
/// `detectors` are the kinds packs declare.
pub(crate) fn profile(
    root: &Path,
    files: &[String],
    indexing: bool,
    detectors: &[Detector],
) -> Profile {
    let mut projects = detect(root, "", false, detectors);
    // The folders under the root that hold a project file of their own.
    let mut folders: BTreeSet<&str> = BTreeSet::new();
    for file in files {
        let Some((folder, name)) = file.rsplit_once('/') else {
            continue;
        };
        let marks = MARKERS.contains(&name)
            || detectors
                .iter()
                .any(|detector| detector.markers.iter().any(|marker| marker == name));
        if marks && !folder.split('/').any(|part| NOT_OURS.contains(&part)) {
            folders.insert(folder);
            if folders.len() >= MOST_PROJECTS {
                break;
            }
        }
    }
    for folder in folders {
        // Under a Cargo workspace: the nearest folder above that is one.
        let in_cargo_workspace = projects.iter().any(|above| {
            above.kind == "rust"
                && above.workspace
                && (above.path.is_empty() || folder.starts_with(&format!("{}/", above.path)))
        });
        projects.extend(detect(
            &root.join(folder),
            folder,
            in_cargo_workspace,
            detectors,
        ));
    }
    Profile { projects, indexing }
}

/// The project the file at `path` is part of: the nearest folder above
/// it that is a project of a kind read here, or that holds a
/// repository (`.git`). The search stops at `stop`, which is not itself
/// looked in (the shell gives the home folder, so that a stray Makefile
/// there does not make a project of everything in it), and never takes
/// the top of the disk. None for a file in no project.
/// Only the kinds read in code count; [`project_root_with`] also counts
/// those packs declare.
#[must_use]
pub fn project_root(path: &Path, stop: Option<&Path>) -> Option<PathBuf> {
    project_root_with(path, stop, &[])
}

/// [`project_root`], where a folder that is a project of a kind one of
/// `detectors` declares is a project too.
#[must_use]
pub fn project_root_with(
    path: &Path,
    stop: Option<&Path>,
    detectors: &[Detector],
) -> Option<PathBuf> {
    let mut folder = path.parent();
    while let Some(here) = folder {
        if Some(here) == stop || here.parent().is_none() {
            return None;
        }
        if exists(here, ".git") || !detect(here, "", false, detectors).is_empty() {
            return Some(here.to_path_buf());
        }
        folder = here.parent();
    }
    None
}
