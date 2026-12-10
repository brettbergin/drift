//! Fingerprints and look-alikes: what a function looks like, the
//! functions shaped like one a person pointed at, and that a
//! look-alike is only ever a suggestion. The app is
//! `tests/apps/lookalike`, read by the catalogs the packs really have.

mod common;

use std::collections::HashSet;

use common::{languages, real, root, under};
use drift_flow::{
    Bounds, Breaks, Capabilities, Edit, File, Fingerprint, Left, LookalikeIndex, Project,
    Requirement, Scope, Summaries, capability_census, capability_lookalikes, check_capabilities,
    edit, fingerprints, summaries,
};

fn folder() -> std::path::PathBuf {
    root().join("engine/crates/drift-flow/tests/apps/lookalike")
}

fn app() -> Vec<File> {
    let files = under(&folder());
    let sources: Vec<(&str, &str)> = files
        .iter()
        .filter(|(path, _)| path.ends_with(".py") || path.ends_with(".js"))
        .map(|(path, text)| (path.as_str(), text.as_str()))
        .collect();
    real(&sources)
}

fn project_text() -> String {
    std::fs::read_to_string(folder().join(".drift/flow.toml")).expect("it is there")
}

fn defined(text: &str) -> Capabilities {
    let (shipped, problems) = Capabilities::load(languages().packs());
    assert_eq!(problems, Vec::<String>::new());
    let (capabilities, problems) = shipped.over(&Project::parse(text).expect("it reads"));
    assert_eq!(problems, Vec::<String>::new());
    capabilities
}

struct Read {
    files: Vec<File>,
    all: Summaries,
    index: LookalikeIndex,
}

fn read() -> Read {
    let files = app();
    let all = summaries(&files, &[], &Bounds::default());
    let index = LookalikeIndex::build(&files, &all, &Left::default());
    Read { files, all, index }
}

fn scope(read: &Read, place: &str) -> Scope {
    read.index
        .named(&read.files, &read.all, place)
        .unwrap_or_else(|| panic!("no function {place}"))
        .scope
}

fn print<'a>(read: &'a Read, place: &str) -> &'a Fingerprint {
    read.index.get(scope(read, place)).expect("it has one")
}

/// The look-alikes of `place`, each as `place score`.
fn like(read: &Read, place: &str) -> Vec<(String, f64)> {
    read.index
        .like(scope(read, place), &HashSet::new())
        .into_iter()
        .map(|one| (one.place, one.score))
        .collect()
}

fn places(found: &[(String, f64)]) -> Vec<&str> {
    found.iter().map(|(place, _)| place.as_str()).collect()
}

// ---- the fingerprint ----

#[test]
fn a_fingerprint_says_effects_shape_and_callees() {
    let read = read();
    let retry = print(&read, "app/net/retry.py::get_with_retry");
    assert_eq!(retry.shape.parameters, ["url", "attempts", "delay"]);
    assert!(retry.shape.returns);
    assert!(!retry.shape.is_async);
    assert!(retry.loops && retry.catches);
    let calls: Vec<String> = retry
        .calls
        .iter()
        .map(|callee| match &callee.package {
            Some(package) => format!("{}@{package}", callee.name),
            None => callee.name.clone(),
        })
        .collect();
    for wanted in ["get@requests", "sleep@time", "range", "raise_for_status"] {
        assert!(calls.contains(&wanted.to_string()), "{calls:?}");
    }
    // `time.sleep` is the clock's door, reached here itself.
    assert!(
        retry.effects_sure.contains(&"clock.sleep".to_string()),
        "{retry:?}"
    );
    assert!(retry.id.starts_with("f1-"), "{}", retry.id);
    let js = print(&read, "web/fetch.js::getWithRetry");
    assert_eq!(js.shape.parameters, ["url", "attempts", "delay"]);
    assert!(js.shape.is_async && js.shape.returns);
    assert_eq!(js.resolved, ["web/fetch.js::sleep"]);
    let report = print(&read, "app/jobs/report.py::fetch_report");
    assert_eq!(report.resolved, ["app/net/retry.py::get_with_retry"]);
}

#[test]
fn renamed_copies_have_one_fingerprint() {
    let read = read();
    // The money rounding copied with its names changed is the same
    // body, and the same number.
    let one = print(&read, "app/money.py::round_money");
    let two = print(&read, "app/billing/invoice.py::to_cents_value");
    assert_eq!(one.body, two.body);
    assert_eq!(one.id, two.id);
    let three = print(&read, "app/billing/totals.py::rounded_total");
    assert_ne!(one.id, three.id);
}

#[test]
fn fingerprints_are_the_same_every_time() {
    let first = read();
    let again = read();
    let a = fingerprints(&first.files, &first.all, &Left::default());
    let b = fingerprints(&again.files, &again.all, &Left::default());
    assert_eq!(a, b);
    assert!(a.len() > 15, "{}", a.len());
    // Through a file's scan written out and read back, as the Flow
    // cache keeps it.
    let mut languages = languages();
    let (catalogs, _) = drift_flow::Catalogs::load(languages.packs());
    let mut kept: Vec<File> = Vec::new();
    for file in &first.files {
        let text = file.facts.text.to_string();
        let name = if file.path.ends_with(".py") {
            "python"
        } else {
            "javascript"
        };
        let language = languages.get(name).expect("the pack loads");
        let (reader, _) =
            drift_flow::Reader::new(&language, catalogs.get(name).expect("a catalog"));
        let rope = drift_rope::Rope::from(text.as_str());
        let mut syntax = drift_syntax::Syntax::new(language);
        assert!(syntax.parse(&rope));
        let scanned = reader.scan(&syntax, &rope);
        let json = serde_json::to_string(&scanned).expect("it is written");
        let back: drift_flow::Scanned = serde_json::from_str(&json).expect("it is read");
        kept.push(File {
            path: file.path.clone(),
            family: file.family.clone(),
            facts: reader.judge(&back, &text),
        });
    }
    let all = summaries(&kept, &[], &Bounds::default());
    assert_eq!(fingerprints(&kept, &all, &Left::default()), a);
}

// ---- look-alikes ----

#[test]
fn two_retry_loops_with_their_names_changed_are_alike() {
    let read = read();
    let found = like(&read, "app/net/retry.py::get_with_retry");
    assert_eq!(
        places(&found)[..1],
        ["app/jobs/sync.py::fetch_again"],
        "{found:?}"
    );
    assert!(found[0].1 >= 0.8, "{found:?}");
    let js = like(&read, "web/fetch.js::getWithRetry");
    assert_eq!(places(&js), ["web/jobs.js::loadAgain"], "{js:?}");
    assert!(js[0].1 >= 0.8, "{js:?}");
    let evidence = &read.index.like(
        scope(&read, "app/net/retry.py::get_with_retry"),
        &HashSet::new(),
    )[0]
    .evidence;
    for said in ["both loop", "both catch an error", "both return a value"] {
        assert!(evidence.contains(&said.to_string()), "{evidence:?}");
    }
    assert!(
        evidence.iter().any(|said| said.starts_with("both call")
            && said.contains("`get`")
            && said.contains("`sleep`")),
        "{evidence:?}"
    );
}

#[test]
fn a_loop_of_another_kind_is_not_alike() {
    let read = read();
    for place in [
        "app/net/retry.py::get_with_retry",
        "web/fetch.js::getWithRetry",
    ] {
        let found = like(&read, place);
        for other in ["app/jobs/sync.py::total_prices", "web/jobs.js::sumPrices"] {
            assert!(!places(&found).contains(&other), "{place}: {found:?}");
        }
    }
}

#[test]
fn money_rounded_three_ways_is_found_from_the_one_pointed_at() {
    let read = read();
    let found = like(&read, "app/money.py::round_money");
    let found = places(&found);
    assert!(
        found.contains(&"app/billing/invoice.py::to_cents_value"),
        "{found:?}"
    );
    assert!(
        found.contains(&"app/billing/totals.py::rounded_total"),
        "{found:?}"
    );
    assert_eq!(found.len(), 2, "{found:?}");
}

#[test]
fn a_helper_copied_with_one_line_changed_is_alike() {
    let read = read();
    let found = like(&read, "app/forms.py::validate_email");
    assert_eq!(
        places(&found),
        ["app/billing/signup.py::check_signup_email"]
    );
    assert!(found[0].1 >= 0.85, "{found:?}");
}

#[test]
fn trivial_functions_are_never_suggested() {
    let read = read();
    assert!(like(&read, "app/models.py::User.name").is_empty());
    for place in ["app/models.py::User.email", "app/models.py::Team.name"] {
        assert!(print(&read, place).tokens < drift_flow::MOST_TRIVIAL);
    }
    for asked in [
        "app/net/retry.py::get_with_retry",
        "app/money.py::round_money",
        "app/forms.py::validate_email",
    ] {
        let found = like(&read, asked);
        assert!(
            !places(&found)
                .iter()
                .any(|place| place.starts_with("app/models.py")),
            "{found:?}"
        );
    }
}

#[test]
fn constructors_that_only_keep_what_they_are_handed_are_not_suggested() {
    let read = read();
    let invoice = print(&read, "app/models.py::Invoice.__init__");
    let shipment = print(&read, "app/models.py::Shipment.__init__");
    assert!(invoice.tokens >= drift_flow::MOST_TRIVIAL);
    // Shaped alike enough to score, all the same.
    let (score, body, _) = drift_flow::score(invoice, shipment);
    assert!(score >= drift_flow::THRESHOLD, "{score} {body}");
    assert!(body < drift_flow::LEAST_BODY_OF_CONSTRUCTORS);
    assert!(like(&read, "app/models.py::Invoice.__init__").is_empty());
}

#[test]
fn a_caller_of_the_way_is_no_look_alike_of_it() {
    let read = read();
    let found = like(&read, "app/net/retry.py::get_with_retry");
    assert!(
        !places(&found).contains(&"app/jobs/report.py::fetch_report"),
        "{found:?}"
    );
    // It is shaped like it, all the same: asked from the other side,
    // the way is no caller of it.
    let back = read
        .index
        .get(scope(&read, "app/jobs/report.py::fetch_report"))
        .unwrap();
    assert!(back.tokens >= drift_flow::MOST_TRIVIAL);
}

// ---- in the census ----

#[test]
fn the_census_lists_look_alikes_and_never_counts_them() {
    let read = read();
    let capabilities = defined(&project_text());
    let census = capability_census(&read.files, &read.all, &capabilities);
    let money = census
        .capabilities
        .iter()
        .find(|found| found.name == "money")
        .expect("money is there");
    // The one pointed at is its only way.
    assert_eq!(money.ways_total, 1);
    assert_eq!(money.ways_sure, 1);
    let lookalikes = capability_lookalikes(&read.index, &read.files, &read.all, &capabilities);
    let of_money = &lookalikes["money"];
    assert_eq!(of_money.of, ["app/money.py::round_money"]);
    let found: Vec<&str> = of_money
        .lookalikes
        .iter()
        .map(|one| one.place.as_str())
        .collect();
    assert_eq!(
        found,
        [
            "app/billing/invoice.py::to_cents_value",
            "app/billing/totals.py::rounded_total"
        ]
    );
    assert!(of_money.lookalikes.iter().all(|one| one.suggested));
    // Nothing else changed in the census for their being found.
    let again = capability_census(&read.files, &read.all, &capabilities);
    assert_eq!(again, census);
    // A capability with neither functions nor sanctioned has none.
    assert!(!lookalikes.contains_key("http"));
}

#[test]
fn a_look_alike_dismissed_is_not_suggested_again_and_one_confirmed_is_a_way() {
    let read = read();
    let text = project_text();
    let dismissed = edit(
        &text,
        &[Edit::Dismiss {
            capability: "money".to_string(),
            place: "app/billing/totals.py::rounded_total".to_string(),
        }],
    )
    .expect("it is written");
    assert!(
        dismissed.contains("dismissed = [\"app/billing/totals.py::rounded_total\"]"),
        "{dismissed}"
    );
    // Twice is once.
    let twice = edit(
        &dismissed,
        &[Edit::Dismiss {
            capability: "money".to_string(),
            place: "app/billing/totals.py::rounded_total".to_string(),
        }],
    )
    .unwrap();
    assert_eq!(twice, dismissed);
    let capabilities = defined(&dismissed);
    let lookalikes = capability_lookalikes(&read.index, &read.files, &read.all, &capabilities);
    let found: Vec<&str> = lookalikes["money"]
        .lookalikes
        .iter()
        .map(|one| one.place.as_str())
        .collect();
    assert_eq!(found, ["app/billing/invoice.py::to_cents_value"]);
    // Confirmed, it is among the functions and a way pointed at.
    let confirmed = edit(
        &dismissed,
        &[Edit::Confirm {
            capability: "money".to_string(),
            place: "app/billing/invoice.py::to_cents_value".to_string(),
        }],
    )
    .unwrap();
    let project = Project::parse(&confirmed).unwrap();
    let entry = &project.capabilities()[0];
    assert_eq!(
        entry.functions,
        [
            "app/money.py::round_money",
            "app/billing/invoice.py::to_cents_value"
        ]
    );
    assert_eq!(entry.dismissed, ["app/billing/totals.py::rounded_total"]);
    let capabilities = defined(&confirmed);
    let census = capability_census(&read.files, &read.all, &capabilities);
    let money = census
        .capabilities
        .iter()
        .find(|found| found.name == "money")
        .unwrap();
    assert_eq!(money.ways_total, 2);
    assert!(money.ways.iter().all(|way| way.pointed));
    let lookalikes = capability_lookalikes(&read.index, &read.files, &read.all, &capabilities);
    assert!(lookalikes["money"].lookalikes.is_empty(), "{lookalikes:?}");
    // Confirming one dismissed takes it out of `dismissed`.
    let back = edit(
        &confirmed,
        &[Edit::Confirm {
            capability: "money".to_string(),
            place: "app/billing/totals.py::rounded_total".to_string(),
        }],
    )
    .unwrap();
    assert!(!back.contains("dismissed"), "{back}");
    // A place that is no function is refused.
    assert!(
        edit(
            &text,
            &[Edit::Dismiss {
                capability: "money".to_string(),
                place: "app/billing/totals.py".to_string(),
            }],
        )
        .is_err()
    );
}

#[test]
fn a_fingerprint_is_kept_with_a_capability() {
    let text = "[[capability]]\nname = \"money\"\nfunctions = [\"a.py::f\"]\nsanctioned = \
                [\"a.py::f\"]\nfingerprint = \"f1-0123456789ab\"\n";
    let project = Project::parse(text).expect("it reads");
    assert_eq!(
        project.capabilities()[0].fingerprint.as_deref(),
        Some("f1-0123456789ab")
    );
    let capabilities = defined(text);
    assert_eq!(
        capabilities.get("money").unwrap().fingerprint.as_deref(),
        Some("f1-0123456789ab")
    );
    assert!(Project::parse(&text.replace("f1-0123456789ab", "")).is_err());
}

// ---- a pointed capability required ----

#[test]
fn a_pointed_capability_required_holds_calls_of_its_functions() {
    let read = read();
    let text = format!(
        "{}\n[[require]]\nname = \"money in one place\"\ncapability = \"money\"\nonly_in = \
         [\"app/money.py\"]\n",
        project_text()
    );
    let capabilities = defined(&text);
    let project = Project::parse(&text).unwrap();
    let requirements: Vec<Requirement> = project.requirements().to_vec();
    let checked = check_capabilities(
        &read.files,
        &requirements,
        &drift_flow::Holding {
            capabilities: &capabilities,
            packages: &drift_flow::Packages::default(),
            left: &Left::default(),
        },
        &Bounds::default(),
        &[],
    );
    assert_eq!(checked.problems, Vec::<String>::new());
    let said: Vec<String> = checked
        .broken
        .iter()
        .map(|broken| {
            let Breaks::Capability(carrying) = &broken.breaks else {
                panic!("not a capability's break");
            };
            format!(
                "{}:{} {} {}",
                carrying.site.file,
                carrying.site.at.line + 1,
                carrying.callee,
                if carrying.holds { "blocks" } else { "said" }
            )
        })
        .collect();
    assert_eq!(
        said,
        [
            "app/billing/pay.py:5 round_money blocks",
            "app/billing/totals.py:11 round_money said",
        ]
    );
    assert!(checked.broken[1].uncertain && !checked.broken[0].uncertain);
    let Breaks::Capability(carrying) = &checked.broken[0].breaks else {
        unreachable!()
    };
    assert!(
        carrying.why.contains("app/money.py::round_money"),
        "{}",
        carrying.why
    );
    // A look-alike is not one of its functions, and never breaks it.
    assert!(
        !checked
            .broken
            .iter()
            .any(|broken| broken.place().file == "app/billing/invoice.py")
    );
}
