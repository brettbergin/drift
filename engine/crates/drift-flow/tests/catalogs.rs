//! Every pack's catalog together: what one inherits from another, the
//! families that makes, a project's rules over all of them; and the
//! catalogs the packs in this repository really have.

mod common;

use std::collections::BTreeMap;

use common::{JAVASCRIPT, PYTHON, languages};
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
        ["javascript", "python", "tsx", "typescript"]
    );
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
