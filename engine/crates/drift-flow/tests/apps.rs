//! What M9 is for: in small apps written to be wrong, every way from
//! a request to SQL, a shell, a file's path, and a template is found;
//! in the same apps with those calls taken out, none is; and what is
//! found can be written out as SARIF. The apps are in `tests/apps`,
//! read by the catalogs the packs really have.

mod common;

use std::fs;
use std::path::{Path, PathBuf};

use common::{languages, lines, root};
use drift_flow::{Bounds, Catalogs, File, Found, Readers, markdown, paths, sarif};

/// Every file under `folder`, in order of path.
fn under(folder: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut entries: Vec<PathBuf> = fs::read_dir(folder)
        .unwrap_or_else(|why| panic!("{}: {why}", folder.display()))
        .flatten()
        .map(|entry| entry.path())
        .collect();
    entries.sort();
    for entry in entries {
        if entry.is_dir() {
            found.extend(under(&entry));
        } else {
            found.push(entry);
        }
    }
    found
}

/// The fixture app `name`, read as the engine would read a folder.
fn read(name: &str) -> Vec<File> {
    let mut languages = languages();
    let (catalogs, problems) = Catalogs::load(languages.packs());
    assert!(problems.is_empty(), "{problems:?}");
    let mut readers = Readers::new(catalogs);
    let folder = root()
        .join("engine/crates/drift-flow/tests/apps")
        .join(name);
    let files: Vec<File> = under(&folder)
        .iter()
        .filter_map(|path| {
            let text = fs::read_to_string(path).expect("a fixture is text");
            let inside = path.strip_prefix(&folder).expect("it is under the folder");
            readers.read(&mut languages, &inside.to_string_lossy(), &text)
        })
        .collect();
    assert_eq!(readers.take_problems(), Vec::<String>::new());
    files
}

fn found(name: &str) -> Found {
    paths(&read(name), &Bounds::default())
}

fn told(name: &str) -> Vec<Vec<String>> {
    found(name).paths.iter().map(lines).collect()
}

#[test]
fn every_way_from_a_request_to_a_sink_in_the_flask_app_is_found() {
    assert_eq!(
        told("flask/vulnerable"),
        [
            vec![
                "source app.py:24 Flask request data in search_notes",
                "sink app.py:26 Template rendering in search_notes",
            ],
            vec![
                "source app.py:37 Flask request data in ping",
                "sink app.py:38 Command execution in ping",
            ],
            vec![
                "source app.py:18 Flask request data in list_notes",
                "calls notes_for at app.py:19 (imported)",
                "sink db.py:11 SQL execution in notes_for",
            ],
            vec![
                "source app.py:31 Flask request data in export",
                "calls export_report at app.py:32 (imported)",
                "sink reports.py:11 File path in export_report",
            ],
            vec![
                "source app.py:24 Flask request data in search_notes",
                "calls search at app.py:25 (imported)",
                "calls run at db.py:16 (in this file)",
                "sink db.py:21 SQL execution in run",
            ],
        ]
    );
}

#[test]
fn with_the_calls_taken_out_of_the_flask_app_nothing_is_found() {
    let files = read("flask/fixed");
    // It still reads its requests, and still has its queries: what is
    // gone is the way from one to the other.
    assert_eq!(
        files
            .iter()
            .map(|file| file.facts.sources.len())
            .sum::<usize>(),
        4
    );
    assert_eq!(
        files
            .iter()
            .map(|file| file.facts.sinks.len())
            .sum::<usize>(),
        2
    );
    let found = paths(&files, &Bounds::default());
    assert!(
        found.paths.is_empty(),
        "{:#?}",
        found.paths.iter().map(lines).collect::<Vec<_>>()
    );
    assert!(!found.truncated);
}

#[test]
fn every_way_from_a_request_to_a_sink_in_the_express_app_is_found() {
    assert_eq!(
        told("express/vulnerable"),
        [
            vec![
                "source server.js:26 Express request data in a function",
                "sink server.js:27 File path in a function",
            ],
            vec![
                "source server.js:31 Express request data in a function",
                "sink server.js:31 Command execution in a function",
            ],
            vec![
                "source server.js:16 Express request data in a function",
                "calls notesFor at server.js:17 (imported)",
                "sink db.js:7 SQL execution in notesFor",
            ],
            vec![
                "source server.js:21 Express request data in a function",
                "calls renderPage at server.js:22 (imported)",
                "sink views.js:5 Template rendering in renderPage",
            ],
            vec![
                "source server.js:22 Express request data in a function",
                "calls renderPage at server.js:22 (imported)",
                "sink views.js:5 Template rendering in renderPage",
            ],
            vec![
                "source server.js:21 Express request data in a function",
                "calls search at server.js:21 (imported)",
                "calls run at db.js:11 (in this file)",
                "encloses a function at db.js:15 (written inside)",
                "sink db.js:15 SQL execution in a function",
            ],
        ]
    );
}

#[test]
fn with_the_calls_taken_out_of_the_express_app_nothing_is_found() {
    let files = read("express/fixed");
    assert_eq!(
        files
            .iter()
            .map(|file| file.facts.sources.len())
            .sum::<usize>(),
        4
    );
    assert_eq!(
        files
            .iter()
            .map(|file| file.facts.sinks.len())
            .sum::<usize>(),
        2
    );
    let found = paths(&files, &Bounds::default());
    assert!(
        found.paths.is_empty(),
        "{:#?}",
        found.paths.iter().map(lines).collect::<Vec<_>>()
    );
}

/// The sources and the sinks read in the fixed app `name`, and that
/// no path is found between them.
fn nothing_is_found_in(name: &str, sources: usize, sinks: usize) {
    let files = read(name);
    // It still reads its requests, and still has its sinks: what is
    // gone is the way from one to the other.
    assert_eq!(
        files
            .iter()
            .map(|file| file.facts.sources.len())
            .sum::<usize>(),
        sources,
        "{name}"
    );
    assert_eq!(
        files
            .iter()
            .map(|file| file.facts.sinks.len())
            .sum::<usize>(),
        sinks,
        "{name}"
    );
    let found = paths(&files, &Bounds::default());
    assert!(
        found.paths.is_empty(),
        "{name}: {:#?}",
        found.paths.iter().map(lines).collect::<Vec<_>>()
    );
    assert!(!found.truncated, "{name}");
}

#[test]
fn every_way_from_a_request_to_a_sink_in_the_go_app_is_found() {
    assert_eq!(
        told("nethttp/vulnerable"),
        [
            vec![
                "source main.go:17 net/http request data in ping",
                "sink main.go:18 Command execution in ping",
            ],
            vec![
                "source main.go:28 net/http request data in greet",
                "sink main.go:30 Template rendering in greet",
            ],
            vec![
                "source main.go:12 net/http request data in listNotes",
                "calls notesFor at main.go:13 (the only one)",
                "sink db.go:8 SQL execution in notesFor",
            ],
            vec![
                "source main.go:23 net/http request data in export",
                "calls exportReport at main.go:24 (the only one)",
                "sink reports.go:10 File path in exportReport",
            ],
        ]
    );
}

#[test]
fn with_the_calls_taken_out_of_the_go_app_nothing_is_found() {
    nothing_is_found_in("nethttp/fixed", 4, 2);
}

#[test]
fn every_way_from_a_request_to_a_sink_in_the_rust_app_is_found() {
    assert_eq!(
        told("axum/vulnerable"),
        [
            vec![
                "source src/main.rs:28 Request extractor in ping",
                "sink src/main.rs:29 Command execution in ping",
            ],
            vec![
                "source src/main.rs:38 Request extractor in greet",
                "sink src/main.rs:39 Template rendering in greet",
            ],
            vec![
                "source src/main.rs:34 Request extractor in export",
                "calls export_report at src/main.rs:35 (the only one)",
                "sink src/reports.rs:6 File path in export_report",
            ],
            vec![
                "source src/main.rs:24 Request extractor in list_notes",
                "calls notes_for at src/main.rs:25 (the only one)",
                "calls run at src/db.rs:5 (in this file)",
                "sink src/db.rs:10 SQL execution in run",
            ],
        ]
    );
}

#[test]
fn with_the_calls_taken_out_of_the_rust_app_nothing_is_found() {
    nothing_is_found_in("axum/fixed", 4, 2);
}

#[test]
fn every_way_from_what_a_script_is_handed_to_a_shell_is_found() {
    // Flow follows calls, not values: `notify` is handed nothing, but
    // it is called after the script's arguments are read, and so is
    // in their reach.
    assert_eq!(
        told("script/vulnerable"),
        [
            vec![
                "source deploy.sh:11 What is typed in notify",
                "sink deploy.sh:12 Command execution in notify",
            ],
            vec![
                "source lib.sh:4 Command line in run_step",
                "sink lib.sh:4 Code evaluation in run_step",
            ],
            vec![
                "source deploy.sh:6 Command line in build",
                "calls run_step at deploy.sh:7 (the only one)",
                "sink lib.sh:4 Code evaluation in run_step",
            ],
            vec![
                "source deploy.sh:15 Command line in the file",
                "calls notify at deploy.sh:16 (in this file)",
                "sink deploy.sh:12 Command execution in notify",
            ],
            vec![
                "source deploy.sh:6 Command line in build",
                "returns to the file at deploy.sh:15 (in this file)",
                "calls notify at deploy.sh:16 (in this file)",
                "sink deploy.sh:12 Command execution in notify",
            ],
            vec![
                "source deploy.sh:15 Command line in the file",
                "calls build at deploy.sh:15 (in this file)",
                "calls run_step at deploy.sh:7 (the only one)",
                "sink lib.sh:4 Code evaluation in run_step",
            ],
        ]
    );
}

#[test]
fn with_the_calls_taken_out_of_the_script_nothing_is_found() {
    nothing_is_found_in("script/fixed", 3, 1);
}

#[test]
fn what_is_found_in_the_apps_is_written_out_as_sarif_and_as_a_report() {
    for (name, kinds) in [
        (
            "flask/vulnerable",
            ["flow/template", "flow/command", "flow/sql", "flow/path"],
        ),
        (
            "express/vulnerable",
            ["flow/path", "flow/command", "flow/sql", "flow/template"],
        ),
        (
            "nethttp/vulnerable",
            ["flow/command", "flow/template", "flow/sql", "flow/path"],
        ),
        (
            "axum/vulnerable",
            ["flow/command", "flow/template", "flow/path", "flow/sql"],
        ),
    ] {
        let found = found(name);
        let log = sarif(&found, Some("/work/app"), "0.0.1");
        let run = &log["runs"][0];
        let results = run["results"].as_array().expect("results");
        assert_eq!(
            results.len(),
            found.paths.len(),
            "{name}: a result to a path"
        );
        let rules: Vec<&str> = run["tool"]["driver"]["rules"]
            .as_array()
            .expect("rules")
            .iter()
            .map(|rule| rule["id"].as_str().expect("an id"))
            .collect();
        assert_eq!(rules, kinds, "{name}");
        for (result, path) in results.iter().zip(&found.paths) {
            let steps = result["codeFlows"][0]["threadFlows"][0]["locations"]
                .as_array()
                .expect("a flow");
            assert_eq!(
                steps.len(),
                path.hops.len() + 2,
                "{name}: the source, each hop, the sink"
            );
            let sink = &result["locations"][0]["physicalLocation"];
            assert_eq!(sink["artifactLocation"]["uri"], path.sink.file.as_str());
            assert_eq!(sink["region"]["startLine"], path.sink.at.line + 1);
        }
        let report = markdown(&found);
        assert!(
            report.starts_with(&format!(
                "# Flow: {} paths from sources to sinks\n",
                found.paths.len()
            )),
            "{name}"
        );
    }
    // And of the fixed ones, that there is nothing.
    for name in [
        "flask/fixed",
        "express/fixed",
        "nethttp/fixed",
        "axum/fixed",
    ] {
        let log = sarif(&found(name), None, "0.0.1");
        assert_eq!(
            log["runs"][0]["results"].as_array().map(Vec::len),
            Some(0),
            "{name}"
        );
    }
}

#[test]
fn a_file_is_read_by_the_catalog_of_its_language_or_not_at_all() {
    let mut languages = languages();
    let (catalogs, _) = Catalogs::load(languages.packs());
    let mut readers = Readers::new(catalogs);
    let python = readers
        .read(&mut languages, "a/b.py", "eval(input())\n")
        .expect("python has a catalog");
    assert_eq!(
        (python.path.as_str(), python.family.as_str()),
        ("a/b.py", "python")
    );
    assert_eq!(
        (python.facts.sources.len(), python.facts.sinks.len()),
        (1, 1)
    );
    // TypeScript is read by JavaScript's catalog, and is of its family.
    let typed = readers
        .read(
            &mut languages,
            "server.ts",
            "const run = (q: string): void => { pool.query(q); };\n",
        )
        .expect("typescript has a catalog");
    assert_eq!(typed.family, "javascript");
    assert_eq!(typed.facts.functions.len(), 1);
    assert_eq!(typed.facts.functions[0].name, "run");
    assert_eq!(typed.facts.sinks.len(), 1);
    let page = readers.read(
        &mut languages,
        "page.tsx",
        "const Page = () => <p>{eval(location.hash)}</p>;\n",
    );
    assert_eq!(
        page.map(|file| (
            file.family,
            file.facts.sources.len(),
            file.facts.sinks.len()
        )),
        Some(("javascript".to_string(), 1, 1))
    );
    // A language with no catalog, and a file of no language.
    assert_eq!(
        readers.read(&mut languages, "main.c", "int main(void) { return 0; }\n"),
        None
    );
    assert_eq!(readers.read(&mut languages, "notes", "just words\n"), None);
    // A file too large to be worth reading is not read.
    let large = format!("eval(input())\n{}", "x = 1\n".repeat(400_000));
    assert_eq!(readers.read(&mut languages, "large.py", &large), None);
    assert_eq!(readers.take_problems(), Vec::<String>::new());
    // Whether a file would be read can be told from its name, before
    // any of it is read.
    for (path, read) in [
        ("a/b.py", true),
        ("server.ts", true),
        ("page.tsx", true),
        ("x.mjs", true),
        ("main.rs", true),
        ("main.go", true),
        ("main.c", false),
        ("notes", false),
        ("README.md", false),
    ] {
        assert_eq!(readers.reads(&languages, path), read, "{path}");
    }
}

#[test]
fn a_rust_call_written_with_its_path_is_followed_by_its_last_name() {
    let mut languages = languages();
    let (catalogs, problems) = Catalogs::load(languages.packs());
    assert!(problems.is_empty(), "{problems:?}");
    let mut readers = Readers::new(catalogs);
    let files: Vec<File> = [
        (
            "main.rs",
            "fn main() {\n    let q = std::env::var(\"Q\").unwrap();\n    db::run(&q);\n}\n",
        ),
        (
            "db.rs",
            "pub fn run(q: &str) {\n    std::process::Command::new(q).status().unwrap();\n}\n",
        ),
    ]
    .iter()
    .filter_map(|(path, text)| readers.read(&mut languages, path, text))
    .collect();
    let found: Vec<Vec<String>> = paths(&files, &Bounds::default())
        .paths
        .iter()
        .map(lines)
        .collect();
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(
        found[0]
            .iter()
            .any(|line| line.starts_with("calls run at main.rs:3")),
        "{found:?}"
    );
}
