//! What kind of project a folder is. Opening a folder reads the files
//! that say so (pyproject.toml, package.json, Cargo.toml, go.mod,
//! Package.swift, a Makefile, a compose file) and answers with a
//! profile: for each project in the folder, its kind, its name, what
//! manages its packages, the interpreter or toolchain it asks for, the
//! frameworks and tools it uses, and the tasks it can run.
//!
//! One fixture for each kind of project the plan names, each held to a
//! profile written out by hand.

mod common;

use common::Tree;
use drift_workspace::{Detector, DetectorTask, Project, Task, project_root, project_root_with};

fn task(name: &str, command: &str) -> Task {
    Task {
        name: name.to_string(),
        command: command.to_string(),
    }
}

fn strings(items: &[&str]) -> Vec<String> {
    items.iter().map(|item| (*item).to_string()).collect()
}

/// The projects of `tree`, once its files have been gathered.
fn projects(tree: &Tree) -> Vec<Project> {
    let workspace = tree.open();
    workspace.wait_indexed();
    let profile = workspace.profile();
    assert!(!profile.indexing);
    profile.projects
}

// MARK: The six fixtures

fn uv_python() -> Tree {
    Tree::new(&[
        (
            "pyproject.toml",
            r#"[project]
name = "inventory"
version = "0.1.0"
requires-python = ">=3.12"
dependencies = ["fastapi>=0.115", "uvicorn[standard]"]

[project.scripts]
inventory = "inventory.cli:main"

[dependency-groups]
dev = ["pytest>=8", "ruff"]

[tool.ruff]
line-length = 100

[tool.pytest.ini_options]
testpaths = ["tests"]
"#,
        ),
        ("uv.lock", "version = 1\n"),
        (".python-version", "3.12\n"),
        ("src/inventory/__init__.py", ""),
        ("src/inventory/app.py", "from fastapi import FastAPI\n"),
        ("src/inventory/cli.py", "def main(): ...\n"),
        ("tests/test_app.py", "def test_nothing(): ...\n"),
        ("README.md", "# inventory\n"),
    ])
}

#[test]
fn a_uv_python_project() {
    assert_eq!(
        projects(&uv_python()),
        vec![Project {
            path: String::new(),
            kind: "python".to_string(),
            name: Some("inventory".to_string()),
            manager: Some("uv".to_string()),
            runtime: Some("3.12".to_string()),
            environment: None,
            workspace: false,
            frameworks: strings(&["fastapi"]),
            tools: strings(&["pytest", "ruff"]),
            tasks: vec![
                task("install", "uv sync"),
                task("test", "uv run pytest"),
                task("lint", "uv run ruff check"),
                task("format", "uv run ruff format"),
                task("inventory", "uv run inventory"),
            ],
        }]
    );
}

fn npm_typescript() -> Tree {
    Tree::new(&[
        (
            "package.json",
            r#"{
  "name": "storefront",
  "version": "1.0.0",
  "scripts": {
    "dev": "next dev",
    "build": "next build",
    "test": "vitest run",
    "lint": "eslint ."
  },
  "dependencies": {"next": "15.0.0", "react": "19.0.0"},
  "devDependencies": {
    "typescript": "5.6.0",
    "vitest": "2.0.0",
    "eslint": "9.0.0",
    "prettier": "3.0.0"
  },
  "engines": {"node": ">=20"}
}
"#,
        ),
        ("package-lock.json", "{}\n"),
        ("tsconfig.json", "{}\n"),
        (".nvmrc", "20\n"),
        ("next.config.mjs", "export default {};\n"),
        (
            "src/app/page.tsx",
            "export default function Page() { return null; }\n",
        ),
        ("src/lib/cart.ts", "export const cart = [];\n"),
    ])
}

#[test]
fn an_npm_typescript_project() {
    assert_eq!(
        projects(&npm_typescript()),
        vec![Project {
            path: String::new(),
            kind: "node".to_string(),
            name: Some("storefront".to_string()),
            manager: Some("npm".to_string()),
            runtime: Some("20".to_string()),
            environment: None,
            workspace: false,
            frameworks: strings(&["next", "react"]),
            tools: strings(&["eslint", "prettier", "typescript", "vitest"]),
            tasks: vec![
                task("install", "npm install"),
                task("dev", "npm run dev"),
                task("build", "npm run build"),
                task("test", "npm run test"),
                task("lint", "npm run lint"),
            ],
        }]
    );
}

fn swift_package() -> Tree {
    Tree::new(&[
        (
            "Package.swift",
            r#"// swift-tools-version: 6.0
import PackageDescription

let package = Package(
    name: "Parsec",
    products: [.library(name: "Parsec", targets: ["Parsec"])],
    targets: [
        .target(name: "Parsec"),
        .executableTarget(name: "parsec-cli", dependencies: ["Parsec"]),
        .testTarget(name: "ParsecTests", dependencies: ["Parsec"]),
    ]
)
"#,
        ),
        ("Sources/Parsec/Parsec.swift", "public struct Parsec {}\n"),
        ("Sources/parsec-cli/main.swift", "print(\"parsec\")\n"),
        ("Tests/ParsecTests/ParsecTests.swift", "import Testing\n"),
    ])
}

#[test]
fn a_swift_package() {
    assert_eq!(
        projects(&swift_package()),
        vec![Project {
            path: String::new(),
            kind: "swift".to_string(),
            name: Some("Parsec".to_string()),
            manager: Some("swiftpm".to_string()),
            runtime: Some("6.0".to_string()),
            environment: None,
            workspace: false,
            frameworks: vec![],
            tools: vec![],
            tasks: vec![
                task("build", "swift build"),
                task("test", "swift test"),
                task("run", "swift run parsec-cli"),
            ],
        }]
    );
}

fn go_module() -> Tree {
    Tree::new(&[
        (
            "go.mod",
            "module example.com/ledger\n\ngo 1.23\n\nrequire github.com/gin-gonic/gin v1.10.0\n",
        ),
        ("main.go", "package main\n\nfunc main() {}\n"),
        ("internal/store/store.go", "package store\n"),
        ("internal/store/store_test.go", "package store\n"),
    ])
}

#[test]
fn a_go_module() {
    assert_eq!(
        projects(&go_module()),
        vec![Project {
            path: String::new(),
            kind: "go".to_string(),
            name: Some("example.com/ledger".to_string()),
            manager: Some("go".to_string()),
            runtime: Some("1.23".to_string()),
            environment: None,
            workspace: false,
            frameworks: strings(&["gin"]),
            tools: vec![],
            tasks: vec![
                task("build", "go build ./..."),
                task("test", "go test ./..."),
                task("vet", "go vet ./..."),
                task("run", "go run ."),
            ],
        }]
    );
}

fn cargo_workspace() -> Tree {
    Tree::new(&[
        (
            "Cargo.toml",
            "[workspace]\nresolver = \"2\"\nmembers = [\"crates/*\"]\n",
        ),
        ("rust-toolchain.toml", "[toolchain]\nchannel = \"1.82.0\"\n"),
        ("rustfmt.toml", "max_width = 100\n"),
        (
            "crates/core/Cargo.toml",
            "[package]\nname = \"tally-core\"\nversion = \"0.1.0\"\nedition = \"2021\"\n",
        ),
        ("crates/core/src/lib.rs", "pub fn tally() {}\n"),
        (
            "crates/cli/Cargo.toml",
            "[package]\nname = \"tally\"\nversion = \"0.1.0\"\nedition = \"2021\"\n",
        ),
        ("crates/cli/src/main.rs", "fn main() {}\n"),
    ])
}

#[test]
fn a_cargo_workspace_and_its_members() {
    assert_eq!(
        projects(&cargo_workspace()),
        vec![
            Project {
                path: String::new(),
                kind: "rust".to_string(),
                name: None,
                manager: Some("cargo".to_string()),
                runtime: Some("1.82.0".to_string()),
                environment: None,
                workspace: true,
                frameworks: vec![],
                tools: strings(&["rustfmt"]),
                tasks: vec![
                    task("build", "cargo build"),
                    task("test", "cargo test"),
                    task("clippy", "cargo clippy"),
                    task("format", "cargo fmt"),
                ],
            },
            Project {
                path: "crates/cli".to_string(),
                kind: "rust".to_string(),
                name: Some("tally".to_string()),
                manager: Some("cargo".to_string()),
                runtime: None,
                environment: None,
                workspace: false,
                frameworks: vec![],
                tools: vec![],
                tasks: vec![
                    task("test", "cargo test -p tally"),
                    task("run", "cargo run -p tally"),
                ],
            },
            Project {
                path: "crates/core".to_string(),
                kind: "rust".to_string(),
                name: Some("tally-core".to_string()),
                manager: Some("cargo".to_string()),
                runtime: None,
                environment: None,
                workspace: false,
                frameworks: vec![],
                tools: vec![],
                tasks: vec![task("test", "cargo test -p tally-core")],
            },
        ]
    );
}

fn monorepo() -> Tree {
    Tree::new(&[
        (
            "Makefile",
            "# What this repository can do.\n.PHONY: all build test clean\n\nIMAGE := shop\n\nall: build test\n\nbuild:\n\t$(MAKE) -C web build\n\ntest:\n\tcd services/api && poetry run pytest\n\nclean:\n\trm -rf dist\n\n%.o: %.c\n\tcc -c $<\n",
        ),
        (
            "docker-compose.yml",
            "services:\n  api:\n    build: services/api\n",
        ),
        ("README.md", "# shop\n"),
        (
            "services/api/pyproject.toml",
            "[tool.poetry]\nname = \"shop-api\"\nversion = \"0.1.0\"\n\n[tool.poetry.dependencies]\npython = \"^3.11\"\ndjango = \"^5.0\"\n\n[tool.poetry.group.dev.dependencies]\npytest = \"^8.0\"\nblack = \"^24.0\"\n\n[tool.black]\nline-length = 100\n",
        ),
        ("services/api/poetry.lock", "# poetry\n"),
        ("services/api/manage.py", "#!/usr/bin/env python\n"),
        ("services/api/shop/settings.py", ""),
        (
            "web/package.json",
            "{\"name\": \"shop-web\", \"packageManager\": \"pnpm@9.1.0\", \"scripts\": {\"build\": \"vite build\", \"start\": \"node server.js\"}, \"dependencies\": {\"express\": \"4.19.0\"}}\n",
        ),
        ("web/pnpm-lock.yaml", "lockfileVersion: '9.0'\n"),
        ("web/server.js", "require('express')();\n"),
        (
            "tools/sync/go.mod",
            "module example.com/shop/sync\n\ngo 1.22\n",
        ),
        ("tools/sync/sync.go", "package sync\n"),
    ])
}

#[test]
fn a_mixed_monorepo() {
    assert_eq!(
        projects(&monorepo()),
        vec![
            Project {
                path: String::new(),
                kind: "make".to_string(),
                name: None,
                manager: None,
                runtime: None,
                environment: None,
                workspace: false,
                frameworks: vec![],
                tools: vec![],
                tasks: vec![
                    task("all", "make all"),
                    task("build", "make build"),
                    task("test", "make test"),
                    task("clean", "make clean"),
                ],
            },
            Project {
                path: String::new(),
                kind: "docker".to_string(),
                name: None,
                manager: None,
                runtime: None,
                environment: None,
                workspace: false,
                frameworks: vec![],
                tools: vec![],
                tasks: vec![task("up", "docker compose up")],
            },
            Project {
                path: "services/api".to_string(),
                kind: "python".to_string(),
                name: Some("shop-api".to_string()),
                manager: Some("poetry".to_string()),
                runtime: Some("^3.11".to_string()),
                environment: None,
                workspace: false,
                frameworks: strings(&["django"]),
                tools: strings(&["black", "pytest"]),
                tasks: vec![
                    task("install", "poetry install"),
                    task("test", "poetry run pytest"),
                    task("format", "poetry run black ."),
                    task("runserver", "poetry run python manage.py runserver"),
                ],
            },
            Project {
                path: "tools/sync".to_string(),
                kind: "go".to_string(),
                name: Some("example.com/shop/sync".to_string()),
                manager: Some("go".to_string()),
                runtime: Some("1.22".to_string()),
                environment: None,
                workspace: false,
                frameworks: vec![],
                tools: vec![],
                tasks: vec![
                    task("build", "go build ./..."),
                    task("test", "go test ./..."),
                    task("vet", "go vet ./..."),
                ],
            },
            Project {
                path: "web".to_string(),
                kind: "node".to_string(),
                name: Some("shop-web".to_string()),
                manager: Some("pnpm".to_string()),
                runtime: None,
                environment: None,
                workspace: false,
                frameworks: strings(&["express"]),
                tools: vec![],
                tasks: vec![
                    task("install", "pnpm install"),
                    task("build", "pnpm run build"),
                    task("start", "pnpm run start"),
                ],
            },
        ]
    );
}

// MARK: The parts, one at a time

#[test]
fn a_folder_that_is_no_project_has_no_projects() {
    let tree = Tree::new(&[("notes.txt", "hello\n"), ("more/notes.md", "")]);
    assert_eq!(projects(&tree), vec![]);
}

#[test]
fn a_python_project_says_where_its_environment_is() {
    let tree = Tree::new(&[
        ("requirements.txt", "flask==3.0\n# a comment\nrequests\n"),
        (".venv/pyvenv.cfg", "home = /usr/bin\n"),
        ("app.py", ""),
    ]);
    let found = projects(&tree);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].kind, "python");
    assert_eq!(found[0].manager.as_deref(), Some("pip"));
    assert_eq!(found[0].environment.as_deref(), Some(".venv"));
    assert_eq!(found[0].frameworks, strings(&["flask"]));
    assert_eq!(
        found[0].tasks,
        vec![task("install", "pip install -r requirements.txt")]
    );
}

#[test]
fn a_node_project_s_manager_is_the_one_whose_lock_file_is_there() {
    for (lock, manager) in [
        ("yarn.lock", "yarn"),
        ("pnpm-lock.yaml", "pnpm"),
        ("bun.lock", "bun"),
        ("package-lock.json", "npm"),
    ] {
        let tree = Tree::new(&[
            (
                "package.json",
                "{\"name\": \"x\", \"scripts\": {\"go\": \"node .\"}}",
            ),
            (lock, ""),
        ]);
        let found = projects(&tree);
        assert_eq!(found[0].manager.as_deref(), Some(manager), "{lock}");
        assert_eq!(
            found[0].tasks[0],
            task("install", &format!("{manager} install"))
        );
        assert_eq!(found[0].tasks[1], task("go", &format!("{manager} run go")));
    }
    // With no lock file, what package.json says, or npm.
    let tree = Tree::new(&[("package.json", "{\"packageManager\": \"yarn@4.1.0\"}")]);
    assert_eq!(projects(&tree)[0].manager.as_deref(), Some("yarn"));
    let tree = Tree::new(&[("package.json", "{}")]);
    assert_eq!(projects(&tree)[0].manager.as_deref(), Some("npm"));
}

#[test]
fn a_node_workspace_says_so_and_its_packages_are_projects() {
    let tree = Tree::new(&[
        (
            "package.json",
            "{\"name\": \"mono\", \"private\": true, \"workspaces\": [\"packages/*\"]}",
        ),
        ("packages/a/package.json", "{\"name\": \"@mono/a\"}"),
        ("packages/b/package.json", "{\"name\": \"@mono/b\"}"),
    ]);
    let found = projects(&tree);
    let seen: Vec<(&str, Option<&str>, bool)> = found
        .iter()
        .map(|project| {
            (
                project.path.as_str(),
                project.name.as_deref(),
                project.workspace,
            )
        })
        .collect();
    assert_eq!(
        seen,
        vec![
            ("", Some("mono"), true),
            ("packages/a", Some("@mono/a"), false),
            ("packages/b", Some("@mono/b"), false),
        ]
    );
}

#[test]
fn a_project_s_own_dependencies_are_not_projects() {
    // No ignore file says to leave these out; they are left out anyway.
    let tree = Tree::new(&[
        ("package.json", "{\"name\": \"app\"}"),
        (
            "node_modules/left-pad/package.json",
            "{\"name\": \"left-pad\"}",
        ),
        ("vendor/lib/go.mod", "module example.com/lib\n"),
        (
            ".venv/lib/python3.12/site-packages/x/pyproject.toml",
            "[project]\nname = \"x\"\n",
        ),
        ("target/package/y/Cargo.toml", "[package]\nname = \"y\"\n"),
    ]);
    let found = projects(&tree);
    let paths: Vec<&str> = found.iter().map(|project| project.path.as_str()).collect();
    assert_eq!(paths, vec![""]);
}

#[test]
fn a_makefile_s_targets_are_tasks_and_its_rules_and_variables_are_not() {
    let tree = Tree::new(&[(
        "Makefile",
        "CC := cc\nFLAGS = -O2\n.PHONY: all\n.DEFAULT_GOAL := all\n\nall: main.o\n\nmain.o: main.c\n\t$(CC) -c main.c\n\n%.o: %.c\n\tcc -c $<\n\ninstall-hooks check-all: all\n\t@true\n\n# deploy: not a target\n\tdeploy: indented, so a recipe line\n",
    )]);
    let found = projects(&tree);
    assert_eq!(found[0].kind, "make");
    // Targets that are files (main.o) are not things to run.
    assert_eq!(
        found[0].tasks,
        vec![
            task("all", "make all"),
            task("install-hooks", "make install-hooks"),
            task("check-all", "make check-all"),
        ]
    );
}

#[test]
fn a_file_that_cannot_be_read_as_what_it_is_still_names_the_kind() {
    let tree = Tree::new(&[
        ("package.json", "{ this is not json"),
        ("sub/pyproject.toml", "[project\nname = "),
    ]);
    let found = projects(&tree);
    let seen: Vec<(&str, &str, Option<&str>)> = found
        .iter()
        .map(|project| {
            (
                project.path.as_str(),
                project.kind.as_str(),
                project.name.as_deref(),
            )
        })
        .collect();
    assert_eq!(seen, vec![("", "node", None), ("sub", "python", None)]);
}

#[test]
fn a_rust_package_by_itself() {
    let tree = Tree::new(&[
        (
            "Cargo.toml",
            "[package]\nname = \"solo\"\nversion = \"0.1.0\"\nrust-version = \"1.75\"\n",
        ),
        ("src/main.rs", "fn main() {}\n"),
    ]);
    assert_eq!(
        projects(&tree),
        vec![Project {
            path: String::new(),
            kind: "rust".to_string(),
            name: Some("solo".to_string()),
            manager: Some("cargo".to_string()),
            runtime: Some("1.75".to_string()),
            environment: None,
            workspace: false,
            frameworks: vec![],
            tools: vec![],
            tasks: vec![
                task("build", "cargo build"),
                task("test", "cargo test"),
                task("clippy", "cargo clippy"),
                task("format", "cargo fmt"),
                task("run", "cargo run"),
            ],
        }]
    );
}

// MARK: The project a file is in

#[test]
fn a_files_project_is_the_nearest_folder_above_it_that_is_one() {
    // Each kind of project the profile reads, and a repository.
    for (marker, text) in [
        ("pyproject.toml", "[project]\nname = \"p\"\n"),
        ("setup.py", ""),
        ("package.json", "{}"),
        ("Cargo.toml", ""),
        ("go.mod", "module m\n"),
        ("Package.swift", ""),
        ("Makefile", "all:\n"),
        ("compose.yaml", ""),
        (".git/HEAD", ""),
    ] {
        let tree = Tree::new(&[
            (&format!("proj/{marker}"), text),
            ("proj/src/deep/a.txt", "a\n"),
        ]);
        let root = tree.path();
        assert_eq!(
            project_root(&root.join("proj/src/deep/a.txt"), Some(&root)),
            Some(root.join("proj")),
            "{marker}"
        );
    }
}

#[test]
fn the_nearest_project_wins_and_one_in_a_repository_is_its_own() {
    let tree = Tree::new(&[
        ("outer/.git/HEAD", ""),
        ("outer/inner/Cargo.toml", ""),
        ("outer/inner/src/lib.rs", ""),
        ("outer/notes.txt", ""),
    ]);
    let root = tree.path();
    assert_eq!(
        project_root(&root.join("outer/inner/src/lib.rs"), Some(&root)),
        Some(root.join("outer/inner"))
    );
    assert_eq!(
        project_root(&root.join("outer/notes.txt"), Some(&root)),
        Some(root.join("outer"))
    );
}

#[test]
fn a_file_in_no_project_has_none_and_the_search_stops_where_it_is_told() {
    let tree = Tree::new(&[("loose/notes.txt", ""), ("Makefile", "all:\n")]);
    let root = tree.path();
    // The folder with the Makefile is where the search stops, and is
    // not looked in.
    assert_eq!(
        project_root(&root.join("loose/notes.txt"), Some(&root)),
        None
    );
    // Told to stop nowhere, it is found.
    assert_eq!(
        project_root(&root.join("loose/notes.txt"), None),
        Some(root.clone())
    );
}

// MARK: Kinds declared by packs

/// What a pack might declare of a CMake project.
fn cmake() -> Detector {
    Detector {
        kind: "cmake".to_string(),
        markers: strings(&["CMakeLists.txt"]),
        manager: None,
        runtime: strings(&[".cmake-version"]),
        environment: strings(&["build"]),
        tasks: vec![
            DetectorTask {
                name: "build".to_string(),
                command: "cmake -B build && cmake --build build".to_string(),
                when: Vec::new(),
            },
            DetectorTask {
                name: "test".to_string(),
                command: "ctest --test-dir build".to_string(),
                when: strings(&["CTestTestfile.cmake", "tests/CMakeLists.txt"]),
            },
        ],
    }
}

fn declared_projects(tree: &Tree, detectors: &[Detector]) -> Vec<Project> {
    let workspace = tree.open();
    workspace.wait_indexed();
    workspace.profile_with(detectors).projects
}

#[test]
fn a_kind_a_pack_declares_is_found_at_the_root_and_under_it() {
    let tree = Tree::new(&[
        ("CMakeLists.txt", "project(top)\n"),
        (".cmake-version", "# pinned\n3.29\n"),
        ("build/.keep", ""),
        ("tests/CMakeLists.txt", ""),
        ("lib/CMakeLists.txt", "project(lib)\n"),
        ("lib/src/a.c", ""),
    ]);
    let found = declared_projects(&tree, &[cmake()]);
    let mut top = Project {
        path: String::new(),
        kind: "cmake".to_string(),
        name: None,
        manager: None,
        runtime: Some("3.29".to_string()),
        environment: Some("build".to_string()),
        workspace: false,
        frameworks: Vec::new(),
        tools: Vec::new(),
        tasks: vec![
            task("build", "cmake -B build && cmake --build build"),
            task("test", "ctest --test-dir build"),
        ],
    };
    // `lib` has no tests and no build folder; `tests` is a folder of
    // the project's own and is marked too.
    let mut lib = top.clone();
    lib.path = "lib".to_string();
    lib.runtime = None;
    lib.environment = None;
    lib.tasks.truncate(1);
    let mut tests = lib.clone();
    tests.path = "tests".to_string();
    top.path = String::new();
    assert_eq!(found, vec![top, lib, tests]);
    // Without the pack, the folder is no project.
    assert_eq!(projects(&tree), Vec::<Project>::new());
}

#[test]
fn a_pack_s_kind_the_code_already_found_adds_nothing() {
    let tree = Tree::new(&[("Makefile", "all:\n"), ("CMakeLists.txt", "")]);
    let mut make = cmake();
    make.kind = "make".to_string();
    make.markers = strings(&["Makefile"]);
    let found = declared_projects(&tree, &[make, cmake()]);
    let kinds: Vec<&str> = found.iter().map(|project| project.kind.as_str()).collect();
    assert_eq!(kinds, vec!["make", "cmake"]);
    assert_eq!(found[0].tasks, vec![task("all", "make all")]);
}

#[test]
fn a_file_s_project_can_be_of_a_kind_a_pack_declares() {
    let tree = Tree::new(&[("proj/CMakeLists.txt", ""), ("proj/src/deep/a.c", "")]);
    let root = tree.path();
    let file = root.join("proj/src/deep/a.c");
    assert_eq!(project_root(&file, Some(&root)), None);
    assert_eq!(
        project_root_with(&file, Some(&root), &[cmake()]),
        Some(root.join("proj"))
    );
}
