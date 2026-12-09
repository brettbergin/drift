//! Architecture rules: what a folder requires of its paths. A mark says
//! what a place is for ("auth", "sanitize"); a requirement says that
//! every path from some sources to some sinks passes a mark, or that
//! there is no such path at all. What breaks one is a path that does
//! not.

mod common;

use common::{PYTHON, read_with, reader};
use drift_flow::{Bounds, Catalog, File, Project, Requirement, check};

/// The test catalog, with marks.
fn catalog() -> String {
    format!(
        "{PYTHON}{}",
        r#"
[[mark]]
name = "Login check"
kind = "auth"
symbols = ["require_login", "*.require_login"]

[[mark]]
name = "Escaping"
kind = "sanitize"
symbols = ["escape"]

[[mark]]
name = "Login required"
kind = "auth"
query = '''
(decorated_definition
  (decorator (identifier) @d (#eq? @d "login_required"))
  definition: (function_definition) @mark)
'''
"#
    )
}

fn files(sources: &[(&str, &str)]) -> Vec<File> {
    let reader = reader("python", &catalog());
    sources
        .iter()
        .map(|(path, source)| File {
            path: (*path).to_string(),
            family: "python".to_string(),
            facts: read_with(&reader, "python", source),
        })
        .collect()
}

fn requirement(from: &str, to: &str, through: Option<&str>) -> Requirement {
    Requirement {
        name: "the rule".to_string(),
        from: from.to_string(),
        to: to.to_string(),
        through: through.map(str::to_string),
        message: None,
        ..Requirement::default()
    }
}

/// What breaks `requirements` in `sources`: each as the requirement's
/// name and where the path's source and sink are, lines from 1.
fn broken(sources: &[(&str, &str)], requirements: &[Requirement]) -> Vec<String> {
    check(&files(sources), requirements, &Bounds::default(), &[])
        .broken
        .iter()
        .map(|broken| {
            format!(
                "{}: {}:{} to {}:{}",
                broken.requirement,
                broken.path().expect("a path").source.file,
                broken.path().expect("a path").source.at.line + 1,
                broken.path().expect("a path").sink.file,
                broken.path().expect("a path").sink.at.line + 1
            )
        })
        .collect()
}

const DB: &str = "\
def run_query(q):
    cursor.execute(q)
";

#[test]
fn a_mark_finds_its_places_by_name() {
    let reader = reader("python", &catalog());
    let facts = read_with(
        &reader,
        "python",
        "def f():\n    require_login()\n    escape(x)\n    g()\n",
    );
    let marks: Vec<(&str, &str, u32)> = facts
        .marks
        .iter()
        .map(|site| (site.rule.as_str(), site.kind.as_str(), site.at.line))
        .collect();
    assert_eq!(
        marks,
        [("Login check", "auth", 1), ("Escaping", "sanitize", 2)]
    );
    // A mark is neither a source nor a sink.
    assert!(facts.sources.is_empty() && facts.sinks.is_empty());
}

#[test]
fn a_path_that_does_not_pass_the_mark_breaks_the_rule() {
    let app = "\
def search():
    q = request.args.get('q')
    return run_query(q)
";
    assert_eq!(
        broken(
            &[("app.py", app), ("db.py", DB)],
            &[requirement("request", "sql", Some("auth"))]
        ),
        ["the rule: app.py:2 to db.py:2"]
    );
}

#[test]
fn a_check_before_the_call_on_the_way_keeps_the_rule() {
    let app = "\
def search():
    require_login()
    q = request.args.get('q')
    return run_query(q)
";
    assert!(
        broken(
            &[("app.py", app), ("db.py", DB)],
            &[requirement("request", "sql", Some("auth"))]
        )
        .is_empty()
    );
}

#[test]
fn a_check_written_after_the_call_does_not_count() {
    let app = "\
def search():
    q = request.args.get('q')
    rows = run_query(q)
    require_login()
    return rows
";
    assert_eq!(
        broken(
            &[("app.py", app), ("db.py", DB)],
            &[requirement("request", "sql", Some("auth"))]
        ),
        ["the rule: app.py:2 to db.py:2"]
    );
}

#[test]
fn a_check_in_a_function_further_along_the_path_keeps_the_rule() {
    let db = "\
def run_query(q):
    auth.require_login()
    cursor.execute(q)
";
    let app = "\
def search():
    q = request.args.get('q')
    return run_query(q)
";
    assert!(
        broken(
            &[("app.py", app), ("db.py", db)],
            &[requirement("request", "sql", Some("auth"))]
        )
        .is_empty()
    );
}

#[test]
fn a_mark_inside_the_sinks_own_call_keeps_the_rule() {
    let app = "\
def search():
    q = request.args.get('q')
    cursor.execute(escape(q))
";
    assert!(
        broken(
            &[("app.py", app)],
            &[requirement("request", "sql", Some("sanitize"))]
        )
        .is_empty()
    );
}

#[test]
fn a_check_on_another_way_does_not_cover_this_one() {
    // `checked` checks and goes to the database, `unchecked` does not:
    // both come from the same handler, and only one way is broken.
    let app = "\
def search():
    q = request.args.get('q')
    checked(q)
    unchecked(q)

def checked(q):
    require_login()
    run_query(q)

def unchecked(q):
    run_query(q)
";
    let found = check(
        &files(&[("app.py", app), ("db.py", DB)]),
        &[requirement("request", "sql", Some("auth"))],
        &Bounds::default(),
        &[],
    );
    assert_eq!(found.broken.len(), 1);
    let through: Vec<&str> = found.broken[0]
        .path()
        .expect("a path")
        .hops
        .iter()
        .filter_map(|hop| hop.to.as_deref())
        .collect();
    assert_eq!(through, ["unchecked", "run_query"]);
}

#[test]
fn a_longer_way_that_skips_the_check_is_found_past_shorter_ones_that_do_not() {
    // More checked ways than a look keeps from one source to one sink:
    // the one way that is not checked is still found.
    let mut app = String::from("def search():\n    q = request.args.get('q')\n");
    for index in 0..6 {
        app.push_str(&format!("    c{index}(q)\n"));
    }
    app.push_str("    a(q)\n\ndef a(q):\n    b(q)\n\ndef b(q):\n    run_query(q)\n");
    for index in 0..6 {
        app.push_str(&format!(
            "\ndef c{index}(q):\n    require_login()\n    run_query(q)\n"
        ));
    }
    assert_eq!(
        broken(
            &[("app.py", &app), ("db.py", DB)],
            &[requirement("request", "sql", Some("auth"))]
        ),
        ["the rule: app.py:2 to db.py:2"]
    );
}

#[test]
fn a_function_marked_whole_covers_every_path_through_it() {
    let app = "\
@login_required
def search():
    q = request.args.get('q')
    return run_query(q)

def open_search():
    q = request.args.get('q')
    return run_query(q)
";
    assert_eq!(
        broken(
            &[("app.py", app), ("db.py", DB)],
            &[requirement("request", "sql", Some("auth"))]
        ),
        ["the rule: app.py:7 to db.py:2"]
    );
}

#[test]
fn with_no_mark_to_pass_every_path_breaks_the_rule() {
    let app = "\
def search():
    require_login()
    q = request.args.get('q')
    return run_query(q)
";
    assert_eq!(
        broken(
            &[("app.py", app), ("db.py", DB)],
            &[requirement("request", "sql", None)]
        ),
        ["the rule: app.py:3 to db.py:2"]
    );
}

#[test]
fn ends_are_chosen_by_kind_or_by_name_and_star_is_any() {
    let app = "\
def search():
    q = request.args.get('q')
    cursor.execute(q)
    eval(input() + q)
";
    let all = [("app.py", app)];
    // Of kind `sql`: one path. By the sink's name, `Eval`: the other.
    assert_eq!(
        broken(&all, &[requirement("request", "sql", None)]),
        ["the rule: app.py:2 to app.py:3"]
    );
    assert_eq!(
        broken(&all, &[requirement("Typed", "Eval", None)]),
        ["the rule: app.py:4 to app.py:4"]
    );
    assert_eq!(broken(&all, &[requirement("*", "*", None)]).len(), 3);
    // Of a kind nothing is: nothing.
    assert!(broken(&all, &[requirement("request", "command", None)]).is_empty());
}

#[test]
fn each_requirement_says_what_broke_it() {
    let app = "\
def search():
    q = request.args.get('q')
    cursor.execute(q)
";
    let rules = [
        Requirement {
            name: "No raw SQL".to_string(),
            ..requirement("request", "sql", None)
        },
        Requirement {
            name: "Checked".to_string(),
            message: Some("call require_login first".to_string()),
            ..requirement("request", "sql", Some("auth"))
        },
    ];
    let found = check(&files(&[("app.py", app)]), &rules, &Bounds::default(), &[]);
    let said: Vec<(&str, Option<&str>, String)> = found
        .broken
        .iter()
        .map(|broken| {
            (
                broken.requirement.as_str(),
                broken.through.as_deref(),
                broken.said(),
            )
        })
        .collect();
    assert_eq!(
        said,
        [
            (
                "No raw SQL",
                None,
                "No raw SQL: Request at app.py:2 reaches here by calls".to_string()
            ),
            (
                "Checked",
                Some("auth"),
                "Checked: call require_login first".to_string()
            ),
        ]
    );
    // With no message, it says what was not passed.
    let found = check(
        &files(&[("app.py", app)]),
        &[requirement("request", "sql", Some("auth"))],
        &Bounds::default(),
        &[],
    );
    assert_eq!(
        found.broken[0].said(),
        "the rule: Request at app.py:2 reaches here by calls, passing no auth"
    );
}

#[test]
fn a_folder_says_its_marks_and_requirements() {
    let project = Project::parse(
        r#"
[[mark]]
name = "Login check"
kind = "auth"
symbols = ["require_login"]

[[require]]
name = "Handlers check the login before the database"
from = "request"
to = "sql"
through = "auth"
message = "call require_login first"

[[require]]
name = "No eval"
from = "*"
to = "eval"
"#,
    )
    .expect("it reads");
    assert_eq!(
        project.requirements(),
        [
            Requirement {
                name: "Handlers check the login before the database".to_string(),
                from: "request".to_string(),
                to: "sql".to_string(),
                through: Some("auth".to_string()),
                message: Some("call require_login first".to_string()),
                ..Requirement::default()
            },
            Requirement {
                name: "No eval".to_string(),
                from: "*".to_string(),
                to: "eval".to_string(),
                through: None,
                message: None,
                ..Requirement::default()
            },
        ]
    );
    // Its marks are over each language's catalog, as its sources are.
    let over = project.over(Catalog::parse(PYTHON).expect("it reads"), "python");
    let marks: Vec<&str> = over.marks.iter().map(|rule| rule.name.as_str()).collect();
    assert_eq!(marks, ["Login check"]);
}

#[test]
fn a_requirement_that_cannot_mean_anything_is_refused() {
    for (text, said) in [
        (
            "[[require]]\nname = \"\"\nfrom = \"a\"\nto = \"b\"\n",
            "a requirement has no name",
        ),
        (
            "[[require]]\nname = \"x\"\nfrom = \"\"\nto = \"b\"\n",
            "the requirement \"x\" says no source it is from",
        ),
        (
            "[[require]]\nname = \"x\"\nfrom = \"a\"\nto = \" \"\n",
            "the requirement \"x\" says no sink it is to",
        ),
        (
            "[[require]]\nname = \"x\"\nfrom = \"a\"\nto = \"b\"\n[[require]]\nname = \"x\"\nfrom = \"a\"\nto = \"b\"\n",
            "there are two requirements called \"x\"",
        ),
    ] {
        assert_eq!(Project::parse(text), Err(said.to_string()), "{text}");
    }
    // A word it does not know is refused, as everywhere in the file.
    assert!(
        Project::parse("[[require]]\nname = \"x\"\nfrom = \"a\"\nto = \"b\"\nthrogh = \"c\"\n")
            .is_err()
    );
}

#[test]
fn a_requirement_whose_ends_or_mark_are_nowhere_is_said() {
    let app = "def f():\n    pass\n";
    let found = check(
        &files(&[("app.py", app)]),
        &[requirement("request", "sql", Some("audit"))],
        &Bounds::default(),
        &[],
    );
    assert!(found.broken.is_empty());
    assert_eq!(found.problems, Vec::<String>::new());
    // What no catalog has is said by whoever knows the catalogs:
    // `Requirement::unknown`.
    let catalog = Catalog::parse(&catalog()).expect("it reads");
    assert_eq!(
        requirement("request", "sql", Some("audit")).unknown(&[&catalog]),
        ["the requirement \"the rule\" passes \"audit\", which no mark is called or is of"]
    );
    assert_eq!(
        requirement("web", "db", Some("auth")).unknown(&[&catalog]),
        [
            "the requirement \"the rule\" is from \"web\", which no source is called or is of",
            "the requirement \"the rule\" is to \"db\", which no sink is called or is of"
        ]
    );
    assert!(
        requirement("*", "Eval", Some("Login check"))
            .unknown(&[&catalog])
            .is_empty()
    );
}

#[test]
fn a_mark_is_written_for_a_name() {
    let mut text = String::new();
    Project::mark_as(&mut text, "require_login", "auth");
    assert_eq!(
        text,
        "[[mark]]\nname = \"require_login (marked auth)\"\nkind = \"auth\"\nsymbols = [\"require_login\", \"*.require_login\"]\n"
    );
    // Twice is once.
    let before = text.clone();
    Project::mark_as(&mut text, "require_login", "auth");
    assert_eq!(text, before);
    let project = Project::parse(&text).expect("it reads");
    let over = project.over(Catalog::parse(PYTHON).expect("it reads"), "python");
    assert_eq!(over.marks[0].kind, "auth");
}
