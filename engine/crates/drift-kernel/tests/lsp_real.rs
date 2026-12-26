//! Real language servers, in small projects made for the test: the
//! servers the repository's packs name, started the way the packs say,
//! asked where a name is defined, where it is used, and who calls it,
//! and of the Python, TypeScript, and C ones also what a name is, what
//! could be typed, what is wrong, and to rename.
//!
//! A server that is not installed is not a failure: its test says so on
//! standard error and passes, because drift does not fetch servers and
//! neither do its tests. The C and Swift ones come with Xcode. The
//! Python and TypeScript ones can be installed into a folder of their
//! own and put on the search path for a run:
//!
//! ```sh
//! npm install --prefix ~/lsp-servers pyright typescript-language-server typescript@6
//! PATH=~/lsp-servers/node_modules/.bin:$PATH cargo test -p drift-kernel --test lsp_real
//! ```
//!
//! CI installs the versions pinned in `tests/lsp-servers` (its
//! package-lock.json) with `Scripts/ci-lsp-servers.sh`; `npm ci
//! --prefix engine/crates/drift-kernel/tests/lsp-servers` gets the same
//! ones here.
//!
//! These need the packs' grammars built: `make grammars`.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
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
        Self::open_with(files, file, None, |_| true)
    }

    /// As `open`, with `settings` as your own settings file, if given,
    /// and with `prepare` run in the project's folder before anything
    /// looks at it: None, with nothing started, if it says the project
    /// could not be made ready.
    fn open_with(
        files: &[(&str, &str)],
        file: &str,
        settings: Option<&str>,
        prepare: impl FnOnce(&Path) -> bool,
    ) -> Option<Self> {
        let made = std::env::temp_dir().join(format!(
            "drift-kernel-lsp-real-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = fs::remove_dir_all(&made);
        fs::create_dir_all(&made).unwrap();
        let top = drift_buffer::file::real_path(&made).unwrap();
        for (path, text) in files {
            let whole = top.join(path);
            fs::create_dir_all(whole.parent().unwrap()).unwrap();
            fs::write(whole, text).unwrap();
        }
        if !prepare(&top) {
            let _ = fs::remove_dir_all(&top);
            return None;
        }
        let mut engine = Engine::new();
        let told = run(
            &mut engine,
            "syntax.configure",
            json!({"packs": repository().join("packs"), "grammars": repository().join("build/grammars")}),
        );
        assert_eq!(told["problems"], json!([]), "{told}");
        if let Some(settings) = settings {
            // Beside the project, not in it.
            let file = top.with_extension("config.toml");
            fs::write(&file, settings).unwrap();
            run(&mut engine, "lsp.configure", json!({"settings": file}));
        }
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
                let path = drift_buffer::file::real_path(&path).unwrap_or(path);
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

    /// What the server says it finds wrong with the open file, once it
    /// has said anything: servers say it on their own, not when asked.
    fn wrong(&mut self) -> Value {
        let deadline = Instant::now() + PATIENCE;
        loop {
            run(&mut self.engine, "lsp.wait", json!({"timeout_ms": 500}));
            let found = run(
                &mut self.engine,
                "lsp.diagnostics",
                json!({"doc": self.doc}),
            );
            if found["diagnostics"]
                .as_array()
                .is_some_and(|found| !found.is_empty())
            {
                return found;
            }
            assert!(
                Instant::now() < deadline,
                "the server found nothing wrong with {}",
                self.file
            );
        }
    }

    /// Checks that the first thing found wrong is an error at `line`
    /// and `column` that names `name`.
    fn check_wrong(&mut self, line: u64, column: u64, name: &str) {
        let found = self.wrong();
        let first = &found["diagnostics"][0];
        assert_eq!(first["severity"], "error", "{first}");
        assert_eq!(first["line"], line, "{first}");
        assert_eq!(first["column"], column, "{first}");
        assert!(first["message"].as_str().unwrap().contains(name), "{first}");
    }

    /// What the server says of the occurrence of `word` numbered
    /// `which`: it must say `said`.
    fn check_hover(&mut self, word: &str, which: usize, said: &str) {
        let (line, column) = self.place(word, which);
        let answer = self.ask_until(
            "lsp.hover",
            &json!({"view": self.view, "line": line, "column": column}),
            |result| !result.is_null(),
        );
        assert!(
            answer["text"].as_str().unwrap().contains(said),
            "the hover over {word} does not say {said}: {answer}"
        );
    }

    /// Asks what could be typed with the caret `typed` characters into
    /// the occurrence of `word` numbered `which`: `word` must be offered.
    fn check_completion(&mut self, word: &str, which: usize, typed: u64) {
        let (line, column) = self.place(word, which);
        let at = json!({"view": self.view, "line": line, "column": column + typed});
        let offered = self.ask_until("lsp.completion", &at, |result| {
            result["items"]
                .as_array()
                .is_some_and(|found| !found.is_empty())
        });
        let labels: Vec<&str> = offered["items"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|item| item["label"].as_str())
            .collect();
        assert!(
            labels.contains(&word),
            "{word} is not offered after {typed} of its letters: {labels:?}"
        );
    }

    /// Renames `word` from its definition to `to`, which must change
    /// every place it is in the open file and nothing else, then makes
    /// the rename and checks the text.
    fn check_rename(&mut self, word: &str, to: &str) {
        let (line, column) = self.place(word, 0);
        let renamed = self.ask(
            "lsp.rename",
            json!({"view": self.view, "line": line, "column": column, "name": to}),
        );
        let files = renamed["edit"]["files"].as_array().unwrap();
        assert_eq!(files.len(), 1, "{renamed}");
        assert_eq!(
            files[0]["edits"].as_array().unwrap().len(),
            self.text.matches(word).count(),
            "{renamed}"
        );
        let applied = run(
            &mut self.engine,
            "lsp.apply",
            json!({"edit": renamed["edit"]}),
        );
        assert_eq!(applied["changed"], json!([self.doc]), "{applied}");
        let text = run(
            &mut self.engine,
            "doc.text",
            json!({"doc": self.doc, "start": 0, "end": 1_000_000}),
        );
        assert_eq!(text.as_str().unwrap(), self.text.replace(word, to));
    }
}

impl Drop for Real {
    fn drop(&mut self) {
        run(&mut self.engine, "lsp.stop", json!({}));
        let _ = fs::remove_dir_all(&self.top);
        let _ = fs::remove_file(self.top.with_extension("config.toml"));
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
    real.check_hover("twice", 1, "twice");
    // And a rename, which changes nothing until it is made.
    real.check_rename("helper", "doubled");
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
    real.check_wrong(1, 11, "undefined_name");
}

/// Lines with letters before the names on them that are more bytes
/// than UTF-16 units, and more units than characters: a column counted
/// one way and read another lands somewhere else.
const C_WIDE: &str = "static int helper(int value) {
    return value * 2;
}

static int twice(int value) {
    /* \u{e9}\u{1F600} */ return helper(helper(value));
}

int main(void) {
    const char *said = \"\u{e9}\u{1F600}\"; return twice(2) + helper(1) + (said != 0);
}
";

/// clangd counts columns in bytes when it is started to
/// (`--offset-encoding=utf-8`), which your settings can say. Asked
/// about names that come after wide letters on their lines, it is sent
/// each place counted in bytes and what it answers is read as bytes:
/// the same places come back as when it counts the editor's way.
#[test]
fn clangd_counting_in_bytes_is_asked_and_answered_in_the_same_places() {
    let Some(mut real) = Real::open_with(
        &[("main.c", C_WIDE), ("compile_flags.txt", "-std=c11\n")],
        "main.c",
        Some("[servers.clangd]\ncommand = [\"clangd\", \"--offset-encoding=utf-8\"]\n"),
        |_| true,
    ) else {
        return;
    };
    real.check_navigation("helper", 3, &["twice", "main"]);
    let status = run(&mut real.engine, "lsp.status", json!({}));
    assert_eq!(
        status["servers"][0]["encoding"], "utf-8",
        "it was started to count in bytes, and says it does: {status}"
    );
    real.check_hover("twice", 1, "twice");
    real.check_rename("helper", "doubled");
}

/// How long a build of the Swift project is given. It is a few lines;
/// the time is the compiler starting, on a machine that may be busy.
const BUILD_PATIENCE: Duration = Duration::from_secs(300);

/// Builds the Swift package in `folder`, which writes the index
/// sourcekit-lsp answers from. False, with a line saying why, if there
/// is no `swift` to build with, or the build fails or takes too long.
fn swift_build(folder: &Path) -> bool {
    let started = Command::new("swift")
        .args(["build", "--package-path"])
        .arg(folder)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
    let mut build = match started {
        Ok(build) => build,
        Err(error) => {
            eprintln!("skipped: swift build could not be started ({error})");
            return false;
        }
    };
    let deadline = Instant::now() + BUILD_PATIENCE;
    loop {
        match build.try_wait() {
            Ok(Some(status)) if status.success() => return true,
            Ok(Some(status)) => {
                eprintln!("skipped: swift build failed ({status})");
                return false;
            }
            Ok(None) if Instant::now() < deadline => thread::sleep(Duration::from_millis(100)),
            _ => {
                let _ = build.kill();
                let _ = build.wait();
                eprintln!("skipped: swift build did not finish in {BUILD_PATIENCE:?}");
                return false;
            }
        }
    }
}

const SWIFT_PACKAGE: &str = "// swift-tools-version:5.9
import PackageDescription

let package = Package(name: \"Demo\", targets: [.target(name: \"Demo\")])
";

const SWIFT_LIBRARY: &str = "func helper(_ value: Int) -> Int {
    return value * 2
}

func twice(_ value: Int) -> Int {
    return helper(helper(value))
}

public func start() -> Int {
    return twice(2) + helper(1)
}
";

/// Where a name is used and who calls it, sourcekit-lsp answers from
/// an index a build writes. So the project here is a package, built
/// before the server is started; and the server, which reads the index
/// after it has started, is asked until it has. Skipped, saying so, if
/// the package cannot be built.
#[test]
fn sourcekit_lsp_finds_uses_and_follows_calls_from_the_index_a_build_writes() {
    let Some(mut real) = Real::open_with(
        &[
            ("Package.swift", SWIFT_PACKAGE),
            ("Sources/Demo/Demo.swift", SWIFT_LIBRARY),
        ],
        "Sources/Demo/Demo.swift",
        None,
        swift_build,
    ) else {
        return;
    };
    real.check_navigation("helper", 3, &["twice", "start"]);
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

#[test]
fn a_python_server_says_what_a_name_is_offers_it_and_renames_it() {
    let Some(mut real) = Real::open(&[("app.py", PYTHON)], "app.py") else {
        return;
    };
    real.check_hover("twice", 1, "twice");
    real.check_completion("helper", 3, 3);
    real.check_rename("helper", "doubled");
}

#[test]
fn a_python_server_says_what_is_wrong() {
    let Some(mut real) = Real::open(
        &[("bad.py", "def broken():\n    return undefined_name\n")],
        "bad.py",
    ) else {
        return;
    };
    real.check_wrong(1, 11, "undefined_name");
}

#[test]
fn the_typescript_server_says_what_a_name_is_offers_it_and_renames_it() {
    let Some(mut real) = Real::open(
        &[("main.ts", TYPESCRIPT), ("tsconfig.json", "{}\n")],
        "main.ts",
    ) else {
        return;
    };
    real.check_hover("twice", 1, "twice");
    real.check_completion("helper", 3, 3);
    real.check_rename("helper", "doubled");
}

#[test]
fn the_typescript_server_says_what_is_wrong() {
    let Some(mut real) = Real::open(
        &[
            (
                "bad.ts",
                "function broken(): number {\n    return undefined_name;\n}\n",
            ),
            ("tsconfig.json", "{}\n"),
        ],
        "bad.ts",
    ) else {
        return;
    };
    real.check_wrong(1, 11, "undefined_name");
}

#[test]
fn gopls_finds_definitions_and_hover_in_a_nested_module() {
    let file = "workhorse/internal/artifacts/entry.go";
    let helper = "workhorse/internal/artifacts/helper.go";
    let Some(mut real) = Real::open(
        &[
            (
                "workhorse/go.mod",
                "module example.com/workhorse\n\ngo 1.22\n",
            ),
            (
                file,
                "package artifacts\n\nfunc entry() int { return total() }\n",
            ),
            (
                helper,
                "package artifacts\n\nfunc total() int { return 42 }\n",
            ),
        ],
        file,
    ) else {
        return;
    };
    let opened = run(&mut real.engine, "lsp.open", json!({"doc":real.doc}));
    assert_eq!(opened["server"]["root"], json!(real.top.join("workhorse")));
    real.check_hover("total", 0, "total");
    let (line, column) = real.place("total", 0);
    let defined = real.ask_until(
        "lsp.definition",
        &json!({"view": real.view, "line": line, "column": column}),
        |result| {
            result["locations"]
                .as_array()
                .is_some_and(|found| !found.is_empty())
        },
    );
    assert_eq!(real.listed(&defined), vec![(helper.to_owned(), 2, 5)]);
}
