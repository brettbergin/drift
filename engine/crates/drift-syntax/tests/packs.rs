//! Language packs: what a `language.toml` says, and which pack a file
//! gets. No grammar is loaded here; a pack is data.

use std::fs;
use std::path::{Path, PathBuf};

use drift_syntax::{Pack, Packs};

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
inherits = ["javascript"]

[detect]
extensions = ["tsx"]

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
    assert!(c.inherits.is_empty());
    assert!(c.indent.after.is_empty());
    let tsx = packs.pack("tsx").unwrap();
    assert_eq!(tsx.inherits, vec!["javascript".to_string()]);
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
