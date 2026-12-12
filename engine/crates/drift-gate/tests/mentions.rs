//! Mentions of a door at the gate: a runtime door named outside the
//! one way, and not called, blocks like a call does; one that was
//! there at adoption is accepted as debt; what drift cannot look up
//! is said, counted as not sure, and blocks nothing.

mod common;

use common::Repo;
use serde_json::{Value, json};

const NET: &str =
    "import http.client\n\n\ndef request(host):\n    return http.client.HTTPSConnection(host)\n";

/// The door kept in a name: no call of it anywhere in the file.
const OLD: &str = "import http.client\n\nKEPT = http.client.HTTPSConnection\n";

/// A folder with one way to call out over HTTP, and one place that
/// names the door without calling it.
fn folder() -> Repo {
    let repo = Repo::new();
    repo.write("app/__init__.py", "");
    repo.write("app/net.py", NET);
    repo.write("app/old.py", OLD);
    repo.commit("first");
    repo
}

/// The folder, with HTTP held to its one way and what was there
/// accepted.
fn adopted() -> Repo {
    let repo = folder();
    let ran = repo.check(&["gate", "init", "--capability", "http=app/net.py::request"]);
    assert_eq!(ran.code, 0, "{ran:?}");
    assert!(ran.out.contains("accepted as debt"), "{ran:?}");
    repo.commit("adopt");
    repo
}

#[test]
fn a_mention_there_at_adoption_is_debt_and_a_new_one_blocks() {
    let repo = adopted();
    // The one that was there is listed as accepted, by its place.
    let accepted = repo.read(".drift/accepted.toml");
    assert!(accepted.contains("app/old.py:3"), "{accepted}");
    assert_eq!(repo.check(&["check"]).code, 0);

    // A new one, in a module alias this time: it blocks, and says the
    // way to go through.
    repo.write(
        "app/reports.py",
        "import http.client as h\n\n\ndef weekly(host):\n    c = h\n    return c.HTTPSConnection(host)\n",
    );
    let ran = repo.check(&["check"]);
    assert_eq!(ran.code, 1, "{ran:?}");
    assert!(ran.out.contains("app/reports.py:5"), "{ran:?}");
    assert!(ran.out.contains("is handed on here"), "{ran:?}");
    assert!(!ran.out.contains("is called here"), "{ran:?}");
    assert!(ran.out.contains("app/net.py::request"), "{ran:?}");
    // The old one stays accepted, and is not said again as new.
    assert!(ran.out.contains("1 break blocks"), "{ran:?}");
    assert!(
        ran.out
            .contains("app/old.py:3:8: one way to call out over HTTP"),
        "{ran:?}"
    );
    assert!(ran.out.contains("1 accepted"), "{ran:?}");

    let report = repo.check(&["check", "--json"]).json();
    let broken: Vec<&Value> = report["breaks"]
        .as_array()
        .expect("breaks")
        .iter()
        .filter(|one| one["status"] == json!("blocking"))
        .collect();
    assert_eq!(broken.len(), 1, "{report}");
    assert_eq!(
        broken[0]["capability"]["mention"],
        json!("holder"),
        "{report}"
    );
}

#[test]
fn a_door_kept_in_a_name_says_it_is_named_and_not_called() {
    let repo = adopted();
    repo.write(
        "app/pool.py",
        "import http.client\n\nMAKERS = {\"https\": http.client.HTTPSConnection}\n",
    );
    let ran = repo.check(&["check"]);
    assert_eq!(ran.code, 1, "{ran:?}");
    assert!(ran.out.contains("app/pool.py:3"), "{ran:?}");
    assert!(ran.out.contains("is named here"), "{ran:?}");
}

#[test]
fn what_cannot_be_looked_up_is_said_as_not_sure_and_does_not_block() {
    let repo = adopted();
    repo.write(
        "app/late.py",
        "import http.client\n\n\ndef make(name, host):\n    return getattr(http.client, name)(host)\n",
    );
    let ran = repo.check(&["check"]);
    assert_eq!(ran.code, 0, "{ran:?}");
    assert!(ran.out.contains("app/late.py:5"), "{ran:?}");
    assert!(ran.out.contains("1 not sure"), "{ran:?}");
    // What only reads a status table of the same module says nothing.
    repo.write(
        "app/late.py",
        "import http.client\nfrom http import HTTPStatus\n\n\ndef reason(code):\n    return http.client.responses[code], HTTPStatus.OK\n",
    );
    let ran = repo.check(&["check"]);
    assert_eq!(ran.code, 0, "{ran:?}");
    assert!(!ran.out.contains("app/late.py"), "{ran:?}");
    assert!(!ran.out.contains("1 not sure"), "{ran:?}");
}

#[test]
fn the_census_counts_what_is_named_and_not_called() {
    let repo = folder();
    let ran = repo.check(&["capabilities", "--capability", "http"]);
    assert_eq!(ran.code, 0, "{ran:?}");
    assert!(ran.out.contains("named, not called: 1 place"), "{ran:?}");
    assert!(ran.out.contains("app/old.py:3"), "{ran:?}");
    let listed = repo
        .check(&["capabilities", "--capability", "http", "--json"])
        .json();
    let http = &listed["capabilities"][0];
    assert_eq!(http["mentions"], json!(1), "{listed}");
    assert_eq!(http["mentions_sure"], json!(1), "{listed}");
    assert_eq!(
        http["mentioned"][0]["file"],
        json!("app/old.py"),
        "{listed}"
    );
}
