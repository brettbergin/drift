//! A sealed place: `sealed` on a requirement over a capability holds
//! what is at a place as it was when an owner sealed it
//! (docs/capabilities.md, "Sealing the way itself"). A change to the
//! function there, a second definition of it, or its going, breaks the
//! requirement until the fingerprint in `.drift/flow.toml` is taken
//! again, which waits for an owner's seal. A requirement that says no
//! `sealed` holds nothing of the kind.

mod common;

use common::real;
use drift_flow::{
    Breaks, Broken, File, Project, Requirement, SEAL_THE_WAY, sealed_entry, sealed_ways,
    way_fingerprint,
};

const CLIENT: &str = "\
import http.client


def request(host, path):
    conn = http.client.HTTPSConnection(host)
    conn.request(\"GET\", path)
    return conn.getresponse()
";

/// What the audit appended: a second `request`, of another signature,
/// over plain HTTP.
const SECOND: &str = "

def request(host, path, method=\"GET\", body=None):
    connection = http.client.HTTPConnection(host)
    connection.request(method, path, body)
    return connection.getresponse()
";

const PLACE: &str = "app/net/client.py::request";

fn client(text: &str) -> Vec<File> {
    real(&[("app/net/client.py", text)])
}

fn http(sealed: &[String]) -> Requirement {
    Requirement {
        name: "one way to call out over HTTP".to_string(),
        capability: Some("http".to_string()),
        only_in: vec![PLACE.to_string()],
        sealed: sealed.to_vec(),
        ..Requirement::default()
    }
}

/// The requirement with `place` sealed as it stands in `files`.
fn sealed_as_in(files: &[File], place: &str) -> Requirement {
    let (print, _) = way_fingerprint(files, place);
    http(&[format!("{place} {print}")])
}

fn found(files: &[File], requirement: &Requirement) -> Vec<Broken> {
    sealed_ways(files, std::slice::from_ref(requirement))
}

fn way(broken: &Broken) -> &drift_flow::SealedWay {
    let Breaks::Way(way) = &broken.breaks else {
        panic!("not a sealed way's break: {broken:?}");
    };
    way
}

#[test]
fn a_requirement_that_seals_nothing_holds_nothing_of_the_way() {
    let changed = format!("{CLIENT}{SECOND}");
    assert_eq!(found(&client(&changed), &http(&[])), Vec::new());
    assert_eq!(found(&client(""), &http(&[])), Vec::new());
}

#[test]
fn a_sealed_way_as_it_was_breaks_nothing_wherever_its_lines_are() {
    let requirement = sealed_as_in(&client(CLIENT), PLACE);
    assert_eq!(found(&client(CLIENT), &requirement), Vec::new());
    // Lines above it, another function beside it, and CRLF line ends
    // leave it what it was.
    let moved = format!("# a note\n\n\n{CLIENT}\n\ndef other(x):\n    return x + 1\n");
    assert_eq!(found(&client(&moved), &requirement), Vec::new());
    let crlf = CLIENT.replace('\n', "\r\n");
    assert_eq!(found(&client(&crlf), &requirement), Vec::new());
}

#[test]
fn a_second_definition_of_a_sealed_function_breaks_it_at_that_definition() {
    let requirement = sealed_as_in(&client(CLIENT), PLACE);
    let changed = format!("{CLIENT}{SECOND}");
    let broken = found(&client(&changed), &requirement);
    assert_eq!(broken.len(), 1);
    let one = &broken[0];
    assert!(!one.uncertain);
    assert_eq!(one.requirement, "one way to call out over HTTP");
    let way = way(one);
    assert_eq!(way.place, PLACE);
    assert_eq!(way.definitions.len(), 2);
    assert_eq!(
        (way.site.file.as_str(), way.site.at.line + 1),
        ("app/net/client.py", 10)
    );
    assert_eq!(
        one.said(),
        format!(
            "one way to call out over HTTP: {PLACE} is sealed, and is defined 2 times where it \
             was defined once when an owner sealed it (app/net/client.py:4, \
             app/net/client.py:10): {SEAL_THE_WAY}"
        )
    );
    assert!(SEAL_THE_WAY.contains("drift capabilities fingerprint"));
    assert!(SEAL_THE_WAY.contains("drift gate seal"));
    // A message of the requirement's is about calls made elsewhere: it
    // does not take the place of what changed and how it is sealed.
    let with = Requirement {
        message: Some("call out with app.net.client.request".to_string()),
        ..requirement
    };
    assert_eq!(found(&client(&changed), &with)[0].said(), one.said());
}

#[test]
fn a_change_inside_a_sealed_function_breaks_it() {
    let requirement = sealed_as_in(&client(CLIENT), PLACE);
    let stored = sealed_entry(&requirement.sealed[0]).1.map(str::to_string);
    for changed in [
        // Plain HTTP in place of HTTPS.
        CLIENT.replace("HTTPSConnection", "HTTPConnection"),
        // What a fingerprint of its shape leaves out: a string, a
        // number, and how far a line is indented.
        CLIENT.replace("\"GET\"", "\"POST\""),
        CLIENT.replace("(host)", "(host, 8080)"),
        CLIENT.replace("def request(host, path):", "def request(host, path=\"/\"):"),
        // Something written straight over it.
        CLIENT.replace("def request", "@insecure\ndef request"),
    ] {
        assert_ne!(changed, CLIENT);
        let broken = found(&client(&changed), &requirement);
        assert_eq!(broken.len(), 1, "{changed}");
        let way = way(&broken[0]);
        assert_eq!(way.stored, stored);
        assert_ne!(Some(&way.now), stored.as_ref());
        assert_eq!(
            broken[0].said(),
            format!(
                "one way to call out over HTTP: {PLACE} is sealed, and is not as it was when an \
                 owner sealed it: {SEAL_THE_WAY}"
            ),
        );
        // Sealed again as it is now, it holds.
        let again = sealed_as_in(&client(&changed), PLACE);
        assert_eq!(found(&client(&changed), &again), Vec::new());
    }
}

#[test]
fn a_sealed_function_that_is_gone_breaks_it() {
    let requirement = sealed_as_in(&client(CLIENT), PLACE);
    let gone = "import http.client\n\n\ndef other(host):\n    return host\n";
    let broken = found(&client(gone), &requirement);
    assert_eq!(broken.len(), 1);
    assert_eq!(
        broken[0].said(),
        format!(
            "one way to call out over HTTP: {PLACE} is sealed, and is no longer there: \
             {SEAL_THE_WAY}"
        )
    );
    assert_eq!(way(&broken[0]).site.file, "app/net/client.py");
    // Nor where the file is not read at all.
    let broken = found(&real(&[("app/other.py", gone)]), &requirement);
    assert_eq!(broken.len(), 1);
    assert_eq!(way(&broken[0]).site.file, "app/net/client.py");
}

#[test]
fn a_place_to_seal_with_no_fingerprint_yet_breaks_it_and_says_so() {
    let requirement = http(&[PLACE.to_string()]);
    let broken = found(&client(CLIENT), &requirement);
    assert_eq!(broken.len(), 1);
    let way = way(&broken[0]);
    assert_eq!(way.stored, None);
    assert_eq!(way.now, way_fingerprint(&client(CLIENT), PLACE).0);
    assert_eq!(
        broken[0].said(),
        format!(
            "one way to call out over HTTP: {PLACE} is to be sealed, and no fingerprint of it \
             has been taken: {SEAL_THE_WAY}"
        )
    );
}

#[test]
fn a_sealed_file_is_held_whole() {
    // Where `only_in` names a file, a second door beside the function
    // is allowed by it: sealing the file holds all of it.
    let place = "app/net/client.py";
    let requirement = Requirement {
        only_in: vec![place.to_string()],
        ..sealed_as_in(&client(CLIENT), place)
    };
    assert_eq!(found(&client(CLIENT), &requirement), Vec::new());
    let beside = format!(
        "{CLIENT}\n\ndef post(host, path, body):\n    connection = http.client.HTTPConnection(host)\n    connection.request(\"POST\", path, body)\n    return connection.getresponse()\n"
    );
    let broken = found(&client(&beside), &requirement);
    assert_eq!(broken.len(), 1);
    assert_eq!(
        broken[0].said(),
        format!(
            "one way to call out over HTTP: {place} is sealed, and is not as it was when an \
             owner sealed it: {SEAL_THE_WAY}"
        )
    );
    // Rebinding the name at the top of the file is a change to it too.
    let rebound = format!("{CLIENT}\n\nrequest = print\n");
    assert_eq!(found(&client(&rebound), &requirement).len(), 1);
}

#[test]
fn a_break_of_a_sealed_way_is_known_by_what_is_there_now() {
    let requirement = sealed_as_in(&client(CLIENT), PLACE);
    let second = format!("{CLIENT}{SECOND}");
    let one = found(&client(&second), &requirement);
    // The same change, with lines above it: the same break.
    let moved = found(&client(&format!("\n\n{second}")), &requirement);
    assert_eq!(one[0].fingerprint, moved[0].fingerprint);
    assert_eq!(one[0].fingerprint.len(), 16);
    // Another change is another break: accepting one accepts no other.
    let other = found(
        &client(&CLIENT.replace("HTTPSConnection", "HTTPConnection")),
        &requirement,
    );
    assert_ne!(one[0].fingerprint, other[0].fingerprint);
}

#[test]
fn a_fingerprint_says_its_recipe_and_how_many_it_is_of() {
    let (print, definitions) = way_fingerprint(&client(CLIENT), PLACE);
    assert!(print.starts_with("w1-1-"), "{print}");
    assert_eq!(print.len(), "w1-1-".len() + 32);
    assert_eq!(definitions.len(), 1);
    let (two, _) = way_fingerprint(&client(&format!("{CLIENT}{SECOND}")), PLACE);
    assert!(two.starts_with("w1-2-"), "{two}");
    let (none, _) = way_fingerprint(&client(""), PLACE);
    assert!(none.starts_with("w1-0-"), "{none}");
    // An entry is a place, and its fingerprint once one is taken.
    assert_eq!(sealed_entry(PLACE), (PLACE, None));
    let entry = format!("{PLACE} {print}");
    assert_eq!(sealed_entry(&entry), (PLACE, Some(print.as_str())));
    assert_eq!(
        sealed_entry("app/my file.py::f"),
        ("app/my file.py::f", None)
    );
}

#[test]
fn a_method_is_sealed_by_what_it_is_written_in() {
    let text = "\
class Client:
    def get(self, url):
        return self.send(\"GET\", url)


class Other:
    def get(self, url):
        return None
";
    let place = "app/net/client.py::Client.get";
    let requirement = Requirement {
        only_in: vec![place.to_string()],
        ..sealed_as_in(&client(text), place)
    };
    // The other class's method of the same name is not it.
    let other = text.replace("return None", "return 1");
    assert_eq!(found(&client(&other), &requirement), Vec::new());
    let changed = text.replace("\"GET\"", "\"HEAD\"");
    assert_eq!(found(&client(&changed), &requirement).len(), 1);
}

#[test]
fn the_folders_file_says_what_is_sealed() {
    let print = way_fingerprint(&client(CLIENT), PLACE).0;
    let text = format!(
        "[[require]]\nname = \"http\"\ncapability = \"http\"\nonly_in = [\"{PLACE}\"]\nsealed = [\"{PLACE} {print}\"]\n"
    );
    let project = Project::parse(&text).expect("it is read");
    assert_eq!(
        project.requirements()[0].sealed,
        [format!("{PLACE} {print}")]
    );
    // Without it, as before.
    let plain = "[[require]]\nname = \"http\"\ncapability = \"http\"\nonly_in = [\"a.py\"]\n";
    assert!(
        Project::parse(plain).expect("it is read").requirements()[0]
            .sealed
            .is_empty()
    );
    // It is about what a capability's requirement holds, and names
    // places.
    let wrong = "[[require]]\nname = \"c\"\ncalls = \"cipher\"\nonly_in = [\"a.py\"]\nsealed = [\"a.py\"]\n";
    let why = Project::parse(wrong).expect_err("refused");
    assert!(why.contains("says sealed and no capability"), "{why}");
    let wrong = "[[require]]\nname = \"http\"\ncapability = \"http\"\nonly_in = [\"a.py\"]\nsealed = [\"a.py::\"]\n";
    let why = Project::parse(wrong).expect_err("refused");
    assert!(why.contains("in sealed, which names no place"), "{why}");
    let wrong = "[[require]]\nname = \"http\"\ncapability = \"http\"\nonly_in = [\"a.py\"]\nsealed = [\"a.py\", \"a.py w1-1-00000000000000000000000000000000\"]\n";
    let why = Project::parse(wrong).expect_err("refused");
    assert!(why.contains("seals \"a.py\" twice"), "{why}");
}

#[test]
fn an_edit_writes_a_fingerprint_where_its_place_is_and_leaves_the_rest() {
    use drift_flow::{Edit, RequirementEntry, edit};
    let a = "w1-1-000000000000000000000000000000aa";
    let b = "w1-2-000000000000000000000000000000bb";
    let before = format!(
        "# ours\n[[require]]\nname = \"http\"\ncapability = \"http\"\nonly_in = [\"{PLACE}\"]\nsealed = [\"{PLACE}\", \"web/net.js::request {a}\"]  # held\n"
    );
    let seal = |place: &str, print: &str| Edit::SealWay {
        requirement: "http".to_string(),
        place: place.to_string(),
        fingerprint: print.to_string(),
    };
    let after = edit(&before, &[seal(PLACE, a), seal("web/net.js::request", b)]).expect("written");
    assert_eq!(
        after,
        before
            .replace(&format!("\"{PLACE}\","), &format!("\"{PLACE} {a}\","))
            .replace(&format!("request {a}\"]"), &format!("request {b}\"]"))
    );
    // Written already: nothing changes. A place not sealed yet is added.
    assert_eq!(edit(&after, &[seal(PLACE, a)]).expect("written"), after);
    let more = edit(&after, &[seal("app/other.py", a)]).expect("written");
    assert!(more.contains(&format!("\"app/other.py {a}\"")), "{more}");
    // What is no fingerprint, and a requirement that is not there, are
    // refused, and nothing is written.
    assert!(edit(&before, &[seal(PLACE, "f1-0123456789ab")]).is_err());
    let nowhere = Edit::SealWay {
        requirement: "other".to_string(),
        place: PLACE.to_string(),
        fingerprint: a.to_string(),
    };
    assert!(edit(&before, &[nowhere]).is_err());
    // A requirement put by a window that does not know of `sealed`
    // keeps it; one that says it, sets it; empty takes it out.
    let entry = |sealed: Option<Vec<String>>| Edit::Require {
        requirement: RequirementEntry {
            name: "http".to_string(),
            capability: Some("http".to_string()),
            only_in: vec![PLACE.to_string()],
            sealed,
            ..RequirementEntry::default()
        },
        was: None,
    };
    assert_eq!(edit(&after, &[entry(None)]).expect("written"), after);
    let set = edit(&after, &[entry(Some(vec![PLACE.to_string()]))]).expect("written");
    assert!(set.contains(&format!("sealed = [\"{PLACE}\"]")), "{set}");
    let out = edit(&after, &[entry(Some(Vec::new()))]).expect("written");
    assert!(!out.contains("sealed"), "{out}");
}
