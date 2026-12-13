//! Colors in the viewport.
//!
//! A document has a language, worked out from its file's name and how it
//! begins. The lines a viewport hands the shell come with what each
//! stretch of them is (a keyword, a string), in UTF-16 columns like
//! everything else on a line. A document with no language still gets
//! the colors any text has: strings, numbers, comments, brackets.
//!
//! These need the packs' grammars built: `make grammars`.

use std::fs;
use std::path::PathBuf;

use drift_kernel::{Engine, MAX_LINE_BYTES};
use serde_json::{Value, json};

fn run(engine: &mut Engine, name: &str, args: Value) -> Value {
    engine
        .run(name, args)
        .unwrap_or_else(|error| panic!("{name} failed: {error:?}"))
}

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

/// An engine that knows the repository's packs.
fn engine() -> Engine {
    let mut engine = Engine::new();
    let told = run(
        &mut engine,
        "syntax.configure",
        json!({"packs": root().join("packs"), "grammars": root().join("build/grammars")}),
    );
    assert_eq!(told["problems"], json!([]), "{told}");
    assert!(
        told["packs"].as_array().unwrap().contains(&json!("python")),
        "{told}"
    );
    engine
}

/// A file in a folder of its own, removed when it goes.
struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str, text: &str) -> Self {
        let folder = std::env::temp_dir().join(format!(
            "drift-syntax-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        let _ = fs::remove_dir_all(&folder);
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join(name), text).unwrap();
        Self(folder.join(name))
    }

    fn open(&self, engine: &mut Engine) -> u64 {
        run(engine, "doc.open", json!({"path": self.0}))["view"]
            .as_u64()
            .expect("a view")
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        if let Some(folder) = self.0.parent() {
            let _ = fs::remove_dir_all(folder);
        }
    }
}

/// What each colored stretch of each of the first `count` lines is: its
/// text and its role's name.
fn colors(engine: &Engine, view: u64, count: u32) -> Vec<Vec<(String, &'static str)>> {
    let viewport = engine.viewport(view, 0, count).expect("a viewport");
    let roles = drift_kernel::roles();
    viewport
        .lines
        .iter()
        .map(|line| {
            let units: Vec<u16> = viewport.text(line).encode_utf16().collect();
            viewport
                .styles(line)
                .iter()
                .map(|style| {
                    let piece =
                        String::from_utf16(&units[style.start as usize..style.end as usize])
                            .expect("styles end between characters");
                    (piece, roles[style.role as usize])
                })
                .collect()
        })
        .collect()
}

fn named<'a>(colors: &'a [(String, &'static str)]) -> Vec<(&'a str, &'static str)> {
    colors
        .iter()
        .map(|(text, role)| (text.as_str(), *role))
        .collect()
}

#[test]
fn a_python_file_comes_with_its_colors() {
    let mut engine = engine();
    let file = Scratch::new("tool.py", "import os\n\n# say it\nprint(\"hi\", 42)\n");
    let view = file.open(&mut engine);
    let lines = colors(&engine, view, 4);
    assert_eq!(
        named(&lines[0]),
        vec![("import", "keyword"), ("os", "variable")]
    );
    assert_eq!(named(&lines[1]), vec![]);
    assert_eq!(named(&lines[2]), vec![("# say it", "comment")]);
    assert_eq!(
        named(&lines[3]),
        vec![
            ("print", "function"),
            ("\"hi\"", "string"),
            ("42", "number")
        ]
    );
    assert!(
        !engine.viewport(view, 0, 4).unwrap().pending,
        "a small file is parsed by the time it is shown"
    );
}

#[test]
fn a_document_says_what_language_it_is_in() {
    let mut engine = engine();
    let file = Scratch::new("tool.py", "x = 1\n");
    let view = file.open(&mut engine);
    let info = run(&mut engine, "doc.info", json!({"view": view}));
    assert_eq!(info["language"], json!("python"));
    assert_eq!(info["language_title"], json!("Python"));

    let plain = Scratch::new("notes.xyz", "x = 1\n");
    let view = plain.open(&mut engine);
    let info = run(&mut engine, "doc.info", json!({"view": view}));
    assert_eq!(info["language"], Value::Null);
    assert_eq!(info["language_title"], Value::Null);
}

#[test]
fn a_script_with_no_extension_is_known_by_its_first_line() {
    let mut engine = engine();
    let file = Scratch::new("tool", "#!/usr/bin/env python3\nimport os\n");
    let view = file.open(&mut engine);
    assert_eq!(
        run(&mut engine, "doc.info", json!({"view": view}))["language"],
        json!("python")
    );
    assert_eq!(
        named(&colors(&engine, view, 2)[1]),
        vec![("import", "keyword"), ("os", "variable")]
    );
}

#[test]
fn a_file_no_pack_knows_still_gets_the_colors_any_text_has() {
    let mut engine = engine();
    let file = Scratch::new(
        "notes.xyz",
        "total = add(\"a b\", 42) # sum\nlist[0] // done\n",
    );
    let view = file.open(&mut engine);
    let lines = colors(&engine, view, 2);
    assert_eq!(
        named(&lines[0]),
        vec![
            ("(", "punctuation"),
            ("\"a b\"", "string"),
            ("42", "number"),
            (")", "punctuation"),
            ("# sum", "comment"),
        ]
    );
    assert_eq!(
        named(&lines[1]),
        vec![
            ("[", "punctuation"),
            ("0", "number"),
            ("]", "punctuation"),
            ("// done", "comment"),
        ]
    );
}

#[test]
fn columns_count_utf16_units_like_the_rest_of_a_line() {
    let mut engine = engine();
    // An e with an acute is one unit and two bytes; the clef is two
    // units and four bytes.
    let file = Scratch::new("tool.py", "x = \"\u{e9}\u{1d11e}\" + 1\n");
    let view = file.open(&mut engine);
    let viewport = engine.viewport(view, 0, 1).unwrap();
    let styles: Vec<(u32, u32, u8)> = viewport
        .styles(&viewport.lines[0])
        .iter()
        .map(|style| (style.start, style.end, style.role))
        .collect();
    let role = |name: &str| {
        drift_kernel::roles()
            .iter()
            .position(|known| *known == name)
            .unwrap() as u8
    };
    assert_eq!(
        styles,
        vec![
            (0, 1, role("variable")),
            (2, 3, role("operator")),
            (4, 9, role("string")),
            (10, 11, role("operator")),
            (12, 13, role("number")),
        ]
    );
}

#[test]
fn typing_changes_the_colors_at_once() {
    let mut engine = engine();
    let file = Scratch::new("tool.py", "import os\nx = 1\n");
    let view = file.open(&mut engine);
    run(
        &mut engine,
        "edit.insert",
        json!({"view": view, "text": "# "}),
    );
    let lines = colors(&engine, view, 2);
    assert_eq!(named(&lines[0]), vec![("# import os", "comment")]);
    assert_eq!(
        named(&lines[1]),
        vec![("x", "variable"), ("=", "operator"), ("1", "number")]
    );
    assert!(!engine.viewport(view, 0, 2).unwrap().pending);

    run(&mut engine, "edit.undo", json!({"view": view}));
    assert_eq!(
        named(&colors(&engine, view, 1)[0]),
        vec![("import", "keyword"), ("os", "variable")]
    );
}

#[test]
fn every_view_of_a_document_sees_the_same_colors() {
    let mut engine = engine();
    let file = Scratch::new("tool.py", "import os\n");
    let view = file.open(&mut engine);
    let other = run(&mut engine, "view.open", json!({"view": view}))["view"]
        .as_u64()
        .unwrap();
    assert_eq!(colors(&engine, view, 1), colors(&engine, other, 1));
    assert!(!colors(&engine, other, 1)[0].is_empty());
}

#[test]
fn a_new_document_has_no_language_until_it_is_given_one() {
    let mut engine = engine();
    let view = run(&mut engine, "doc.new", json!({"text": "import os\n"}))["view"]
        .as_u64()
        .unwrap();
    assert_eq!(
        run(&mut engine, "doc.info", json!({"view": view}))["language"],
        Value::Null
    );
    assert_eq!(named(&colors(&engine, view, 1)[0]), vec![]);

    let info = run(
        &mut engine,
        "doc.set_language",
        json!({"view": view, "language": "python"}),
    );
    assert_eq!(info["language"], json!("python"));
    assert_eq!(
        named(&colors(&engine, view, 1)[0]),
        vec![("import", "keyword"), ("os", "variable")]
    );

    run(
        &mut engine,
        "doc.set_language",
        json!({"view": view, "language": null}),
    );
    assert_eq!(named(&colors(&engine, view, 1)[0]), vec![]);
}

#[test]
fn a_language_nobody_has_is_refused() {
    let mut engine = engine();
    let view = run(&mut engine, "doc.new", json!({}))["view"]
        .as_u64()
        .unwrap();
    let error = engine
        .run(
            "doc.set_language",
            json!({"view": view, "language": "klingon"}),
        )
        .expect_err("there is no such pack");
    assert_eq!(error.code, "no_such_language");
}

#[test]
fn a_new_document_that_begins_like_a_script_is_one() {
    let mut engine = engine();
    let view = run(
        &mut engine,
        "doc.new",
        json!({"text": "#!/usr/bin/env python3\nimport os\n"}),
    )["view"]
        .as_u64()
        .unwrap();
    assert_eq!(
        run(&mut engine, "doc.info", json!({"view": view}))["language"],
        json!("python")
    );
}

#[test]
fn saving_under_a_name_gives_a_document_that_name_s_language() {
    let mut engine = engine();
    let view = run(&mut engine, "doc.new", json!({"text": "import os\n"}))["view"]
        .as_u64()
        .unwrap();
    let place = Scratch::new("placeholder", "");
    let path = place.0.with_file_name("saved.py");
    run(&mut engine, "doc.save", json!({"view": view, "path": path}));
    assert_eq!(
        run(&mut engine, "doc.info", json!({"view": view}))["language"],
        json!("python")
    );
    assert_eq!(
        named(&colors(&engine, view, 1)[0]),
        vec![("import", "keyword"), ("os", "variable")]
    );
}

#[test]
fn a_new_document_can_be_told_what_file_its_text_is_like() {
    // How a preview shows a file it was handed the text of: the
    // language its name gives it, and no file.
    let mut engine = engine();
    let rust = run(
        &mut engine,
        "doc.new",
        json!({"text": "fn main() {}\n", "like": "/somewhere/main.rs"}),
    );
    assert_eq!(rust["language"], json!("rust"));
    assert_eq!(rust["path"], json!(null), "it is still no file");
    assert_eq!(rust["name"], json!("untitled"));
    let view = rust["view"].as_u64().unwrap();
    run(&mut engine, "syntax.wait", json!({"view": view}));
    assert_eq!(
        named(&colors(&engine, view, 1)[0])[..2],
        [("fn", "keyword"), ("main", "function")]
    );
    // By its whole name too, and by how it begins when its name says
    // nothing.
    let make = run(
        &mut engine,
        "doc.new",
        json!({"text": "all:\n", "like": "Makefile"}),
    );
    assert_eq!(make["language"], json!("make"));
    let script = run(
        &mut engine,
        "doc.new",
        json!({"text": "#!/usr/bin/env python3\n", "like": "tool"}),
    );
    assert_eq!(script["language"], json!("python"));
    let unknown = run(
        &mut engine,
        "doc.new",
        json!({"text": "words\n", "like": "notes.unknown"}),
    );
    assert_eq!(unknown["language"], json!(null));
}

#[test]
fn a_file_s_own_name_outranks_what_its_text_was_said_to_be_like() {
    let mut engine = engine();
    let view = run(
        &mut engine,
        "doc.new",
        json!({"text": "import os\n", "like": "main.rs"}),
    )["view"]
        .as_u64()
        .unwrap();
    let place = Scratch::new("placeholder", "");
    let path = place.0.with_file_name("saved.py");
    run(&mut engine, "doc.save", json!({"view": view, "path": path}));
    assert_eq!(
        run(&mut engine, "doc.info", json!({"view": view}))["language"],
        json!("python")
    );
}

#[test]
fn a_language_that_was_chosen_survives_saving_under_another_name() {
    let mut engine = engine();
    let view = run(&mut engine, "doc.new", json!({"text": "import os\n"}))["view"]
        .as_u64()
        .unwrap();
    run(
        &mut engine,
        "doc.set_language",
        json!({"view": view, "language": "python"}),
    );
    let place = Scratch::new("placeholder", "");
    let path = place.0.with_file_name("saved.xyz");
    run(&mut engine, "doc.save", json!({"view": view, "path": path}));
    assert_eq!(
        run(&mut engine, "doc.info", json!({"view": view}))["language"],
        json!("python")
    );
}

#[test]
fn a_line_too_long_to_hand_over_has_no_colors() {
    let mut engine = engine();
    let long = format!("x = \"{}\"\nimport os\n", "a".repeat(MAX_LINE_BYTES));
    let file = Scratch::new("tool.py", &long);
    let view = file.open(&mut engine);
    let viewport = engine.viewport(view, 0, 2).unwrap();
    assert!(viewport.lines[0].long);
    assert!(viewport.styles(&viewport.lines[0]).is_empty());
    assert_eq!(
        named(&colors(&engine, view, 2)[1]),
        vec![("import", "keyword"), ("os", "variable")]
    );
}

#[test]
fn a_large_file_is_parsed_apart_and_shown_meanwhile() {
    let mut engine = engine();
    // Well past what is parsed before the file is shown.
    let source = "import os\nprint(\"hi\", 42)\n".repeat(40_000);
    assert!(source.len() > drift_kernel::PARSE_NOW_BYTES);
    let file = Scratch::new("big.py", &source);
    let view = file.open(&mut engine);

    // Shown at once, colored or not, and it says more is coming.
    let first = engine.viewport(view, 0, 2).unwrap();
    assert_eq!(first.text(&first.lines[0]), "import os");
    if first.pending {
        // Typing does not wait for it either.
        run(
            &mut engine,
            "edit.insert",
            json!({"view": view, "text": "# "}),
        );
    } else {
        run(
            &mut engine,
            "edit.insert",
            json!({"view": view, "text": "# "}),
        );
    }

    assert_eq!(
        run(&mut engine, "syntax.wait", json!({"view": view})),
        json!({"pending": false})
    );
    let after = engine.viewport(view, 0, 2).unwrap();
    assert!(!after.pending);
    let lines = colors(&engine, view, 2);
    assert_eq!(named(&lines[0]), vec![("# import os", "comment")]);
    assert_eq!(
        named(&lines[1]),
        vec![
            ("print", "function"),
            ("\"hi\"", "string"),
            ("42", "number")
        ]
    );
}

#[test]
fn an_engine_told_of_no_packs_gives_generic_colors_until_it_is() {
    let mut engine = Engine::new();
    let file = Scratch::new("tool.py", "import os # x\n");
    let view = file.open(&mut engine);
    assert_eq!(
        run(&mut engine, "doc.info", json!({"view": view}))["language"],
        Value::Null
    );
    assert_eq!(
        named(&colors(&engine, view, 1)[0]),
        vec![("# x", "comment")]
    );

    // Told where the packs are, the documents already open get theirs.
    run(
        &mut engine,
        "syntax.configure",
        json!({"packs": root().join("packs"), "grammars": root().join("build/grammars")}),
    );
    assert_eq!(
        run(&mut engine, "doc.info", json!({"view": view}))["language"],
        json!("python")
    );
    assert_eq!(
        named(&colors(&engine, view, 1)[0]),
        vec![
            ("import", "keyword"),
            ("os", "variable"),
            ("# x", "comment")
        ]
    );
}

#[test]
fn the_roles_have_names_in_the_order_of_their_numbers() {
    let mut engine = Engine::new();
    let roles = run(&mut engine, "syntax.roles", json!({}));
    let names: Vec<&str> = roles["roles"]
        .as_array()
        .unwrap()
        .iter()
        .map(|name| name.as_str().unwrap())
        .collect();
    assert_eq!(names, drift_kernel::roles());
    assert_eq!(
        &names[..5],
        ["plain", "keyword", "string", "number", "comment"]
    );
}

#[test]
fn the_languages_there_are_can_be_listed() {
    let mut engine = engine();
    let listed = run(&mut engine, "syntax.languages", json!({}));
    let python = listed["languages"]
        .as_array()
        .unwrap()
        .iter()
        .find(|language| language["name"] == json!("python"))
        .expect("python is listed");
    assert_eq!(python["title"], json!("Python"));
    // A pack that no file is by itself is not offered.
    let names: Vec<&str> = listed["languages"]
        .as_array()
        .unwrap()
        .iter()
        .map(|language| language["name"].as_str().unwrap())
        .collect();
    assert!(names.contains(&"markdown"));
    assert!(!names.contains(&"markdown_inline"), "{names:?}");
}

#[test]
fn a_language_inside_another_is_colored_as_itself() {
    let mut engine = engine();
    let file = Scratch::new(
        "notes.md",
        "# Title\n\n```python\nimport os\n```\n\nSome *text*.\n",
    );
    let view = file.open(&mut engine);
    let lines = colors(&engine, view, 7);
    assert_eq!(
        named(&lines[0]),
        vec![("#", "operator"), ("Title", "heading")]
    );
    assert_eq!(
        named(&lines[3]),
        vec![("import", "keyword"), ("os", "variable")],
        "the code in the fence is Python"
    );
    assert_eq!(
        named(&lines[6]),
        vec![
            ("*", "punctuation"),
            ("text", "emphasis"),
            ("*", "punctuation")
        ]
    );
}

#[test]
fn a_pack_that_cannot_be_loaded_is_reported_and_its_files_get_generic_colors() {
    let mut engine = Engine::new();
    run(
        &mut engine,
        "syntax.configure",
        json!({"packs": root().join("packs"), "grammars": root().join("build/no-grammars-here")}),
    );
    let file = Scratch::new("tool.py", "import os # x\n");
    let view = file.open(&mut engine);
    assert_eq!(
        run(&mut engine, "doc.info", json!({"view": view}))["language"],
        json!("python"),
        "it is still a Python file"
    );
    assert_eq!(
        named(&colors(&engine, view, 1)[0]),
        vec![("# x", "comment")]
    );
    let problems = run(&mut engine, "syntax.problems", json!({}));
    let problems = problems["problems"].as_array().unwrap();
    assert_eq!(problems.len(), 1, "{problems:?}");
    assert!(
        problems[0]
            .as_str()
            .unwrap()
            .starts_with("python: its grammar is not built")
    );
    assert_eq!(
        run(&mut engine, "syntax.problems", json!({}))["problems"],
        json!([]),
        "said once"
    );
}

#[test]
fn a_fence_can_name_its_language_by_any_name_a_pack_answers_to() {
    let mut engine = engine();
    let file = Scratch::new(
        "fences.md",
        "```cpp\nint x;\n```\n\n```python3\nimport os\n```\n\n```golang\npackage main\n```\n",
    );
    let view = file.open(&mut engine);
    let lines = colors(&engine, view, 11);
    assert_eq!(
        named(&lines[1]),
        vec![("int", "type"), ("x", "variable"), (";", "punctuation")],
        "C++ inherits C syntax"
    );
    assert_eq!(
        named(&lines[5]),
        vec![("import", "keyword"), ("os", "variable")],
        "python3 is Python"
    );
    assert_eq!(
        named(&lines[9]),
        vec![("package", "keyword")],
        "golang is Go"
    );
}

#[test]
fn the_languages_say_every_name_they_answer_to() {
    let mut engine = engine();
    let listed = run(&mut engine, "syntax.languages", json!({}));
    let names_of = |pack: &str| -> Vec<String> {
        let language = listed["languages"]
            .as_array()
            .unwrap()
            .iter()
            .find(|language| language["name"] == json!(pack))
            .unwrap_or_else(|| panic!("{pack} is listed"));
        serde_json::from_value(language["names"].clone()).unwrap()
    };
    let c = names_of("c");
    assert!(c.contains(&"h".to_string()), "{c:?}");
    let cpp = names_of("cpp");
    for name in ["cpp", "c++", "cc", "cxx", "hpp"] {
        assert!(!c.contains(&name.to_string()), "{c:?}");
        assert!(cpp.contains(&name.to_string()), "{cpp:?}");
    }
    let python = names_of("python");
    for name in ["python", "py", "python3"] {
        assert!(python.contains(&name.to_string()), "{name}: {python:?}");
    }
}
