//! A catalog: what a pack's `flow.toml` says a function, a call, a
//! source, and a sink are in its language; and what a project's own
//! `.drift/flow.toml` adds to that and takes away.

use drift_flow::{Catalog, Project, Rule, names};

const PYTHON: &str = r#"
functions = "(function_definition name: (identifier) @name) @function"
calls = "(call function: (_) @callee) @call"

[[source]]
name = "Flask request data"
kind = "request"
framework = "flask"
query = "(attribute) @source"

[[source]]
name = "What is typed"
kind = "input"
symbols = ["input"]

[[sink]]
name = "SQL execution"
kind = "sql"
symbols = ["*.execute", "*.executemany"]
"#;

fn rule(name: &str, kind: &str) -> Rule {
    Rule {
        name: name.to_string(),
        kind: kind.to_string(),
        ..Rule::default()
    }
}

#[test]
fn a_catalog_says_what_functions_calls_sources_and_sinks_are() {
    let catalog = Catalog::parse(PYTHON).expect("it reads");
    assert_eq!(catalog.inherits, None);
    assert_eq!(
        catalog.functions.as_deref(),
        Some("(function_definition name: (identifier) @name) @function")
    );
    assert_eq!(
        catalog.calls.as_deref(),
        Some("(call function: (_) @callee) @call")
    );
    assert_eq!(
        catalog.sources,
        [
            Rule {
                framework: Some("flask".to_string()),
                query: Some("(attribute) @source".to_string()),
                ..rule("Flask request data", "request")
            },
            Rule {
                symbols: vec!["input".to_string()],
                ..rule("What is typed", "input")
            },
        ]
    );
    assert_eq!(
        catalog.sinks,
        [Rule {
            symbols: vec!["*.execute".to_string(), "*.executemany".to_string()],
            ..rule("SQL execution", "sql")
        }]
    );
}

#[test]
fn a_catalog_may_be_another_languages_with_more() {
    let catalog = Catalog::parse("inherits = \"javascript\"\n").expect("it reads");
    assert_eq!(catalog.inherits.as_deref(), Some("javascript"));
    assert_eq!((catalog.functions, catalog.calls), (None, None));
    assert!(catalog.sources.is_empty() && catalog.sinks.is_empty());
}

#[test]
fn what_is_wrong_with_a_catalog_is_said() {
    let wrong = |text: &str| Catalog::parse(text).expect_err("it is wrong");
    // A rule that could find nothing.
    let nothing = wrong("[[sink]]\nname = \"SQL\"\nkind = \"sql\"\n");
    assert!(
        nothing.contains("SQL") && nothing.contains("neither a query nor symbols"),
        "{nothing}"
    );
    // A rule nobody could name in a report.
    let unnamed = wrong("[[source]]\nkind = \"request\"\nsymbols = [\"input\"]\n");
    assert!(unnamed.contains("name"), "{unnamed}");
    let no_kind = wrong("[[source]]\nname = \"x\"\nsymbols = [\"input\"]\n");
    assert!(no_kind.contains("kind"), "{no_kind}");
    // A word that means nothing here: a misspelling is not let pass.
    let misspelt = wrong("[[sink]]\nname = \"SQL\"\nkind = \"sql\"\nsymbol = [\"x\"]\n");
    assert!(misspelt.contains("symbol"), "{misspelt}");
    let stray = wrong("sinks = []\n");
    assert!(stray.contains("sinks"), "{stray}");
    // Not TOML at all.
    assert!(!wrong("[[sink\n").is_empty());
    // Whatever is wrong is said in one line, with the line it is on.
    for text in [
        "[[sink\n",
        "sinks = []\n",
        "\n\n[[sink]]\nname = \"SQL\"\nkind = \"sql\"\nsymbol = [\"x\"]\n",
    ] {
        let said = wrong(text);
        assert!(!said.contains('\n'), "{said:?}");
        assert!(said.starts_with("line "), "{said:?}");
    }
    assert!(misspelt.starts_with("line 4: "), "{misspelt}");
    // A pattern for names that can match nothing.
    let empty = wrong("[[sink]]\nname = \"SQL\"\nkind = \"sql\"\nsymbols = [\"\"]\n");
    assert!(empty.contains("SQL") && empty.contains("empty"), "{empty}");
    // Two rules of one name cannot be told apart, or switched off apart.
    let twice = wrong(
        "[[sink]]\nname = \"SQL\"\nkind = \"sql\"\nsymbols = [\"a\"]\n\
         [[sink]]\nname = \"SQL\"\nkind = \"sql\"\nsymbols = [\"b\"]\n",
    );
    assert!(twice.contains("SQL") && twice.contains("two"), "{twice}");
}

#[test]
fn a_name_in_a_catalog_is_matched_against_what_is_called() {
    // A name alone is that name and no other.
    assert!(names("eval", "eval"));
    assert!(!names("eval", "evaluate"));
    assert!(!names("eval", "x.eval"));
    assert!(!names("eval", "medieval"));
    // With what it is called on.
    assert!(names("os.system", "os.system"));
    assert!(!names("os.system", "myos.system"));
    assert!(!names("os.system", "os.system.again"));
    // A star is anything, and something.
    assert!(names("*.execute", "cursor.execute"));
    assert!(names("*.execute", "self.db.cursor().execute"));
    assert!(!names("*.execute", "execute"), "a star is not nothing");
    assert!(!names("*.execute", ".execute"));
    assert!(!names("*.execute", "cursor.executemany"));
    assert!(names("subprocess.*", "subprocess.run"));
    assert!(names("subprocess.*", "subprocess.check_output"));
    assert!(!names("subprocess.*", "subprocess"));
    assert!(names("*.cursor.*", "db.cursor.execute"));
    assert!(!names("*.cursor.*", "db.cursors.execute"));
    assert!(names("a*c*e", "abcde"));
    assert!(
        names("a*c*e", "abcdcde"),
        "a star takes as little or as much as lets the rest fit"
    );
    assert!(!names("a*c*e", "abde"));
    // However it is spaced, and whether it is asked for gently.
    assert!(names("os.system", "os . system"));
    assert!(names("os.system", "os\n    .system"));
    assert!(names("*.query", "db?.query"));
    assert!(names("db.query", "db?.query"));
    assert!(
        names("*.unwrap", "value!.unwrap"),
        "nor does insisting change what is called"
    );
}

const PROJECT: &str = r#"
disable = ["What is typed"]

[[source]]
name = "The queue"
kind = "queue"
language = "python"
symbols = ["queue.get"]

[[sink]]
name = "Our own shell"
kind = "command"
symbols = ["run_shell", "*.run_shell"]

[[sink]]
name = "Templates"
kind = "template"
language = "javascript"
query = "(template_string) @sink"
"#;

#[test]
fn a_project_adds_rules_and_switches_rules_off() {
    let project = Project::parse(PROJECT).expect("it reads");
    let python = project.over(Catalog::parse(PYTHON).expect("it reads"), "python");
    let sources: Vec<&str> = python
        .sources
        .iter()
        .map(|rule| rule.name.as_str())
        .collect();
    assert_eq!(
        sources,
        ["Flask request data", "The queue"],
        "one switched off, one added"
    );
    let sinks: Vec<&str> = python.sinks.iter().map(|rule| rule.name.as_str()).collect();
    assert_eq!(
        sinks,
        ["SQL execution", "Our own shell"],
        "a rule for no one language is for all"
    );
    assert_eq!(python.sinks[1].symbols, ["run_shell", "*.run_shell"]);
    assert_eq!(
        python.functions.as_deref(),
        Some("(function_definition name: (identifier) @name) @function"),
        "the rest is as it was"
    );

    let javascript = project.over(Catalog::default(), "javascript");
    let sinks: Vec<&str> = javascript
        .sinks
        .iter()
        .map(|rule| rule.name.as_str())
        .collect();
    assert_eq!(sinks, ["Our own shell", "Templates"]);
    assert!(javascript.sources.is_empty(), "the queue is Python's");
}

#[test]
fn a_projects_rule_takes_the_place_of_a_packs_of_the_same_name() {
    let project = Project::parse(
        "[[sink]]\nname = \"SQL execution\"\nkind = \"sql\"\nsymbols = [\"db.run\"]\n\
         [[source]]\nname = \"What is typed\"\nkind = \"input\"\nlanguage = \"ruby\"\nsymbols = [\"gets\"]\n",
    )
    .expect("it reads");
    let python = project.over(Catalog::parse(PYTHON).expect("it reads"), "python");
    assert_eq!(python.sinks.len(), 1, "one rule of that name, not two");
    assert_eq!(
        python.sinks[0].symbols,
        ["db.run"],
        "and it is the project's"
    );
    assert_eq!(
        python.sources[1].symbols,
        ["input"],
        "a rule for another language takes no rule's place here"
    );
}

#[test]
fn switching_off_is_by_name_and_only_that_name() {
    let project =
        Project::parse("disable = [\"SQL\", \"Flask request data\"]\n").expect("it reads");
    let python = project.over(Catalog::parse(PYTHON).expect("it reads"), "python");
    let sources: Vec<&str> = python
        .sources
        .iter()
        .map(|rule| rule.name.as_str())
        .collect();
    assert_eq!(sources, ["What is typed"]);
    assert_eq!(python.sinks.len(), 1, "\"SQL\" is not \"SQL execution\"");
}

#[test]
fn what_is_wrong_with_a_projects_rules_is_said() {
    let wrong = |text: &str| Project::parse(text).expect_err("it is wrong");
    // A query is written for one language's trees.
    let which = wrong(
        "[[sink]]\nname = \"Templates\"\nkind = \"template\"\nquery = \"(template_string) @sink\"\n",
    );
    assert!(
        which.contains("Templates") && which.contains("language"),
        "{which}"
    );
    let nothing = wrong("[[source]]\nname = \"x\"\nkind = \"y\"\n");
    assert!(nothing.contains("neither a query nor symbols"), "{nothing}");
    let stray = wrong("functions = \"(x)\"\n");
    assert!(stray.contains("functions"), "{stray}");
    // An empty file is a project with nothing to say.
    let nothing = Project::parse("").expect("it reads");
    assert_eq!(
        nothing.over(Catalog::parse(PYTHON).expect("it reads"), "python"),
        Catalog::parse(PYTHON).expect("it reads")
    );
}

#[test]
fn marking_a_name_writes_a_rule_a_project_reads_back() {
    let mut text = String::new();
    Project::mark(&mut text, "run_query", true);
    Project::mark(&mut text, "read_queue", false);
    // Marked again, nothing is written twice.
    let once = text.clone();
    Project::mark(&mut text, "run_query", true);
    assert_eq!(text, once);
    let project = Project::parse(&text).unwrap_or_else(|why| panic!("{why}\n{text}"));
    let catalog = project.over(Catalog::default(), "go");
    assert_eq!(catalog.sinks.len(), 1);
    assert_eq!(catalog.sinks[0].name, "run_query (marked)");
    assert_eq!(catalog.sinks[0].kind, "marked");
    assert_eq!(
        catalog.sinks[0].symbols,
        ["run_query", "*.run_query"],
        "however it is called"
    );
    assert_eq!(catalog.sources.len(), 1);
    assert_eq!(catalog.sources[0].name, "read_queue (marked)");

    // What a person wrote in the file is kept as they wrote it.
    let mut theirs = "# ours\ndisable = [\"SQL execution\"]\n".to_string();
    Project::mark(&mut theirs, "render", true);
    assert!(
        theirs.starts_with("# ours\ndisable = [\"SQL execution\"]\n"),
        "{theirs}"
    );
    let project = Project::parse(&theirs).unwrap_or_else(|why| panic!("{why}\n{theirs}"));
    let python = project.over(Catalog::parse(PYTHON).expect("it reads"), "python");
    let sinks: Vec<&str> = python.sinks.iter().map(|rule| rule.name.as_str()).collect();
    assert_eq!(sinks, ["render (marked)"]);
}

#[test]
fn a_project_can_have_its_tests_looked_through() {
    // Left out unless the folder says otherwise.
    assert!(!Project::parse("").expect("it reads").tests());
    assert!(
        !Project::parse("disable = [\"SQL execution\"]\n")
            .expect("it reads")
            .tests()
    );
    assert!(!Project::parse("tests = false\n").expect("it reads").tests());
    let with = Project::parse("tests = true\n\n[[sink]]\nname = \"Ours\"\nkind = \"command\"\nsymbols = [\"run_shell\"]\n")
        .expect("it reads");
    assert!(with.tests());
    assert_eq!(with.over(Catalog::default(), "go").sinks.len(), 1);
    // It is a yes or a no.
    let wrong = Project::parse("tests = \"yes\"\n").expect_err("it is wrong");
    assert!(wrong.contains("line 1"), "{wrong}");
    // A rule marked in a file that says it keeps the word.
    let mut text = "tests = true\n".to_string();
    Project::mark(&mut text, "run_query", true);
    assert!(Project::parse(&text).expect("it reads").tests());
}
