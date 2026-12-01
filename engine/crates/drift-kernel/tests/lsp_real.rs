//! Real language servers, in small projects made for the test: the
//! servers the repository's packs name, started the way the packs say,
//! asked where a name is defined, where it is used, and who calls it.
//!
//! A server that is not installed is not a failure: its test says so on
//! standard error and passes, because drift does not fetch servers and
//! neither do its tests. On the Mac this was written on, that is the
//! Python and TypeScript servers; the C and Swift ones come with Xcode.
//!
//! These need the packs' grammars built: `make grammars`.

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use drift_kernel::Engine;
use serde_json::{Value, json};

/// How long a real server is given: they index before they answer.
const PATIENCE: Duration = Duration::from_secs(90);

fn run(engine: &mut Engine, name: &str, args: Value) -> Value {
    engine
        .run(name, args)
        .unwrap_or_else(|error| panic!("{name} failed: {error:?}"))
}

fn repository() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

static NEXT: AtomicUsize = AtomicUsize::new(0);

/// A project on disk, an engine with its folder open, and one of its
/// files open and shown to its language's server.
struct Real {
    top: PathBuf,
    engine: Engine,
    doc: u64,
    view: u64,
    file: String,
    text: String,
}

impl Real {
    /// A project of `files` with `file` open. None, with a line saying
    /// so, if the server for its language is not installed.
    fn open(files: &[(&str, &str)], file: &str) -> Option<Self> {
        let made = std::env::temp_dir().join(format!(
            "drift-kernel-lsp-real-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = fs::remove_dir_all(&made);
        fs::create_dir_all(&made).unwrap();
        let top = fs::canonicalize(&made).unwrap();
        for (path, text) in files {
            let whole = top.join(path);
            fs::create_dir_all(whole.parent().unwrap()).unwrap();
            fs::write(whole, text).unwrap();
        }
        let mut engine = Engine::new();
        let told = run(
            &mut engine,
            "syntax.configure",
            json!({"packs": repository().join("packs"), "grammars": repository().join("build/grammars")}),
        );
        assert_eq!(told["problems"], json!([]), "{told}");
        run(
            &mut engine,
            "lsp.configure",
            json!({"timeout_ms": PATIENCE.as_millis() as u64}),
        );
        let opened = run(&mut engine, "workspace.open", json!({"path": top}));
        run(
            &mut engine,
            "workspace.wait",
            json!({"workspace": opened["id"]}),
        );
        let info = run(&mut engine, "doc.open", json!({"path": top.join(file)}));
        let (doc, view) = (info["id"].as_u64().unwrap(), info["view"].as_u64().unwrap());
        let shown = run(&mut engine, "lsp.open", json!({"doc": doc}));
        let text = files
            .iter()
            .find(|(path, _)| *path == file)
            .map(|(_, text)| (*text).to_owned())
            .unwrap();
        let real = Self {
            top,
            engine,
            doc,
            view,
            file: file.to_owned(),
            text,
        };
        if shown["server"].is_null() {
            eprintln!(
                "skipped: no server for {file} is installed ({})",
                shown["missing"]["install"]
                    .as_str()
                    .unwrap_or("no pack names one")
            );
            return None;
        }
        eprintln!("asking {} about {file}", shown["server"]["name"]);
        Some(real)
    }

    /// Where the occurrence numbered `which` (from 0) of `word` is in
    /// the open file: its line and column.
    fn place(&self, word: &str, which: usize) -> (u64, u64) {
        let at = self
            .text
            .match_indices(word)
            .nth(which)
            .unwrap_or_else(|| panic!("{word} is not in the file {} times", which + 1))
            .0;
        let before = &self.text[..at];
        let line = before.matches('\n').count();
        let column = before
            .rsplit('\n')
            .next()
            .unwrap_or("")
            .encode_utf16()
            .count();
        (line as u64, column as u64)
    }

    /// Every place `word` is in the open file, as an answer lists
    /// places: the file from the project's root, a line, and a column.
    fn places(&self, word: &str) -> Vec<(String, u64, u64)> {
        (0..self.text.matches(word).count())
            .map(|which| {
                let (line, column) = self.place(word, which);
                (self.file.clone(), line, column)
            })
            .collect()
    }

    /// Asks `command` with `args` and waits for the answer.
    fn ask(&mut self, command: &str, args: Value) -> Value {
        let asked = run(&mut self.engine, command, args);
        let request = asked["request"].as_u64().expect("a request");
        let waited = run(
            &mut self.engine,
            "lsp.wait",
            json!({"request": request, "timeout_ms": PATIENCE.as_millis() as u64}),
        );
        let answer = waited["events"]
            .as_array()
            .and_then(|events| {
                events
                    .iter()
                    .find(|event| event["type"] == "answer" && event["request"] == request)
            })
            .cloned()
            .unwrap_or_else(|| panic!("{command} was never answered: {waited}"));
        assert!(answer.get("error").is_none(), "{command}: {answer}");
        answer["result"].clone()
    }

    /// Asks `command` about a place until the answer is one `ready`
    /// accepts: a server that is still reading the project answers
    /// with nothing, and is asked again.
    fn ask_until(&mut self, command: &str, args: &Value, ready: impl Fn(&Value) -> bool) -> Value {
        let deadline = Instant::now() + PATIENCE;
        loop {
            let result = self.ask(command, args.clone());
            if ready(&result) {
                return result;
            }
            assert!(
                Instant::now() < deadline,
                "{command} never answered usefully; last: {result}"
            );
            thread::sleep(Duration::from_millis(250));
        }
    }

    /// The places an answer lists, each as the file from the project's
    /// root, a line, and a column, in order.
    fn listed(&self, result: &Value) -> Vec<(String, u64, u64)> {
        let mut places: Vec<(String, u64, u64)> = result["locations"]
            .as_array()
            .cloned()
            .unwrap_or_default()
            .iter()
            .map(|place| {
                let path = PathBuf::from(place["path"].as_str().unwrap());
                let path = fs::canonicalize(&path).unwrap_or(path);
                (
                    path.strip_prefix(&self.top)
                        .map_or_else(|_| path.clone(), PathBuf::from)
                        .to_string_lossy()
                        .into_owned(),
                    place["line"].as_u64().unwrap(),
                    place["column"].as_u64().unwrap(),
                )
            })
            .collect();
        places.sort();
        places
    }

    /// Goes to the definition of the occurrence of `word` numbered
    /// `which`, finds every use of it, and follows who calls it: the
    /// three things the plan asks of a real server.
    fn check_navigation(&mut self, word: &str, which: usize, callers: &[&str]) {
        let view = self.view;
        let (line, column) = self.place(word, which);
        let at = json!({"view": view, "line": line, "column": column});

        let defined = self.ask_until("lsp.definition", &at, |result| {
            result["locations"]
                .as_array()
                .is_some_and(|found| !found.is_empty())
        });
        let (first_line, first_column) = self.place(word, 0);
        assert_eq!(
            self.listed(&defined),
            vec![(self.file.clone(), first_line, first_column)],
            "the definition of {word}"
        );

        let everywhere = self.places(word);
        let used = self.ask_until("lsp.references", &at, |result| {
            result["locations"]
                .as_array()
                .is_some_and(|found| found.len() >= everywhere.len())
        });
        assert_eq!(self.listed(&used), everywhere, "the uses of {word}");

        // From the definition: who calls it.
        let from = json!({"view": view, "line": first_line, "column": first_column});
        let started = self.ask_until("lsp.call_hierarchy", &from, |result| {
            result["items"]
                .as_array()
                .is_some_and(|found| !found.is_empty())
        });
        let item = &started["items"][0];
        assert_eq!(
            item["name"].as_str().map(|name| name.contains(word)),
            Some(true),
            "{item}"
        );
        let incoming = json!({"server": item["server"], "item": item["raw"]});
        let called = self.ask_until("lsp.incoming_calls", &incoming, |result| {
            result["calls"]
                .as_array()
                .is_some_and(|found| found.len() >= callers.len())
        });
        let names: Vec<String> = called["calls"]
            .as_array()
            .unwrap()
            .iter()
            .map(|call| call["item"]["name"].as_str().unwrap_or("").to_owned())
            .collect();
        for caller in callers {
            assert!(
                names.iter().any(|name| name.contains(caller)),
                "{caller} calls {word}, and is not among {names:?}"
            );
        }
    }
}

impl Drop for Real {
    fn drop(&mut self) {
        run(&mut self.engine, "lsp.stop", json!({}));
        let _ = fs::remove_dir_all(&self.top);
    }
}

const C: &str = "static int helper(int value) {
    return value * 2;
}

static int twice(int value) {
    return helper(helper(value));
}

int main(void) {
    return twice(2) + helper(1);
}
";

#[test]
fn clangd_goes_to_a_definition_finds_uses_and_follows_calls() {
    let Some(mut real) = Real::open(
        &[("main.c", C), ("compile_flags.txt", "-std=c11\n")],
        "main.c",
    ) else {
        return;
    };
    real.check_navigation("helper", 3, &["twice", "main"]);

    // And what it says of a name.
    let (line, column) = real.place("twice", 1);
    let said = real.ask_until(
        "lsp.hover",
        &json!({"view": real.view, "line": line, "column": column}),
        |result| !result.is_null(),
    );
    assert!(said["text"].as_str().unwrap().contains("twice"), "{said}");

    // And a rename, which changes nothing until it is made.
    let (line, column) = real.place("helper", 0);
    let renamed = real.ask(
        "lsp.rename",
        json!({"view": real.view, "line": line, "column": column, "name": "doubled"}),
    );
    let files = renamed["edit"]["files"].as_array().unwrap();
    assert_eq!(files.len(), 1, "{renamed}");
    assert_eq!(files[0]["edits"].as_array().unwrap().len(), 4);
    let applied = run(
        &mut real.engine,
        "lsp.apply",
        json!({"edit": renamed["edit"]}),
    );
    assert_eq!(applied["changed"], json!([real.doc]), "{applied}");
    let text = run(
        &mut real.engine,
        "doc.text",
        json!({"doc": real.doc, "start": 0, "end": 1_000_000}),
    );
    assert_eq!(text.as_str().unwrap(), C.replace("helper", "doubled"));
}

#[test]
fn clangd_says_what_is_wrong() {
    let Some(mut real) = Real::open(
        &[
            (
                "bad.c",
                "int broken(void) {\n    return undefined_name;\n}\n",
            ),
            ("compile_flags.txt", "-std=c11\n"),
        ],
        "bad.c",
    ) else {
        return;
    };
    let deadline = Instant::now() + PATIENCE;
    let found = loop {
        run(&mut real.engine, "lsp.wait", json!({"timeout_ms": 500}));
        let found = run(
            &mut real.engine,
            "lsp.diagnostics",
            json!({"doc": real.doc}),
        );
        if found["diagnostics"]
            .as_array()
            .is_some_and(|found| !found.is_empty())
        {
            break found;
        }
        assert!(Instant::now() < deadline, "clangd found nothing wrong");
    };
    let first = &found["diagnostics"][0];
    assert_eq!(first["severity"], "error", "{first}");
    assert_eq!(first["line"], 1, "{first}");
    assert_eq!(first["column"], 11, "{first}");
    assert!(
        first["message"]
            .as_str()
            .unwrap()
            .contains("undefined_name"),
        "{first}"
    );
}

const SWIFT: &str = "func helper(_ value: Int) -> Int {
    return value * 2
}

func twice(_ value: Int) -> Int {
    return helper(helper(value))
}

print(twice(2) + helper(1))
";

/// sourcekit-lsp answers where a name is defined from the file alone.
/// Where it is used and who calls it come from an index that a build
/// writes, which a test does not wait for.
#[test]
fn sourcekit_lsp_goes_to_a_definition() {
    let Some(mut real) = Real::open(&[("main.swift", SWIFT)], "main.swift") else {
        return;
    };
    let (line, column) = real.place("helper", 3);
    let defined = real.ask_until(
        "lsp.definition",
        &json!({"view": real.view, "line": line, "column": column}),
        |result| {
            result["locations"]
                .as_array()
                .is_some_and(|found| !found.is_empty())
        },
    );
    assert_eq!(
        real.listed(&defined),
        vec![("main.swift".to_owned(), 0, 5)],
        "the definition of helper"
    );
}

const PYTHON: &str = "def helper(value):
    return value * 2


def twice(value):
    return helper(helper(value))


print(twice(2) + helper(1))
";

#[test]
fn a_python_server_goes_to_a_definition_finds_uses_and_follows_calls() {
    let Some(mut real) = Real::open(&[("app.py", PYTHON)], "app.py") else {
        return;
    };
    real.check_navigation("helper", 3, &["twice"]);
}

const TYPESCRIPT: &str = "function helper(value: number): number {
    return value * 2;
}

function twice(value: number): number {
    return helper(helper(value));
}

console.log(twice(2) + helper(1));
";

#[test]
fn the_typescript_server_goes_to_a_definition_finds_uses_and_follows_calls() {
    let Some(mut real) = Real::open(
        &[("main.ts", TYPESCRIPT), ("tsconfig.json", "{}\n")],
        "main.ts",
    ) else {
        return;
    };
    real.check_navigation("helper", 3, &["twice"]);
}
