//! The Capabilities models, held to the engine's answers as they are
//! written (docs/commands.md), from a small shop that calls out over
//! HTTP two ways and reads its configuration two ways.

use super::*;
use crate::flow_console::Config;
use serde_json::json;

fn site(line: u64, text: &str, holds: bool) -> Value {
    json!({"effect": "net.http", "module": "fakehttp", "name": "get",
           "at": {"line": line, "column": 11, "end_line": line, "end_column": 23},
           "text": text, "indent": 4, "call": true, "native": false, "sure": true,
           "origin": "read", "certain": holds, "holds": holds,
           "package": {"name": "fakehttp", "version": "1.2.3", "how": "read"}})
}

fn way(function: &str, file: &str, via: &str, from: &str, sure: bool, callers: u64) -> Value {
    json!({"kind": if callers > 0 { "wrapper" } else { "direct" },
           "function": function, "file": file, "place": format!("{file}::{function}"),
           "at": {"line": 5, "column": 4, "end_line": 5, "end_column": 11},
           "via": via, "language": "python", "from": from, "effects": ["net.http"],
           "sites": 2, "sure_sites": if sure { 2 } else { 0 }, "sure": sure,
           "shown": [site(7, "return fakehttp.post(url, body)", sure), site(8, "return fakehttp.get(url)", sure)],
           "callers": callers, "unsure_callers": if callers > 1 { 1 } else { 0 },
           "caller_files": callers.min(2), "users": callers + 1, "unsure_users": 0,
           "user_files": 2, "sanctioned": false, "pointed": false})
}

fn capability(name: &str, title: &str, quiet: bool, more: u64, groups: Value) -> Value {
    json!({"name": name, "title": title, "does": "call out over HTTP",
           "effects": ["net.http"], "except": [], "quiet": quiet, "folder": false,
           "ways_total": 3, "ways_sure": 2, "vias": 2, "files": 2, "sanctioned": [],
           "sanctioned_missing": [], "offset": 0, "more": more, "groups": groups})
}

fn census() -> Census {
    let mut census: Census = serde_json::from_value(json!({
        "done": true, "cancelled": false, "phase": "done", "files": 8, "read": 8,
        "tests_left_out": 2, "problems": [], "total": 3,
        "capabilities": [
            capability("http", "HTTP calls", false, 1, json!([
                {"via": "fakehttp", "language": "python", "from": "package", "version": "1.2.3",
                 "total": 1, "ways": [way("request", "shop/net/client.py", "fakehttp", "package", true, 3)]},
                {"via": "urllib", "language": "python", "from": "runtime", "total": 2,
                 "ways": [way("push_invoice", "shop/billing/sync.py", "urllib", "runtime", false, 0)]},
            ])),
            capability("logging", "Logging and output", true, 0, json!([])),
            capability("config", "Configuration and secrets", false, 0, json!([])),
            capability("clock", "Clock", true, 0, json!([])),
        ],
    }))
    .unwrap();
    census.first_pages();
    census
}

fn config(requirements: Value) -> Config {
    serde_json::from_value(json!({
        "path": "/f/.drift/flow.toml", "exists": true, "version": "aa",
        "look": {"depth": 8, "returns": 1, "each": 3, "limit": 500},
        "usual": {"depth": 8, "returns": 1, "each": 3, "limit": 500},
        "most": {"depth": 32, "returns": 32, "each": 20, "limit": 5000},
        "requirements": requirements,
        "capabilities": [
            {"name": "http", "title": "HTTP calls", "does": "call out over HTTP",
             "effects": ["net.http"], "except": [], "quiet": false, "functions": [],
             "sanctioned": [], "folder": false, "weight": 100},
            {"name": "network", "title": "Other network", "does": "open a connection",
             "effects": ["net"], "except": ["net.http"], "quiet": false, "functions": [],
             "sanctioned": [], "folder": false, "weight": 90},
            {"name": "config", "title": "Configuration and secrets", "does": "read configuration",
             "effects": ["env"], "except": ["env.write"], "quiet": false, "functions": [],
             "sanctioned": [], "folder": false, "weight": 50},
        ],
    }))
    .unwrap()
}

#[test]
fn the_census_is_said_in_the_engines_order_with_the_quiet_ones_folded() {
    let census = census();
    let loud: Vec<&str> = census.loud().map(|c| c.name.as_str()).collect();
    assert_eq!(loud, ["http", "config"]);
    let quiet: Vec<&str> = census.quiet().map(|c| c.name.as_str()).collect();
    assert_eq!(quiet, ["logging", "clock"]);
    assert_eq!(
        census.quiet_said().as_deref(),
        Some("Everywhere by nature: Logging and output, Clock")
    );
    assert_eq!(
        census.said(),
        "2 capabilities done in 8 files. 2 are done more than one way. 2 test files left out."
    );
    let http = census.capability("http").unwrap();
    assert_eq!(http.heading(), "HTTP calls: 3 ways in 2 files");
    assert_eq!(
        http.counts(),
        "2 sure, 1 not sure  \u{b7}  through 2 things"
    );
}

#[test]
fn a_census_under_way_says_what_it_is_doing() {
    let mut census = Census {
        files: 120,
        read: 40,
        phase: "reading".into(),
        ..Census::default()
    };
    assert!(census.working());
    assert_eq!(census.said(), "Reading the folder: 40 of 120 files read...");
    census.phase = "packages".into();
    assert_eq!(census.said(), "Reading the packages the folder imports...");
    census.phase = "counting".into();
    census.read = 120;
    assert!(
        census
            .said()
            .starts_with("Counting the ways: 120 files read")
    );
    census.cancelled = true;
    assert_eq!(census.said(), "The scan was stopped.");
}

#[test]
fn groups_say_what_their_ways_go_through() {
    let census = census();
    let http = census.capability("http").unwrap();
    assert_eq!(
        http.groups[0].heading(),
        "through fakehttp 1.2.3 (a package): 1 way"
    );
    assert_eq!(
        http.groups[1].heading(),
        "through urllib (python's runtime): 2 ways"
    );
    let own = Group {
        language: "python".into(),
        from: "own".into(),
        total: 1,
        ..Group::default()
    };
    assert_eq!(own.heading(), "python's own names: 1 way");
}

#[test]
fn a_way_says_where_it_is_who_calls_it_and_whether_drift_is_sure() {
    let census = census();
    let http = census.capability("http").unwrap();
    let request = &http.groups[0].ways[0];
    assert_eq!(request.name(), "request");
    assert_eq!(
        request.detail(),
        "shop/net/client.py:6  \u{b7}  wrapper  \u{b7}  3 callers in 2 files (2 sure, 1 not)  \u{b7}  reached from 4 places in 2 files"
    );
    assert_eq!(request.not_sure_said(), None);
    let (sites, more) = request.site_lines();
    assert_eq!(sites[1].line(), "9: return fakehttp.get(url)");
    assert_eq!(more, None);
    let push = &http.groups[1].ways[0];
    assert_eq!(push.kind_said(), "direct");
    assert!(push.callers_said() == "no callers");
    assert!(push.not_sure());
    assert!(
        push.not_sure_said()
            .unwrap()
            .starts_with("Not sure: no site of it holds")
    );
    assert_eq!(
        push.shown[0].line(),
        "8: return fakehttp.post(url, body)   (not sure)"
    );
    let top = Way {
        file: "shop/boot.py".into(),
        ..Way::default()
    };
    assert_eq!(top.name(), "top of shop/boot.py");
}

#[test]
fn a_ways_line_under_its_name_is_short_and_its_detail_says_it_in_full() {
    let census = census();
    let http = census.capability("http").unwrap();
    let request = &http.groups[0].ways[0];
    assert_eq!(
        request.summary(),
        "shop/net/client.py:6  \u{b7}  wrapper  \u{b7}  3 callers  \u{b7}  reached from 4 places"
    );
    let push = &http.groups[1].ways[0];
    assert_eq!(
        push.summary(),
        "shop/billing/sync.py:6  \u{b7}  direct  \u{b7}  no callers  \u{b7}  reached from 1 place  \u{b7}  not sure"
    );
    let mut standard = request.clone();
    standard.sanctioned = true;
    assert!(
        standard
            .summary()
            .starts_with("the standard way  \u{b7}  shop/net/client.py:6")
    );
}

#[test]
fn a_capabilitys_heading_line_is_short() {
    let census = census();
    let http = census.capability("http").unwrap();
    assert_eq!(
        http.summary(),
        "2 sure, 1 not sure  \u{b7}  through 2 things"
    );
    let mut all_sure = http.clone();
    all_sure.ways_sure = all_sure.ways_total;
    assert_eq!(all_sure.summary(), "3 sure  \u{b7}  through 2 things");
    assert_eq!(enforced_said(None), "Not enforced");
}

#[test]
fn choosing_a_way_is_said_short_on_its_button_and_in_full_in_its_tooltip() {
    assert_eq!(choose_label(false), "Make Standard");
    assert_eq!(choose_label(true), "Also Allow Here");
    assert_eq!(
        choose_tip("hash", false),
        "Make this the standard way to hash: what is there today is allowed as an exception, and the commit check refuses only a new way"
    );
    assert_eq!(
        choose_tip("hash", true),
        "Make this one of the places the standard way to hash may be done too"
    );
}

#[test]
fn ways_come_a_page_at_a_time_and_each_knows_its_page() {
    let mut census = census();
    let http = census.capability("http").unwrap().clone();
    assert_eq!(http.shown(), 2);
    let more = http.more().unwrap();
    assert_eq!(more.label, "Show 1 More");
    assert_eq!(more.said, "1 more, less spread");
    assert_eq!(
        http.next_page(7),
        json!({"capabilities": 7, "capability": "http", "offset": 2, "limit": 50})
    );
    assert!(http.ways().all(|way| way.page == (0, 2)));
    // The engine's next page: one more way through urllib, and one
    // through a group not seen yet.
    let page: Census = serde_json::from_value(json!({
        "done": true,
        "capabilities": [capability("http", "HTTP calls", false, 0, json!([
            {"via": "urllib", "language": "python", "from": "runtime", "total": 2,
             "ways": [way("ledger_status", "shop/billing/sync.py", "urllib", "runtime", true, 0)]},
            {"via": "", "language": "python", "from": "own", "total": 1,
             "ways": [way("ping", "shop/ping.py", "", "own", true, 0)]},
        ]))],
    }))
    .unwrap();
    census.merge_page(page);
    let http = census.capability("http").unwrap();
    assert_eq!(http.shown(), 4);
    assert_eq!(http.more(), None);
    assert_eq!(http.groups.len(), 3);
    assert_eq!(http.groups[1].ways.len(), 2);
    let ledger = http
        .way("shop/billing/sync.py::ledger_status|runtime|python|urllib")
        .unwrap();
    assert_eq!(ledger.page, (2, 2));
    assert_eq!(http.groups[0].ways[0].page, (0, 2));
}

#[test]
fn a_census_tolerates_an_engine_with_look_alikes_and_one_without() {
    let census = census();
    assert!(census.capability("http").unwrap().lookalikes.is_empty());
    let with: Capability = serde_json::from_value(json!({
        "name": "http", "lookalikes": [{"place": "shop/old.py::fetch", "matched": ["body"]}],
    }))
    .unwrap();
    assert_eq!(with.lookalikes.len(), 1);
}

#[test]
fn a_capability_is_held_by_a_requirement_over_it_and_says_its_debt() {
    let config = config(json!([
        {"name": "one way to read configuration", "from": "", "to": "", "calls": null,
         "only_in": ["shop/settings.py::setting"], "unknown": [], "capability": "config",
         "no_unrecorded": false},
        {"name": "Logins are checked", "from": "request", "to": "sql", "through": "auth",
         "only_in": [], "unknown": []},
    ]));
    assert_eq!(side_count(&config), "1 enforced");
    assert_eq!(held("http", &config, None), None);
    let unchecked = held("config", &config, None).unwrap();
    assert_eq!(
        unchecked.said(),
        "Enforced: only in shop/settings.py::setting. Not checked yet"
    );
    let checked: arch::Progress = serde_json::from_value(json!({
        "done": true,
        "requirements": [{"name": "one way to read configuration", "only_in": ["shop/settings.py::setting"],
                          "broken": 1, "uncertain": 2, "accepted": 3, "capability": "config"}],
        "broken": [],
    }))
    .unwrap();
    let held = held("config", &config, Some(&checked)).unwrap();
    assert_eq!(
        held.said(),
        "Enforced: only in shop/settings.py::setting. 3 allowed as exceptions, 1 violated, 2 not sure"
    );
    assert_eq!(enforced_said(Some(&unchecked)), "Enforced");
    assert_eq!(enforced_said(Some(&held)), "Enforced, 1 violated");
    assert_eq!(
        config.requirements[0].sentence(),
        "Calls that carry config are made only in shop/settings.py::setting"
    );
    assert_eq!(
        arch::standing_of(&checked.requirements[0]),
        "1 call violates it"
    );
}

fn proposal() -> Proposal {
    serde_json::from_value(json!({
        "capability": "http", "title": "HTTP calls",
        "requirement": {"name": "one way to call out over HTTP", "capability": "http",
                        "only_in": ["shop/net/client.py::request"],
                        "message": "Call out over HTTP with shop.net.client.request"},
        "edits": [],
        "written": "[[require]]\nname = \"one way to call out over HTTP\"\n",
        "path": "/f/.drift/flow.toml", "allowed": 2,
        "blocking": [
            {"fingerprint": "a", "requirement": "one way to call out over HTTP",
             "file": "shop/billing/sync.py", "function": "push_invoice",
             "at": {"line": 9, "column": 9, "end_line": 9, "end_column": 16},
             "text": "with urlopen(url) as answer:", "said": "", "where": "shop/billing/sync.py:10",
             "callee": "urlopen", "door": "urllib.request.urlopen",
             "why": "urllib.request.urlopen reaches net.http (a door of the runtime)",
             "holds": true, "origin": "table"},
            {"fingerprint": "b", "file": "shop/billing/sync.py", "function": null,
             "at": {"line": 14, "column": 11}, "callee": "urlopen"},
        ],
        "not_sure": [{"fingerprint": "c", "file": "shop/jobs.py", "function": "poll",
                      "at": {"line": 3, "column": 4}, "callee": "conn.request"}],
        "files": [{"file": "shop/billing/sync.py", "blocking": 2, "not_sure": 0},
                  {"file": "shop/jobs.py", "blocking": 0, "not_sure": 1}],
        "lock": [{"package": "fakehttp", "version": "1.2.3", "names": ["fakehttp.post", "fakehttp.get"]}],
        "lock_changes": ["fakehttp 1.2.3 is added (read), with 2 of its names"],
        "already": null, "problems": [],
    }))
    .unwrap()
}

#[test]
fn choosing_says_what_it_writes_and_splits_what_it_breaks_into_debt_and_not_sure() {
    let confirm = proposal().confirm();
    assert_eq!(confirm.heading, "one way to call out over HTTP");
    assert_eq!(
        confirm.body,
        "Calls that carry http are made only in shop/net/client.py::request (HTTP calls). Elsewhere it says: Call out over HTTP with shop.net.client.request. 2 calls are inside the places."
    );
    assert!(confirm.written.starts_with("[[require]]"));
    assert_eq!(
        confirm.blocking,
        "Will be allowed as exceptions: 2 calls violate it today that would block. Each is written to .drift/accepted.toml, so the commit check blocks only what is new."
    );
    assert_eq!(
        confirm.not_sure,
        "Said, not blocking: 1 call drift is not sure of. It is allowed too, so a lock written later does not make it new."
    );
    assert_eq!(
        confirm.files,
        [
            "shop/billing/sync.py: 2 blocking",
            "shop/jobs.py: 0 blocking, 1 not sure"
        ]
    );
    assert_eq!(
        confirm.lock,
        ["fakehttp 1.2.3: fakehttp.post, fakehttp.get"]
    );
    assert_eq!(confirm.button, "Write and Allow 3");
    let proposal = proposal();
    assert_eq!(
        proposal.blocking[0].line(),
        "shop/billing/sync.py:10  urlopen  in push_invoice"
    );
    assert_eq!(
        proposal.blocking[1].line(),
        "shop/billing/sync.py:15  urlopen  at the top of the file"
    );
    let mut nothing = proposal.clone();
    nothing.blocking.clear();
    nothing.not_sure.clear();
    nothing.already = Some("one way to call out over HTTP".into());
    let confirm = nothing.confirm();
    assert_eq!(confirm.button, "Write");
    assert_eq!(
        confirm.blocking,
        "Nothing that would block violates it today."
    );
    assert_eq!(confirm.not_sure, "");
    assert!(
        confirm
            .body
            .contains("This adds to one way to call out over HTTP, which the folder has.")
    );
}

#[test]
fn what_promoting_and_demoting_did_is_said() {
    assert_eq!(
        promoted_said(&json!({
            "requirement": {"name": "one way to call out over HTTP"},
            "wrote": {"flow": true, "lock": true, "accepted": 3},
            "waits_for_seal": true,
        })),
        "one way to call out over HTTP is written, 3 calls allowed as exceptions, and the lock records what its packages do. It waits for sign-off: Sign Off under Rules"
    );
    assert_eq!(
        promoted_said(&json!({"requirement": {"name": "one way to hash"},
                              "wrote": {"flow": true, "lock": false, "accepted": 0},
                              "waits_for_seal": false})),
        "one way to hash is written"
    );
    assert_eq!(
        demoted_said(
            &json!({"capability": "http", "removed": ["one way to call out over HTTP"],
                             "orphaned": [{"fingerprint": "a", "where": "x.py:1"}],
                             "waits_for_seal": false})
        ),
        "one way to call out over HTTP is taken out. 1 entry it allowed is orphaned in .drift/accepted.toml: nothing is violated by it now, to take out under Allowed Exceptions"
    );
}

#[test]
fn packages_say_how_each_is_known_and_what_wants_doing() {
    let packages: Packages = serde_json::from_value(json!({
        "done": true, "phase": "done", "locked": false,
        "packages": [
            {"language": "python", "name": "fakehttp", "direct": true, "version": "1.2.3",
             "found": "/s/fakehttp", "how": "read", "reaches": ["env", "net.http"], "native": false,
             "names": [{"name": "fakehttp.get", "calls": 1, "recorded": false, "unresolved": false}]},
            {"language": "python", "name": "speedy", "direct": true, "version": "3.1",
             "how": "read", "reaches": ["native"], "native": true, "names": []},
            {"language": "python", "name": "urllib3", "direct": false, "how": "read"},
        ],
        "unrecorded": ["fakehttp", "speedy"], "unrecorded_names": [], "unknown": ["absent"],
        "stale": [{"name": "old", "locked": "1.0", "installed": "2.0", "why": "1.0 is locked and 2.0 is installed"}],
    }))
    .unwrap();
    assert_eq!(packages.used().count(), 2);
    assert!(
        packages
            .said()
            .starts_with("The folder uses 2 packages. It has no effects lock")
    );
    let fakehttp = &packages.packages[0];
    assert_eq!(fakehttp.title(), "fakehttp 1.2.3");
    assert_eq!(
        fakehttp.detail(),
        "python  \u{b7}  read where it is installed  \u{b7}  reaches env, net.http  \u{b7}  1 name called"
    );
    assert!(
        packages.packages[1]
            .detail()
            .contains("compiled code: effects unknown")
    );
    let lists = packages.lists();
    let titles: Vec<&str> = lists.iter().map(|list| list.title).collect();
    assert_eq!(titles, ["Unrecorded", "Unknown", "Stale"]);
    assert_eq!(lists[0].items, ["fakehttp", "speedy"]);
    assert_eq!(lists[2].items, ["old: 1.0 is locked and 2.0 is installed"]);
    assert!(
        Packages {
            done: true,
            ..Packages::default()
        }
        .lists()
        .is_empty()
    );
    let (heading, lines) = lock_said(&json!({
        "written": true, "differs": true, "packages": 2,
        "changes": {"lines": ["fakehttp 1.2.3 is added (read), with 1 of its names"]},
    }));
    assert_eq!(
        heading,
        "The lock is written: 2 packages. It waits for sign-off, as any change to .drift does"
    );
    assert_eq!(
        lines,
        ["fakehttp 1.2.3 is added (read), with 1 of its names"]
    );
    let (heading, _) = lock_said(&json!({"written": false, "differs": false, "packages": 2}));
    assert_eq!(
        heading,
        "The lock records the packages as they are: nothing to change"
    );
}

#[test]
fn a_line_says_which_capability_it_carries_and_why() {
    let config = config(json!([]));
    let effects = json!({"language": "python", "effects": [
        {"effect": "env", "module": "os", "name": "getenv",
         "at": {"line": 8, "column": 13, "end_line": 8, "end_column": 22}, "sure": true},
        {"effect": "net.raw", "module": "socket", "name": "socket",
         "at": {"line": 12, "column": 4, "end_line": 12, "end_column": 10}, "sure": true},
    ]});
    let sites = sites_on(&effects, 8);
    assert_eq!(sites.len(), 1);
    let carried = carried_by(&sites, &config.capabilities);
    assert_eq!(
        why_title(&carried),
        "Why Is This Configuration and Secrets?"
    );
    let carried = carried_by(&sites_on(&effects, 12), &config.capabilities);
    assert_eq!(why_title(&carried), "Why Is This Other Network?");
    assert_eq!(why_title(&[]), "Why Is This a Capability?");
    assert!(!config.capabilities[1].carries("net.http"));
    assert!(config.capabilities[0].carries("net.http"));
    assert!(!config.capabilities[0].carries("net.httpx"));

    let why: Why = serde_json::from_value(json!({
        "call": {"file": "shop/orders.py", "function": "place", "callee": "request",
                 "effects": [{"effect": "net.http", "sure": true, "depth": 1, "cut": false,
                              "lines": ["shop/orders.py:9  place calls request",
                                        "shop/net/client.py:8  request reaches fakehttp.post: net.http (read of its package)",
                                        "fakehttp/api.py:14  post calls request"]}]},
        "function": {"file": "shop/orders.py", "function": "place", "effects": []},
        "truncated": false,
    }))
    .unwrap();
    let (heading, shown) = why_shown(&why, &config.capabilities, 8);
    assert_eq!(heading, "request reaches");
    assert_eq!(shown[0].heading, "HTTP calls: net.http, sure");
    assert_eq!(
        shown[0].steps[1],
        Step {
            text: "shop/net/client.py:8  request reaches fakehttp.post: net.http (read of its package)".into(),
            file: Some("shop/net/client.py".into()),
            line: Some(7),
        }
    );
    assert_eq!(Step::parse("nothing here").file, None);
    // A mention, no call: of the function's effects, those from the line.
    let mention: Why = serde_json::from_value(json!({
        "call": null,
        "function": {"file": "shop/report.py", "function": "send_report", "effects": [
            {"effect": "env", "sure": true, "lines": ["shop/report.py:9  send_report reaches os.environ: env"]},
            {"effect": "net.http", "sure": true, "lines": ["shop/report.py:10  send_report calls request"]},
        ]},
    }))
    .unwrap();
    let (heading, shown) = why_shown(&mention, &config.capabilities, 8);
    assert_eq!(heading, "send_report reaches");
    assert_eq!(shown.len(), 1);
    assert_eq!(shown[0].heading, "Configuration and secrets: env, sure");
    assert_eq!(why_shown(&mention, &config.capabilities, 2).1.len(), 2);
    let (heading, shown) = why_shown(&Why::default(), &config.capabilities, 0);
    assert!(heading.starts_with("Nothing on this line"));
    assert!(shown.is_empty());
}

#[test]
fn a_capability_break_says_breaks_why_and_use() {
    let progress: arch::Progress = serde_json::from_value(json!({
        "done": true, "requirements": [],
        "broken": [{
            "requirement": "one way to call out over HTTP", "uncertain": false,
            "said": "one way to call out over HTTP: Call out over HTTP with shop.net.client.request",
            "file": "shop/billing/sync.py",
            "at": {"line": 9, "column": 9, "end_line": 9, "end_column": 16},
            "fingerprint": "a", "calls": "http", "callee": "urlopen", "shown": "urlopen",
            "only_in": ["shop/net/client.py::request"],
            "path": {"source": {"rule": "http", "kind": "capability", "file": "shop/billing/sync.py",
                                "at": {"line": 9, "column": 9}, "text": ""},
                     "hops": [], "sink": {"rule": "http", "kind": "capability", "file": "shop/billing/sync.py",
                                          "at": {"line": 9, "column": 9}, "text": ""}},
            "capability": {"capability": "http", "title": "HTTP calls", "callee": "urlopen",
                           "shown": "urlopen", "only_in": ["shop/net/client.py::request"],
                           "effects": ["net.http"], "door": "urllib.request.urlopen",
                           "origin": "table", "via": [], "sure": true, "certain": true, "holds": true,
                           "why": "urllib.request.urlopen reaches net.http (a door of the runtime)",
                           "use": [{"place": "shop/net/client.py::request", "said": "shop.net.client.request",
                                    "file": "shop/net/client.py", "line": 6}]},
        }],
    }))
    .unwrap();
    let at = Place {
        line: 9,
        column: 9,
        ..Place::default()
    };
    assert_eq!(
        arch::capability_lines(&progress, "shop/billing/sync.py", at),
        [
            "breaks: http (HTTP calls): urlopen is called here, outside shop/net/client.py::request",
            "why:    urllib.request.urlopen reaches net.http (a door of the runtime)",
            "use:    shop.net.client.request, defined at shop/net/client.py:6",
        ]
    );
    assert!(arch::capability_lines(&progress, "shop/other.py", at).is_empty());
}

#[test]
fn a_package_the_lock_records_waits_for_a_person_to_confirm_it() {
    let packages: Packages = serde_json::from_value(json!({
        "done": true, "phase": "done", "locked": true,
        "packages": [
            {"language": "python", "name": "fakehttp", "direct": true, "version": "1.2.3",
             "how": "lock", "reaches": ["env", "net.http"],
             "names": [{"name": "fakehttp.get", "calls": 1, "recorded": true, "effects": [
                 {"effect": "env", "certain": true, "via": "os.environ"},
                 {"effect": "net.http", "certain": true, "via": "http.client.HTTPConnection"},
                 {"effect": "env", "certain": false, "via": "os.getenv", "inside": true},
             ]}]},
            {"language": "javascript", "name": "pg", "direct": true, "version": "8.11.0",
             "how": "lock", "reaches": ["net.raw"], "confirmed": ["net.raw"],
             "names": [{"name": "pg.Client", "calls": 2, "recorded": true, "effects": [
                 {"effect": "net.raw", "certain": true, "via": "net.connect"},
             ]}]},
            {"language": "python", "name": "crowd", "direct": true, "how": "lock",
             "reaches": ["proc"],
             "names": [{"name": "crowd.pair", "calls": 1, "recorded": true, "effects": [
                 {"effect": "proc", "certain": false, "via": "subprocess.run"},
             ]}]},
            {"language": "python", "name": "wrapper", "direct": true, "how": "read",
             "reaches": ["net.http"],
             "names": [{"name": "wrapper.fetch", "calls": 1, "recorded": false, "effects": [
                 {"effect": "net.http", "certain": true, "via": "http.client.HTTPConnection"},
             ]}]},
            {"language": "python", "name": "vendor", "direct": true, "how": "declared",
             "reaches": ["db"], "names": []},
        ],
        "unrecorded": ["wrapper"],
    }))
    .unwrap();
    let [fakehttp, pg, crowd, wrapper, vendor] = &packages.packages[..] else {
        panic!("five packages");
    };
    // Recorded, and confirmed by nobody: what it reaches certainly, and
    // not only inside, waits.
    assert_eq!(fakehttp.unconfirmed(), ["env", "net.http"]);
    assert!(fakehttp.can_confirm() && !fakehttp.can_unconfirm());
    assert!(
        fakehttp.detail().ends_with("not confirmed: env, net.http"),
        "{}",
        fakehttp.detail()
    );
    // Confirmed already: it may be taken back.
    assert!(pg.unconfirmed().is_empty());
    assert!(!pg.can_confirm() && pg.can_unconfirm());
    assert!(
        pg.detail().ends_with("confirmed: net.raw"),
        "{}",
        pg.detail()
    );
    // A guess has nothing to confirm; a package read and not recorded
    // is recorded first; a declared one is a person's already.
    for package in [crowd, wrapper, vendor] {
        assert!(!package.can_confirm(), "{}", package.name);
        assert!(!package.can_unconfirm(), "{}", package.name);
    }
    let lists = packages.lists();
    let titles: Vec<&str> = lists.iter().map(|list| list.title).collect();
    assert_eq!(titles, ["Unrecorded", "Not confirmed"]);
    assert_eq!(lists[1].items, ["fakehttp: env, net.http"]);
    assert_eq!(
        confirm_args(7, fakehttp),
        json!({"workspace": 7, "package": "fakehttp", "language": "python"})
    );
    assert_eq!(
        confirmation_said(
            &json!({"package": "fakehttp", "added": ["env", "net.http"],
                    "confirmed": ["env", "net.http"], "written": true, "waits_for_seal": true}),
            true
        ),
        "fakehttp: confirmed env, net.http. Its calls that reach them block from now on where they violate a rule. It waits for sign-off, as any change to .drift does"
    );
    assert_eq!(
        confirmation_said(
            &json!({"package": "pg", "removed": ["net.raw"], "confirmed": [],
                    "written": true, "waits_for_seal": false}),
            false
        ),
        "pg: took back net.raw. Its calls that reach it are said from now on, and do not block"
    );
    assert_eq!(
        confirmation_said(
            &json!({"package": "pg", "added": [], "confirmed": ["net.raw"], "written": false}),
            true
        ),
        "pg: nothing more to confirm"
    );
}

#[test]
fn what_the_manifests_list_unrecorded_is_listed_and_recorded_as_reaching_nothing() {
    let packages: Packages = serde_json::from_value(json!({
        "done": true, "phase": "done", "locked": true,
        "packages": [],
        "not_recorded": [
            {"language": "javascript", "name": "left-pad", "file": "package.json",
             "at": {"line": 4, "column": 5, "end_line": 4, "end_column": 13},
             "text": "\"left-pad\": \"1.3.0\",", "indent": 4},
            {"language": "go", "name": "github.com/google/uuid", "file": "tools/go.mod",
             "at": {"line": 6, "column": 1, "end_line": 6, "end_column": 23},
             "text": "github.com/google/uuid v1.6.0", "indent": 1},
        ],
    }))
    .unwrap();
    let rows: Vec<(String, String)> = packages
        .not_recorded
        .iter()
        .map(|one| (one.title(), one.detail()))
        .collect();
    assert_eq!(
        rows,
        [
            (
                "left-pad".to_owned(),
                "javascript  \u{b7}  package.json:5".to_owned()
            ),
            (
                "github.com/google/uuid".to_owned(),
                "go  \u{b7}  tools/go.mod:7".to_owned()
            ),
        ]
    );
    assert_eq!(
        record_none_args(7, &packages.not_recorded[0]),
        json!({"workspace": 7, "packages": ["left-pad"], "language": "javascript", "none": true})
    );
    assert_eq!(
        record_said(&json!({
            "recorded": [{"language": "javascript", "name": "left-pad"}],
            "written": true, "waits_for_seal": true,
            "lines": ["left-pad is added, declared to reach nothing"],
        })),
        "left-pad is recorded in the lock as reaching nothing. It waits for sign-off, as any change to .drift does"
    );
    // Nothing listed unrecorded: no list.
    assert!(Packages::default().not_recorded.is_empty());
}

#[test]
fn the_constants_a_package_carries_are_said_under_it() {
    let packages: Packages = serde_json::from_value(json!({
        "done": true, "phase": "done", "locked": true,
        "packages": [
            {"language": "javascript", "name": "wire", "direct": true, "version": "2.0.0",
             "how": "lock", "reaches": ["net.raw"],
             "names": [{"name": "wire.attach", "calls": 1, "recorded": true, "effects": [
                 {"effect": "net.raw", "certain": true, "via": "net.connect"},
             ]}],
             "constants": [{"set": "Postgres startup codes", "capability": "database",
                            "found": 2, "needed": 2, "of": 4, "file": "wire/index.js",
                            "line": 2,
                            "said": "contains 2 of 4 Postgres startup codes (wire/index.js:3)"}]},
            {"language": "javascript", "name": "left-pad", "direct": true, "how": "lock",
             "reaches": [], "names": []},
        ],
    }))
    .unwrap();
    let [wire, pad] = &packages.packages[..] else {
        panic!("two packages");
    };
    assert_eq!(
        wire.evidence(),
        ["Evidence for database: contains 2 of 4 Postgres startup codes (wire/index.js:3)"]
    );
    // Evidence is for a person: it confirms nothing, and blocks nothing.
    assert_eq!(wire.unconfirmed(), ["net.raw"]);
    assert!(pad.evidence().is_empty());
}

#[test]
fn review_legacy_callers_before_writing() {
    let proposal: Proposal = serde_json::from_value(json!({
        "capability":"config",
        "legacy":[{"helper":"old.py::read","callers":["jobs.py:4"],"ambiguous":["maybe.py:7"]}]
    }))
    .unwrap();
    assert!(proposal.confirm().body.contains("Block new calls"));
}
