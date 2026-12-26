//! What a language server knows, as it shows in the text: what it found
//! wrong, as marks on the lines; and what it says each name is, as
//! colors over the ones the grammar gave.
//!
//! The server is the scripted one. The language is Python, from a pack
//! made for the test with the repository's grammar and queries, so
//! these need the packs' grammars built: `make grammars`.

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use drift_kernel::{Engine, MARK_ERROR, MARK_HINT, MARK_INFO, MARK_WARNING};
use serde_json::{Value, json};

const FAKE: &str = env!("CARGO_BIN_EXE_drift-fake-lsp");

fn run(engine: &mut Engine, name: &str, args: Value) -> Value {
    engine
        .run(name, args)
        .unwrap_or_else(|error| panic!("{name} failed: {error:?}"))
}

fn repository() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

static NEXT: AtomicUsize = AtomicUsize::new(0);

/// A folder with one Python file in it, a Python pack that names the
/// scripted server, and the server's script. Gone when this is dropped.
struct Project {
    top: PathBuf,
}

impl Project {
    fn new(script: &Value, text: &str) -> Self {
        let made = std::env::temp_dir().join(format!(
            "drift-kernel-lsp-paint-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = fs::remove_dir_all(&made);
        fs::create_dir_all(made.join("proj")).unwrap();
        let top = drift_buffer::file::real_path(&made).unwrap();
        fs::write(top.join("proj/a.py"), text).unwrap();
        fs::write(top.join("script.json"), script.to_string()).unwrap();
        // The repository's Python, with another server.
        let pack = top.join("packs/python");
        fs::create_dir_all(pack.join("queries")).unwrap();
        for query in fs::read_dir(repository().join("packs/python/queries")).unwrap() {
            let query = query.unwrap();
            fs::copy(query.path(), pack.join("queries").join(query.file_name())).unwrap();
        }
        fs::write(
            pack.join("language.toml"),
            format!(
                "name = \"python\"\ntitle = \"Python\"\n\n[detect]\nextensions = [\"py\"]\n\n[[lsp.servers]]\nname = \"fake\"\ncommand = [{:?}, {:?}]\n\n[grammar]\nsource = \"the repository's\"\nrev = \"as built\"\n",
                FAKE,
                top.join("script.json").to_string_lossy()
            ),
        )
        .unwrap();
        Self { top }
    }

    /// An engine with the file open and shown to the server: the
    /// document and its view.
    fn open(&self) -> (Engine, u64, u64) {
        let mut engine = Engine::new();
        let told = run(
            &mut engine,
            "syntax.configure",
            json!({"packs": self.top.join("packs"), "grammars": repository().join("build/grammars")}),
        );
        assert_eq!(told["problems"], json!([]), "{told}");
        let info = run(
            &mut engine,
            "doc.open",
            json!({"path": self.top.join("proj/a.py")}),
        );
        assert_eq!(info["language"], "python");
        let (doc, view) = (info["id"].as_u64().unwrap(), info["view"].as_u64().unwrap());
        let shown = run(&mut engine, "lsp.open", json!({"doc": doc}));
        assert_eq!(shown["server"]["name"], "fake", "{shown}");
        run(&mut engine, "syntax.wait", json!({"doc": doc}));
        (engine, doc, view)
    }
}

impl Drop for Project {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.top);
    }
}

/// Waits, up to two seconds, for there to have been an event of each
/// of `kinds` (`diagnostics`, `tokens`, `running`).
fn wait_for(engine: &mut Engine, kinds: &[&str]) {
    let deadline = Instant::now() + Duration::from_secs(2);
    let mut seen: Vec<Value> = Vec::new();
    loop {
        let has = |kind: &str| {
            seen.iter().any(|event| {
                event["type"] == kind || (kind == "running" && event["state"] == "running")
            })
        };
        if kinds.iter().all(|kind| has(kind)) {
            return;
        }
        let left = deadline.saturating_duration_since(Instant::now());
        assert!(
            !left.is_zero(),
            "{kinds:?} never all came; what did: {seen:?}"
        );
        let waited = run(
            engine,
            "lsp.wait",
            json!({"timeout_ms": left.as_millis() as u64}),
        );
        seen.extend(waited["events"].as_array().cloned().unwrap_or_default());
    }
}

fn range(line: u64, column: u64, end_line: u64, end_column: u64) -> Value {
    json!({
        "start": {"line": line, "character": column},
        "end": {"line": end_line, "character": end_column},
    })
}

/// The marks of the kinds a server's findings have, on each of the
/// first `count` lines: where each starts and ends, and its kind.
fn problems_marked(engine: &Engine, view: u64, count: u32) -> Vec<Vec<(u32, u32, u8)>> {
    let viewport = engine.viewport(view, 0, count).expect("a viewport");
    viewport
        .lines
        .iter()
        .map(|line| {
            viewport
                .marks(line)
                .iter()
                .filter(|mark| (MARK_ERROR..=MARK_HINT).contains(&mark.kind))
                .map(|mark| (mark.start, mark.end, mark.kind))
                .collect()
        })
        .collect()
}

/// What each colored stretch of line `line` is: its text and its
/// role's name.
fn colors(engine: &Engine, view: u64, line: usize) -> Vec<(String, &'static str)> {
    let viewport = engine.viewport(view, 0, 50).expect("a viewport");
    let roles = drift_kernel::roles();
    let line = &viewport.lines[line];
    let units: Vec<u16> = viewport.text(line).encode_utf16().collect();
    viewport
        .styles(line)
        .iter()
        .map(|style| {
            (
                String::from_utf16(&units[style.start as usize..style.end as usize]).unwrap(),
                roles[style.role as usize],
            )
        })
        .collect()
}

/// The role `word` has on line `line`, if all of it has one role.
fn role_of(engine: &Engine, view: u64, line: usize, word: &str) -> Option<&'static str> {
    colors(engine, view, line)
        .into_iter()
        .find(|(text, _)| text == word)
        .map(|(_, role)| role)
}

fn publishing(diagnostics: Value) -> Value {
    json!({"after": {"textDocument/didOpen": [{"notify": "textDocument/publishDiagnostics", "params": {
        "uri": "$uri", "version": "$version", "diagnostics": diagnostics,
    }}]}})
}

const TEXT: &str = "total = 1\nprint(totl)\nvalue = total\n";

// MARK: What is wrong

#[test]
fn what_is_wrong_is_marked_on_its_text_by_how_bad_it_is() {
    let project = Project::new(
        &publishing(json!([
            {"range": range(1, 6, 1, 10), "severity": 1, "message": "undefined"},
            {"range": range(0, 0, 0, 5), "severity": 2, "message": "unused"},
            {"range": range(2, 0, 2, 5), "severity": 3, "message": "note"},
            {"range": range(2, 8, 2, 13), "severity": 4, "message": "could be shorter"},
        ])),
        TEXT,
    );
    let (mut engine, _, view) = project.open();
    wait_for(&mut engine, &["diagnostics"]);
    assert_eq!(
        problems_marked(&engine, view, 3),
        vec![
            vec![(0, 5, MARK_WARNING)],
            vec![(6, 10, MARK_ERROR)],
            vec![(0, 5, MARK_INFO), (8, 13, MARK_HINT)],
        ]
    );
}

#[test]
fn the_marks_move_with_the_text_and_go_when_the_server_says_nothing_is_wrong() {
    let mut script = publishing(json!([
        {"range": range(1, 6, 1, 10), "severity": 1, "message": "undefined"},
    ]));
    script["after"]["textDocument/didChange"] = json!([{"notify": "textDocument/publishDiagnostics", "params": {
        "uri": "$uri", "version": "$version", "diagnostics": [],
    }}]);
    let project = Project::new(&script, TEXT);
    let (mut engine, _, view) = project.open();
    wait_for(&mut engine, &["diagnostics"]);
    run(
        &mut engine,
        "edit.insert",
        json!({"view": view, "text": "# first\n"}),
    );
    // Before the server has heard of the change.
    assert_eq!(
        problems_marked(&engine, view, 4),
        vec![vec![], vec![], vec![(6, 10, MARK_ERROR)], vec![]]
    );
    wait_for(&mut engine, &["diagnostics"]);
    assert_eq!(
        problems_marked(&engine, view, 4),
        vec![vec![], vec![], vec![], vec![]]
    );
}

#[test]
fn something_wrong_across_lines_is_marked_on_each_and_does_not_hide_what_else_is_there() {
    let project = Project::new(
        &publishing(json!([
            // From `= 1` on the first line to `print` on the second.
            {"range": range(0, 6, 1, 5), "severity": 2, "message": "long"},
            {"range": range(0, 8, 0, 9), "severity": 1, "message": "inside it"},
            {"range": range(1, 6, 1, 10), "severity": 1, "message": "after it"},
        ])),
        TEXT,
    );
    let (mut engine, _, view) = project.open();
    wait_for(&mut engine, &["diagnostics"]);
    assert_eq!(
        problems_marked(&engine, view, 2),
        vec![
            vec![(6, 9, MARK_WARNING), (8, 9, MARK_ERROR)],
            vec![(0, 5, MARK_WARNING), (6, 10, MARK_ERROR)],
        ]
    );
}

#[test]
fn something_wrong_at_a_place_with_no_width_is_marked_on_the_character_there() {
    let project = Project::new(
        &publishing(json!([
            // Before `=` on the first line.
            {"range": range(0, 6, 0, 6), "severity": 1, "message": "here"},
            // At the end of the second: nothing after it to mark, so
            // the character before.
            {"range": range(1, 11, 1, 11), "severity": 1, "message": "expected something"},
        ])),
        TEXT,
    );
    let (mut engine, _, view) = project.open();
    wait_for(&mut engine, &["diagnostics"]);
    assert_eq!(
        problems_marked(&engine, view, 2),
        vec![vec![(6, 7, MARK_ERROR)], vec![(10, 11, MARK_ERROR)]]
    );
}

// MARK: What each name is

/// A script whose server says it gives tokens, and gives `data` for
/// the first asking and `again` for every one after.
fn with_tokens(data: Value, again: Value) -> Value {
    json!({
        "capabilities": {"semanticTokensProvider": {
            "legend": {
                "tokenTypes": ["function", "parameter", "class", "variable", "property"],
                "tokenModifiers": ["readonly"],
            },
            "full": true,
        }},
        "replies": {"textDocument/semanticTokens/full": [{"result": {"data": data}}, {"result": {"data": again}}]},
    })
}

/// Lines: 0 `def run(job):`, 1 `    job.go()`, 2 `Limit = 3`.
const CODE: &str = "def run(job):\n    job.go()\nLimit = 3\n";

#[test]
fn what_a_server_says_a_name_is_colors_it_over_what_the_grammar_said() {
    // `job` where it is declared and where it is used, as a class (not
    // what it is, but not what the grammar would say either); `Limit`
    // as a variable that is not to be changed.
    let data = json!([0, 8, 3, 2, 0, 1, 4, 3, 2, 0, 1, 0, 5, 3, 1]);
    let project = Project::new(&with_tokens(data.clone(), data), CODE);
    let (mut engine, _, view) = project.open();
    // As the grammar has it.
    assert_eq!(role_of(&engine, view, 0, "def"), Some("keyword"));
    assert_eq!(role_of(&engine, view, 0, "run"), Some("function"));
    let before = role_of(&engine, view, 0, "job");
    assert_ne!(before, Some("type"));
    wait_for(&mut engine, &["tokens"]);
    assert_eq!(role_of(&engine, view, 0, "job"), Some("type"));
    assert_eq!(role_of(&engine, view, 1, "job"), Some("type"));
    assert_eq!(role_of(&engine, view, 2, "Limit"), Some("constant"));
    // What the server said nothing of is as it was.
    assert_eq!(role_of(&engine, view, 0, "def"), Some("keyword"));
    assert_eq!(role_of(&engine, view, 0, "run"), Some("function"));
    assert_eq!(role_of(&engine, view, 2, "3"), Some("number"));
}

#[test]
fn what_a_server_calls_a_parameter_is_one() {
    // `run` as a parameter (token type 1), which the grammar would
    // never say of it; and `Limit` as a parameter that is not to be
    // changed, which is a constant like any other name that is not.
    let data = json!([0, 4, 3, 1, 0, 2, 0, 5, 1, 1]);
    let project = Project::new(&with_tokens(data.clone(), data), CODE);
    let (mut engine, _, view) = project.open();
    assert_eq!(role_of(&engine, view, 0, "run"), Some("function"));
    wait_for(&mut engine, &["tokens"]);
    assert_eq!(role_of(&engine, view, 0, "run"), Some("parameter"));
    assert_eq!(role_of(&engine, view, 2, "Limit"), Some("constant"));
}

#[test]
fn a_names_color_stays_on_it_as_text_is_typed_and_is_asked_for_again() {
    let first = json!([0, 8, 3, 2, 0]);
    // After the change: the same name, a line further down.
    let second = json!([1, 8, 3, 2, 0, 1, 4, 3, 2, 0]);
    let project = Project::new(&with_tokens(first, second), CODE);
    let (mut engine, _, view) = project.open();
    wait_for(&mut engine, &["tokens"]);
    assert_eq!(role_of(&engine, view, 0, "job"), Some("type"));
    assert_ne!(role_of(&engine, view, 1, "job"), Some("type"));
    run(
        &mut engine,
        "edit.insert",
        json!({"view": view, "text": "# top\n"}),
    );
    // At once, before the server has been asked again.
    assert_eq!(role_of(&engine, view, 1, "job"), Some("type"));
    // And then as the server says of the new text.
    wait_for(&mut engine, &["tokens"]);
    assert_eq!(role_of(&engine, view, 1, "job"), Some("type"));
    assert_eq!(role_of(&engine, view, 2, "job"), Some("type"));
}

#[test]
fn a_server_that_gives_no_tokens_is_not_asked_for_any() {
    let project = Project::new(&json!({"capabilities": {}}), CODE);
    let log = project.top.join("log.jsonl");
    fs::write(
        project.top.join("script.json"),
        json!({"log": log, "capabilities": {}}).to_string(),
    )
    .unwrap();
    let (mut engine, _, view) = project.open();
    wait_for(&mut engine, &["running"]);
    run(
        &mut engine,
        "edit.insert",
        json!({"view": view, "text": "x"}),
    );
    run(&mut engine, "lsp.poll", json!({}));
    let deadline = Instant::now() + Duration::from_secs(2);
    let sent = loop {
        let sent = fs::read_to_string(&log).unwrap_or_default();
        if sent.contains("textDocument/didChange") || Instant::now() >= deadline {
            break sent;
        }
        std::thread::sleep(Duration::from_millis(5));
    };
    assert!(sent.contains("textDocument/didChange"), "{sent}");
    assert!(!sent.contains("textDocument/semanticTokens/full"), "{sent}");
}

#[test]
fn text_read_again_from_disk_keeps_none_of_the_old_colors_or_marks() {
    let mut script = with_tokens(json!([0, 8, 3, 2, 0]), json!([]));
    script["after"] = publishing(json!([
        {"range": range(0, 4, 0, 7), "severity": 1, "message": "wrong"},
    ]))["after"]
        .clone();
    let project = Project::new(&script, CODE);
    let (mut engine, doc, view) = project.open();
    wait_for(&mut engine, &["tokens", "diagnostics"]);
    // Both were there to lose.
    assert_eq!(role_of(&engine, view, 0, "job"), Some("type"));
    assert_eq!(
        problems_marked(&engine, view, 1),
        vec![vec![(4, 7, MARK_ERROR)]]
    );
    fs::write(project.top.join("proj/a.py"), "def other(job):\n    pass\n").unwrap();
    run(&mut engine, "doc.reload", json!({"doc": doc}));
    run(&mut engine, "syntax.wait", json!({"doc": doc}));
    assert_ne!(role_of(&engine, view, 0, "job"), Some("type"));
    assert_eq!(problems_marked(&engine, view, 2), vec![vec![], vec![]]);
}
