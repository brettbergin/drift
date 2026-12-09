//! What the corpora found (docs/assertions-proof.md): changes that
//! are not new breaks and must not block, and a commit to a large
//! repository checked by reading only the files that changed.

mod common;

use common::Repo;
use serde_json::{Value, json};

const RULES: &str = r#"
[[require]]
name = "One way to encrypt"
calls = "cipher"
only_in = ["app/security/crypto.py"]
message = "use app.security.crypto.seal"
"#;

const CRYPTO: &str = "\
from cryptography.fernet import Fernet

def seal(key, data):
    return Fernet(key).encrypt(data)
";

const LEGACY: &str = "\
from Crypto.Cipher import AES

def sync(key, rows):
    box = AES.new(key, AES.MODE_GCM)
    return box.encrypt(rows)
";

const EXPORT: &str = "\
from cryptography.fernet import Fernet

def export(key, rows):
    return Fernet(key).encrypt(rows)
";

/// A service with one sanctioned way to encrypt and one outlier from
/// before the assertion, accepted, all committed.
fn adopted() -> Repo {
    let repo = Repo::new();
    repo.write(".drift/flow.toml", RULES);
    repo.write("app/security/crypto.py", CRYPTO);
    repo.write("app/legacy.py", LEGACY);
    repo.write("app/views.py", "def index():\n    return 'hello'\n");
    let found = repo.check(&["--format", "json"]).json();
    let fingerprint = found["breaks"][0]["fingerprint"]
        .as_str()
        .unwrap()
        .to_string();
    repo.write(
        ".drift/accepted.toml",
        &format!("[[accepted]]\nfingerprint = \"{fingerprint}\"\nwhy = \"there before\"\n"),
    );
    repo.commit("adopt");
    repo
}

/// Each break as its file, line, and status.
fn breaks(report: &Value) -> Vec<String> {
    report["breaks"]
        .as_array()
        .unwrap()
        .iter()
        .map(|broken| {
            format!(
                "{}:{} {}",
                broken["file"].as_str().unwrap(),
                broken["line"],
                broken["status"].as_str().unwrap()
            )
        })
        .collect()
}

#[test]
fn renaming_the_function_around_a_call_that_was_there_is_not_a_new_break() {
    let repo = adopted();
    repo.write(
        "app/legacy.py",
        &LEGACY.replace("def sync", "def sync_rows"),
    );
    repo.git(&["add", "-A"]);
    let ran = repo.check(&["--staged", "--base", "HEAD", "--format", "json"]);
    assert_eq!(ran.code, 0, "{ran:?}");
    let report = ran.json();
    assert_eq!(breaks(&report), ["app/legacy.py:4 existing"]);
    assert!(
        report["notes"]
            .as_array()
            .unwrap()
            .iter()
            .any(|note| note.as_str().unwrap().contains("renamed")),
        "{report}"
    );
    // The working tree against the commit says the same.
    assert_eq!(repo.check(&["--base", "HEAD"]).code, 0);
}

#[test]
fn a_second_call_beside_one_that_was_there_is_still_new() {
    let repo = adopted();
    repo.write(
        "app/legacy.py",
        &format!(
            "{}\ndef again(key, rows):\n    return AES.new(key, AES.MODE_GCM).encrypt(rows)\n",
            LEGACY.replace("def sync", "def sync_rows")
        ),
    );
    repo.git(&["add", "-A"]);
    let ran = repo.check(&["--staged", "--base", "HEAD", "--format", "json"]);
    assert_eq!(ran.code, 1, "{ran:?}");
    let mut found = breaks(&ran.json());
    found.sort();
    assert_eq!(
        found,
        ["app/legacy.py:4 existing", "app/legacy.py:8 blocking"]
    );
}

#[test]
fn a_call_that_went_from_one_file_does_not_speak_for_one_in_another() {
    let repo = adopted();
    repo.git(&["rm", "-q", "app/legacy.py"]);
    repo.write("app/billing.py", LEGACY);
    repo.git(&["add", "-A"]);
    let ran = repo.check(&["--staged", "--base", "HEAD", "--format", "json"]);
    assert_eq!(ran.code, 1, "{ran:?}");
    assert_eq!(breaks(&ran.json()), ["app/billing.py:4 blocking"]);
}

/// The report without what differs from one run to the next.
fn same(mut report: Value) -> Value {
    report["base"]["kept"] = json!(null);
    report
}

#[test]
fn a_change_is_checked_by_reading_only_the_files_that_changed() {
    let repo = adopted();
    // The base's breaks are kept by the first check against it.
    repo.write("README", "notes\n");
    repo.git(&["add", "-A"]);
    let first = repo.check(&["--staged", "--base", "HEAD", "--verbose"]);
    assert_eq!(first.code, 0, "{first:?}");
    assert!(first.err.contains("base: checked"), "{first:?}");
    // From then on only what changed is read, and it says the same as
    // reading everything: the outlier accepted, the new one blocking.
    repo.write("app/billing/export.py", EXPORT);
    repo.git(&["add", "-A"]);
    let narrow = repo.check(&[
        "--staged",
        "--base",
        "HEAD",
        "--verbose",
        "--format",
        "json",
    ]);
    assert_eq!(narrow.code, 1, "{narrow:?}");
    assert!(
        narrow.err.contains("2 files that changed since the base"),
        "{narrow:?}"
    );
    let mut found = breaks(&narrow.json());
    found.sort();
    assert_eq!(
        found,
        [
            "app/billing/export.py:4 blocking",
            "app/legacy.py:4 accepted"
        ]
    );
    let whole = repo.check(&["--staged", "--base", "HEAD", "--whole", "--format", "json"]);
    assert_eq!(same(narrow.json()), same(whole.json()));
    // A file taken out, and one changed so that it no longer breaks.
    repo.git(&["rm", "-q", "-f", "app/billing/export.py"]);
    repo.write("app/legacy.py", "def sync(key, rows):\n    return rows\n");
    repo.git(&["add", "-A"]);
    let narrow = repo.check(&["--staged", "--base", "HEAD", "--format", "json"]);
    assert_eq!(narrow.code, 0, "{narrow:?}");
    assert!(breaks(&narrow.json()).is_empty(), "{narrow:?}");
    let whole = repo.check(&["--staged", "--base", "HEAD", "--whole", "--format", "json"]);
    assert_eq!(same(narrow.json()), same(whole.json()));
}

#[test]
fn what_was_staged_and_passed_is_the_next_commits_base_already() {
    let repo = adopted();
    repo.write("README", "notes\n");
    repo.git(&["add", "-A"]);
    assert_eq!(repo.check(&["--staged", "--base", "HEAD"]).code, 0);
    repo.git(&["commit", "-q", "-m", "notes"]);
    repo.write("README", "more notes\n");
    repo.git(&["add", "-A"]);
    let next = repo.check(&["--staged", "--base", "HEAD", "--verbose"]);
    assert_eq!(next.code, 0, "{next:?}");
    assert!(next.err.contains("base: kept"), "{next:?}");
    assert!(!next.err.contains("base: checked"), "{next:?}");
    // And the commit itself, as the hold checks it.
    repo.git(&["commit", "-q", "-m", "more"]);
    let held = repo.check(&["--commit", "HEAD", "--verbose"]);
    assert_eq!(held.code, 0, "{held:?}");
    assert!(
        held.err.contains("files that changed since the base"),
        "{held:?}"
    );
}

#[test]
fn a_requirement_about_paths_reads_every_file() {
    let repo = adopted();
    let rules = format!(
        "{RULES}\n[[mark]]\nname = \"Seal\"\nkind = \"encrypt\"\nsymbols = [\"seal\"]\n\n\
         [[sink]]\nname = \"Store\"\nkind = \"datastore\"\nsymbols = [\"*.save\"]\n\n\
         [[require]]\nname = \"Every write is sealed\"\nto = \"datastore\"\nthrough = \"encrypt\"\n"
    );
    repo.write(".drift/flow.toml", &rules);
    repo.commit("a path requirement");
    repo.write("README", "notes\n");
    repo.git(&["add", "-A"]);
    assert_eq!(repo.check(&["--staged", "--base", "HEAD"]).code, 0);
    repo.write("README", "more\n");
    repo.git(&["add", "-A"]);
    let ran = repo.check(&["--staged", "--base", "HEAD", "--verbose"]);
    assert_eq!(ran.code, 0, "{ran:?}");
    assert!(!ran.err.contains("files that changed since"), "{ran:?}");
}
