//! A folder's own rules as a console edits them: `.drift/flow.toml`
//! changed an entry at a time, as text, with the person's comments,
//! order, and spacing left as they were; and the `[look]` table that
//! says how far a look goes.

use drift_flow::{Bounds, Edit, Look, Project, edit};
use serde_json::json;

/// The edits `value` says, as a command is handed them.
fn edits(value: serde_json::Value) -> Vec<Edit> {
    serde_json::from_value(value).expect("edits read")
}

fn edited(text: &str, value: serde_json::Value) -> String {
    edit(text, &edits(value)).expect("the edits apply")
}

const WRITTEN: &str = r#"# Our rules. Kept by hand too.
disable = ["Template rendering"]

# The shell we wrap.
[[sink]]
name = "Our own shell"
kind = "command" # what it is
symbols = ["run_shell", "*.run_shell"]

[[require]]
name = "Logins first"
from = "request"
to = "sql"
through = "auth"
"#;

#[test]
fn a_look_table_says_how_far_a_look_goes() {
    let project = Project::parse("[look]\ndepth = 12\nlimit = 900\n").expect("it reads");
    assert_eq!(
        project.look(),
        Look {
            depth: Some(12),
            limit: Some(900),
            ..Look::default()
        }
    );
    let bounds = project.look().over(Bounds::default());
    assert_eq!(bounds.depth, 12);
    assert_eq!(bounds.limit, 900);
    assert_eq!(bounds.returns, Bounds::default().returns);
    assert_eq!(bounds.each, Bounds::default().each);
}

#[test]
fn a_look_table_out_of_range_or_misspelled_is_refused() {
    let too_deep = Project::parse("[look]\ndepth = 33\n").expect_err("refused");
    assert!(too_deep.contains("depth"), "{too_deep}");
    let none_each = Project::parse("[look]\neach = 0\n").expect_err("refused");
    assert!(none_each.contains("each"), "{none_each}");
    assert!(Project::parse("[look]\ndepht = 3\n").is_err());
    assert!(Project::parse("[look]\nlimit = -1\n").is_err());
}

#[test]
fn switching_a_rule_off_and_on_keeps_the_rest_as_written() {
    let off = edited(
        WRITTEN,
        json!([{"op": "disable", "name": "Code evaluation"}]),
    );
    assert_eq!(
        off,
        WRITTEN.replace(
            "disable = [\"Template rendering\"]",
            "disable = [\"Template rendering\", \"Code evaluation\"]"
        )
    );
    // Twice is once.
    assert_eq!(
        edited(&off, json!([{"op": "disable", "name": "Code evaluation"}])),
        off
    );
    let on = edited(&off, json!([{"op": "enable", "name": "Code evaluation"}]));
    assert_eq!(on, WRITTEN);
    // The last name taken out takes the list with it.
    let none = edited(
        WRITTEN,
        json!([{"op": "enable", "name": "Template rendering"}]),
    );
    assert!(!none.contains("disable"), "{none}");
    assert!(
        none.starts_with("# Our rules. Kept by hand too.\n"),
        "{none}"
    );
}

#[test]
fn a_file_with_no_disable_is_given_one_above_its_rules() {
    let text = "[[sink]]\nname = \"Ours\"\nkind = \"command\"\nsymbols = [\"run\"]\n";
    let off = edited(text, json!([{"op": "disable", "name": "Ours"}]));
    assert_eq!(off, format!("disable = [\"Ours\"]\n{text}"));
    assert_eq!(
        edited("", json!([{"op": "disable", "name": "Ours"}])),
        "disable = [\"Ours\"]\n"
    );
}

#[test]
fn a_disable_that_is_not_a_list_is_not_written_over() {
    let why = edit(
        "disable = \"Ours\"\n",
        &edits(json!([{"op": "disable", "name": "Theirs"}])),
    )
    .expect_err("refused");
    assert!(why.contains("disable"), "{why}");
}

#[test]
fn a_rule_is_added_under_the_last_of_its_kind() {
    let added = edited(
        WRITTEN,
        json!([{"op": "put", "as": "sink", "rule": {
            "name": "Queue send", "kind": "outbound", "symbols": ["*.send"]
        }}]),
    );
    assert!(
        added.contains(
            "symbols = [\"run_shell\", \"*.run_shell\"]\n\n[[sink]]\nname = \"Queue send\"\nkind = \"outbound\"\nsymbols = [\"*.send\"]\n\n[[require]]"
        ),
        "{added}"
    );
    let project = Project::parse(&added).expect("it reads");
    assert_eq!(project.rules().count(), 2);
}

#[test]
fn a_rule_is_changed_where_it_is_and_its_comments_stay() {
    let changed = edited(
        WRITTEN,
        json!([{"op": "put", "as": "sink", "rule": {
            "name": "Our own shell", "kind": "exec", "symbols": ["run_shell", "*.run_shell"]
        }}]),
    );
    assert_eq!(
        changed,
        WRITTEN.replace(
            "kind = \"command\" # what it is",
            "kind = \"exec\" # what it is"
        )
    );
}

#[test]
fn a_rule_can_be_renamed_and_given_a_query() {
    let changed = edited(
        WRITTEN,
        json!([{"op": "put", "as": "sink", "was": "Our own shell", "rule": {
            "name": "Shell", "kind": "command", "language": "python",
            "query": "(call) @sink", "symbols": []
        }}]),
    );
    let project = Project::parse(&changed).expect("it reads");
    let (what, language, rule) = project.rules().next().expect("one rule");
    assert_eq!(what, "sink");
    assert_eq!(language, Some("python"));
    assert_eq!(rule.name, "Shell");
    assert_eq!(rule.query.as_deref(), Some("(call) @sink"));
    assert!(rule.symbols.is_empty());
    assert!(!changed.contains("symbols"), "{changed}");
    assert!(
        changed.contains("# The shell we wrap.\n[[sink]]\nname = \"Shell\""),
        "{changed}"
    );
}

#[test]
fn changing_a_rule_that_is_gone_is_refused() {
    let why = edit(
        WRITTEN,
        &edits(json!([{"op": "put", "as": "sink", "was": "Gone", "rule": {
            "name": "Gone", "kind": "command", "symbols": ["x"]
        }}])),
    )
    .expect_err("refused");
    assert!(why.contains("Gone"), "{why}");
}

#[test]
fn a_rule_is_taken_out_with_what_it_says() {
    let out = edited(
        WRITTEN,
        json!([{"op": "remove", "as": "sink", "name": "Our own shell"}]),
    );
    assert!(!out.contains("Our own shell"), "{out}");
    assert!(!out.contains("run_shell"), "{out}");
    assert!(out.contains("[[require]]"), "{out}");
    // What is not there is taken out already.
    assert_eq!(
        edited(
            &out,
            json!([{"op": "remove", "as": "sink", "name": "Our own shell"}])
        ),
        out
    );
}

#[test]
fn a_rule_the_engine_would_refuse_is_not_written() {
    let why = edit(
        WRITTEN,
        &edits(json!([{"op": "put", "as": "source", "rule": {
            "name": "Nothing", "kind": "request", "symbols": []
        }}])),
    )
    .expect_err("refused");
    assert!(why.contains("would find nothing"), "{why}");
    let why = edit(
        WRITTEN,
        &edits(json!([{"op": "put", "as": "source", "rule": {
            "name": "Queried", "kind": "request", "query": "(call) @source"
        }}])),
    )
    .expect_err("refused");
    assert!(why.contains("no language"), "{why}");
}

#[test]
fn edits_are_made_together_or_not_at_all() {
    let why = edit(
        WRITTEN,
        &edits(json!([
            {"op": "disable", "name": "Code evaluation"},
            {"op": "put", "as": "sink", "rule": {"name": "", "kind": "x", "symbols": ["y"]}}
        ])),
    );
    assert!(why.is_err());
}

#[test]
fn a_requirement_is_added_changed_and_taken_out() {
    let added = edited(
        WRITTEN,
        json!([{"op": "require", "requirement": {
            "name": "No eval", "from": "*", "to": "eval"
        }}]),
    );
    let project = Project::parse(&added).expect("it reads");
    let names: Vec<&str> = project
        .requirements()
        .iter()
        .map(|r| r.name.as_str())
        .collect();
    assert_eq!(names, ["Logins first", "No eval"]);
    let changed = edited(
        &added,
        json!([{"op": "require", "requirement": {
            "name": "Logins first", "from": "request", "to": "sql",
            "message": "call require_login first"
        }}]),
    );
    let project = Project::parse(&changed).expect("it reads");
    let first = &project.requirements()[0];
    assert_eq!(first.through, None);
    assert_eq!(first.message.as_deref(), Some("call require_login first"));
    let out = edited(&changed, json!([{"op": "unrequire", "name": "No eval"}]));
    assert_eq!(
        Project::parse(&out).expect("it reads").requirements().len(),
        1
    );
    assert!(!out.contains("No eval"), "{out}");
}

#[test]
fn tests_and_bounds_are_set_and_taken_back() {
    let set = edited(
        WRITTEN,
        json!([
            {"op": "tests", "value": true},
            {"op": "look", "bound": "depth", "value": 12},
            {"op": "look", "bound": "limit", "value": 900}
        ]),
    );
    let project = Project::parse(&set).expect("it reads");
    assert!(project.tests());
    assert_eq!(project.look().depth, Some(12));
    assert_eq!(project.look().limit, Some(900));
    assert!(set.starts_with("# Our rules. Kept by hand too.\n"), "{set}");
    let back = edited(
        &set,
        json!([
            {"op": "tests", "value": false},
            {"op": "look", "bound": "depth", "value": null},
            {"op": "look", "bound": "limit", "value": null}
        ]),
    );
    assert_eq!(back, WRITTEN);
    let why = edit(
        WRITTEN,
        &edits(json!([{"op": "look", "bound": "depth", "value": 99}])),
    )
    .expect_err("refused");
    assert!(why.contains("depth"), "{why}");
    assert!(
        serde_json::from_value::<Vec<Edit>>(json!([{"op": "look", "bound": "width", "value": 1}]))
            .is_err()
    );
}

#[test]
fn a_mark_with_a_definition_is_written_inline() {
    let added = edited(
        "",
        json!([{"op": "put", "as": "sink", "rule": {
            "name": "run (marked at store/db.py:12)", "kind": "marked",
            "symbols": ["run", "*.run"],
            "defined": {"file": "store/db.py", "line": 11}
        }}]),
    );
    assert!(
        added.contains("defined = { file = \"store/db.py\", line = 11 }"),
        "{added}"
    );
    let project = Project::parse(&added).expect("it reads");
    let (_, _, rule) = project.rules().next().expect("one rule");
    assert_eq!(rule.defined.as_ref().map(|at| at.line), Some(11));
}

#[test]
fn text_that_is_not_toml_is_not_written_over() {
    let why =
        edit("[[sink\n", &edits(json!([{"op": "tests", "value": true}]))).expect_err("refused");
    assert!(why.contains("line 1"), "{why}");
}

#[test]
fn a_sink_says_which_argument_is_judged_and_whether_it_builds() {
    let text = edited(
        WRITTEN,
        json!([{"op": "put", "as": "sink", "rule": {
            "name": "Our own shell", "kind": "command",
            "symbols": ["run_shell", "*.run_shell"], "argument": 1, "builds": true,
        }}]),
    );
    assert!(text.contains("kind = \"command\" # what it is\n"), "{text}");
    assert!(text.contains("argument = 1\nbuilds = true\n"), "{text}");
    let rule = Project::parse(&text)
        .expect("it reads")
        .rules()
        .find(|(_, _, rule)| rule.name == "Our own shell")
        .map(|(_, _, rule)| rule.clone())
        .expect("the rule");
    assert_eq!((rule.argument, rule.builds), (Some(1), true));
    // Taken back, the lines go.
    let back = edited(
        &text,
        json!([{"op": "put", "as": "sink", "rule": {
            "name": "Our own shell", "kind": "command", "symbols": ["run_shell", "*.run_shell"],
        }}]),
    );
    assert_eq!(back, WRITTEN);
    // Only a sink is handed anything to judge.
    let source = edit(
        WRITTEN,
        &edits(json!([{"op": "put", "as": "source", "rule": {
            "name": "Ours", "kind": "request", "symbols": ["ours"], "argument": 0,
        }}])),
    );
    assert!(source.is_err(), "{source:?}");
}

#[test]
fn servers_are_switched_on_in_the_look_table_and_off_again() {
    let on = edited(WRITTEN, json!([{"op": "servers", "on": true}]));
    assert!(on.contains("\n[look]\nservers = true\n"), "{on}");
    assert_eq!(
        Project::parse(&on).expect("it reads").look().servers,
        Some(true)
    );
    let off = edited(&on, json!([{"op": "servers", "on": false}]));
    assert_eq!(off, WRITTEN);
}
