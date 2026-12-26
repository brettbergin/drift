//! Paths written out: as Markdown for a person, and as SARIF for the
//! tools that read it.

mod common;

use common::found;
use drift_flow::{Found, markdown, sarif};
use serde_json::{Value, json};

const APP: &str = "\
def param():
    return request.args.get('q')

def search():
    q = param()
    def later():
        return run_query(q)
    return later
";
const DB: &str = "\
def run_query(q):
    cursor.execute(q)
";

/// The paths through `sources`, with each hop's line filled in from
/// them.
fn shown(sources: &[(&str, &str)]) -> Found {
    let mut found = found(sources);
    found.show(|file, line| {
        let (_, text) = sources.iter().find(|(path, _)| *path == file)?;
        text.lines().nth(line as usize).map(str::to_string)
    });
    found
}

#[test]
fn each_step_says_where_its_shown_line_starts_so_its_place_can_be_found_in_it() {
    let found = shown(&[("app.py", APP), ("db.py", DB)]);
    let path = &found.paths[0];
    let line = |file: &str, line: u32| {
        let text = if file == "app.py" { APP } else { DB };
        text.lines().nth(line as usize).unwrap().to_string()
    };
    let mut steps = vec![(
        &path.source.file,
        path.source.at,
        &path.source.text,
        path.source.indent,
    )];
    steps.extend(
        path.hops
            .iter()
            .map(|hop| (&hop.file, hop.at, &hop.text, hop.indent)),
    );
    steps.push((
        &path.sink.file,
        path.sink.at,
        &path.sink.text,
        path.sink.indent,
    ));
    assert!(steps.len() > 2, "{steps:?}");
    for (file, at, text, indent) in steps {
        let whole = line(file, at.line);
        assert_eq!(
            &whole[indent as usize..],
            text.as_str(),
            "{file}:{}",
            at.line
        );
        assert!(
            at.column >= indent,
            "the step is on what is shown: {file}:{}",
            at.line
        );
    }
    assert_eq!(path.source.indent, 4, "{:?}", path.source);
}

const REPORT: &str = "\
# Flow: 1 path from a source to a sink

Each path is a way, by calls, from a place a stranger's data comes in to a place it must not reach unchecked. This is reachability, not proof: no value is followed.

## 1. Request to SQL

Trust 0.30. 3 hops.

1. **Source**: Request (request), `app.py:2`, in `param`

       return request.args.get('q')

2. **Hands back to** `search`, `app.py:5`. By name: the function of that name in this file.

       q = param()

3. **Encloses** `later`, `app.py:6`. Written inside it.

       def later():

4. **Calls** `run_query`, `app.py:7`. By name: the only function of that name.

       return run_query(q)

5. **Sink**: SQL (sql), `db.py:2`, in `run_query`

       cursor.execute(q)
";

#[test]
fn a_report_says_each_path_a_step_to_a_line_with_how_each_was_worked_out() {
    assert_eq!(markdown(&shown(&[("app.py", APP), ("db.py", DB)])), REPORT);
}

#[test]
fn a_report_counts_what_it_has_and_says_when_there_may_be_more() {
    let none = markdown(&Found::default());
    assert!(
        none.starts_with("# Flow: no paths from sources to sinks\n\n"),
        "{none}"
    );
    assert!(none.ends_with("no value is followed.\n"), "{none}");

    let direct =
        "def search():\n    cursor.execute(request.args['a'])\n    eval(request.form['b'])\n";
    let two = shown(&[("app.py", direct)]);
    assert_eq!(two.paths.len(), 3);
    let report = markdown(&two);
    assert!(
        report.starts_with("# Flow: 3 paths from sources to sinks\n"),
        "{report}"
    );
    assert!(report.contains("\n## 1. Request to SQL\n\nTrust 1.00. No hops: the source and the sink are in one function.\n"), "{report}");
    assert!(report.contains("\n## 2. Request to Eval\n"), "{report}");
    assert!(report.contains("\n## 3. Request to Eval\n"), "{report}");
    assert!(!report.contains("there may be more"), "{report}");

    let cut = markdown(&Found {
        truncated: true,
        ..two
    });
    assert!(
        cut.contains(
            "\n\nLooking stopped at a bound: there may be more paths than these.\n\n## 1."
        ),
        "{cut}"
    );
}

#[test]
fn a_report_names_a_function_with_no_name_and_the_top_of_a_file_for_what_they_are() {
    let app =
        "q = input('? ')\nrun = lambda: cursor.execute(q)\nhandle(lambda: eval(input('? ')))\n";
    let report = markdown(&shown(&[("app.py", app)]));
    assert!(
        report.contains("1. **Source**: Typed (input), `app.py:3`, in a function with no name\n"),
        "{report}"
    );
    assert!(
        report.contains("**Sink**: Eval (code), `app.py:3`, in a function with no name\n"),
        "{report}"
    );
    // A hop with no line filled in has none shown.
    let bare = markdown(&found(&[("app.py", APP), ("db.py", DB)]));
    assert!(bare.contains("2. **Hands back to** `search`, `app.py:5`. By name: the function of that name in this file.\n\n3. **Encloses**"), "{bare}");

    let top = "q = input('? ')\nrun_query(q)\n";
    let report = markdown(&shown(&[("app.py", top), ("a.py", DB), ("b.py", DB)]));
    assert!(
        report.contains("1. **Source**: Typed (input), `app.py:1`, at the top of the file\n"),
        "{report}"
    );
    assert!(
        report.contains(
            "2. **Calls** `run_query`, `app.py:2`. By name: one of 2 functions of that name.\n"
        ),
        "{report}"
    );
}

fn region(location: &Value) -> (u64, u64, u64, u64) {
    let region = &location["physicalLocation"]["region"];
    let number = |key: &str| {
        region[key]
            .as_u64()
            .unwrap_or_else(|| panic!("no {key} in {region}"))
    };
    (
        number("startLine"),
        number("startColumn"),
        number("endLine"),
        number("endColumn"),
    )
}

fn uri(location: &Value) -> &str {
    location["physicalLocation"]["artifactLocation"]["uri"]
        .as_str()
        .expect("a uri")
}

#[test]
fn sarif_says_each_path_as_a_result_with_its_code_flow() {
    let log = sarif(
        &shown(&[("app.py", APP), ("db.py", DB)]),
        Some("/work/the app"),
        "1.2.3",
    );
    assert_eq!(log["version"], "2.1.0");
    assert_eq!(
        log["$schema"],
        "https://json.schemastore.org/sarif-2.1.0.json"
    );
    let runs = log["runs"].as_array().expect("runs");
    assert_eq!(runs.len(), 1);
    let run = &runs[0];
    assert_eq!(run["tool"]["driver"]["name"], "drift");
    assert_eq!(run["tool"]["driver"]["version"], "1.2.3");
    assert_eq!(
        run["columnKind"], "utf16CodeUnits",
        "columns are counted as an editor counts them"
    );
    assert_eq!(
        run["originalUriBaseIds"],
        json!({"SRCROOT": {"uri": "file:///work/the%20app/"}})
    );

    let rules = run["tool"]["driver"]["rules"].as_array().expect("rules");
    assert_eq!(rules.len(), 1);
    assert_eq!(rules[0]["id"], "flow/sql");
    assert!(
        rules[0]["shortDescription"]["text"]
            .as_str()
            .is_some_and(|text| text.contains("sql"))
    );
    assert!(
        rules[0]["help"]["text"]
            .as_str()
            .is_some_and(|text| text.contains("not proof"))
    );

    let results = run["results"].as_array().expect("results");
    assert_eq!(results.len(), 1);
    let result = &results[0];
    assert_eq!(result["ruleId"], "flow/sql");
    assert_eq!(result["ruleIndex"], 0);
    assert_eq!(result["level"], "warning");
    assert_eq!(
        result["message"]["text"],
        "Request, read in param, reaches SQL in run_query by 3 hops. This is reachability, not proof."
    );
    // A result is where its sink is: lines and columns from 1, the end
    // one past the last character.
    let at = &result["locations"][0];
    assert_eq!(uri(at), "db.py");
    assert_eq!(
        at["physicalLocation"]["artifactLocation"]["uriBaseId"],
        "SRCROOT"
    );
    assert_eq!(region(at), (2, 5, 2, 19));
    assert_eq!(
        at["physicalLocation"]["region"]["snippet"]["text"],
        "cursor.execute(q)"
    );

    // And its flow is the source, every hop, and the sink, in order.
    let flows = result["codeFlows"].as_array().expect("code flows");
    assert_eq!(flows.len(), 1);
    let thread = flows[0]["threadFlows"].as_array().expect("thread flows");
    assert_eq!(thread.len(), 1);
    let steps = thread[0]["locations"].as_array().expect("locations");
    let said: Vec<(&str, u64, &str)> = steps
        .iter()
        .map(|step| {
            let location = &step["location"];
            (
                uri(location),
                region(location).0,
                location["message"]["text"].as_str().expect("a message"),
            )
        })
        .collect();
    assert_eq!(
        said,
        [
            ("app.py", 2, "Source: Request, in param"),
            (
                "app.py",
                5,
                "Hands back to search. By name: the function of that name in this file."
            ),
            ("app.py", 6, "Encloses later. Written inside it."),
            (
                "app.py",
                7,
                "Calls run_query. By name: the only function of that name."
            ),
            ("db.py", 2, "Sink: SQL, in run_query"),
        ]
    );
    assert_eq!(
        region(&steps[0]["location"]),
        (2, 12, 2, 24),
        "request.args"
    );
    assert_eq!(result["properties"]["hops"], 3);
    let trust = result["properties"]["confidence"]
        .as_f64()
        .expect("a number");
    assert!((trust - 0.302).abs() < 0.001, "{trust}");
    assert_eq!(run["properties"]["truncated"], false);
}

#[test]
fn sarif_has_a_rule_for_each_kind_of_sink_and_points_each_result_at_its_own() {
    let direct =
        "def search():\n    cursor.execute(request.args['a'])\n    eval(request.form['b'])\n";
    let found = shown(&[("app.py", direct)]);
    let log = sarif(
        &Found {
            truncated: true,
            ..found
        },
        None,
        "0.0.1",
    );
    let run = &log["runs"][0];
    let rules: Vec<&str> = run["tool"]["driver"]["rules"]
        .as_array()
        .expect("rules")
        .iter()
        .map(|rule| rule["id"].as_str().expect("an id"))
        .collect();
    assert_eq!(
        rules,
        ["flow/sql", "flow/code"],
        "each once, in the order they are first met"
    );
    let pointed: Vec<(&str, u64)> = run["results"]
        .as_array()
        .expect("results")
        .iter()
        .map(|result| {
            (
                result["ruleId"].as_str().expect("an id"),
                result["ruleIndex"].as_u64().expect("an index"),
            )
        })
        .collect();
    assert_eq!(
        pointed,
        [("flow/sql", 0), ("flow/code", 1), ("flow/code", 1)]
    );
    assert_eq!(
        run["results"][0]["message"]["text"],
        "Request reaches SQL in search, where it is read. This is reachability, not proof."
    );
    assert_eq!(run["properties"]["truncated"], true);
    // With no folder said, paths are as they are and nothing says
    // what they are from.
    assert!(run.get("originalUriBaseIds").is_none());
    assert!(
        run["results"][0]["locations"][0]["physicalLocation"]["artifactLocation"]
            .get("uriBaseId")
            .is_none()
    );
}

#[test]
fn sarif_writes_a_path_as_a_uri() {
    let app = "def search():\n    cursor.execute(request.args['a'])\n";
    let log = sarif(
        &shown(&[("my app/caf\u{e9} #1/a+b.py", app)]),
        Some("/work"),
        "0.0.1",
    );
    let at = &log["runs"][0]["results"][0]["locations"][0];
    assert_eq!(uri(at), "my%20app/caf%C3%A9%20%231/a%2Bb.py");
    assert_eq!(
        log["runs"][0]["originalUriBaseIds"]["SRCROOT"]["uri"],
        "file:///work/"
    );
}

#[test]
fn sarif_writes_a_windows_folder_as_a_file_address() {
    for (folder, address) in [
        (r"C:\work\the app", "file:///C:/work/the%20app/"),
        // As the system names a folder it has resolved.
        (r"\\?\C:\work\the app", "file:///C:/work/the%20app/"),
        (r"C:\", "file:///C:/"),
        (r"\\host\share\app", "file://host/share/app/"),
        (r"\\?\UNC\host\share\app", "file://host/share/app/"),
        // Elsewhere a backslash is a letter of a name like any other.
        (r"/work/a\b", "file:///work/a%5Cb/"),
        ("/", "file:///"),
    ] {
        let log = sarif(&shown(&[]), Some(folder), "0.0.1");
        assert_eq!(
            log["runs"][0]["originalUriBaseIds"]["SRCROOT"]["uri"], address,
            "{folder}"
        );
    }
}

#[test]
fn sarif_with_nothing_found_is_still_a_run() {
    let log = sarif(&Found::default(), None, "0.0.1");
    assert_eq!(log["runs"][0]["results"], json!([]));
    assert_eq!(log["runs"][0]["tool"]["driver"]["rules"], json!([]));
    assert_eq!(log["runs"][0]["tool"]["driver"]["name"], "drift");
}
