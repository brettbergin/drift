//! Language packs: what a `language.toml` says, and which pack a file
//! gets. No grammar is loaded here; a pack is data.

use std::fs;
use std::path::{Path, PathBuf};

use drift_syntax::{Pack, Packs, ProjectKind, ProjectTask};

/// A folder of packs made for one test, removed when it goes.
struct Folder(PathBuf);

impl Folder {
    fn new(packs: &[(&str, &str)]) -> Self {
        let unique = format!(
            "drift-packs-{}-{:?}-{}",
            std::process::id(),
            std::thread::current().id(),
            packs.len()
        );
        let root = std::env::temp_dir().join(unique);
        let _ = fs::remove_dir_all(&root);
        for (name, toml) in packs {
            fs::create_dir_all(root.join(name)).unwrap();
            fs::write(root.join(name).join("language.toml"), toml).unwrap();
        }
        Self(root)
    }

    fn packs(&self) -> (Packs, Vec<String>) {
        Packs::load(&self.0, &self.0.join("grammars"))
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

const PYTHON: &str = r##"
name = "python"
title = "Python"

[detect]
extensions = ["py", "pyi"]
filenames = ["SConstruct"]
interpreters = ["python", "python3"]

[comment]
line = "#"

[indent]
after = [":"]

[grammar]
source = "https://github.com/tree-sitter/tree-sitter-python"
rev = "293fdc02038ee2bf0e2e206711b69c90ac0d413f"
"##;

const C: &str = r##"
name = "c"
title = "C"

[detect]
extensions = ["c", "h"]
first_line = ["/* -*- C -*-"]

[comment]
line = "//"
block = ["/*", "*/"]
"##;

const MAKE: &str = r##"
name = "make"
title = "Make"

[detect]
extensions = ["mk"]
filenames = ["Makefile", "makefile", "GNUmakefile"]
modes = ["make", "makefile"]
"##;

const TSX: &str = r##"
name = "tsx"
title = "TSX"

[detect]
extensions = ["tsx"]

[queries]
highlights = ["javascript/highlights.scm", "javascript/highlights-jsx.scm", "typescript/highlights.scm"]
tags = ["typescript/tags.scm"]

[grammar]
source = "https://github.com/tree-sitter/tree-sitter-typescript"
rev = "f975a621f4e7f532fe322e13c4f79495e0a7b2e7"
path = "tsx"
"##;

fn detected(packs: &Packs, path: &str, start: &str) -> Option<String> {
    packs
        .detect(Some(Path::new(path)), start)
        .map(|pack| pack.name.clone())
}

#[test]
fn a_pack_is_what_its_file_says() {
    let folder = Folder::new(&[("python", PYTHON)]);
    let (packs, problems) = folder.packs();
    assert_eq!(problems, Vec::<String>::new());
    let python: &Pack = packs.pack("python").expect("the pack is there");
    assert_eq!(python.name, "python");
    assert_eq!(python.title, "Python");
    assert_eq!(python.comment.line.as_deref(), Some("#"));
    assert_eq!(python.comment.block, None);
    assert_eq!(python.indent.after, vec![":".to_string()]);
    let grammar = python.grammar.as_ref().expect("it names a grammar");
    assert_eq!(
        grammar.source,
        "https://github.com/tree-sitter/tree-sitter-python"
    );
    assert_eq!(grammar.rev, "293fdc02038ee2bf0e2e206711b69c90ac0d413f");
    assert_eq!(grammar.path, "");
    assert_eq!(grammar.symbol, "tree_sitter_python");
}

#[test]
fn what_a_pack_leaves_out_has_a_sensible_value() {
    let folder = Folder::new(&[("c", C), ("tsx", TSX)]);
    let (packs, problems) = folder.packs();
    assert_eq!(problems, Vec::<String>::new());
    let c = packs.pack("c").unwrap();
    assert!(
        c.grammar.is_none(),
        "a pack can be detection and comments alone"
    );
    assert_eq!(c.comment.block, Some(("/*".to_string(), "*/".to_string())));
    assert!(c.indent.after.is_empty());
    assert!(!c.hidden);
    // A pack's queries are its own files of the usual names, unless it
    // lists others: its own, or another pack's as "pack/file".
    assert_eq!(c.queries.highlights, vec!["highlights.scm".to_string()]);
    assert_eq!(c.queries.injections, vec!["injections.scm".to_string()]);
    assert_eq!(c.queries.tags, vec!["tags.scm".to_string()]);
    assert_eq!(c.queries.locals, vec!["locals.scm".to_string()]);
    let tsx = packs.pack("tsx").unwrap();
    assert_eq!(
        tsx.queries.highlights,
        vec![
            "javascript/highlights.scm".to_string(),
            "javascript/highlights-jsx.scm".to_string(),
            "typescript/highlights.scm".to_string(),
        ]
    );
    assert_eq!(tsx.queries.tags, vec!["typescript/tags.scm".to_string()]);
    assert_eq!(tsx.queries.injections, vec!["injections.scm".to_string()]);
    assert_eq!(tsx.grammar.as_ref().unwrap().path, "tsx");
    assert_eq!(tsx.grammar.as_ref().unwrap().symbol, "tree_sitter_tsx");
}

#[test]
fn packs_are_listed_by_name() {
    let folder = Folder::new(&[("python", PYTHON), ("c", C), ("make", MAKE)]);
    let (packs, _) = folder.packs();
    assert_eq!(packs.names(), vec!["c", "make", "python"]);
}

#[test]
fn a_file_is_known_by_its_extension() {
    let folder = Folder::new(&[("python", PYTHON), ("c", C), ("make", MAKE)]);
    let (packs, _) = folder.packs();
    assert_eq!(
        detected(&packs, "/src/app/main.py", ""),
        Some("python".into())
    );
    assert_eq!(detected(&packs, "types.pyi", ""), Some("python".into()));
    assert_eq!(
        detected(&packs, "/src/MAIN.PY", ""),
        Some("python".into()),
        "whatever its case"
    );
    assert_eq!(detected(&packs, "/src/a.h", ""), Some("c".into()));
    assert_eq!(detected(&packs, "/src/notes.txt", ""), None);
    assert_eq!(
        detected(&packs, "/src/py", ""),
        None,
        "a name is not an extension"
    );
}

#[test]
fn a_file_is_known_by_its_name() {
    let folder = Folder::new(&[("python", PYTHON), ("make", MAKE)]);
    let (packs, _) = folder.packs();
    assert_eq!(detected(&packs, "/repo/Makefile", ""), Some("make".into()));
    assert_eq!(
        detected(&packs, "/repo/SConstruct", ""),
        Some("python".into())
    );
    assert_eq!(
        detected(&packs, "/repo/makefile.py", ""),
        Some("python".into())
    );
    assert_eq!(
        detected(&packs, "/repo/MAKEFILE", ""),
        None,
        "names are exact"
    );
}

#[test]
fn a_file_is_known_by_how_its_name_begins() {
    let docker = r##"
name = "dockerfile"
title = "Dockerfile"

[detect]
filenames = ["Dockerfile"]
prefixes = ["Dockerfile."]
"##;
    let folder = Folder::new(&[("python", PYTHON), ("dockerfile", docker)]);
    let (packs, problems) = folder.packs();
    assert_eq!(problems, Vec::<String>::new());
    assert_eq!(
        detected(&packs, "/app/Dockerfile", ""),
        Some("dockerfile".into())
    );
    assert_eq!(
        detected(&packs, "/app/Dockerfile.dev", ""),
        Some("dockerfile".into())
    );
    assert_eq!(
        detected(&packs, "/app/Dockerfile.py", ""),
        Some("dockerfile".into()),
        "the name says more than the extension"
    );
    assert_eq!(detected(&packs, "/app/MyDockerfile.dev", ""), None);
    assert_eq!(
        detected(&packs, "/app/Dockerfile", "#!/usr/bin/python\n"),
        Some("dockerfile".into())
    );
}

#[test]
fn a_pack_can_be_one_that_no_file_is_by_itself() {
    let inline = "name = \"markdown_inline\"\nhidden = true\n";
    let folder = Folder::new(&[("python", PYTHON), ("markdown_inline", inline)]);
    let (packs, problems) = folder.packs();
    assert_eq!(problems, Vec::<String>::new());
    assert!(packs.pack("markdown_inline").unwrap().hidden);
    assert!(!packs.pack("python").unwrap().hidden);
    // It is still a pack, for another to bring in; it is not offered.
    assert_eq!(packs.names(), vec!["markdown_inline", "python"]);
    let offered: Vec<&str> = packs
        .offered()
        .iter()
        .map(|pack| pack.name.as_str())
        .collect();
    assert_eq!(offered, vec!["python"]);
}

#[test]
fn a_script_is_known_by_its_first_line() {
    let folder = Folder::new(&[("python", PYTHON), ("c", C)]);
    let (packs, _) = folder.packs();
    for start in [
        "#!/usr/bin/python\nprint(1)\n",
        "#!/usr/bin/env python3\n",
        "#! /usr/bin/env python3 -u\n",
        "#!/usr/bin/env -S python3 -u\n",
        "#!/usr/local/bin/python3.12\n",
    ] {
        assert_eq!(
            detected(&packs, "/bin/tool", start),
            Some("python".into()),
            "{start}"
        );
    }
    assert_eq!(detected(&packs, "/bin/tool", "#!/bin/sh\n"), None);
    assert_eq!(detected(&packs, "/bin/tool", "# python\n"), None);
    assert_eq!(
        detected(&packs, "/bin/tool", "/* -*- C -*- */\n"),
        Some("c".into()),
        "a pack can name how its files begin"
    );
}

#[test]
fn a_modeline_says_what_a_file_is() {
    let folder = Folder::new(&[("python", PYTHON), ("make", MAKE)]);
    let (packs, _) = folder.packs();
    for start in [
        "# vim: set ft=python:\n",
        "# vim: ft=python sw=4\n",
        "# vi: filetype=python\n",
        "# -*- mode: python -*-\n",
        "# -*- python -*-\n",
        "# -*- coding: utf-8; mode: Python -*-\n",
        "\n# vim: ft=python\n",
    ] {
        assert_eq!(
            detected(&packs, "/x/BUILD", start),
            Some("python".into()),
            "{start}"
        );
    }
    assert_eq!(
        detected(&packs, "/x/rules", "# vim: ft=makefile\n"),
        Some("make".into()),
        "a pack can answer to more than its name"
    );
    assert_eq!(detected(&packs, "/x/BUILD", "# vim: ft=cobol\n"), None);
}

#[test]
fn the_name_wins_over_the_extension_and_both_over_the_content() {
    let folder = Folder::new(&[("python", PYTHON), ("make", MAKE), ("c", C)]);
    let (packs, _) = folder.packs();
    assert_eq!(
        detected(&packs, "/x/tool.py", "#!/bin/make -f\n# vim: ft=make\n"),
        Some("python".into())
    );
    assert_eq!(
        detected(&packs, "/x/Makefile", "# -*- python -*-\n"),
        Some("make".into())
    );
}

#[test]
fn text_with_no_file_can_still_be_known() {
    let folder = Folder::new(&[("python", PYTHON)]);
    let (packs, _) = folder.packs();
    assert_eq!(
        packs
            .detect(None, "#!/usr/bin/env python3\n")
            .map(|pack| pack.name.as_str()),
        Some("python")
    );
    assert!(packs.detect(None, "hello\n").is_none());
}

#[test]
fn a_pack_that_cannot_be_read_is_a_problem_and_the_rest_still_load() {
    let folder = Folder::new(&[
        ("python", PYTHON),
        ("broken", "name = \n"),
        ("misnamed", "name = \"other\"\ntitle = \"Other\"\n"),
        ("untitled", "name = \"untitled\"\n"),
    ]);
    fs::create_dir_all(folder.0.join("not-a-pack")).unwrap();
    let (packs, problems) = folder.packs();
    assert_eq!(packs.names(), vec!["python", "untitled"]);
    assert_eq!(
        packs.pack("untitled").unwrap().title,
        "untitled",
        "the name stands in"
    );
    assert_eq!(problems.len(), 2, "{problems:?}");
    assert!(
        problems[0].starts_with("broken/language.toml: "),
        "{problems:?}"
    );
    assert_eq!(
        problems[1],
        "misnamed/language.toml: the pack in a folder is named for the folder, not \"other\""
    );
}

#[test]
fn no_packs_at_all_is_not_a_problem() {
    let folder = Folder::new(&[]);
    let (packs, problems) = folder.packs();
    assert!(packs.names().is_empty());
    assert!(problems.is_empty());
    assert!(packs.detect(Some(Path::new("a.py")), "").is_none());
}

#[test]
fn a_pack_declares_kinds_of_project() {
    let folder = Folder::new(&[(
        "c",
        r##"
name = "c"

[[project]]
kind = "cmake"
markers = ["CMakeLists.txt"]
runtime = [".cmake-version"]
tasks = [
  { name = "build", command = "cmake -B build && cmake --build build" },
  { name = "test", command = "ctest --test-dir build", when = ["CTestTestfile.cmake"] },
]
"##,
    )]);
    let (packs, problems) = folder.packs();
    assert_eq!(problems, Vec::<String>::new());
    assert_eq!(
        packs.pack("c").unwrap().projects,
        vec![ProjectKind {
            kind: "cmake".to_string(),
            markers: vec!["CMakeLists.txt".to_string()],
            manager: None,
            runtime: vec![".cmake-version".to_string()],
            environment: Vec::new(),
            tasks: vec![
                ProjectTask {
                    name: "build".to_string(),
                    command: "cmake -B build && cmake --build build".to_string(),
                    when: Vec::new(),
                },
                ProjectTask {
                    name: "test".to_string(),
                    command: "ctest --test-dir build".to_string(),
                    when: vec!["CTestTestfile.cmake".to_string()],
                },
            ],
        }]
    );
    // A pack that declares none has none.
    let folder = Folder::new(&[("python", PYTHON)]);
    assert!(folder.packs().0.pack("python").unwrap().projects.is_empty());
}

#[test]
fn a_kind_of_project_that_cannot_be_told_is_a_problem() {
    for (body, problem) in [
        (
            "kind = \"\"\nmarkers = [\"a\"]",
            "project: a kind has no name",
        ),
        (
            "kind = \"k\"\nmarkers = []",
            "project: k has no marker files",
        ),
        (
            "kind = \"k\"\nmarkers = [\"sub/a\"]",
            "project: k names \"sub/a\", which is not a file's name in the project's folder",
        ),
        (
            "kind = \"k\"\nmarkers = [\"a\"]\ntasks = [{ name = \"t\", command = \"\" }]",
            "project: k has a task with no name or no command",
        ),
    ] {
        let text = format!("name = \"odd\"\n\n[[project]]\n{body}\n");
        let folder = Folder::new(&[("odd", &text)]);
        let (packs, problems) = folder.packs();
        assert!(packs.pack("odd").is_none(), "{body}");
        assert_eq!(
            problems,
            vec![format!("odd/language.toml: {problem}")],
            "{body}"
        );
    }
}

#[test]
fn a_file_with_no_extension_is_told_by_how_it_begins_and_only_it_is_read() {
    let folder = Folder::new(&[("python", PYTHON), ("make", MAKE)]);
    let (packs, _) = folder.packs();
    let detect = |path: &str, start: &str| {
        let mut asked = false;
        let found = packs
            .detect_file(Path::new(path), || {
                asked = true;
                Some(start.to_string())
            })
            .map(|pack| pack.name.clone());
        (found, asked)
    };
    let script = "#!/usr/bin/env python3\n";
    // Its name says: nothing is read.
    assert_eq!(detect("a.py", ""), (Some("python".to_string()), false));
    assert_eq!(
        detect("Makefile", script),
        (Some("make".to_string()), false)
    );
    // No extension: how it begins.
    assert_eq!(
        detect("bin/deploy", script),
        (Some("python".to_string()), true)
    );
    assert_eq!(detect(".hook", script), (Some("python".to_string()), true));
    assert_eq!(detect("notes", "words\n"), (None, true));
    // An extension no pack knows: not read.
    assert_eq!(detect("data.xyz", script), (None, false));
}

#[test]
fn a_language_is_found_by_any_name_it_answers_to() {
    let folder = Folder::new(&[
        (
            "c",
            "name = \"c\"\n[detect]\nextensions = [\"c\", \"h\"]\naliases = [\"CPP\", \"c++\"]\n",
        ),
        ("python", PYTHON),
        ("make", MAKE),
    ]);
    let (packs, problems) = folder.packs();
    assert_eq!(problems, Vec::<String>::new());
    assert_eq!(packs.pack("c").unwrap().detect.aliases, vec!["cpp", "c++"]);
    let named = |name: &str| packs.named(name).map(|pack| pack.name.clone());
    for (name, pack) in [
        ("c", Some("c")),
        ("cpp", Some("c")),
        ("C++", Some("c")),
        ("h", Some("c")),
        ("py", Some("python")),
        ("Python3", Some("python")),
        ("makefile", Some("make")),
        (" python ", Some("python")),
        ("cobol", None),
        ("", None),
    ] {
        assert_eq!(named(name).as_deref(), pack, "{name:?}");
    }
    // Every name, the pack's own first.
    assert_eq!(
        packs.pack("c").unwrap().names(),
        vec!["c", "cpp", "c++", "h"]
    );
}
