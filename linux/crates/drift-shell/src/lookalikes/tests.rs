//! Look-alikes and pointing, held to the engine's answers as they are
//! written (docs/commands.md), from a small app whose money is rounded
//! one way, pointed at, and two functions shaped like it.

use super::*;
use crate::capabilities::Census;
use serde_json::json;

fn alike(file: &str, function: &str, line: u64, score: f64) -> Value {
    json!({"file": file, "function": function, "place": format!("{file}::{function}"),
           "at": {"line": line, "column": 4, "end_line": line, "end_column": 17},
           "score": score, "body": 0.71,
           "evidence": ["bodies 71% alike", "the same 2 parameters (amount, places)", "both return a value"],
           "suggested": true, "like": "app/money.py::round_money"})
}

fn pointed_way() -> Value {
    json!({
        "kind": "direct", "function": "round_money", "file": "app/money.py",
        "place": "app/money.py::round_money",
        "at": {"line": 3, "column": 4, "end_line": 3, "end_column": 15},
        "via": "", "language": "python", "from": "pointed", "effects": [],
        "sites": 0, "sure_sites": 0, "sure": true, "shown": [], "callers": 1,
        "unsure_callers": 0, "caller_files": 1, "users": 1, "unsure_users": 0,
        "user_files": 1, "sanctioned": true, "pointed": true})
}

fn census(lookalikes: Value, more: u64, fingerprint: Value) -> Census {
    serde_json::from_value(json!({
        "done": true, "cancelled": false, "phase": "done", "files": 9, "read": 9,
        "tests_left_out": 0, "problems": [], "total": 1,
        "capabilities": [{
            "name": "money-rounding", "title": "Money rounding", "does": "round money",
            "effects": [], "except": [], "quiet": false, "folder": true,
            "ways_total": 1, "ways_sure": 1, "vias": 1, "files": 1,
            "sanctioned": ["app/money.py::round_money"], "sanctioned_missing": [],
            "offset": 0, "more": 0,
            "groups": [{"via": "", "language": "python", "from": "pointed", "total": 1, "ways": [pointed_way()]}],
            "lookalikes": lookalikes, "lookalikes_more": more, "fingerprint": fingerprint,
        }],
    }))
    .unwrap()
}

#[test]
fn a_capabilitys_lookalikes_are_suggestions_apart_from_its_ways() {
    let found = census(
        json!([
            alike("app/billing/totals.py", "rounded_total", 3, 0.824),
            alike("app/jobs/report.py", "to_cents", 10, 0.61),
        ]),
        3,
        Value::Null,
    );
    let capability = &found.capabilities[0];
    // Never counted: the census says one way, whatever is like it.
    assert_eq!(capability.heading(), "Money rounding: 1 way in 1 file");
    assert_eq!(capability.ways().count(), 1);
    let shown = looks_like(capability).unwrap();
    assert_eq!(
        shown.heading,
        "Looks like the standard way: 2 functions and 3 more"
    );
    assert!(
        shown.note.contains("never counted, never blocking"),
        "{}",
        shown.note
    );
    let first = &shown.lookalikes[0];
    assert_eq!(first.name(), "rounded_total");
    assert_eq!(
        first.detail(),
        "app/billing/totals.py:4  \u{b7}  82% alike  \u{b7}  like app/money.py::round_money"
    );
    assert_eq!(
        first.evidence_said(),
        "bodies 71% alike; the same 2 parameters (amount, places); both return a value"
    );
    assert_eq!(shown.lookalikes[1].score_said(), "61% alike");
    assert_eq!(shape_said(capability), None);

    // Confirm and Dismiss are the engine's edits, by place.
    assert_eq!(
        confirm_edit("money-rounding", &first.place),
        json!({"op": "confirm", "capability": "money-rounding",
               "place": "app/billing/totals.py::rounded_total"})
    );
    assert_eq!(
        dismiss_edit("money-rounding", "app/jobs/report.py::to_cents"),
        json!({"op": "dismiss", "capability": "money-rounding",
               "place": "app/jobs/report.py::to_cents"})
    );
    assert_eq!(
        decided_said(false, "to_cents", "Money rounding"),
        "to_cents is not suggested for Money rounding again. Scanning again"
    );
}

#[test]
fn a_capability_with_none_shows_none_and_one_changed_says_so() {
    let found = census(
        json!([]),
        0,
        json!({"stored": "f1-0123456789ab", "now": "f1-ba9876543210", "changed": true}),
    );
    let capability = &found.capabilities[0];
    assert_eq!(looks_like(capability), None);
    assert_eq!(
        shape_said(capability).unwrap(),
        "The function pointed at changed shape since it was (f1-0123456789ab is now f1-ba9876543210): its look-alikes are by what it is now"
    );
    // An engine that says nothing of look-alikes reads as none.
    let old: Census = serde_json::from_value(json!({"done": true, "capabilities": [
        {"name": "http", "groups": []}]}))
    .unwrap();
    assert_eq!(looks_like(&old.capabilities[0]), None);
    assert_eq!(old.capabilities[0].fingerprint, None);
}

fn pointed(fits: Value, lookalikes: Value, trivial: bool) -> Pointed {
    serde_json::from_value(json!({
        "capabilities": 7, "done": true,
        "function": {"file": "app/money.py", "function": "round_money",
                     "place": "app/money.py::round_money",
                     "at": {"line": 3, "column": 4, "end_line": 3, "end_column": 15}},
        "fingerprint": {"file": "app/money.py", "function": "round_money",
                        "place": "app/money.py::round_money",
                        "at": {"line": 3, "column": 4, "end_line": 3, "end_column": 15},
                        "effects_sure": [], "effects_unsure": [],
                        "shape": {"parameters": ["amount", "places"], "returns": true, "async": false},
                        "resolved": [], "calls": [{"name": "quantize"}], "tokens": 41,
                        "loops": false, "catches": false, "id": "f1-0123456789ab",
                        "body": "def F ( $1 , $2 = N ) :"},
        "trivial": trivial, "fits": fits, "named_by": [],
        "lookalikes": lookalikes, "more": 0,
    }))
    .unwrap()
}

#[test]
fn pointing_at_a_function_with_no_effect_offers_a_capability_of_its_own() {
    let point = pointed(
        json!([]),
        json!([alike("app/billing/totals.py", "rounded_total", 3, 0.82)]),
        false,
    );
    let offer = point.offer();
    assert_eq!(offer.heading, "Make round_money the Standard Way");
    assert_eq!(
        offer.looks,
        "round_money(amount, places)  \u{b7}  hands a value back  \u{b7}  reaches no effect"
    );
    // Look-alikes first, as suggestions.
    assert_eq!(
        offer.lookalikes_heading,
        "Looks like it: 1 function. Suggestions only: never counted, never blocking"
    );
    assert_eq!(offer.lookalikes[0].name(), "rounded_total");
    assert_eq!(offer.fit, None);
    assert!(offer.fits.is_empty());
    assert_eq!(offer.name, "round-money");
    assert_eq!(
        point.define_args(3, "money-rounding", "Money rounding", "round money", true),
        json!({"workspace": 3, "capabilities": 7, "name": "money-rounding",
               "file": "app/money.py", "function": "round_money", "new": true,
               "title": "Money rounding", "does": "round money"})
    );
    assert_eq!(
        point
            .define_args(3, "money-rounding", " ", "", true)
            .get("title"),
        None
    );
}

#[test]
fn pointing_at_one_whose_effects_fit_offers_that_capability_and_not_a_quiet_one() {
    let point = pointed(
        json!([
            {"name": "logging", "title": "Logging and output", "weight": 1, "quiet": true,
             "sure": true, "ways_total": 40, "ways": []},
            {"name": "http", "title": "HTTP calls", "weight": 5, "quiet": false, "sure": true,
             "ways_total": 3, "ways": [{"place": "app/net/client.py::request", "kind": "wrapper",
                                        "via": "requests", "from": "package", "sanctioned": false}]},
        ]),
        json!([]),
        false,
    );
    let offer = point.offer();
    assert_eq!(offer.fit.as_ref().map(Fit::called), Some("HTTP calls"));
    assert_eq!(
        offer.fits,
        [
            "Its effects fit Logging and output (40 ways): everywhere by nature, not offered",
            "Its effects fit HTTP calls (3 ways)",
        ]
    );
    assert_eq!(
        offer.lookalikes_heading,
        "Nothing in the folder looks like it"
    );
    let small = pointed(json!([]), json!([]), true).offer();
    assert!(small.lookalikes_heading.starts_with("Too small to compare"));
}

#[test]
fn a_capabilitys_name_is_made_of_lower_case_words() {
    assert_eq!(name_of("roundMoney").as_deref(), Some("round-money"));
    assert_eq!(
        name_of("Money.round_half_up").as_deref(),
        Some("round-half-up")
    );
    assert_eq!(name_of("Money rounding").as_deref(), Some("money-rounding"));
    assert_eq!(name_of("  "), None);
}

#[test]
fn what_defining_did_is_said_in_words() {
    assert_eq!(
        defined_said(&json!({"did": "defined", "capability": "money-rounding",
                             "place": "app/money.py::round_money", "fingerprint": "f1-0123456789ab",
                             "written": true, "waits_for_seal": true})),
        "app/money.py::round_money is the standard way of money-rounding, a capability of the folder's own, by its fingerprint f1-0123456789ab. Nothing is enforced yet: Make This the Standard in Capabilities enforces it. It waits for sign-off"
    );
    assert_eq!(
        defined_said(&json!({"did": "sanctioned", "capability": "http",
                             "place": "app/net/client.py::request", "written": false})),
        "app/net/client.py::request is the standard way of http. It was so already. Nothing is enforced yet: Make This the Standard in Capabilities enforces it"
    );
}
