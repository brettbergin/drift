//! Capabilities: what `packs/capabilities.toml` and a folder's own
//! `[[capability]]` tables say, the ways a folder does each (the
//! functions that cross the folder's edge themselves), and the census
//! over them, ranked by spread. The app is `tests/apps/capabilities`,
//! read by the catalogs and the boundary tables the packs really have.

mod common;

use common::{languages, real, root, under};
use drift_flow::{
    Bounds, Capabilities, Capability, CapabilityCensus, CapabilityWay, CapabilityWays, Edit, File,
    Project, capability_census, edit, summaries,
};
use serde_json::json;

fn folder() -> std::path::PathBuf {
    root().join("engine/crates/drift-flow/tests/apps/capabilities")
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

/// What drift ships.
fn shipped() -> Capabilities {
    let (capabilities, problems) = Capabilities::load(languages().packs());
    assert_eq!(problems, Vec::<String>::new());
    capabilities
}

/// The fixture folder's own rules.
fn project() -> Project {
    let text = std::fs::read_to_string(folder().join(".drift/flow.toml")).expect("it is there");
    Project::parse(&text).expect("it reads")
}

/// What drift ships with the fixture folder's own over it.
fn defined() -> Capabilities {
    let (capabilities, problems) = shipped().over(&project());
    assert_eq!(problems, Vec::<String>::new());
    capabilities
}

fn taken(files: &[File], capabilities: &Capabilities) -> CapabilityCensus {
    let all = summaries(files, &[], &Bounds::default());
    capability_census(files, &all, capabilities)
}

fn found<'a>(census: &'a CapabilityCensus, name: &str) -> &'a CapabilityWays {
    census
        .capabilities
        .iter()
        .find(|found| found.name == name)
        .unwrap_or_else(|| panic!("no capability {name}"))
}

/// A way on a line: what it goes through, where it is, its kind, its
/// own sites (and how many are sure), the calls of it (and how many
/// are not sure) with their files, and the functions that reach it
/// (and how many not surely) with theirs.
fn line(way: &CapabilityWay) -> String {
    let mut line = format!(
        "{}:{}:{} {} {} sites={}/{} callers={}/{} in {} users={}/{} in {}",
        way.from.word(),
        way.language,
        way.via,
        way.place,
        way.kind.word(),
        way.sites,
        way.sure_sites,
        way.callers,
        way.unsure_callers,
        way.caller_files,
        way.users,
        way.unsure_users,
        way.user_files,
    );
    if way.sanctioned {
        line.push_str(" sanctioned");
    }
    if way.pointed {
        line.push_str(" pointed");
    }
    line
}

fn lines(found: &CapabilityWays) -> Vec<String> {
    found.ways.iter().map(line).collect()
}

/// A way's own sites, each as `module.name effect@line`, with a `?`
/// where it is not sure.
fn sites(way: &CapabilityWay) -> Vec<String> {
    way.shown
        .iter()
        .map(|site| {
            format!(
                "{}{}{} {}@{}{}",
                site.module,
                if site.module.is_empty() { "" } else { "." },
                site.name,
                site.effect,
                site.at.line + 1,
                if site.sure { "" } else { "?" },
            )
        })
        .collect()
}

// ---- what is shipped ----

#[test]
fn the_shipped_capabilities_are_the_ones_the_plan_names() {
    let shipped = shipped();
    let said: Vec<String> = shipped
        .all()
        .iter()
        .map(|capability| {
            format!(
                "{}: {} / one way to {} / {}{}{}",
                capability.name,
                capability.title,
                capability.does,
                capability.effects.join(","),
                if capability.except.is_empty() {
                    String::new()
                } else {
                    format!(" except {}", capability.except.join(","))
                },
                if capability.quiet { " (quiet)" } else { "" },
            )
        })
        .collect();
    assert_eq!(
        said,
        [
            "http: HTTP calls / one way to call out over HTTP / net.http",
            "network: Other network / one way to open a connection that is not HTTP / net except net.http",
            "database: Database access / one way to reach the database / db",
            "config: Configuration and secrets / one way to read configuration / env except env.write",
            "subprocess: Subprocesses / one way to run another program / proc",
            "random: Randomness / one way to get randomness / random",
            "encryption: Encryption / one way to encrypt / crypto.cipher",
            "hashing: Hashing / one way to hash / crypto.digest,crypto.kdf",
            "signing: Signing / one way to sign / crypto.sign",
            "files-write: File storage / one way to write a file / fs.write",
            "clock: Clock / one way to read the clock / clock except clock.sleep (quiet)",
            "logging: Logging and output / one way to write to standard output / stream (quiet)",
            "files-read: Files read / one way to read a file / fs.read (quiet)",
        ]
    );
    assert!(shipped.all().iter().all(|capability| !capability.folder));
}

#[test]
fn a_site_carries_a_capability_by_its_effect_or_one_under_it_but_for_what_is_excepted() {
    let shipped = shipped();
    let carries = |name: &str, effect: &str| shipped.get(name).expect("shipped").carries(effect);
    assert!(carries("http", "net.http"));
    assert!(!carries("http", "net"));
    assert!(!carries("http", "net.raw"));
    // `net` is every effect under it, less what is another's.
    assert!(carries("network", "net"));
    assert!(carries("network", "net.raw"));
    assert!(carries("network", "net.smtp"));
    assert!(carries("network", "net.dns"));
    assert!(!carries("network", "net.http"));
    // A name that only starts the same is not under it.
    assert!(!carries("network", "native"));
    assert!(carries("random", "random.secure"));
    assert!(carries("clock", "clock"));
    assert!(!carries("clock", "clock.sleep"));
    assert!(carries("config", "env"));
    assert!(!carries("config", "env.write"));
    assert!(!carries("files-read", "fs.write"));
}

#[test]
fn a_capabilities_file_that_is_wrong_says_so_and_keeps_what_is_right() {
    let (read, problems) = Capabilities::parse(
        r#"
[[capability]]
name = "http"
title = "HTTP calls"
does = "call out over HTTP"
effects = ["net.http"]

[[capability]]
name = "Loud Name"
title = "Wrong"
does = "be wrong"
effects = ["net"]

[[capability]]
name = "teleport"
title = "Teleporting"
does = "teleport"
effects = ["teleport"]

[[capability]]
name = "nothing"
title = "Nothing"
does = "do nothing"

[[capability]]
name = "http"
title = "Again"
does = "call out again"
effects = ["net"]

[[capability]]
name = "odd-except"
title = "Odd"
does = "be odd"
effects = ["net"]
except = ["db"]
"#,
    );
    let names: Vec<&str> = read.all().iter().map(|c| c.name.as_str()).collect();
    assert_eq!(names, ["http"]);
    assert_eq!(problems.len(), 5, "{problems:#?}");
    assert!(problems[0].contains("Loud Name"), "{problems:#?}");
    assert!(problems[1].contains("teleport"), "{problems:#?}");
    assert!(problems[2].contains("nothing"), "{problems:#?}");
    assert!(problems[3].contains("two"), "{problems:#?}");
    assert!(problems[4].contains("db"), "{problems:#?}");
    // Not TOML at all: nothing, and one problem.
    let (none, problems) = Capabilities::parse("[[capability]\nname = ");
    assert!(none.all().is_empty());
    assert_eq!(problems.len(), 1);
    // No file is no capabilities, and nothing wrong.
    let (none, problems) = Capabilities::parse("");
    assert!(none.all().is_empty());
    assert!(problems.is_empty());
}

#[test]
fn packs_from_before_there_were_capabilities_have_none_and_nothing_is_wrong() {
    // A folder of packs with a pack in it and no capabilities.toml.
    let folder = std::env::temp_dir().join(format!("drift-flow-old-packs-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(folder.join("json")).expect("made");
    std::fs::copy(
        root().join("packs/json/language.toml"),
        folder.join("json/language.toml"),
    )
    .expect("copied");
    let (packs, problems) = drift_syntax::Packs::load(&folder, &root().join("build/grammars"));
    assert!(problems.is_empty(), "{problems:?}");
    assert_eq!(packs.names(), ["json"]);
    let (none, problems) = Capabilities::load(&packs);
    assert!(none.all().is_empty());
    assert!(problems.is_empty(), "{problems:?}");
    // And no packs at all.
    let (packs, _) = drift_syntax::Packs::load(&folder.join("nowhere"), &folder);
    let (none, problems) = Capabilities::load(&packs);
    assert!(none.all().is_empty() && problems.is_empty());
    let _ = std::fs::remove_dir_all(&folder);
}

// ---- a folder's own ----

#[test]
fn a_folders_capability_of_a_shipped_name_changes_what_it_writes_and_keeps_the_rest() {
    let defined = defined();
    let http = defined.get("http").expect("still there");
    assert_eq!(
        http,
        &Capability {
            name: "http".into(),
            title: "Calls out over HTTP".into(),
            does: "call out over HTTP".into(),
            effects: vec!["net.http".into()],
            except: Vec::new(),
            quiet: false,
            functions: Vec::new(),
            sanctioned: vec!["app/net/client.py::request".into()],
            folder: true,
            weight: 100,
            packages: Vec::new(),
            claims: Vec::new(),
            may_be: vec!["net.raw".into(), "proc".into()],
            fingerprint: None,
            dismissed: Vec::new(),
            words: ["http", "https", "fetch", "request", "header", "url"]
                .map(String::from)
                .to_vec(),
            dismissed_packages: Vec::new(),
        }
    );
    // It keeps its place among the shipped, and the folder's new one
    // comes after them.
    let names: Vec<&str> = defined.all().iter().map(|c| c.name.as_str()).collect();
    assert_eq!(names[0], "http");
    assert_eq!(names.last(), Some(&"money"));
    assert_eq!(names.len(), shipped().all().len() + 1);
    let money = defined.get("money").expect("added");
    assert_eq!(money.title, "Money arithmetic");
    assert_eq!(money.does, "do arithmetic on money");
    assert!(money.effects.is_empty());
    assert_eq!(
        money.functions,
        ["app/money.py::add", "app/money.py::Money.round"]
    );
    assert!(money.folder);
    assert!(!defined.get("config").expect("shipped").folder);
}

#[test]
fn a_folders_capability_can_change_the_effects_and_be_made_quiet_or_loud() {
    let project = Project::parse(
        r#"
[[capability]]
name = "network"
effects = ["net.raw"]
except = []

[[capability]]
name = "clock"
quiet = false

[[capability]]
name = "feature-flags"
effects = ["env"]
quiet = true
"#,
    )
    .expect("it reads");
    let (defined, problems) = shipped().over(&project);
    assert_eq!(problems, Vec::<String>::new());
    let network = defined.get("network").expect("there");
    assert_eq!(network.effects, ["net.raw"]);
    assert!(network.except.is_empty());
    assert_eq!(network.title, "Other network");
    assert!(!defined.get("clock").expect("there").quiet);
    // One of the folder's own with no title is called by its name.
    let flags = defined.get("feature-flags").expect("there");
    assert_eq!(flags.title, "feature-flags");
    assert_eq!(flags.does, "do feature-flags");
    assert!(flags.quiet);
}

#[test]
fn a_folders_capability_that_could_find_nothing_is_said_and_left_out() {
    // Whether a name is shipped is not the file's to know: the file
    // reads, and what it adds to nothing is said when it is put over
    // what is shipped.
    let project = Project::parse("[[capability]]\nname = \"validation\"\ntitle = \"Validation\"\n")
        .expect("it reads");
    let (defined, problems) = shipped().over(&project);
    assert!(defined.get("validation").is_none());
    assert_eq!(problems.len(), 1);
    assert!(
        problems[0].contains("validation") && problems[0].contains("functions"),
        "{problems:#?}"
    );
}

#[test]
fn a_folders_capabilities_that_are_wrong_refuse_the_file_as_any_entry_does() {
    let refused = |text: &str| Project::parse(text).expect_err("refused");
    let loud = refused("[[capability]]\nname = \"HTTP Calls\"\n");
    assert!(loud.contains("HTTP Calls"), "{loud}");
    let unknown = refused("[[capability]]\nname = \"x\"\neffects = [\"teleport\"]\n");
    assert!(unknown.contains("teleport"), "{unknown}");
    let twice = refused("[[capability]]\nname = \"x\"\n\n[[capability]]\nname = \"x\"\n");
    assert!(twice.contains("two capabilities"), "{twice}");
    let outside = refused("[[capability]]\nname = \"x\"\neffects = [\"net\"]\nexcept = [\"db\"]\n");
    assert!(outside.contains("db"), "{outside}");
    let empty = refused("[[capability]]\nname = \"x\"\nfunctions = [\"\"]\n");
    assert!(empty.contains("empty"), "{empty}");
    let blank = refused("[[capability]]\nname = \"x\"\ntitle = \" \"\neffects = [\"net\"]\n");
    assert!(blank.contains("title"), "{blank}");
    assert!(Project::parse("[[capability]]\nname = \"x\"\nfingerprint = \"abc\"\n").is_err());
    assert!(Project::parse("[[capability]]\ntitle = \"x\"\n").is_err());
}

// ---- the file, edited ----

fn edits(value: serde_json::Value) -> Vec<Edit> {
    serde_json::from_value(value).expect("edits read")
}

const WRITTEN: &str = r#"# Our rules. Kept by hand too.
tests = true

# HTTP goes one way here.
[[capability]]
name = "http"
title = "Calls out" # our word for it
sanctioned = [
  "app/net/client.py::request", # the one
]

[[require]]
name = "Logins first"
from = "request"
to = "sql"
through = "auth"
"#;

#[test]
fn a_capability_is_added_under_the_last_and_the_rest_stays_as_written() {
    let after = edit(
        WRITTEN,
        &edits(json!([{"op": "capability", "capability": {
            "name": "money",
            "title": "Money arithmetic",
            "does": "do arithmetic on money",
            "functions": ["app/money.py::add"],
        }}])),
    )
    .expect("it applies");
    assert_eq!(
        after,
        r#"# Our rules. Kept by hand too.
tests = true

# HTTP goes one way here.
[[capability]]
name = "http"
title = "Calls out" # our word for it
sanctioned = [
  "app/net/client.py::request", # the one
]

[[capability]]
name = "money"
title = "Money arithmetic"
does = "do arithmetic on money"
functions = ["app/money.py::add"]

[[require]]
name = "Logins first"
from = "request"
to = "sql"
through = "auth"
"#
    );
    let project = Project::parse(&after).expect("it reads");
    assert_eq!(project.capabilities().len(), 2);
    assert_eq!(project.capabilities()[1].name, "money");
}

#[test]
fn a_capability_is_changed_where_it_is_and_what_it_does_not_say_is_taken_out() {
    let after = edit(
        WRITTEN,
        &edits(json!([{"op": "capability", "capability": {
            "name": "http",
            "title": "Calls out",
            "quiet": true,
            "effects": ["net.http", "net.raw"],
        }}])),
    )
    .expect("it applies");
    assert_eq!(
        after,
        r#"# Our rules. Kept by hand too.
tests = true

# HTTP goes one way here.
[[capability]]
name = "http"
title = "Calls out" # our word for it
effects = ["net.http", "net.raw"]
quiet = true

[[require]]
name = "Logins first"
from = "request"
to = "sql"
through = "auth"
"#
    );
    // Under another name: the one it had is the one changed.
    let renamed = edit(
        WRITTEN,
        &edits(json!([{"op": "capability", "was": "http", "capability": {
            "name": "web",
            "effects": ["net.http"],
            "sanctioned": ["app/net/client.py::request"],
        }}])),
    )
    .expect("it applies");
    let project = Project::parse(&renamed).expect("it reads");
    assert_eq!(project.capabilities().len(), 1);
    assert_eq!(project.capabilities()[0].name, "web");
    assert_eq!(project.capabilities()[0].title, None);
    assert!(renamed.contains("# HTTP goes one way here.\n[[capability]]\nname = \"web\""));
    // One that is not there cannot be renamed.
    let missing = edit(
        WRITTEN,
        &edits(json!([{"op": "capability", "was": "ftp", "capability": {"name": "web"}}])),
    )
    .expect_err("refused");
    assert!(missing.contains("ftp"), "{missing}");
}

#[test]
fn the_sanctioned_ways_are_set_alone_and_the_rest_of_the_capability_is_left() {
    let after = edit(
        WRITTEN,
        &edits(json!([{"op": "sanction", "capability": "http",
            "places": ["app/net/client.py::request", "app/net/legacy.py::fetch"]}])),
    )
    .expect("it applies");
    assert!(
        after.contains(
            "title = \"Calls out\" # our word for it\nsanctioned = [\"app/net/client.py::request\", \"app/net/legacy.py::fetch\"]\n"
        ),
        "{after}"
    );
    // The same places again change nothing, comments and all.
    let same = edit(
        WRITTEN,
        &edits(json!([{"op": "sanction", "capability": "http",
            "places": ["app/net/client.py::request"]}])),
    )
    .expect("it applies");
    assert_eq!(same, WRITTEN);
    // Of a capability the file does not have yet, which may be one
    // drift ships: a table with the name and the places.
    let made = edit(
        "",
        &edits(json!([{"op": "sanction", "capability": "config",
            "places": ["app/settings.py::setting"]}])),
    )
    .expect("it applies");
    assert_eq!(
        made,
        "[[capability]]\nname = \"config\"\nsanctioned = [\"app/settings.py::setting\"]\n"
    );
    // No places takes the line out, and a table that then says only
    // its name goes with it.
    let unmade = edit(
        &made,
        &edits(json!([{"op": "sanction", "capability": "config", "places": []}])),
    )
    .expect("it applies");
    assert_eq!(unmade, "");
    let kept = edit(
        WRITTEN,
        &edits(json!([{"op": "sanction", "capability": "http", "places": []}])),
    )
    .expect("it applies");
    assert!(
        kept.contains("name = \"http\"\ntitle = \"Calls out\" # our word for it\n\n[[require]]")
    );
}

#[test]
fn a_capability_is_taken_out_with_what_it_says() {
    let after = edit(
        WRITTEN,
        &edits(json!([{"op": "uncapability", "name": "http"}])),
    )
    .expect("it applies");
    assert!(!after.contains("capability"), "{after}");
    assert!(after.contains("[[require]]\nname = \"Logins first\""));
    assert!(after.starts_with("# Our rules. Kept by hand too.\ntests = true\n"));
    // One that is not there: nothing.
    let same = edit(
        WRITTEN,
        &edits(json!([{"op": "uncapability", "name": "ftp"}])),
    )
    .expect("it applies");
    assert_eq!(same, WRITTEN);
}

#[test]
fn an_edit_that_would_write_a_capability_a_look_refuses_writes_nothing() {
    let refused = edit(
        WRITTEN,
        &edits(json!([{"op": "capability", "capability": {
            "name": "teleport", "effects": ["teleport"]}}])),
    )
    .expect_err("refused");
    assert!(refused.contains("teleport"), "{refused}");
}

// ---- ways ----

#[test]
fn http_is_done_five_ways_through_four_doors_and_the_sanctioned_one_comes_first() {
    let files = app();
    let census = taken(&files, &defined());
    let http = found(&census, "http");
    assert_eq!(http.title, "Calls out over HTTP");
    assert_eq!(http.does, "call out over HTTP");
    assert_eq!(
        (http.ways_total, http.ways_sure, http.vias, http.files),
        (5, 5, 4, 5)
    );
    assert_eq!(
        lines(http),
        [
            // Three calls by import, and `connection.request(..)` in
            // legacy.py, matched by its name alone: counted, not sure.
            "runtime:python:urllib app/net/client.py::request wrapper sites=1/1 callers=4/1 in 3 users=5/1 in 4 sanctioned",
            "runtime:python:http app/net/legacy.py::fetch wrapper sites=1/1 callers=1/0 in 1 users=2/0 in 2",
            "runtime:javascript:http web/server.js::call wrapper sites=1/1 callers=1/0 in 1 users=1/0 in 1",
            "runtime:python:urllib app/sync.py direct sites=1/1 callers=0/0 in 0 users=0/0 in 0",
            "own:javascript: web/api.js::health direct sites=1/1 callers=0/0 in 0 users=0/0 in 0",
        ]
    );
    assert_eq!(http.sanctioned, ["app/net/client.py::request"]);
    assert!(http.sanctioned_missing.is_empty());
    assert_eq!(sites(&http.ways[0]), ["urllib.request.urlopen net.http@6"]);
    assert_eq!(
        sites(&http.ways[1]),
        ["http.client.HTTPSConnection net.http@6"]
    );
    assert_eq!(sites(&http.ways[4]), ["fetch net.http@2"]);
    assert_eq!(
        http.ways[0].shown[0].text,
        "return urllib.request.urlopen(url)"
    );
    // The top of a file is a way with no function, named by its file.
    assert_eq!(http.ways[3].function, None);
    assert_eq!(http.ways[3].at, None);
    assert!(http.ways.iter().all(|way| way.sure));
}

#[test]
fn ways_are_grouped_by_what_they_go_through() {
    let files = app();
    let census = taken(&files, &defined());
    let page = found(&census, "http").page(0, 10);
    assert_eq!(page.more, 0);
    let groups: Vec<String> = page
        .groups
        .iter()
        .map(|group| {
            let places: Vec<&str> = group.ways.iter().map(|way| way.place.as_str()).collect();
            format!(
                "{}:{}:{} {}: {}",
                group.from.word(),
                group.language,
                group.via,
                group.total,
                places.join(" ")
            )
        })
        .collect();
    assert_eq!(
        groups,
        [
            "runtime:python:urllib 2: app/net/client.py::request app/sync.py",
            "runtime:python:http 1: app/net/legacy.py::fetch",
            "runtime:javascript:http 1: web/server.js::call",
            "own:javascript: 1: web/api.js::health",
        ]
    );
}

#[test]
fn a_page_of_ways_is_capped_and_says_how_many_more_there_are() {
    let files = app();
    let census = taken(&files, &defined());
    let http = found(&census, "http");
    let first = http.page(0, 2);
    assert_eq!(first.more, 3);
    let shown = |page: &drift_flow::WaysPage| -> Vec<String> {
        page.groups
            .iter()
            .flat_map(|group| group.ways.iter().map(|way| way.place.clone()))
            .collect()
    };
    assert_eq!(
        shown(&first),
        ["app/net/client.py::request", "app/net/legacy.py::fetch"]
    );
    // A group says how many ways go through it in all, shown or not.
    assert_eq!(first.groups[0].total, 2);
    assert_eq!(first.groups[0].ways.len(), 1);
    let rest = http.page(2, 2);
    assert_eq!(rest.more, 1);
    assert_eq!(shown(&rest), ["web/server.js::call", "app/sync.py"]);
    let last = http.page(4, 2);
    assert_eq!(last.more, 0);
    assert_eq!(shown(&last), ["web/api.js::health"]);
    let past = http.page(9, 2);
    assert_eq!(past.more, 0);
    assert!(past.groups.is_empty());
}

#[test]
fn no_http_call_is_other_network() {
    let files = app();
    let census = taken(&files, &defined());
    let network = found(&census, "network");
    assert_eq!(
        lines(network),
        [
            "runtime:python:smtplib app/mail.py::send direct sites=1/1 callers=0/0 in 0 users=0/0 in 0",
            "runtime:python:socket app/net/raw.py::probe direct sites=1/1 callers=0/0 in 0 users=0/0 in 0",
        ]
    );
    assert_eq!(sites(&network.ways[0]), ["smtplib.SMTP net.smtp@5"]);
    assert_eq!(
        sites(&network.ways[1]),
        ["socket.create_connection net.raw@5"]
    );
}

#[test]
fn configuration_is_read_three_ways() {
    let files = app();
    let census = taken(&files, &defined());
    let config = found(&census, "config");
    assert_eq!(
        (
            config.ways_total,
            config.ways_sure,
            config.vias,
            config.files
        ),
        (3, 3, 2, 3)
    );
    assert_eq!(
        lines(config),
        [
            "runtime:python:os app/settings.py::setting wrapper sites=1/1 callers=3/0 in 2 users=4/0 in 3",
            "runtime:python:os app/billing.py::charge wrapper sites=1/1 callers=1/0 in 1 users=1/0 in 1",
            "own:javascript: web/server.js::port wrapper sites=1/1 callers=1/0 in 1 users=1/0 in 1",
        ]
    );
    assert!(config.sanctioned.is_empty());
}

#[test]
fn a_way_drift_is_not_sure_of_is_listed_after_the_sure_ones_however_many_call_it() {
    let files = app();
    let census = taken(&files, &defined());
    let read = found(&census, "files-read");
    assert!(read.quiet);
    assert_eq!((read.ways_total, read.ways_sure), (2, 1));
    assert_eq!(
        lines(read),
        [
            "own:python: app/store.py::load direct sites=1/1 callers=0/0 in 0 users=0/0 in 0",
            "own:python: app/store.py::put wrapper sites=1/0 callers=2/0 in 1 users=2/0 in 1",
        ]
    );
    assert!(read.ways[0].sure);
    assert!(!read.ways[1].sure);
    assert_eq!(sites(&read.ways[1]), ["open fs.read@12?"]);
}

#[test]
fn a_capability_a_person_pointed_at_has_the_functions_listed_as_its_ways() {
    let files = app();
    let census = taken(&files, &defined());
    let money = found(&census, "money");
    assert_eq!(
        (money.ways_total, money.ways_sure, money.vias, money.files),
        (2, 2, 1, 1)
    );
    assert_eq!(
        lines(money),
        [
            "pointed:python: app/money.py::add wrapper sites=0/0 callers=1/0 in 1 users=2/0 in 2 pointed",
            "pointed:python: app/money.py::Money.round direct sites=0/0 callers=0/0 in 0 users=0/0 in 0 pointed",
        ]
    );
    assert!(census.problems.is_empty(), "{:#?}", census.problems);
}

#[test]
fn a_function_pointed_at_that_is_not_there_and_a_sanctioned_way_that_is_none_are_said() {
    let files = app();
    let project = Project::parse(
        r#"
[[capability]]
name = "http"
sanctioned = ["app/net/client.py::request", "app/net/gone.py::request"]

[[capability]]
name = "money"
functions = ["app/money.py::add", "app/money.py::subtract", "app/nowhere.py::add"]
"#,
    )
    .expect("it reads");
    let (defined, problems) = shipped().over(&project);
    assert!(problems.is_empty());
    let census = taken(&files, &defined);
    assert_eq!(
        found(&census, "http").sanctioned_missing,
        ["app/net/gone.py::request"]
    );
    assert_eq!(found(&census, "money").ways_total, 1);
    assert_eq!(census.problems.len(), 2, "{:#?}", census.problems);
    assert!(census.problems[0].contains("app/money.py::subtract"));
    assert!(census.problems[1].contains("app/nowhere.py::add"));
}

// ---- the census ----

#[test]
fn capabilities_are_ranked_by_spread_and_the_quiet_ones_come_last() {
    let files = app();
    let census = taken(&files, &defined());
    let ranked: Vec<String> = census
        .capabilities
        .iter()
        .map(|found| {
            format!(
                "{}{}: {} ways, {} sure, {} vias, {} files",
                found.name,
                if found.quiet { " (quiet)" } else { "" },
                found.ways_total,
                found.ways_sure,
                found.vias,
                found.files
            )
        })
        .collect();
    assert_eq!(
        ranked,
        [
            "http: 5 ways, 5 sure, 4 vias, 5 files",
            "config: 3 ways, 3 sure, 2 vias, 3 files",
            "network: 2 ways, 2 sure, 2 vias, 2 files",
            "money: 2 ways, 2 sure, 1 vias, 1 files",
            "files-write: 1 ways, 1 sure, 1 vias, 1 files",
            "logging (quiet): 2 ways, 2 sure, 2 vias, 2 files",
            "files-read (quiet): 2 ways, 1 sure, 1 vias, 1 files",
            "clock (quiet): 1 ways, 1 sure, 1 vias, 1 files",
        ]
    );
}

#[test]
fn with_what_is_shipped_alone_http_keeps_its_title_and_nothing_is_sanctioned() {
    let files = app();
    let census = taken(&files, &shipped());
    let http = found(&census, "http");
    assert_eq!(http.title, "HTTP calls");
    assert!(http.sanctioned.is_empty());
    assert!(http.ways.iter().all(|way| !way.sanctioned));
    // The most called comes first all the same.
    assert_eq!(http.ways[0].place, "app/net/client.py::request");
    assert!(
        census
            .capabilities
            .iter()
            .all(|found| found.name != "money")
    );
}

#[test]
fn a_census_of_nothing_is_empty() {
    let all = summaries(&[], &[], &Bounds::default());
    let census = capability_census(&[], &all, &shipped());
    assert!(census.capabilities.is_empty());
    assert!(census.problems.is_empty());
}

#[test]
fn each_shipped_capability_has_a_weight_and_the_network_and_the_database_weigh_most() {
    let shipped = shipped();
    let weights: Vec<(&str, u32)> = shipped
        .all()
        .iter()
        .map(|capability| (capability.name.as_str(), capability.weight))
        .collect();
    assert_eq!(
        weights,
        [
            ("http", 100),
            ("network", 90),
            ("database", 100),
            ("config", 50),
            ("subprocess", 80),
            ("random", 40),
            ("encryption", 70),
            ("hashing", 70),
            ("signing", 70),
            ("files-write", 60),
            ("clock", 20),
            ("logging", 10),
            ("files-read", 30),
        ]
    );
}

#[test]
fn a_folder_says_a_capabilitys_weight_and_the_packages_that_do_it() {
    let project = Project::parse(
        "[[capability]]\nname = \"http\"\npackages = [\"httpx\", \"aiohttp\"]\n\n\
         [[capability]]\nname = \"flags\"\neffects = [\"env\"]\nweight = 75\npackages = [\"launchdarkly\"]\nclaims = [\"net\", \"env\"]\n",
    )
    .expect("it reads");
    let (defined, problems) = shipped().over(&project);
    assert_eq!(problems, Vec::<String>::new());
    let http = defined.get("http").expect("http");
    assert_eq!(http.packages, ["httpx", "aiohttp"]);
    assert_eq!(http.weight, 100, "the shipped weight stays");
    assert_eq!(http.claimed(), ["net"]);
    let flags = defined.get("flags").expect("flags");
    assert_eq!(flags.weight, 75);
    assert_eq!(flags.claimed(), ["net", "env"]);
    // A new one that says no weight weighs the usual.
    let project = Project::parse("[[capability]]\nname = \"tick\"\neffects = [\"clock\"]\n")
        .expect("it reads");
    let (defined, _) = shipped().over(&project);
    assert_eq!(defined.get("tick").expect("tick").weight, 50);
    // What is wrong refuses the file.
    let refused = |text: &str| Project::parse(text).expect_err("refused");
    let spaced = refused("[[capability]]\nname = \"http\"\npackages = [\"http x\"]\n");
    assert!(spaced.contains("http x"), "{spaced}");
    let alone = refused("[[capability]]\nname = \"http\"\nclaims = [\"net\"]\n");
    assert!(alone.contains("claims"), "{alone}");
    let nothing = refused("[[capability]]\nname = \"http\"\npackages = [\"httpx\"]\nclaims = []\n");
    assert!(nothing.contains("claims no effect"), "{nothing}");
    let teleport = refused(
        "[[capability]]\nname = \"http\"\npackages = [\"httpx\"]\nclaims = [\"teleport\"]\n",
    );
    assert!(teleport.contains("teleport"), "{teleport}");
    let light = refused("[[capability]]\nname = \"http\"\nweight = 0\n");
    assert!(light.contains("weighs 0"), "{light}");
}

#[test]
fn the_packages_a_capability_claims_are_written_by_an_edit() {
    let after = edit(
        WRITTEN,
        &edits(json!([{"op": "capability", "capability": {
            "name": "http",
            "title": "Calls out",
            "sanctioned": ["app/net/client.py::request"],
            "packages": ["httpx"],
            "weight": 120,
        }}])),
    )
    .expect("it applies");
    assert!(
        after.contains(
            "sanctioned = [\n  \"app/net/client.py::request\", # the one\n]\nweight = 120\npackages = [\"httpx\"]\n"
        ),
        "{after}"
    );
    let project = Project::parse(&after).expect("it reads");
    let http = &project.capabilities()[0];
    assert_eq!(http.packages, ["httpx"]);
    assert_eq!(http.weight, Some(120));
    assert_eq!(http.claims, None);
    // Said again without them, they are taken out.
    let back = edit(
        &after,
        &edits(json!([{"op": "capability", "capability": {
            "name": "http",
            "title": "Calls out",
            "sanctioned": ["app/net/client.py::request"],
        }}])),
    )
    .expect("it applies");
    assert_eq!(back, WRITTEN);
}

/// What builds, benchmarks or tests a program is not a way of it: a
/// file under `.github`, `benches` or `benchsuite`, and in Rust what
/// is written for tests inside a file (`#[cfg(test)]`, `mod tests`),
/// as test files are left out. A folder that says such a directory is
/// its own has its ways back.
#[test]
fn tooling_benches_and_a_rust_files_own_tests_are_no_ways() {
    let files = real(&[
        (
            "src/lib.rs",
            "use std::fs;\n\npub fn save() {\n    fs::write(\"a\", \"b\").unwrap();\n}\n\n#[cfg(test)]\nmod tests {\n    use std::fs;\n\n    #[test]\n    fn it() {\n        let braces = \"}{\";\n        fs::write(\"t\", braces).unwrap();\n    }\n}\n\n#[cfg(test)]\nfn helper() {\n    std::fs::write(\"h\", \"\").unwrap();\n}\n\npub fn keep() {\n    std::fs::write(\"k\", \"\").unwrap();\n}\n",
        ),
        (
            "benches/bench.rs",
            "pub fn bench() {\n    std::fs::write(\"x\", \"\").unwrap();\n}\n",
        ),
        (
            ".github/tools/tool.rs",
            "pub fn tool() {\n    std::fs::write(\"y\", \"\").unwrap();\n}\n",
        ),
    ]);
    let all = summaries(&files, &[], &Bounds::default());
    let places = |left: &drift_flow::Left| -> Vec<String> {
        let census = drift_flow::capability_census_of(
            &files,
            &all,
            &shipped(),
            &drift_flow::Packages::default(),
            left,
        );
        let mut places: Vec<String> = found(&census, "files-write")
            .ways
            .iter()
            .map(|way| way.place.clone())
            .collect();
        places.sort();
        places
    };
    assert_eq!(
        places(&drift_flow::Left::of(None)),
        ["src/lib.rs::keep", "src/lib.rs::save"]
    );
    let project = Project::parse("ignore = [\"!benches/**\"]\n").expect("it reads");
    assert_eq!(
        places(&drift_flow::Left::of(Some(&project))),
        [
            "benches/bench.rs::bench",
            "src/lib.rs::keep",
            "src/lib.rs::save"
        ]
    );
}

/// Tooling folders are listed last: a way under `script/`, `scripts/`,
/// `tools/` or `hack/` at the top of the folder (a mock server for the
/// tests, a script that copies examples) comes after the program's own
/// ways in the census however much it is called, and is still a way.
/// A folder that says such a directory is its own ranks it as any.
#[test]
fn tooling_folders_are_listed_last() {
    let mock = "use std::fs;\n\npub fn open_state() {\n    fs::write(\"state\", \"\").unwrap();\n}\n\npub fn a() {\n    open_state();\n}\n\npub fn b() {\n    open_state();\n}\n";
    let files = real(&[
        ("script/ghmock/store.rs", mock),
        (
            "script/ghmock/serve.rs",
            "pub fn serve() {\n    crate::store::open_state();\n}\n",
        ),
        (
            "scripts/copy.rs",
            "pub fn copy() {\n    std::fs::write(\"c\", \"\").unwrap();\n}\n",
        ),
        (
            "src/cache.rs",
            "pub fn put() {\n    std::fs::write(\"p\", \"\").unwrap();\n}\n",
        ),
        (
            "src/tools/keep.rs",
            "pub fn keep() {\n    std::fs::write(\"k\", \"\").unwrap();\n}\n",
        ),
    ]);
    let all = summaries(&files, &[], &Bounds::default());
    let places = |left: &drift_flow::Left| -> Vec<String> {
        let census = drift_flow::capability_census_of(
            &files,
            &all,
            &shipped(),
            &drift_flow::Packages::default(),
            left,
        );
        found(&census, "files-write")
            .ways
            .iter()
            .map(|way| way.place.clone())
            .collect()
    };
    assert_eq!(
        places(&drift_flow::Left::of(None)),
        [
            "src/cache.rs::put",
            "src/tools/keep.rs::keep",
            "script/ghmock/store.rs::open_state",
            "scripts/copy.rs::copy",
        ]
    );
    let project = Project::parse("ignore = [\"!script/**\"]\n").expect("it reads");
    assert_eq!(
        places(&drift_flow::Left::of(Some(&project)))[0],
        "script/ghmock/store.rs::open_state"
    );
}
