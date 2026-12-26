//! `drift gate init`: the census of how a folder does each thing
//! today, and what choosing a sanctioned way writes: the assertion,
//! and each call that breaks it today accepted, so that the gate
//! blocks only what is new. The app is drift-flow's fixture
//! (`drift-flow/tests/apps/census/python`), copied into a repository
//! made for the test: read, never run.
//!
//! These need the packs' grammars built: `make grammars`.

mod common;

use std::fs;
use std::path::Path;

use common::{Repo, checkout};
use serde_json::{Value, json};

fn copy(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap().flatten() {
        let (path, target) = (entry.path(), to.join(entry.file_name()));
        if path.is_dir() {
            copy(&path, &target);
        } else {
            fs::copy(&path, &target).unwrap();
        }
    }
}

/// A repository holding the app that encrypts four ways, committed.
fn app() -> Repo {
    let repo = Repo::new();
    copy(
        &checkout().join("engine/crates/drift-flow/tests/apps/census/python"),
        &repo.root(),
    );
    repo.git(&["config", "user.name", "Ada Lovelace"]);
    repo.commit("first");
    repo
}

const SEAL: &str = "cipher=app/security/crypto.py::seal";

/// The switches are all that is written without a choice (the owner's
/// defaults): new packages block (`[packages] unrecorded = "block"`),
/// packages are held to where they are imported (`imports =
/// "recorded"`), and what drift cannot read blocks (`[check] unread =
/// "block"`).
const SWITCH: &str =
    "[packages]\nunrecorded = \"block\"\nimports = \"recorded\"\n\n[check]\nunread = \"block\"\n";

#[test]
fn a_folder_two_deep_leaves_out_what_it_keeps_for_others() {
    let repo = Repo::new();
    repo.write("services/web/app.py", "print('hello')\n");
    repo.write("services/web/vendor/kept.py", "print('theirs')\n");
    repo.commit("first");
    let ran = repo.check(&["gate", "init", "services/web"]);
    assert_eq!(ran.code, 0, "{ran:?}");
    let rules = repo.read("services/web/.drift/flow.toml");
    assert!(rules.contains("\"vendor/**\""), "{rules}");
}

#[test]
fn the_census_is_printed_and_only_new_packages_are_held_without_a_choice() {
    let repo = app();
    let ran = repo.check(&["gate", "init"]);
    assert_eq!(ran.code, 0, "{ran:?}");
    let expected = "\
Encryption (cipher): 4 ways, 10 uses
   1. app/security/crypto.py::seal     6 callers (1 not sure)   Fernet
   2. utils/fields.py::encrypt_field   2 callers                AES.new
   3. billing/export.py::export_rows   direct                   Fernet (line 6)
   4. legacy/sync.py (top level)       direct                   AES.new (line 6)

Password hashing (password-hash): 2 ways, 3 uses
   1. app/security/passwords.py::hash_password   2 callers   bcrypt.hashpw
   2. legacy/users.py::reset_password            direct      hashlib.pbkdf2_hmac (line 6)
";
    assert!(ran.out.contains(expected), "{}", ran.out);
    assert!(ran.out.contains("13 files read"), "{}", ran.out);
    assert!(
        ran.out.contains("No sanctioned way was chosen."),
        "{}",
        ran.out
    );
    assert!(
        ran.out
            .contains("wrote [packages] unrecorded = \"block\" to .drift/flow.toml"),
        "{}",
        ran.out
    );
    assert!(
        ran.out
            .contains("drift gate init --choose cipher=app/security/crypto.py::seal"),
        "{}",
        ran.out
    );
    // A person types `drift`: what is printed names no other program.
    assert!(!ran.out.contains("drift-check"), "{}", ran.out);
    assert_eq!(repo.read(".drift/flow.toml"), SWITCH);
    assert_eq!(repo.git(&["status", "--porcelain"]), "?? .drift/\n");
}

#[test]
fn json_gives_the_same() {
    let repo = app();
    let report = repo.check(&["gate", "init", "--json"]).json();
    assert_eq!(report["schema"], json!(1));
    assert_eq!(report["written"], json!(false));
    assert_eq!(report["proposals"], json!([]));
    let cipher = &report["families"][0];
    assert_eq!(cipher["kind"], json!("cipher"));
    let ways: Vec<(&str, u64)> = cipher["ways"]
        .as_array()
        .unwrap()
        .iter()
        .map(|way| {
            (
                way["place"].as_str().unwrap(),
                way["callers"].as_u64().unwrap(),
            )
        })
        .collect();
    assert_eq!(
        ways,
        [
            ("app/security/crypto.py::seal", 6),
            ("utils/fields.py::encrypt_field", 2),
            ("billing/export.py::export_rows", 0),
            ("legacy/sync.py", 0),
        ]
    );
    assert_eq!(report["new_packages"], json!("block"));
    assert_eq!(report["new_packages_written"], json!(true));
    assert_eq!(repo.read(".drift/flow.toml"), SWITCH);
}

#[test]
fn a_dry_run_shows_what_would_be_written_and_writes_nothing() {
    let repo = app();
    let ran = repo.check(&["gate", "init", "--choose", SEAL, "--dry-run"]);
    assert_eq!(ran.code, 0, "{ran:?}");
    assert!(
        ran.out.contains("Would be written to .drift/flow.toml:"),
        "{}",
        ran.out
    );
    assert!(ran.out.contains("calls = \"cipher\""), "{}", ran.out);
    assert!(
        ran.out.contains("3 calls break it today, to be accepted"),
        "{}",
        ran.out
    );
    assert!(
        ran.out
            .contains("billing/export.py:6  Fernet in export_rows"),
        "{}",
        ran.out
    );
    assert!(
        ran.out.contains("Nothing was written (--dry-run)."),
        "{}",
        ran.out
    );
    assert!(!repo.root().join(".drift").exists());
    assert_eq!(repo.git(&["status", "--porcelain"]), "");
    let report = repo
        .check(&["gate", "init", "--choose", SEAL, "--dry-run", "--json"])
        .json();
    assert_eq!(report["written"], json!(false));
    assert_eq!(report["dry_run"], json!(true));
    assert_eq!(report["accepted"].as_array().unwrap().len(), 3);
    assert!(!repo.root().join(".drift").exists());
}

#[test]
fn choosing_writes_the_assertion_and_accepts_what_breaks_it_so_only_what_is_new_blocks() {
    let repo = app();
    // Rules and debt a person already keeps stay as they are written.
    repo.write(".drift/flow.toml", "# Ours, kept by hand.\ntests = false\n");
    repo.write(
        ".drift/accepted.toml",
        "# Debt, oldest first.\n[[accepted]]\nfingerprint = \"0000000000000000\" # long gone\n",
    );
    repo.commit("rules");
    let ran = repo.check(&["gate", "init", "--choose", SEAL]);
    assert_eq!(ran.code, 0, "{ran:?}");
    assert!(
        ran.out.contains("Written to .drift/flow.toml:"),
        "{}",
        ran.out
    );
    assert!(
        ran.out.contains(
            "wrote 1 assertion to .drift/flow.toml and accepted 3 breaks in .drift/accepted.toml"
        ),
        "{}",
        ran.out
    );

    let rules = repo.read(".drift/flow.toml");
    assert!(
        rules.starts_with("# Ours, kept by hand.\ntests = false\n"),
        "{rules}"
    );
    assert!(
        rules.contains("[[require]]\nname = \"One way to encrypt\""),
        "{rules}"
    );
    assert!(rules.contains("calls = \"cipher\""), "{rules}");
    assert!(
        rules.contains("only_in = [\"app/security/crypto.py::seal\"]"),
        "{rules}"
    );
    assert!(
        rules.contains("message = \"use app.security.crypto.seal\""),
        "{rules}"
    );
    assert!(rules.contains("kind = \"sanctioned\""), "{rules}");

    let accepted = repo.read(".drift/accepted.toml");
    assert!(
        accepted.starts_with(
            "# Debt, oldest first.\n[[accepted]]\nfingerprint = \"0000000000000000\" # long gone\n"
        ),
        "{accepted}"
    );
    let table: toml::Table = accepted.parse().unwrap();
    let entries = table["accepted"].as_array().unwrap();
    assert_eq!(entries.len(), 4);
    let places: Vec<&str> = entries[1..]
        .iter()
        .map(|entry| entry["where"].as_str().unwrap())
        .collect();
    assert_eq!(
        places,
        [
            "billing/export.py:6",
            "legacy/sync.py:6",
            "utils/fields.py:6"
        ]
    );
    for entry in &entries[1..] {
        assert_eq!(
            entry["why"].as_str(),
            Some("there before the assertion (gate init)")
        );
        assert_eq!(entry["by"].as_str(), Some("Ada Lovelace"));
        assert_eq!(entry["requirement"].as_str(), Some("One way to encrypt"));
        assert!(entry["at"].is_datetime(), "{entry}");
    }

    // Everything that breaks it today is accepted: the gate lets it by.
    let ran = repo.check(&["--format", "json"]);
    assert_eq!(ran.code, 0, "{ran:?}");
    let report = ran.json();
    assert_eq!(
        report["counts"],
        json!({"broken": 3, "reported": 3, "blocking": 0, "existing": 0, "accepted": 3,
               "not_sure": 0, "not_confirmed": 0})
    );
    assert_eq!(report["problems"], json!([]));
    repo.commit("the gate");

    // A fifth way: a new call of a cipher, somewhere else.
    repo.write(
        "app/invoices.py",
        "from cryptography.fernet import Fernet\n\n\n\
         def seal_invoice(key, invoice):\n    return Fernet(key).encrypt(invoice)\n",
    );
    let ran = repo.check(&[]);
    assert_eq!(ran.code, 1, "{ran:?}");
    assert!(ran.out.contains("app/invoices.py:5"), "{}", ran.out);
    assert!(
        ran.out.contains("use app.security.crypto.seal"),
        "{}",
        ran.out
    );
    let report = repo.check(&["--format", "json"]).json();
    let blocking: Vec<&Value> = report["breaks"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|broken| broken["status"] == "blocking")
        .collect();
    assert_eq!(blocking.len(), 1);
    assert_eq!(blocking[0]["file"], json!("app/invoices.py"));
    assert_eq!(
        blocking[0]["said"],
        json!("One way to encrypt: use app.security.crypto.seal")
    );
    // Calling the sanctioned way instead is let by.
    repo.write(
        "app/invoices.py",
        "from app.security.crypto import seal\n\n\n\
         def seal_invoice(invoice):\n    return seal(invoice)\n",
    );
    assert_eq!(repo.check(&[]).code, 0);

    // Choosing again writes nothing twice.
    let ran = repo.check(&["gate", "init", "--choose", SEAL]);
    assert_eq!(ran.code, 0, "{ran:?}");
    assert_eq!(repo.read(".drift/flow.toml"), rules);
    assert_eq!(repo.read(".drift/accepted.toml"), accepted);
}

#[test]
fn several_families_can_be_chosen_at_once_and_a_file_can_be_the_place() {
    let repo = app();
    let ran = repo.check(&[
        "gate",
        "init",
        "--choose",
        SEAL,
        "--choose",
        "password-hash=app/security/passwords.py",
    ]);
    assert_eq!(ran.code, 0, "{ran:?}");
    assert!(ran.out.contains("wrote 2 assertions"), "{}", ran.out);
    assert!(ran.out.contains("accepted 4 breaks"), "{}", ran.out);
    let rules = repo.read(".drift/flow.toml");
    assert!(
        rules.contains("name = \"One way to hash a password\""),
        "{rules}"
    );
    assert!(
        rules.contains("only_in = [\"app/security/passwords.py\"]"),
        "{rules}"
    );
    assert_eq!(repo.check(&[]).code, 0);
}

#[test]
fn a_choice_that_cannot_be_is_refused_and_writes_nothing() {
    let repo = app();
    let ran = repo.check(&["gate", "init", "--choose", "cipher=tools/archive.py::seal"]);
    assert_eq!(ran.code, 2, "{ran:?}");
    assert!(ran.err.contains("no call of cipher"), "{ran:?}");
    // One bad choice among good ones writes none of them.
    let ran = repo.check(&["gate", "init", "--choose", SEAL, "--choose", "token=app"]);
    assert_eq!(ran.code, 2, "{ran:?}");
    assert!(!repo.root().join(".drift").exists());
    let ran = repo.check(&["gate", "init", "--choose", "cipher"]);
    assert_eq!(ran.code, 2, "{ran:?}");
    // An accepted file that cannot be read is not written beside.
    repo.write(".drift/accepted.toml", "[[accepted]\n");
    let ran = repo.check(&["gate", "init", "--choose", SEAL]);
    assert_eq!(ran.code, 2, "{ran:?}");
    assert!(ran.err.contains(".drift/accepted.toml"), "{ran:?}");
    assert!(!repo.root().join(".drift/flow.toml").exists());
    let help = repo.check(&["gate", "init", "--help"]);
    assert_eq!(help.code, 0);
    assert!(help.out.contains("--choose KIND=PLACE"), "{help:?}");
}

#[test]
fn after_writing_it_says_what_is_next_to_seal_and_to_install() {
    // A folder that seals nothing is offered a start.
    let repo = app();
    let ran = repo.check(&["gate", "init", "--choose", SEAL]);
    assert_eq!(ran.code, 0, "{ran:?}");
    assert!(
        ran.out.contains("To start: drift gate seal --init"),
        "{}",
        ran.out
    );
    assert!(
        ran.out
            .contains("To hold every commit to them: drift gate install"),
        "{}",
        ran.out
    );
    assert!(!ran.out.contains("waits for a seal"), "{}", ran.out);
    // Nothing written, nothing next.
    let again = repo.check(&["gate", "init", "--dry-run", "--choose", SEAL]);
    assert!(!again.out.contains("gate install"), "{}", again.out);
}

#[test]
fn where_the_assertions_are_sealed_what_init_writes_waits_for_a_seal_and_the_hooks_hold_it() {
    let repo = app();
    // An owner's key, beside the repository, and the first seal.
    let key = repo.beside("keys").join("ada");
    let made = std::process::Command::new("ssh-keygen")
        .args(["-q", "-t", "ed25519", "-N", "", "-C", "ada", "-f"])
        .arg(&key)
        .output()
        .expect("ssh-keygen is needed to test the seal");
    assert!(made.status.success(), "{made:?}");
    let key = key.to_string_lossy().into_owned();
    let seal = |args: &[&str]| {
        let mut all = vec!["gate", "seal", "--key", &key, "--yes"];
        all.extend(args);
        repo.check(&all)
    };
    let ran = seal(&["--init", "--identity", "ada@example.com"]);
    assert_eq!(ran.code, 0, "{ran:?}");
    repo.commit("sealed");
    assert_eq!(repo.check(&["gate", "install"]).code, 0);
    let before = repo.git(&["rev-parse", "HEAD"]);

    let ran = repo.check(&["gate", "init", "--choose", SEAL]);
    assert_eq!(ran.code, 0, "{ran:?}");
    assert!(
        ran.out.contains(
            "This waits for a seal: it counts once an owner has read it and run: drift gate seal"
        ),
        "{}",
        ran.out
    );
    assert!(!ran.out.contains("seal --init"), "{}", ran.out);
    assert!(ran.out.contains("drift gate install"), "{}", ran.out);
    assert!(!ran.out.contains("drift-check"), "{}", ran.out);

    // The hooks hold what it wrote until an owner seals it, and the
    // seal's report says what init accepted, entry by entry.
    repo.git(&["add", "-A"]);
    for args in [
        &["commit", "-q", "-m", "one way"][..],
        &["commit", "-q", "--no-verify", "-m", "one way"][..],
    ] {
        let ran = repo.try_git(args);
        assert_ne!(ran.code, 0, "{ran:?}");
        assert!(
            ran.err
                .contains("the assertions are not sealed by an owner"),
            "{ran:?}"
        );
        assert!(
            ran.err.contains("requirement \"One way to encrypt\""),
            "{ran:?}"
        );
        assert!(
            ran.err.contains("there before the assertion (gate init)"),
            "{ran:?}"
        );
        assert_eq!(repo.git(&["rev-parse", "HEAD"]), before);
    }
    let ran = seal(&[]);
    assert_eq!(ran.code, 0, "{ran:?}");
    repo.git(&["add", "-A"]);
    let ran = repo.try_git(&["commit", "-q", "-m", "one way, sealed"]);
    assert_eq!(ran.code, 0, "{ran:?}");
    assert_ne!(repo.git(&["rev-parse", "HEAD"]), before);

    // `gate accept` and `gate init` write the same entry: one of each
    // in one file reads the same but for who, when, and why.
    let json = repo.check(&["gate", "init", "--json", "--dry-run", "--choose", SEAL]);
    assert_eq!(json.json()["waits_for_seal"], json!(false), "a dry run");
    let accepted = repo.read(".drift/accepted.toml");
    let entry = accepted
        .split("[[accepted]]\n")
        .nth(1)
        .unwrap_or_else(|| panic!("{accepted}"));
    let keys: Vec<&str> = entry
        .lines()
        .filter_map(|line| line.split(" = ").next())
        .filter(|key| !key.is_empty())
        .collect();
    assert_eq!(
        keys,
        ["fingerprint", "requirement", "by", "at", "why", "where"]
    );
}

#[test]
fn the_capabilities_are_offered_beside_the_families_and_one_can_be_chosen() {
    let repo = app();
    let ran = repo.check(&["gate", "init"]);
    assert_eq!(ran.code, 0, "{ran:?}");
    assert!(
        ran.out
            .contains("\nCapabilities (drift capabilities lists their ways):\n"),
        "{}",
        ran.out
    );
    assert!(
        ran.out.contains("drift gate init --capability CAP=PLACE"),
        "{}",
        ran.out
    );
    let report: Value =
        serde_json::from_str(&repo.check(&["gate", "init", "--json"]).out).expect("JSON");
    let capabilities = report["capabilities"].as_array().expect("capabilities");
    assert!(!capabilities.is_empty(), "{report}");
    let first = capabilities
        .iter()
        .find(|one| one["quiet"] != json!(true))
        .expect("one that is not quiet");
    let name = first["name"].as_str().unwrap().to_string();
    // The census's first way of it, chosen.
    let listed = repo.check(&["capabilities", "--capability", &name, "--json"]);
    let listed: Value = serde_json::from_str(&listed.out).expect("JSON");
    let place = listed["capabilities"][0]["groups"][0]["ways"][0]["place"]
        .as_str()
        .expect("a way")
        .to_string();
    let ran = repo.check(&["gate", "init", "--capability", &format!("{name}={place}")]);
    assert_eq!(ran.code, 0, "{ran:?}");
    assert!(
        ran.out.contains("written, and accepted as debt"),
        "{}",
        ran.out
    );
    let rules = repo.read(".drift/flow.toml");
    assert!(
        rules.contains(&format!("capability = \"{name}\"")),
        "{rules}"
    );
    // What was there is accepted: the folder passes.
    assert_eq!(repo.check(&["check"]).code, 0);
}

#[test]
fn it_leads_with_capabilities_and_a_capabilitys_name_chosen_is_its_one_way() {
    let repo = app();
    let ran = repo.check(&["gate", "init"]);
    assert_eq!(ran.code, 0, "{ran:?}");
    let capabilities = ran.out.find("Capabilities (").expect("capabilities");
    let families = ran.out.find("Encryption (cipher)").expect("the family");
    assert!(capabilities < families, "{}", ran.out);
    assert!(
        ran.out.contains("cipher is encryption"),
        "the family is said as its capability: {}",
        ran.out
    );
    // The family as the census says it, with its capability.
    let report = repo.check(&["gate", "init", "--json"]).json();
    assert_eq!(report["families"][0]["capability"], json!("encryption"));
    // The old shape, and a capability's name in it.
    let report = repo
        .check(&[
            "gate",
            "init",
            "--choose",
            "encryption=app/security/crypto.py::seal",
            "--dry-run",
            "--json",
        ])
        .json();
    assert_eq!(report["proposals"], json!([]), "{report}");
    let chosen = report["capabilities_chosen"].as_array().expect("chosen");
    assert_eq!(chosen.len(), 1, "{report}");
    assert_eq!(chosen[0]["capability"], json!("encryption"));
    let report = repo
        .check(&["gate", "init", "--choose", SEAL, "--dry-run", "--json"])
        .json();
    assert_eq!(report["capabilities_chosen"], json!([]));
    assert_eq!(
        report["proposals"][0]["requirement"]["calls"],
        json!("cipher")
    );
    // The dry runs wrote nothing; the first init wrote the switch.
    assert_eq!(repo.read(".drift/flow.toml"), SWITCH);
}
