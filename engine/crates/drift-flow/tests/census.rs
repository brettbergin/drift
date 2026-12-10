//! The census: for each family (the marks of one kind), every place a
//! folder calls it, grouped by the function that does, with how many
//! calls there are of each such function; and what choosing one of
//! them as the sanctioned way would write and would break. The apps
//! are in `tests/apps/census`, read by the catalogs the packs really
//! have.

mod common;

use common::{installed, real, root, under};
use drift_flow::{Bounds, Census, Edit, Family, File, Project, Way, census, edit, propose};

/// The files of the fixture app `name` that are code.
fn app(name: &str) -> Vec<File> {
    let folder = root()
        .join("engine/crates/drift-flow/tests/apps/census")
        .join(name);
    let files = under(&folder);
    let sources: Vec<(&str, &str)> = files
        .iter()
        .filter(|(path, _)| path.ends_with(".py") || path.ends_with(".js"))
        .map(|(path, text)| (path.as_str(), text.as_str()))
        .collect();
    real(&sources)
}

fn taken(files: &[File]) -> Census {
    census(files, &Bounds::default(), &[], None)
}

fn family<'a>(census: &'a Census, kind: &str) -> &'a Family {
    census
        .families
        .iter()
        .find(|family| family.kind == kind)
        .unwrap_or_else(|| panic!("no family {kind}: {census:#?}"))
}

/// A way on a line: where, how many call it (and how many of those
/// drift is not sure of), and what it calls itself.
fn line(way: &Way) -> String {
    let callees: Vec<String> = way
        .direct
        .iter()
        .map(|direct| format!("{}@{}", direct.callee, direct.at.line + 1))
        .collect();
    format!(
        "{} {} callers={} unsure={} {}",
        way.kind.word(),
        way.place,
        way.callers,
        way.unsure,
        callees.join(",")
    )
}

fn lines(family: &Family) -> Vec<String> {
    family.ways.iter().map(line).collect()
}

#[test]
fn encryption_done_four_ways_is_four_ways_the_most_called_first() {
    let files = app("python");
    let census = taken(&files);
    let cipher = family(&census, "cipher");
    assert_eq!(
        lines(cipher),
        [
            "wrapper app/security/crypto.py::seal callers=6 unsure=1 Fernet@10",
            "wrapper utils/fields.py::encrypt_field callers=2 unsure=0 AES.new@6",
            "direct billing/export.py::export_rows callers=0 unsure=0 Fernet@6",
            "direct legacy/sync.py callers=0 unsure=0 AES.new@6",
        ]
    );
    assert_eq!(cipher.title, "Encryption");
    // Four calls of a library; ten places the app encrypts.
    assert_eq!(cipher.calls, 4);
    assert_eq!(cipher.uses, 10);
    assert_eq!(
        cipher.libraries,
        ["Python cipher (cryptography, PyCryptodome, PyNaCl)"]
    );
    let callees: Vec<(&str, usize)> = cipher
        .callees
        .iter()
        .map(|callee| (callee.callee.as_str(), callee.calls))
        .collect();
    assert_eq!(callees, [("AES.new", 2), ("Fernet", 2)]);
}

#[test]
fn a_wrapper_says_where_it_is_and_who_calls_it() {
    let files = app("python");
    let census = taken(&files);
    let seal = &family(&census, "cipher").ways[0];
    assert_eq!(seal.function.as_deref(), Some("seal"));
    assert_eq!(seal.file, "app/security/crypto.py");
    assert_eq!(seal.at.map(|at| at.line), Some(8));
    let callers: Vec<String> = seal
        .caller_sites
        .iter()
        .map(|caller| {
            format!(
                "{}:{} {}{}",
                caller.file,
                caller.at.line + 1,
                caller.function.as_deref().unwrap_or("(top level)"),
                if caller.unsure { " ?" } else { "" }
            )
        })
        .collect();
    // The first few, in the order of the files.
    assert_eq!(
        callers,
        [
            "app/accounts.py:7 register",
            "app/accounts.py:15 store_note",
            "app/orders.py:5 place",
            "app/orders.py:9 refund",
            "app/profile.py:5 set_address",
        ]
    );
}

#[test]
fn a_function_of_the_same_name_that_another_file_imports_is_no_caller() {
    // tools/cli.py calls the `seal` it imports from tools/archive.py:
    // by the imports it is not the cipher's, and is not counted. What
    // app/reports.py calls could be either, and is counted as not sure.
    let files = app("python");
    let census = taken(&files);
    let cipher = family(&census, "cipher");
    assert!(
        cipher
            .ways
            .iter()
            .all(|way| way.file != "tools/archive.py" && way.file != "tools/cli.py"),
        "{cipher:#?}"
    );
    assert_eq!((cipher.ways[0].callers, cipher.ways[0].unsure), (6, 1));
}

#[test]
fn passwords_hashed_two_ways_are_two_ways() {
    let files = app("python");
    let census = taken(&files);
    assert_eq!(
        lines(family(&census, "password-hash")),
        [
            "wrapper app/security/passwords.py::hash_password callers=2 unsure=0 bcrypt.hashpw@6",
            "direct legacy/users.py::reset_password callers=0 unsure=0 hashlib.pbkdf2_hmac@6",
        ]
    );
    // The families a person knows come first, in one order.
    let kinds: Vec<&str> = census
        .families
        .iter()
        .map(|family| family.kind.as_str())
        .collect();
    assert_eq!(kinds, ["cipher", "password-hash"]);
}

#[test]
fn only_the_kinds_asked_for_are_counted() {
    let files = app("python");
    let only = ["password-hash".to_string()];
    let census = census(&files, &Bounds::default(), &[], Some(&only));
    assert_eq!(census.families.len(), 1);
    assert_eq!(census.families[0].kind, "password-hash");
}

#[test]
fn a_small_javascript_app() {
    let files = app("node");
    let census = taken(&files);
    assert_eq!(
        lines(family(&census, "cipher")),
        [
            "wrapper lib/crypto.js::seal callers=2 unsure=0 crypto.createCipheriv@7",
            "direct routes/export.js::exportAll callers=0 unsure=0 crypto.subtle.encrypt@4",
        ]
    );
}

#[test]
fn a_method_is_named_with_its_class_and_a_closure_is_its_function() {
    let files = real(&[
        (
            "vault.py",
            "from cryptography.fernet import Fernet\n\n\
             class Vault:\n    def seal(self, data):\n        def run():\n            \
             return Fernet(self.key).encrypt(data)\n        return run()\n\n    \
             def twice(self, data):\n        return self.seal(self.seal(data))\n",
        ),
        ("app.py", "def other():\n    pass\n"),
    ]);
    let census = taken(&files);
    assert_eq!(
        lines(family(&census, "cipher")),
        ["wrapper vault.py::Vault.seal callers=2 unsure=0 Fernet@6"]
    );
}

#[test]
fn choosing_a_way_proposes_the_assertion_and_what_breaks_it_today() {
    let files = app("python");
    let proposal = propose(
        &files,
        "cipher",
        &["app/security/crypto.py::seal".to_string()],
        &Project::default(),
    )
    .unwrap();
    let requirement = &proposal.requirement;
    assert_eq!(requirement.name, "One way to encrypt");
    assert_eq!(requirement.calls.as_deref(), Some("cipher"));
    assert_eq!(requirement.only_in, ["app/security/crypto.py::seal"]);
    assert_eq!(
        requirement.message.as_deref(),
        Some("use app.security.crypto.seal")
    );
    // The mark is tied to the one definition.
    let mark = proposal.mark.as_ref().expect("a mark");
    assert_eq!(mark.kind, "sanctioned");
    assert_eq!(mark.symbols, ["seal", "*.seal"]);
    let defined = mark.defined.as_ref().expect("tied to the definition");
    assert_eq!(
        (defined.file.as_str(), defined.line),
        ("app/security/crypto.py", 8)
    );
    assert_eq!(proposal.allowed, 1);
    // Today's breaks: the three other ways, each known by a
    // fingerprint a check would give it.
    let breaks: Vec<String> = proposal
        .breaks
        .iter()
        .map(|broken| {
            let (file, at) = broken.at();
            format!("{file}:{}", at.line + 1)
        })
        .collect();
    assert_eq!(
        breaks,
        [
            "billing/export.py:6",
            "legacy/sync.py:6",
            "utils/fields.py:6"
        ]
    );
    assert!(
        proposal
            .breaks
            .iter()
            .all(|broken| broken.said() == "One way to encrypt: use app.security.crypto.seal")
    );

    // The edits are what `flow.config_edit` takes, and what they write
    // is checked to break the same, by the same fingerprints.
    assert!(matches!(proposal.edits[0], Edit::Put { .. }));
    assert!(matches!(proposal.edits[1], Edit::Require { .. }));
    let written = edit("# ours\ntests = false\n", &proposal.edits).unwrap();
    assert!(written.starts_with("# ours\n"), "{written}");
    let project = Project::parse(&written).unwrap();
    let checked = drift_flow::check(&files, project.requirements(), &Bounds::default(), &[]);
    let found: Vec<&str> = checked
        .broken
        .iter()
        .map(|broken| broken.fingerprint.as_str())
        .collect();
    let proposed: Vec<&str> = proposal
        .breaks
        .iter()
        .map(|broken| broken.fingerprint.as_str())
        .collect();
    assert_eq!(found, proposed);
}

#[test]
fn a_file_can_be_the_place_and_then_no_mark_is_made() {
    let files = app("python");
    let proposal = propose(
        &files,
        "password-hash",
        &["app/security/passwords.py".to_string()],
        &Project::default(),
    )
    .unwrap();
    assert_eq!(proposal.requirement.name, "One way to hash a password");
    assert_eq!(proposal.requirement.only_in, ["app/security/passwords.py"]);
    assert_eq!(
        proposal.requirement.message.as_deref(),
        Some("this is done only in app/security/passwords.py")
    );
    assert!(proposal.mark.is_none());
    assert_eq!(proposal.edits.len(), 1);
    assert_eq!(proposal.breaks.len(), 1);
}

#[test]
fn a_place_that_makes_no_such_call_is_refused() {
    let files = app("python");
    let none = Project::default();
    let refused =
        |kind: &str, place: &str| propose(&files, kind, &[place.to_string()], &none).unwrap_err();
    assert!(refused("cipher", "tools/archive.py::seal").contains("no call of cipher"));
    assert!(refused("cipher", "app/nowhere.py").contains("no call of cipher"));
    assert!(refused("no-such", "app/security/crypto.py").contains("no-such"));
    assert!(propose(&files, "cipher", &[], &none).is_err());
}

#[test]
fn a_requirement_already_about_the_family_is_said() {
    let files = app("python");
    let project = Project::parse(
        "[[require]]\nname = \"Ciphers stay put\"\ncalls = \"cipher\"\nonly_in = [\"app/security\"]\n",
    )
    .unwrap();
    let proposal = propose(
        &files,
        "cipher",
        &["app/security/crypto.py::seal".to_string()],
        &project,
    )
    .unwrap();
    assert_eq!(proposal.already, ["Ciphers stay put"]);
}

#[test]
fn the_sanctioned_way_itself_is_not_a_family() {
    // The mark choosing writes is the answer, not something to count.
    let mut languages = common::languages();
    let (catalogs, _) = drift_flow::Catalogs::load(languages.packs());
    let project = Project::parse(
        "[[mark]]\nname = \"seal (the one way to encrypt)\"\nkind = \"sanctioned\"\n\
         symbols = [\"seal\", \"*.seal\"]\n",
    )
    .unwrap();
    let mut readers = drift_flow::Readers::new(catalogs.over(&project));
    let mut files: Vec<File> = [
        ("crypto.py", "from cryptography.fernet import Fernet\n\ndef seal(d):\n    return Fernet(K).encrypt(d)\n"),
        ("app.py", "from crypto import seal\n\ndef save(d):\n    return seal(d)\n"),
    ]
    .iter()
    .map(|(path, text)| readers.read(&mut languages, path, text).unwrap())
    .collect();
    // The families, made of the calls that carry their capabilities, as
    // the engine makes them before it takes a census.
    let (capabilities, problems) = drift_flow::Capabilities::load(languages.packs());
    assert!(problems.is_empty(), "{problems:?}");
    drift_flow::families::apply(&mut files, &capabilities);
    let census = taken(&files);
    let kinds: Vec<&str> = census
        .families
        .iter()
        .map(|family| family.kind.as_str())
        .collect();
    assert_eq!(kinds, ["cipher"]);
}

// What real code showed (docs/assertions-proof.md): calls counted as
// callers that are written as calls of something else.

#[test]
fn a_call_of_a_module_the_file_imports_is_not_a_call_of_another_files_function() {
    // itsdangerous, installed, signs with `hmac`.
    let files = installed(
        "census-signing",
        &[
            (
                "app/core/signing.py",
                "from itsdangerous import TimestampSigner\n\ndef loads(text, key):\n    return TimestampSigner(key).unsign(text)\n",
            ),
            (
                "app/admin/models.py",
                "import json\n\ndef message(raw):\n    return json.loads(raw)\n",
            ),
            (
                "app/sessions/base.py",
                "from core import signing\n\ndef decode(text, key):\n    return signing.loads(text, key)\n",
            ),
            (
                "app/.drift/flow.toml",
                "[dependencies]\npython = [\"../site-packages\"]\n",
            ),
            (
                "site-packages/itsdangerous-2.1.0.dist-info/METADATA",
                "Metadata-Version: 2.1\nName: itsdangerous\nVersion: 2.1.0\n",
            ),
            (
                "site-packages/itsdangerous/__init__.py",
                "import hmac\n\n\ndef TimestampSigner(key):\n    return hmac.new(key, b'', 'sha1')\n",
            ),
        ],
    );
    let census = taken(&files);
    let way = &family(&census, "token").ways[0];
    assert_eq!(way.place, "core/signing.py::loads");
    let callers: Vec<&str> = way
        .caller_sites
        .iter()
        .map(|caller| caller.file.as_str())
        .collect();
    assert_eq!(callers, ["sessions/base.py"], "{way:#?}");
    assert_eq!(way.callers, 1);
}

#[test]
fn a_way_drift_is_sure_is_called_comes_before_one_matched_by_a_common_name() {
    let files = real(&[
        (
            "core/update.py",
            "import subprocess\n\ndef update():\n    subprocess.Popen('git pull', shell=True)\n",
        ),
        (
            "core/shell.py",
            "import subprocess\n\ndef run_tool(argv):\n    return subprocess.run(argv)\n\ndef a():\n    run_tool(['ls'])\n\ndef b():\n    run_tool(['id'])\n",
        ),
        (
            "wire/digest.py",
            "def digest(h, parts):\n    h.update(parts[0])\n    h.update(parts[1])\n    h.update(parts[2])\n",
        ),
    ]);
    let census = taken(&files);
    let ways = &family(&census, "subprocess").ways;
    assert_eq!(
        lines(family(&census, "subprocess")),
        [
            "wrapper core/shell.py::run_tool callers=2 unsure=0 subprocess.run@4",
            "wrapper core/update.py::update callers=3 unsure=3 subprocess.Popen@4",
        ],
        "{ways:#?}"
    );
}

#[test]
fn a_call_of_another_types_function_of_the_same_name_is_not_a_caller() {
    // A Rust program's HTTP is a crate that reaches a socket, which is
    // other network, so the type's `new` opens a database here (the
    // compiled rusqlite is the door) where it made an HTTP client.
    let files = real(&[(
        "src/api.rs",
        "pub struct Store;\n\nimpl Store {\n    pub fn new() -> Self {\n        let _db = rusqlite::Connection::open_in_memory();\n        Store\n    }\n}\n\nfn headers() {\n    let _map = HeaderMap::new();\n    let _zero = Zeroizing::new(1);\n}\n\nfn start() {\n    let _store = Store::new();\n}\n",
    )]);
    let census = taken(&files);
    assert_eq!(
        lines(family(&census, "sql-connect")),
        ["wrapper src/api.rs::Store.new callers=1 unsure=0 rusqlite::Connection::open_in_memory@5"]
    );
}
