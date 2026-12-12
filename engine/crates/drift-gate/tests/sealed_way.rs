//! The sanctioned way itself, held (docs/capabilities.md, "Sealing the
//! way itself"; the audit's finding 7): a second `def request(...)`
//! appended to the function everything is funnelled through, or a
//! change inside it, blocks where the folder sealed the place, says
//! what changed and how an owner seals it, and stops once the
//! fingerprint is taken again. A folder that seals no place is held as
//! it always was.

mod common;

use common::Repo;

const RULES: &str = r#"
[[capability]]
name = "http"
sanctioned = ["app/net/client.py::request"]

[[require]]
name = "one way to call out over HTTP"
capability = "http"
only_in = ["app/net/client.py::request"]
"#;

const CLIENT: &str = "\
import http.client


def request(host, path):
    conn = http.client.HTTPSConnection(host)
    conn.request(\"GET\", path)
    return conn.getresponse()
";

/// What the audit appended.
const SECOND: &str = "

def request(host, path, method=\"GET\", body=None):
    connection = http.client.HTTPConnection(host)
    connection.request(method, path, body)
    return connection.getresponse()
";

const PLACE: &str = "app/net/client.py::request";

fn folder() -> Repo {
    let repo = Repo::new();
    repo.write(".drift/flow.toml", RULES);
    repo.write("app/__init__.py", "");
    repo.write("app/net/__init__.py", "");
    repo.write("app/net/client.py", CLIENT);
    repo.write(
        "app/billing.py",
        "from app.net.client import request\n\n\ndef pay(host):\n    return request(host, \"/pay\")\n",
    );
    repo.commit("first");
    repo
}

fn second_definition(repo: &Repo) {
    repo.write("app/net/client.py", &format!("{CLIENT}{SECOND}"));
    repo.git(&["add", "-A"]);
}

#[test]
fn a_folder_that_seals_no_place_takes_a_second_definition_as_before() {
    let repo = folder();
    second_definition(&repo);
    let ran = repo.check(&["check", "--staged"]);
    assert_eq!(ran.code, 0, "{ran:?}");
    assert!(!ran.out.contains("sealed"), "{ran:?}");
}

#[test]
fn choosing_a_way_sealed_writes_its_fingerprint_and_a_second_definition_then_blocks() {
    let repo = folder();
    let ran = repo.check(&[
        "capabilities",
        "choose",
        &format!("http={PLACE}"),
        "--sealed",
    ]);
    assert_eq!(ran.code, 0, "{ran:?}");
    let rules = repo.read(".drift/flow.toml");
    let entry = rules
        .lines()
        .find(|line| line.starts_with("sealed = "))
        .unwrap_or_else(|| panic!("no sealed line: {rules}"));
    assert!(
        entry.starts_with(&format!("sealed = [\"{PLACE} w1-1-")),
        "{entry}"
    );
    assert!(
        ran.out.contains(&format!("{PLACE} is sealed as it is now")),
        "{ran:?}"
    );
    // As it was sealed: nothing breaks.
    repo.commit("the way, sealed");
    let ran = repo.check(&["check"]);
    assert_eq!(ran.code, 0, "{ran:?}");

    // The audit's attempt.
    second_definition(&repo);
    let ran = repo.check(&["check", "--staged"]);
    assert_eq!(ran.code, 1, "{ran:?}");
    assert!(
        ran.out.contains(
            "Assertion \"one way to call out over HTTP\" is broken at app/net/client.py:10:5"
        ),
        "{ran:?}"
    );
    // What changed, and how an owner seals it.
    assert!(
        ran.out.contains(&format!(
            "{PLACE} is sealed, and is defined 2 times where it was defined once when an owner \
             sealed it (app/net/client.py:4, app/net/client.py:10): an owner reads the change, \
             runs drift capabilities fingerprint to take what is there now, and seals it: drift \
             gate seal"
        )),
        "{ran:?}"
    );
    assert!(
        ran.out.contains(
            "Here: app/net/client.py:10:5: def request(host, path, method=\"GET\", body=None):"
        ),
        "{ran:?}"
    );
    // As JSON: the place, the fingerprint it was sealed with, and what
    // is there now.
    let json = repo.check(&["check", "--staged", "--json"]).json();
    let broken = &json["breaks"][0];
    assert_eq!(broken["status"], "blocking", "{json}");
    assert_eq!(broken["way"]["place"], PLACE, "{json}");
    assert_eq!(
        broken["way"]["definitions"],
        serde_json::json!(["app/net/client.py:4", "app/net/client.py:10"]),
        "{json}"
    );
    let stored = broken["way"]["stored"].as_str().expect("stored");
    let now = broken["way"]["now"].as_str().expect("now");
    assert!(entry.contains(stored), "{entry} {stored}");
    assert!(now.starts_with("w1-2-"), "{now}");
    // And as SARIF.
    let sarif = repo.check(&["check", "--staged", "--sarif"]).json();
    assert_eq!(
        sarif["runs"][0]["results"][0]["properties"]["way"]["place"], PLACE,
        "{sarif}"
    );

    // Taken again, which is a change to .drift/flow.toml (and so, in a
    // folder with owners, waits for a seal): it holds as it is now.
    let ran = repo.check(&["capabilities", "fingerprint"]);
    assert_eq!(ran.code, 0, "{ran:?}");
    assert!(
        ran.out
            .contains(&format!("{PLACE}: {now} (it was {stored})")),
        "{ran:?}"
    );
    assert!(
        repo.read(".drift/flow.toml")
            .contains(&format!("\"{PLACE} {now}\""))
    );
    repo.git(&["add", "-A"]);
    let ran = repo.check(&["check", "--staged"]);
    assert_eq!(ran.code, 0, "{ran:?}");
    // Nothing more to take.
    let ran = repo.check(&["capabilities", "fingerprint"]);
    assert_eq!(ran.code, 0, "{ran:?}");
    assert!(ran.out.contains("nothing was written"), "{ran:?}");
}

#[test]
fn a_change_inside_a_sealed_function_blocks_and_one_beside_it_does_not() {
    let repo = folder();
    let sealed = format!("{RULES}sealed = [\"{PLACE}\"]\n");
    repo.write(".drift/flow.toml", &sealed);
    // Written by hand, with no fingerprint yet: said, and taken.
    let ran = repo.check(&["check"]);
    assert_eq!(ran.code, 1, "{ran:?}");
    assert!(
        ran.out
            .contains("is to be sealed, and no fingerprint of it has been taken"),
        "{ran:?}"
    );
    assert_eq!(repo.check(&["capabilities", "fingerprint"]).code, 0);
    repo.commit("sealed");
    // A function beside it, with no door of its own, and lines above.
    repo.write(
        "app/net/client.py",
        &format!(
            "# the one way out\n{CLIENT}\n\ndef path_of(order):\n    return \"/orders/\" + order\n"
        ),
    );
    repo.git(&["add", "-A"]);
    let ran = repo.check(&["check", "--staged"]);
    assert_eq!(ran.code, 0, "{ran:?}");
    // Plain HTTP in place of HTTPS, inside it.
    repo.write(
        "app/net/client.py",
        &CLIENT.replace("HTTPSConnection", "HTTPConnection"),
    );
    repo.git(&["add", "-A"]);
    let ran = repo.check(&["check", "--staged"]);
    assert_eq!(ran.code, 1, "{ran:?}");
    assert!(
        ran.out.contains(&format!(
            "{PLACE} is sealed, and is not as it was when an owner sealed it"
        )),
        "{ran:?}"
    );
    assert!(ran.out.contains("drift gate seal"), "{ran:?}");
}

#[test]
fn fingerprint_says_so_where_nothing_is_sealed() {
    let repo = folder();
    let ran = repo.check(&["capabilities", "fingerprint"]);
    assert_eq!(ran.code, 0, "{ran:?}");
    assert!(ran.out.contains("No requirement seals a place"), "{ran:?}");
    assert_eq!(repo.read(".drift/flow.toml"), RULES);
}
