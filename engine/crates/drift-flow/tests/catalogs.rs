//! Every pack's catalog together: what one inherits from another, the
//! families that makes, a project's rules over all of them; and the
//! catalogs the packs in this repository really have.

mod common;

use std::collections::BTreeMap;

use common::{JAVASCRIPT, PYTHON, languages, read_with, reader, root};
use drift_flow::{Catalog, Catalogs, Project, Reader};

fn catalog(text: &str) -> Catalog {
    Catalog::parse(text).unwrap_or_else(|why| panic!("{why}"))
}

fn named(rules: &[drift_flow::Rule]) -> Vec<&str> {
    rules.iter().map(|rule| rule.name.as_str()).collect()
}

fn raw(catalogs: &[(&str, &str)]) -> BTreeMap<String, Catalog> {
    catalogs
        .iter()
        .map(|(pack, text)| ((*pack).to_string(), catalog(text)))
        .collect()
}

const TYPESCRIPT: &str = "inherits = \"javascript\"\nfunctions = \"(function_declaration) @function\"\n\n[[sink]]\nname = \"Decorated\"\nkind = \"sql\"\nsymbols = [\"*.find\"]\n";
const TSX: &str = "\
inherits = \"typescript\"
calls = \"(new_expression constructor: (_) @callee) @call\"

[[sink]]
name = \"SQL\"
kind = \"sql\"
symbols = [\"*.run\"]
";

#[test]
fn a_catalog_that_inherits_is_the_other_with_its_own_over_it() {
    let (catalogs, problems) = Catalogs::resolve(raw(&[
        ("tsx", TSX),
        ("typescript", TYPESCRIPT),
        ("javascript", JAVASCRIPT),
        ("python", PYTHON),
    ]));
    assert!(problems.is_empty(), "{problems:?}");
    assert_eq!(
        catalogs.packs(),
        ["javascript", "python", "tsx", "typescript"]
    );
    let javascript = catalogs.get("javascript").expect("its own");
    assert_eq!(javascript, &catalog(JAVASCRIPT));

    let typescript = catalogs.get("typescript").expect("javascript's, and more");
    assert_eq!(
        typescript.inherits, None,
        "it is whole: nothing is left to look up"
    );
    assert_eq!(
        typescript.functions.as_deref(),
        Some("(function_declaration) @function"),
        "its own word for a function, which is not JavaScript's"
    );
    assert_eq!(typescript.calls, javascript.calls);
    assert_eq!(named(&typescript.sources), ["Request"]);
    assert_eq!(named(&typescript.sinks), ["SQL", "Decorated"]);

    // What inherits from what inherits has all three, and its own
    // word where it says one: a rule of a name takes that rule's place.
    let tsx = catalogs.get("tsx").expect("typescript's, and more");
    assert_eq!(
        tsx.functions, typescript.functions,
        "what it inherits is what that one ended with"
    );
    assert_eq!(
        tsx.calls.as_deref(),
        Some("(new_expression constructor: (_) @callee) @call"),
        "its own word for a call, which is not JavaScript's"
    );
    assert_eq!(named(&tsx.sinks), ["Decorated", "SQL"]);
    assert_eq!(tsx.sinks[1].symbols, ["*.run"]);
    assert_eq!(
        named(&typescript.sinks),
        ["SQL", "Decorated"],
        "and typescript's is as it was"
    );

    // Languages that share a catalog call each other's functions.
    assert_eq!(catalogs.family("javascript"), Some("javascript"));
    assert_eq!(catalogs.family("typescript"), Some("javascript"));
    assert_eq!(catalogs.family("tsx"), Some("javascript"));
    assert_eq!(catalogs.family("python"), Some("python"));
    assert_eq!(catalogs.family("rust"), None);
    assert!(catalogs.get("rust").is_none());
}

#[test]
fn what_cannot_be_inherited_is_said_and_left_out() {
    let (catalogs, problems) = Catalogs::resolve(raw(&[
        ("a", "inherits = \"b\"\n"),
        ("b", "inherits = \"a\"\n"),
        ("c", "inherits = \"nothing\"\n"),
        ("d", "inherits = \"c\"\n"),
        ("e", "inherits = \"e\"\n"),
        ("python", PYTHON),
    ]));
    assert_eq!(catalogs.packs(), ["python"]);
    assert_eq!(
        problems,
        [
            "a/flow.toml: it inherits b, whose catalog cannot be made whole",
            "b/flow.toml: it inherits a, whose catalog cannot be made whole",
            "c/flow.toml: it inherits nothing, which has no catalog",
            "d/flow.toml: it inherits c, whose catalog cannot be made whole",
            "e/flow.toml: it inherits itself",
        ]
    );
}

#[test]
fn a_projects_rules_go_over_every_catalog() {
    let (catalogs, _) = Catalogs::resolve(raw(&[
        ("javascript", JAVASCRIPT),
        ("typescript", TYPESCRIPT),
        ("python", PYTHON),
    ]));
    let project = Project::parse(
        "disable = [\"SQL\"]\n\
         [[sink]]\nname = \"Ours\"\nkind = \"command\"\nsymbols = [\"run_shell\"]\n\
         [[source]]\nname = \"Queue\"\nkind = \"queue\"\nlanguage = \"typescript\"\nsymbols = [\"queue.get\"]\n",
    )
    .expect("it reads");
    let over = catalogs.over(&project);
    assert_eq!(
        named(&over.get("python").expect("python").sinks),
        ["Eval", "Ours"]
    );
    assert_eq!(
        named(&over.get("javascript").expect("javascript").sinks),
        ["Ours"]
    );
    assert_eq!(
        named(&over.get("typescript").expect("typescript").sinks),
        ["Decorated", "Ours"]
    );
    assert_eq!(
        named(&over.get("typescript").expect("typescript").sources),
        ["Request", "Queue"]
    );
    assert_eq!(
        named(&over.get("javascript").expect("javascript").sources),
        ["Request"],
        "a rule is for the language it names"
    );
    assert_eq!(over.family("typescript"), Some("javascript"));
    assert_eq!(
        named(&catalogs.get("python").expect("python").sinks),
        ["SQL", "Eval"],
        "what it went over is as it was"
    );
}

#[test]
fn the_packs_own_catalogs_are_read_and_every_query_in_them_is_right() {
    let mut languages = languages();
    let (catalogs, problems) = Catalogs::load(languages.packs());
    assert!(problems.is_empty(), "{problems:?}");
    assert_eq!(
        catalogs.packs(),
        [
            "bash",
            "c",
            "cpp",
            "csharp",
            "go",
            "java",
            "javascript",
            "kotlin",
            "php",
            "python",
            "ruby",
            "rust",
            "swift",
            "tsx",
            "typescript"
        ]
    );
    assert_eq!(catalogs.family("go"), Some("go"));
    assert_eq!(catalogs.family("rust"), Some("rust"));
    assert_eq!(catalogs.family("tsx"), Some("javascript"));
    assert_eq!(catalogs.family("typescript"), Some("javascript"));
    for pack in catalogs.packs() {
        let language = languages
            .get(pack)
            .unwrap_or_else(|| panic!("the {pack} pack loads"));
        let catalog = catalogs.get(pack).expect("it was listed");
        assert!(
            catalog.functions.is_some() && catalog.calls.is_some(),
            "{pack} says what a function and a call are"
        );
        let (_, problems) = Reader::new(&language, catalog);
        assert!(problems.is_empty(), "{pack}: {problems:?}");
    }
    // The kinds section 7.7 of the plan lists, each language has.
    for pack in ["python", "javascript"] {
        let catalog = catalogs.get(pack).expect("it was listed");
        let kinds = |rules: &[drift_flow::Rule]| -> Vec<String> {
            rules.iter().map(|rule| rule.kind.clone()).collect()
        };
        for source in ["request", "environment", "file", "argv"] {
            assert!(
                kinds(&catalog.sources).contains(&source.to_string()),
                "{pack} has no source of the kind {source}"
            );
        }
        for sink in ["sql", "command", "eval", "path", "outbound", "template"] {
            assert!(
                kinds(&catalog.sinks).contains(&sink.to_string()),
                "{pack} has no sink of the kind {sink}"
            );
        }
    }
}

#[test]
fn go_and_rust_have_the_kinds_they_can_be_told_by() {
    let languages = languages();
    let (catalogs, problems) = Catalogs::load(languages.packs());
    assert!(problems.is_empty(), "{problems:?}");
    // Neither has an eval, and what is unsafe to load is not told by
    // a call in either: the rest of what section 7.7 lists, both have.
    for pack in ["go", "rust"] {
        let catalog = catalogs.get(pack).expect("it was listed");
        let kinds = |rules: &[drift_flow::Rule]| -> Vec<String> {
            rules.iter().map(|rule| rule.kind.clone()).collect()
        };
        for source in ["request", "environment", "file", "argv", "input"] {
            assert!(
                kinds(&catalog.sources).contains(&source.to_string()),
                "{pack} has no source of the kind {source}"
            );
        }
        for sink in ["sql", "command", "path", "outbound", "template"] {
            assert!(
                kinds(&catalog.sinks).contains(&sink.to_string()),
                "{pack} has no sink of the kind {sink}"
            );
        }
    }
}

/// What the pack's own catalog finds in `source`: each source and
/// each sink as its rule and its line, counted from 1.
fn found_by_the_pack(pack: &str, source: &str) -> (Vec<String>, Vec<String>) {
    let catalog = std::fs::read_to_string(root().join("packs").join(pack).join("flow.toml"))
        .expect("the pack has a catalog");
    let facts = read_with(&reader(pack, &catalog), pack, source);
    let said = |sites: &[drift_flow::Site]| -> Vec<String> {
        sites
            .iter()
            .map(|site| format!("{} {}", site.at.line + 1, site.rule))
            .collect()
    };
    (said(&facts.sources), said(&facts.sinks))
}

#[test]
fn in_go_a_query_asked_for_a_name_is_a_source_and_one_handed_sql_is_a_sink() {
    let (sources, sinks) = found_by_the_pack(
        "go",
        "package main

func handle(c *gin.Context) {
\tname := c.Query(\"name\")
\tkeys := r.URL.Query()
\trows, _ := db.Query(\"SELECT * FROM notes WHERE owner = '\" + name + \"'\")
\trows, _ = db.Query(q)
\trows, _ = db.Query(\"SELECT * FROM notes WHERE owner = ?\", name)
\tdb.ExecContext(ctx, q)
\tdb.ExecContext(ctx, \"DELETE FROM notes\")
\tdb.Exec(\"DELETE FROM notes\")
\tos.Getenv(\"HOME\")
\t_ = os.Args[1]
}
",
    );
    assert_eq!(
        sources,
        [
            "4 Gin or Echo request data",
            "5 net/http request data",
            "12 Environment",
            "13 Command line",
        ]
    );
    assert_eq!(
        sinks,
        ["6 SQL execution", "7 SQL execution", "9 SQL execution"]
    );
}

#[test]
fn in_rust_a_handlers_extractors_are_sources_and_paths_are_names_either_way() {
    let (sources, sinks) = found_by_the_pack(
        "rust",
        "async fn handle(Query(q): Query<Params>, body: web::Json<Body>, n: u32) {
    let home = std::env::var(\"HOME\");
    let first = env::args().nth(1);
    std::process::Command::new(&q.cmd);
    Command::new(&q.cmd);
    std::fs::write(&q.path, \"\");
    fs::write(&q.path, \"\");
    conn.execute(&q.sql, []);
    let made = Connection::open(\"notes.db\");
    let page = Html(q.name);
}
",
    );
    assert_eq!(
        sources,
        [
            "1 Request extractor",
            "1 Request extractor",
            "2 Environment",
            "3 Command line",
        ]
    );
    assert_eq!(
        sinks,
        [
            "4 Command execution",
            "5 Command execution",
            "6 File path",
            "7 File path",
            "8 SQL execution",
            "10 Template rendering",
        ]
    );
}

#[test]
fn in_bash_what_a_script_is_handed_is_a_source_and_a_shell_handed_it_a_sink() {
    let (sources, sinks) = found_by_the_pack(
        "bash",
        "#!/bin/bash
name=\"$1\"
all=\"${@}\"
read -r answer
count=$#
deploy() {
    eval \"$answer\"
    bash -c \"$name\"
    bash ./build.sh
    psql -c \"SELECT * FROM t WHERE n = '$name'\"
    curl \"$2\"
}
",
    );
    assert_eq!(
        sources,
        [
            "2 Command line",
            "3 Command line",
            "4 What is typed",
            "11 Command line",
        ]
    );
    assert_eq!(
        sinks,
        [
            "7 Code evaluation",
            "8 Command execution",
            "10 SQL execution",
            "11 Outbound request",
        ]
    );
}

#[test]
fn in_bash_the_scripts_own_path_is_no_source() {
    let (sources, sinks) = found_by_the_pack(
        "bash",
        "#!/bin/bash
source \"$(dirname \"$0\")/utils.sh\"
. \"${0%/*}/lib.sh\"
echo \"usage: $0 name\"
eval \"$10\"
",
    );
    assert_eq!(sources, ["5 Command line"]);
    assert_eq!(
        sinks,
        [
            "2 Code evaluation",
            "3 Code evaluation",
            "5 Code evaluation"
        ]
    );
}

#[test]
fn ruby_catalog_finds_web_and_runtime_boundaries_without_static_dispatch_or_plain_sql() {
    let (sources, sinks) = found_by_the_pack(
        "ruby",
        r##"def show
  key = params[:id]
  query = request.query_parameters
  token = ENV["TOKEN"]
  argument = ARGV[0]
  line = gets
  File.read(key)
  send_file key
  redirect_to key
  Net::HTTP.get(key)
  URI.open(key)
  connection.execute(query)
  Record.find_by_sql(query)
  Record.where("name = #{key}")
  Record.order("name #{key}")
  Record.where("name = ?", key)
  Record.order(:name)
  item.public_send(:fixed, key)
  item.public_send(key)
  item.send(key)
  eval(line)
  item.instance_eval(line)
  Item.class_eval(line)
  system(argument)
  exec(argument)
  spawn(argument)
  Open3.capture3(argument)
  IO.popen(argument)
  `#{argument}`
end
"##,
    );
    assert_eq!(
        sources,
        [
            "2 Rails request data",
            "3 Rails request data",
            "4 Environment",
            "5 Command line",
            "6 Standard input",
            "7 File contents"
        ]
    );
    assert_eq!(
        sinks,
        [
            "7 File path",
            "8 File path",
            "9 Redirect",
            "10 Outbound request",
            "11 Outbound request",
            "12 SQL execution",
            "13 SQL execution",
            "14 SQL execution",
            "15 SQL execution",
            "19 Dynamic dispatch",
            "20 Dynamic dispatch",
            "21 Code evaluation",
            "22 Code evaluation",
            "23 Code evaluation",
            "24 Command execution",
            "25 Command execution",
            "26 Command execution",
            "27 Command execution",
            "28 Command execution",
            "29 Command execution",
        ]
    );
}

#[test]
fn ruby_controller_paths_reach_the_sink_in_another_file() {
    let paths = common::really_told(&[
        (
            "app/controllers/items_controller.rb",
            "class ItemsController\n  def show\n    Files.load_item(params[:name])\n  end\nend\n",
        ),
        (
            "app/services/files.rb",
            "class Files\n  def self.load_item(name)\n    File.open(name)\n  end\nend\n",
        ),
    ]);
    assert!(
        paths.iter().any(
            |path| path.first().unwrap().contains("items_controller.rb:3")
                && path.last().unwrap().contains("files.rb:3")
        ),
        "{paths:?}"
    );
}
