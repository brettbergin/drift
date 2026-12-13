//! Effects: a call, or a mention, that a file's imports say is of one
//! of the runtime's doors (a pack's `effects.toml`) is an effect site,
//! kept with the file's facts. The app is `tests/apps/effects`, read
//! by the table the Python pack really has.

mod common;

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use common::{languages, real, root, under};
use drift_flow::{
    Catalog, Catalogs, EFFECTS, EffectSite, Effects, Facts, File, Kept, Lasting, Reader, Readers,
    Scanned,
};
use drift_rope::Rope;
use drift_syntax::Syntax;

/// The fixture app's files, read by the packs' own catalogs.
fn app() -> Vec<File> {
    let folder = root().join("engine/crates/drift-flow/tests/apps/effects");
    let files = under(&folder);
    let sources: Vec<(&str, &str)> = files
        .iter()
        .filter(|(path, _)| path.ends_with(".py"))
        .map(|(path, text)| (path.as_str(), text.as_str()))
        .collect();
    real(&sources)
}

/// An effect site on a line: the line it is on (from 1), the effect,
/// the door, whether it is a call or a mention, and how it was worked
/// out.
fn line(site: &EffectSite) -> String {
    format!(
        "{} {} {}:{} {} {}{}",
        site.at.line + 1,
        site.effect,
        site.module,
        site.name,
        if site.call { "call" } else { "use" },
        site.how.word(),
        if site.sure { "" } else { " unsure" },
    )
}

fn lines(facts: &Facts) -> Vec<String> {
    facts.effects.iter().map(line).collect()
}

fn of<'a>(files: &'a [File], path: &str) -> &'a File {
    files
        .iter()
        .find(|file| file.path == path)
        .unwrap_or_else(|| panic!("{path} was not read"))
}

/// The Python pack's catalog, with `table` as its doors.
fn python_with(table: &str) -> (Reader, Vec<String>) {
    let mut languages = languages();
    let (catalogs, problems) = Catalogs::load(languages.packs());
    assert!(problems.is_empty(), "{problems:?}");
    let mut catalog: Catalog = catalogs.get("python").expect("python has one").clone();
    let (effects, mut problems) = Effects::parse(table);
    catalog.effects = effects.doors;
    let language = languages.get("python").expect("the pack loads");
    let (reader, wrong) = Reader::new(&language, &catalog);
    problems.extend(wrong);
    (reader, problems)
}

fn scan(reader: &Reader, source: &str) -> Scanned {
    let mut languages = languages();
    let language = languages.get("python").expect("the pack loads");
    let rope = Rope::from(source);
    let mut syntax = Syntax::new(language);
    assert!(syntax.parse(&rope));
    reader.scan(&syntax, &rope)
}

/// What `table` finds in `source`, which is Python.
fn found(table: &str, source: &str) -> Vec<String> {
    let (reader, problems) = python_with(table);
    assert!(problems.is_empty(), "{problems:?}");
    lines(&reader.judge(&scan(&reader, source), source))
}

#[test]
fn a_call_is_a_door_by_each_way_a_file_imports_it() {
    let files = app();
    assert_eq!(
        lines(&of(&files, "app/net.py").facts),
        [
            // import a.b
            "11 net.http http.client:HTTPSConnection call import",
            // import a.b as c
            "13 net.http urllib.request:urlopen call import",
            "14 net.http urllib.request:urlopen call import",
            // import a as c
            "19 net.raw socket:socket call import",
            "21 net.raw socket:create_connection call import",
            // from a import b
            "25 net.smtp smtplib:SMTP call import",
            // from a import b as c, and from a import b
            "30 proc subprocess:Popen call import",
            "31 proc subprocess:run call import",
        ]
    );
}

#[test]
fn a_method_of_a_value_is_no_door_and_the_call_that_made_it_is() {
    let files = app();
    let net = &of(&files, "app/net.py").facts;
    // conn.request, link.connect, server.sendmail: what they are
    // called on is a value, of a type nobody said.
    for line in [12, 20, 26] {
        assert!(
            net.effects.iter().all(|site| site.at.line + 1 != line),
            "{:#?}",
            net.effects
        );
    }
}

#[test]
fn a_library_that_is_no_door_has_no_effect_yet() {
    let files = app();
    let net = &of(&files, "app/net.py").facts;
    // requests.get reaches the network, and it is reading requests
    // that will say so: it is in no table.
    assert!(
        net.calls.iter().any(|call| call.callee == "requests.get"),
        "{:#?}",
        net.calls
    );
    assert!(
        net.effects.iter().all(|site| site.at.line + 1 != 35),
        "{:#?}",
        net.effects
    );
}

#[test]
fn the_environment_is_read_by_a_mention_and_the_languages_own_names_are_doors() {
    let files = app();
    assert_eq!(
        lines(&of(&files, "app/config.py").facts),
        [
            "8 env os:environ use import",
            "9 env os:environ use import",
            "10 env os:environ use import",
            "11 env os:environ use import",
            "12 env os:getenv call import",
            "13 env os:getenv call import",
            "14 env os:environ use import",
            // A value is put in it: the door that says `writes`.
            "15 env.write os:environ use import",
            "16 env.write os:putenv call import",
            "21 stream :print call global",
            // Written to: `sys.stdout.write` is the door, and a
            // mention of `sys.stderr` (`print(file=sys.stderr)`) none.
            "22 stream sys:stdout.write call import",
            "23 stream :print call global",
            "24 stream :input call global",
            "29 fs.read os.path:exists call import",
            "30 fs.read :open call global",
        ]
    );
}

#[test]
fn a_mention_is_where_the_door_is_written_and_no_more() {
    let files = app();
    let config = of(&files, "app/config.py");
    let text = &config.facts.text;
    let written: Vec<&str> = config
        .facts
        .effects
        .iter()
        .filter(|site| !site.call)
        .map(|site| &text[site.bytes.clone()])
        .collect();
    assert_eq!(
        written,
        [
            "os.environ",
            "os.environ",
            "environ",
            "environ",
            "os.environ",
            "os.environ",
        ]
    );
    let first = &config.facts.effects[0];
    assert_eq!(first.text, "home = os.environ[\"HOME\"]");
    assert_eq!(first.indent, 4);
    assert_eq!((first.at.column, first.at.end_column), (11, 21));
    // A call is all of the call.
    let call = config
        .facts
        .effects
        .iter()
        .find(|site| site.name == "putenv")
        .expect("os.putenv is a door");
    assert_eq!(&text[call.bytes.clone()], "os.putenv(\"READY\", \"1\")");
    assert_eq!((call.at.column, call.at.end_column), (4, 13));
}

#[test]
fn a_name_the_file_makes_or_takes_from_the_folder_is_no_door() {
    let files = app();
    // `print` is defined here, `input` is handed in, `open` is from a
    // file beside this one, `urlopen` and `getenv` from a module that
    // is not the door's, `socket` and `subprocess` are the folder's
    // own, and `time` in `wait` is what it is handed. Only `now`
    // reads the clock.
    assert_eq!(
        lines(&of(&files, "app/own.py").facts),
        ["30 clock time:time call import"]
    );
}

#[test]
fn a_method_of_a_class_does_not_hide_the_languages_own_name() {
    let files = app();
    // `self.open` is the class's; a bare `open` beside it is the
    // language's, which a method never answers to.
    assert_eq!(
        lines(&of(&files, "app/store.py").facts),
        ["7 fs.read :open call global"]
    );
    assert_eq!(
        lines(&of(&files, "app/storage.py").facts),
        ["5 fs.read builtins:open call import"]
    );
}

#[test]
fn every_site_of_the_app_is_sure() {
    for file in app() {
        assert!(
            file.facts.effects.iter().all(|site| site.sure),
            "{}: {:#?}",
            file.path,
            file.facts.effects
        );
    }
}

const TABLE: &str = r#"
[[door]]
effect = "env"
module = "os"
names = ["environ"]
uses = true

[[door]]
effect = "env"
module = "os"
names = ["getenv"]

[[door]]
effect = "crypto.digest"
module = "hashlib"
names = ["*"]

[[door]]
effect = "crypto.cipher"
module = "cryptography"
names = ["*"]
native = true

[[door]]
effect = "clock"
module = "datetime"
names = ["datetime.now"]

[[door]]
effect = "stream"
module = ""
names = ["print"]
"#;

#[test]
fn a_star_is_every_name_of_the_module_and_of_what_is_in_it() {
    let source = "\
import hashlib
from hashlib import sha256 as digest
from cryptography.fernet import Fernet
import datetime
from datetime import datetime as moment

hashlib.md5(b'')
digest(b'')
Fernet(key)
datetime.datetime.now()
moment.now()
moment.fromtimestamp(0)
";
    let (reader, problems) = python_with(TABLE);
    assert!(problems.is_empty(), "{problems:?}");
    let facts = reader.judge(&scan(&reader, source), source);
    assert_eq!(
        lines(&facts),
        [
            "7 crypto.digest hashlib:md5 call import",
            "8 crypto.digest hashlib:sha256 call import",
            "9 crypto.cipher cryptography:fernet.Fernet call import",
            "10 clock datetime:datetime.now call import",
            "11 clock datetime:datetime.now call import",
        ]
    );
    let native: Vec<bool> = facts.effects.iter().map(|site| site.native).collect();
    assert_eq!(native, [false, false, true, false, false]);
}

#[test]
fn a_mention_in_an_import_a_string_or_a_comment_is_none() {
    let source = "\
import os
from os import environ
# os.environ is read below
text = \"os.environ\"
value = other.environ
key = os.environ
";
    assert_eq!(found(TABLE, source), ["6 env os:environ use import"]);
}

#[test]
fn a_name_put_in_or_handed_is_the_files_own() {
    let source = "\
def log(print):
    print('handed')

def tell():
    print('the door')

def quiet():
    print = lambda text: None
    print('put in')
";
    assert_eq!(found(TABLE, source), ["5 stream :print call global"]);
}

/// What a function is handed is its parameters' names, and nothing
/// else its header says: a door's module named in a parameter's type,
/// a default, or the result's type is still the module inside it
/// (docs/capabilities-proof.md, the miss).
#[test]
fn a_type_or_a_default_in_a_functions_header_is_not_a_name_it_is_handed() {
    let source = "\
import os
import hashlib

def home(path: os.PathLike) -> str:
    return os.environ['HOME']

def digest(data: bytes = hashlib.sha256(b'').digest()) -> 'hashlib.Hash':
    return hashlib.md5(data)

def own(os, hashlib=None):
    return os.environ['HOME'], hashlib.md5(b'')

async def later(*, os: 'Fake', **rest) -> os.PathLike:
    return os.getenv('X')

def one_line(x: os.PathLike): return os.getenv('Y')

f = lambda os: os.getenv('Z')
";
    assert_eq!(
        found(TABLE, source),
        [
            "5 env os:environ use import",
            "7 crypto.digest hashlib:sha256 call import",
            "8 crypto.digest hashlib:md5 call import",
            "16 env os:getenv call import",
        ]
    );
}

#[test]
fn a_name_imported_from_two_places_is_a_door_drift_is_not_sure_of() {
    // Which of the two the file got is decided as it runs.
    let source = "\
try:
    from hashlib import md5 as digest
except ImportError:
    from thirdparty.md5 import md5 as digest
import os

digest(b'')
os.getenv('X')
";
    assert_eq!(
        found(TABLE, source),
        [
            "7 crypto.digest hashlib:md5 call import unsure",
            "8 env os:getenv call import",
        ]
    );
    // The same name from the same place twice is one import.
    let source = "\
import os
def f():
    import os
    return os.getenv('X')
";
    assert_eq!(found(TABLE, source), ["4 env os:getenv call import"]);
}

#[test]
fn what_is_wrong_with_a_table_is_said_and_the_rest_still_stands() {
    let (effects, problems) = Effects::parse(
        r#"
[[door]]
effect = "net.http"
module = "http.client"
names = ["HTTPConnection"]

[[door]]
effect = "network"
module = "socket"
names = ["socket"]

[[door]]
effect = "proc"
module = "subprocess"
names = []

[[door]]
effect = "net.raw"
module = "ctypes"
names = ["*"]
native = true

[[door]]
effect = "stream"
module = ""
names = ["*"]

[[door]]
effect = "clock"
module = "time"
names = ["time", " "]
"#,
    );
    assert_eq!(effects.doors.len(), 1, "{:#?}", effects.doors);
    assert_eq!(effects.doors[0].module, "http.client");
    assert_eq!(problems.len(), 5, "{problems:#?}");
    assert!(problems[0].contains("\"network\""), "{problems:#?}");
    assert!(problems[1].contains("subprocess"), "{problems:#?}");
    assert!(problems[2].contains("native"), "{problems:#?}");
    assert!(problems[3].contains('*'), "{problems:#?}");
    assert!(problems[4].contains("time"), "{problems:#?}");
}

#[test]
fn a_table_that_is_not_toml_or_has_a_word_nobody_knows_is_a_problem_and_no_panic() {
    let (effects, problems) = Effects::parse("[[door]\neffect = ");
    assert!(effects.doors.is_empty());
    assert_eq!(problems.len(), 1);
    assert!(problems[0].starts_with("line 1:"), "{problems:?}");

    let (effects, problems) = Effects::parse(
        "[[door]]\neffect = \"env\"\nmodule = \"os\"\nnames = [\"getenv\"]\ncalls = true\n",
    );
    assert!(effects.doors.is_empty());
    assert_eq!(problems.len(), 1);
    assert!(problems[0].contains("calls"), "{problems:?}");

    let (effects, problems) = Effects::parse("");
    assert!(effects.doors.is_empty());
    assert!(problems.is_empty());
}

#[test]
fn a_packs_bad_table_is_said_with_its_file_and_its_catalog_still_loads() {
    let top = std::env::temp_dir().join(format!("drift-effects-{}", std::process::id()));
    let pack = top.join("python");
    std::fs::create_dir_all(&pack).expect("a folder can be made");
    let real = root().join("packs/python");
    for file in ["language.toml", "flow.toml"] {
        std::fs::copy(real.join(file), pack.join(file)).expect("a file can be copied");
    }
    std::fs::write(
        pack.join("effects.toml"),
        "[[door]]\neffect = \"nowhere\"\nmodule = \"os\"\nnames = [\"getenv\"]\n\n\
         [[door]]\neffect = \"env\"\nmodule = \"os\"\nnames = [\"getenv\"]\n",
    )
    .expect("a file can be written");
    let (packs, _) = drift_syntax::Packs::load(&top, &root().join("build/grammars"));
    let (catalogs, problems) = Catalogs::load(&packs);
    std::fs::remove_dir_all(&top).ok();
    assert_eq!(problems.len(), 1, "{problems:?}");
    assert!(
        problems[0].starts_with("python/effects.toml: ") && problems[0].contains("nowhere"),
        "{problems:?}"
    );
    let catalog = catalogs.get("python").expect("the catalog still loads");
    assert_eq!(catalog.effects.len(), 1);
    assert!(!catalog.sinks.is_empty());
}

#[test]
fn a_catalog_that_inherits_has_the_others_doors_and_its_own() {
    let door = |module: &str| {
        Effects::parse(&format!(
            "[[door]]\neffect = \"fs.read\"\nmodule = \"{module}\"\nnames = [\"readFile\"]\n"
        ))
        .0
        .doors
    };
    let mut base = Catalog::parse("calls = \"(call) @call\"").expect("it is right");
    base.effects = door("fs");
    let mut own = Catalog::parse("inherits = \"javascript\"").expect("it is right");
    own.effects = door("fs/promises");
    let raw = [
        ("javascript".to_string(), base),
        ("typescript".to_string(), own),
    ]
    .into_iter()
    .collect();
    let (catalogs, problems) = Catalogs::resolve(raw);
    assert!(problems.is_empty(), "{problems:?}");
    let modules: Vec<&str> = catalogs
        .get("typescript")
        .expect("it is whole")
        .effects
        .iter()
        .map(|door| door.module.as_str())
        .collect();
    assert_eq!(modules, ["fs", "fs/promises"]);
}

#[test]
fn what_a_scan_kept_says_the_same_effects_when_it_is_read_back() {
    let folder = root().join("engine/crates/drift-flow/tests/apps/effects");
    let mut languages = languages();
    let (catalogs, _) = Catalogs::load(languages.packs());
    let language = languages.get("python").expect("the pack loads");
    let (reader, problems) = Reader::new(&language, catalogs.get("python").expect("it has one"));
    assert!(problems.is_empty(), "{problems:?}");
    let mut sites = 0;
    for (path, text) in under(&folder) {
        if !path.ends_with(".py") {
            continue;
        }
        let scanned = scan(&reader, &text);
        let written = serde_json::to_vec(&scanned).expect("it is written");
        let back: Scanned = serde_json::from_slice(&written).expect("it is read");
        assert_eq!(back, scanned, "{path}");
        let (first, again) = (reader.judge(&scanned, &text), reader.judge(&back, &text));
        assert_eq!(first.effects, again.effects, "{path}");
        sites += again.effects.len();
    }
    assert!(sites > 20, "{sites}");
}

/// A store that keeps what it is handed, and counts.
#[derive(Default)]
struct Store {
    kept: Mutex<HashMap<String, Vec<u8>>>,
}

impl Lasting for Store {
    fn find(&self, keys: &[String]) -> Vec<Option<Vec<u8>>> {
        let kept = self.kept.lock().expect("nothing panics holding it");
        keys.iter().map(|key| kept.get(key).cloned()).collect()
    }

    fn keep(&self, entries: Vec<(String, Vec<u8>)>) {
        self.kept
            .lock()
            .expect("nothing panics holding it")
            .extend(entries);
    }
}

#[test]
fn a_file_had_from_the_store_is_not_parsed_and_has_its_effects() {
    let folder = root().join("engine/crates/drift-flow/tests/apps/effects");
    let sources: HashMap<String, String> = under(&folder)
        .into_iter()
        .filter(|(path, _)| path.ends_with(".py"))
        .collect();
    let mut wanted: Vec<(String, String)> = sources
        .keys()
        .map(|path| (path.clone(), "python".to_string()))
        .collect();
    wanted.sort();
    let text_of = |path: &str| sources.get(path).cloned();
    let store: Arc<dyn Lasting> = Arc::new(Store::default());
    let look = || {
        let mut languages = languages();
        let (catalogs, _) = Catalogs::load(languages.packs());
        let mut readers = Readers::new(catalogs);
        let mut kept = Kept::lasting(Some(store.clone()));
        let read = readers.read_all(&mut languages, &wanted, &text_of, &mut kept, &|| true);
        assert_eq!(readers.take_problems(), Vec::<String>::new());
        read
    };
    let first = look();
    assert_eq!(first.parsed, wanted.len());
    let again = look();
    assert_eq!(again.parsed, 0);
    assert_eq!(first.files.len(), again.files.len());
    for (one, other) in first.files.iter().zip(&again.files) {
        assert_eq!(one.facts.effects, other.facts.effects, "{}", one.path);
    }
    let config = again
        .files
        .iter()
        .find(|file| file.path == "app/config.py")
        .expect("it was read");
    assert_eq!(config.facts.effects.len(), 15);
}

#[test]
fn a_door_added_by_its_name_is_judged_from_what_was_scanned() {
    let source = "import os\nos.getpid()\nos.getenv('X')\n";
    let (reader, _) = python_with(TABLE);
    let scanned = scan(&reader, source);
    assert_eq!(
        lines(&reader.judge(&scanned, source)),
        ["3 env os:getenv call import"]
    );
    let more =
        format!("{TABLE}\n[[door]]\neffect = \"proc\"\nmodule = \"os\"\nnames = [\"getpid\"]\n");
    let (wider, problems) = python_with(&more);
    assert!(problems.is_empty(), "{problems:?}");
    assert_eq!(
        lines(&wider.judge(&scanned, source)),
        [
            "2 proc os:getpid call import",
            "3 env os:getenv call import"
        ]
    );
}

#[test]
fn pythons_table_names_a_door_for_every_effect_and_no_library() {
    let languages = languages();
    let (catalogs, problems) = Catalogs::load(languages.packs());
    assert!(problems.is_empty(), "{problems:?}");
    let doors = &catalogs.get("python").expect("python has one").effects;
    for effect in EFFECTS {
        // `net` alone is for a runtime whose door says no more.
        if *effect == "net" {
            continue;
        }
        assert!(
            doors.iter().any(|door| door.effect == *effect),
            "no door of Python's has the effect {effect}"
        );
    }
    for library in [
        "requests", "httpx", "urllib3", "aiohttp", "flask", "django", "werkzeug", "jwt",
    ] {
        assert!(
            doors.iter().all(|door| {
                door.module != library && !door.module.starts_with(&format!("{library}."))
            }),
            "{library} is a library, read where it is installed: it is no door"
        );
    }
    // Only what drift cannot read is a door outside the runtime, and
    // only for what the runtime has no door of its own to say.
    for door in doors.iter().filter(|door| door.native) {
        assert!(
            door.effect.starts_with("crypto.") || door.effect == "db",
            "{door:?}"
        );
    }
}

// ---- What a door can say beyond its names ----

#[test]
fn a_door_of_so_many_arguments_is_only_a_call_handed_that_many() {
    let table = r#"
[[door]]
effect = "clock"
module = "time"
names = ["time"]
args = 0

[[door]]
effect = "clock.sleep"
module = "time"
names = ["time"]
args = 2
"#;
    let source = "\
import time
time.time()
time.time(1)
time.time(1, 2)
time.time(*parts)
time.time(1, [2, 3])
";
    assert_eq!(
        found(table, source),
        [
            "2 clock time:time call import",
            "4 clock.sleep time:time call import",
            "6 clock.sleep time:time call import",
        ]
    );
}

const OPENS: &str = r#"
[[door]]
effect = "fs.read"
module = ""
names = ["open"]
mode = { arg = 1, name = "mode", write = "[wax+]" }

[[door]]
effect = "fs.write"
module = "shutil"
names = ["pack"]
mode = { arg = 0, write = "out" }
"#;

#[test]
fn what_an_open_is_handed_says_whether_it_reads_or_writes() {
    let source = "\
import shutil
open(path)
open(path, 'w')
open(path, \"rb\")
open(path, mode='a')
open(path, encoding='utf-8')
open(path, 'r+', encoding='utf-8')
open(path, mode)
open(path, mode=how)
open(*parts)
open(path, f'{kind}b')
shutil.pack('output')
shutil.pack('input')
shutil.pack()
shutil.pack(where)
";
    assert_eq!(
        found(OPENS, source),
        [
            "2 fs.read :open call global",
            "3 fs.write :open call global",
            "4 fs.read :open call global",
            "5 fs.write :open call global",
            "6 fs.read :open call global",
            "7 fs.write :open call global",
            // Not written out: the door's own effect, and not sure.
            "8 fs.read :open call global unsure",
            "9 fs.read :open call global unsure",
            "10 fs.read :open call global unsure",
            "11 fs.read :open call global unsure",
            // `write` that is no `[...]` is itself, somewhere in it.
            "12 fs.write shutil:pack call import",
            "13 fs.read shutil:pack call import",
            "14 fs.read shutil:pack call import",
            "15 fs.write shutil:pack call import unsure",
        ]
    );
}

const WRITES: &str = r#"
[[door]]
effect = "env"
module = "os"
names = ["environ"]
uses = true

[[door]]
effect = "env.write"
module = "os"
names = ["environ"]
uses = true
writes = true
"#;

#[test]
fn a_mention_a_value_is_put_in_or_that_is_deleted_is_the_door_that_writes() {
    let source = "\
import os
from os import environ
os.environ['A'] = '1'
del os.environ['A']
os.environ['A'] += ':more'
environ['B'] = v
a = os.environ['A']
if os.environ['A'] == '1': pass
os.environ.get('A')
os.environ = {}
model = os.environ
";
    assert_eq!(
        found(WRITES, source),
        [
            "3 env.write os:environ use import",
            "4 env.write os:environ use import",
            "5 env.write os:environ use import",
            "6 env.write os:environ use import",
            "7 env os:environ use import",
            "8 env os:environ use import",
            "9 env os:environ use import",
            "10 env.write os:environ use import",
            "11 env os:environ use import",
        ]
    );
    // A table with no door that writes: a part a value is put in is
    // the mention it always was, and a name a value is put in is none.
    let (plain, _) = WRITES.split_at(WRITES.find("[[door]]\neffect = \"env.write\"").expect("it"));
    let source = "\
import os
os.environ['A'] = '1'
del os.environ['A']
os.environ = {}
";
    assert_eq!(
        found(plain, source),
        ["2 env os:environ use import", "3 env os:environ use import",]
    );
}

#[test]
fn a_module_that_ends_in_a_star_is_every_module_one_name_further_in() {
    let table = r#"
[[door]]
effect = "crypto.digest"
module = "Crypto.Hash.*"
names = ["new"]

[[door]]
effect = "crypto.sign"
module = "Crypto.Signature.*"
names = ["*"]
"#;
    let source = "\
import Crypto.Hash
from Crypto.Hash import SHA256, new
from Crypto.Hash.SHA256 import new as sha
from Crypto.Signature import pss, deep
import Crypto.Signature
SHA256.new(b'')
sha(b'')
Crypto.Hash.MD5.new()
new()
Crypto.Hash.new()
SHA256.inner.new()
SHA256.other()
pss.new(key)
pss.inner.verify()
Crypto.Signature.new()
";
    assert_eq!(
        found(table, source),
        [
            "6 crypto.digest Crypto.Hash.SHA256:new call import",
            "7 crypto.digest Crypto.Hash.SHA256:new call import",
            "8 crypto.digest Crypto.Hash.MD5:new call import",
            "13 crypto.sign Crypto.Signature.pss:new call import",
            "14 crypto.sign Crypto.Signature.pss:inner.verify call import",
        ]
    );
    // Written as Ruby and Rust write it.
    let (effects, problems) = Effects::parse(
        "[[door]]\neffect = \"crypto.digest\"\nmodule = \"Digest::*\"\nnames = [\"hexdigest\"]\n",
    );
    assert!(problems.is_empty(), "{problems:?}");
    assert_eq!(effects.doors[0].module, "Digest::*");
}

#[test]
fn a_name_written_out_wins_over_a_star_and_the_longer_module_over_the_shorter() {
    let table = r#"
[[door]]
effect = "crypto.digest"
module = "hashlib"
names = ["*"]

[[door]]
effect = "crypto.kdf"
module = "hashlib"
names = ["pbkdf2_hmac"]

[[door]]
effect = "crypto.cipher"
module = "cryptography"
names = ["*"]

[[door]]
effect = "crypto.sign"
module = "cryptography.hazmat"
names = ["*"]

[[door]]
effect = "env"
module = "os"
names = ["path.exists"]

[[door]]
effect = "fs.read"
module = "os.path"
names = ["exists"]

[[door]]
effect = "crypto.kdf"
module = "Crypto.*"
names = ["new"]

[[door]]
effect = "crypto.cipher"
module = "Crypto.Cipher"
names = ["new"]
"#;
    let source = "\
import hashlib, os, cryptography.hazmat.hmac, cryptography.fernet
import Crypto.Cipher, Crypto.Other
hashlib.md5(b'')
hashlib.pbkdf2_hmac('sha256', b'', b'', 1)
cryptography.fernet.Fernet(key)
cryptography.hazmat.hmac.HMAC(key)
os.path.exists(path)
Crypto.Cipher.new()
Crypto.Other.new()
";
    assert_eq!(
        found(table, source),
        [
            "3 crypto.digest hashlib:md5 call import",
            "4 crypto.kdf hashlib:pbkdf2_hmac call import",
            "5 crypto.cipher cryptography:fernet.Fernet call import",
            "6 crypto.sign cryptography.hazmat:hmac.HMAC call import",
            "7 fs.read os.path:exists call import",
            "8 crypto.cipher Crypto.Cipher:new call import",
            "9 crypto.kdf Crypto.Other:new call import",
        ]
    );
}

#[test]
fn a_call_that_is_a_door_is_the_one_site_and_a_mention_under_it_none() {
    let source = "\
import os
os.environ.get('A')
os.environ.setdefault('A', '1')
";
    // By the mention alone, each is one site.
    assert_eq!(
        found(WRITES, source),
        ["2 env os:environ use import", "3 env os:environ use import",]
    );
    // A door for the call takes its place: one site still, and the
    // call's effect.
    let more = format!(
        "{WRITES}\n[[door]]\neffect = \"env.write\"\nmodule = \"os\"\nnames = \
         [\"environ.setdefault\"]\n"
    );
    assert_eq!(
        found(&more, source),
        [
            "2 env os:environ use import",
            "3 env.write os:environ.setdefault call import",
        ]
    );
}

#[test]
fn every_name_of_a_package_is_a_door_where_it_is_called_and_not_where_it_is_named() {
    let table = r#"
[[door]]
effect = "crypto.digest"
module = "cryptography.hazmat.primitives.hashes"
names = ["*"]
native = true

[[door]]
effect = "random.secure"
module = "nacl.utils"
names = ["random"]
native = true
"#;
    let source = "\
from cryptography.hazmat.primitives import hashes
from nacl.utils import random
kind = hashes.SHA256
sign(data, hashes.SHA256())
isinstance(kind, hashes.HashAlgorithm)
random(32)
";
    let (reader, problems) = python_with(table);
    assert!(problems.is_empty(), "{problems:?}");
    let facts = reader.judge(&scan(&reader, source), source);
    assert_eq!(
        lines(&facts),
        [
            "4 crypto.digest cryptography.hazmat.primitives.hashes:SHA256 call import",
            "6 random.secure nacl.utils:random call import",
        ]
    );
    assert!(facts.effects.iter().all(|site| site.native));
}

#[test]
fn what_is_wrong_with_what_a_door_says_beyond_its_names_is_said() {
    let door = |more: &str| {
        let (effects, problems) = Effects::parse(&format!(
            "[[door]]\neffect = \"fs.read\"\nmodule = \"os\"\nnames = [\"open\"]\n{more}\n"
        ));
        (effects.doors.len(), problems.join("; "))
    };
    assert_eq!(door("").0, 1);
    assert_eq!(door("args = 0").0, 1);
    assert_eq!(door("mode = { arg = 1, write = \"[wax+]\" }").0, 1);
    assert_eq!(door("uses = true\nwrites = true").0, 1);
    for (more, why) in [
        ("writes = true", "writes without uses"),
        ("uses = true\nargs = 0", "uses with args"),
        (
            "uses = true\nmode = { arg = 1, write = \"w\" }",
            "uses with",
        ),
        ("mode = { arg = 1, write = \"\" }", "says nothing"),
        ("mode = { arg = 1, write = \"w\", flags = 2 }", "flags"),
        ("typed = true", "typed"),
    ] {
        let (doors, problems) = door(more);
        assert_eq!(doors, 0, "{more}");
        assert!(problems.contains(why), "{more}: {problems}");
    }
    let table = |text: &str| Effects::parse(text).1.join("; ");
    assert!(
        table("[[door]]\neffect = \"env\"\nmodule = \"os\"\nnames = [\"getenv\"]\nmode = { arg = 0, write = \"w\" }\n")
            .contains("only a door of fs.read or fs.write")
    );
    assert!(
        table("[[door]]\neffect = \"env\"\nmodule = \"a.*.b\"\nnames = [\"x\"]\n")
            .contains("a module that is none")
    );
    assert!(
        table("[[door]]\neffect = \"env\"\nmodule = \"*\"\nnames = [\"x\"]\n")
            .contains("a module that is none")
    );
    assert!(
        table("[[door]]\neffect = \"env\"\nmodule = \"os\"\nnames = [\"*\"]\nuses = true\n")
            .contains("* and uses")
    );
    assert!(
        table("[[door]]\neffect = \"net.http\"\nmodule = \"net/http\"\nnames = [\"Client.Do\", \"Get\"]\ntyped = true\n")
            .contains("typed")
    );
    // A compiled package may be the door for randomness fit for
    // secrets too, and for nothing but that, crypto and a database.
    assert_eq!(
        table(
            "[[door]]\neffect = \"random.secure\"\nmodule = \"nacl.utils\"\nnames = [\"random\"]\nnative = true\n"
        ),
        ""
    );
    assert!(
        table(
            "[[door]]\neffect = \"random\"\nmodule = \"fastrand\"\nnames = [\"*\"]\nnative = true\n"
        )
        .contains("native")
    );
}

#[test]
fn pythons_own_table_tells_writing_from_reading_and_tls_is_the_network() {
    let source = "\
import io, os, ssl, sys
from sys import stderr

def keep(path, text, how):
    with open(path, 'w') as out:
        out.write(text)
    io.open(path, mode='ab')
    open(path, how)
    os.fdopen(3, 'w')
    os.environ['SEEN'] = '1'
    del os.environ['SEEN']

def tell(text):
    if sys.stdout is None or not sys.stdout.isatty():
        return
    sys.stdout.write(text)
    stderr.write(text)
    context = ssl.create_default_context()
    ssl.SSLContext()
";
    let files = real(&[("keep.py", source)]);
    assert_eq!(
        lines(&files[0].facts),
        [
            "5 fs.write :open call global",
            "7 fs.write io:open call import",
            "8 fs.read :open call global unsure",
            "9 fs.write os:fdopen call import",
            "10 env.write os:environ use import",
            "11 env.write os:environ use import",
            "16 stream sys:stdout.write call import",
            "17 stream sys:stderr.write call import",
            "18 net ssl:create_default_context call import",
            "19 net ssl:SSLContext call import",
        ]
    );
}

#[test]
fn python_comprehensions_bind_the_body_and_later_clauses_only() {
    let files = real(&[(
        "scope.py",
        r#"def show():
    a = [print(1) for print in [str] if print(2)]
    b = {print(1) for _, print in [(0, str)]}
    c = {x: print(x) for x in [1] for print in [str]}
    d = (print(1) for print in [str])
    real = [print(1) for x in [0]]
    seq = [print(1) for print in [print(2)]]
    early = [print(x) for x in [1] if print(x) for print in [str]]
    print(3)
"#,
    )]);
    assert_eq!(
        lines(&of(&files, "scope.py").facts),
        [
            "6 stream :print call global",
            "7 stream :print call global",
            "8 stream :print call global",
            "9 stream :print call global",
        ]
    );
}

#[test]
fn python_standard_streams_require_an_output_destination_or_prompt() {
    let files = real(&[(
        "output.py",
        r#"import sys
import io
from io import StringIO
from sys import stderr as err
def show(target):
    b = StringIO()
    print("memory", file=b)
    print("inline", file=StringIO())
    print("qualified", file=io.StringIO())
    print("normal")
    print("standard", file=sys.stdout)
    print("errors", file=sys.stderr)
    print("alias", file=err)
    print("default", file=None)
    print("unknown", file=target)
    print("unknown", **target)
    b = target
    print("unknown", file=b)
    input()
    input("Name")
    input("")
    input(*target)
"#,
    )]);
    assert_eq!(
        lines(&of(&files, "output.py").facts),
        [
            "10 stream :print call global",
            "11 stream :print call global",
            "12 stream :print call global",
            "13 stream :print call global",
            "14 stream :print call global",
            "15 stream :print call global unsure",
            "16 stream :print call global unsure",
            "18 stream :print call global unsure",
            "20 stream :input call global",
            "22 stream :input call global unsure",
        ]
    );
}

#[test]
fn configuration_aliases_and_shadowed_builtins_have_separate_bindings() {
    let files = real(&[(
        "names.py",
        r#"import os as runtime
from os import getenv as setting
def load(key):
    return runtime.getenv(key), setting(key)
def local(runtime, setting):
    return runtime.getenv('PORT'), setting('PORT')
def output(convert, items):
    print = convert
    return [print(item) for item in items]
def display(items):
    return [print(1) for print in items], print(2)
"#,
    )]);
    assert_eq!(
        lines(&of(&files, "names.py").facts),
        [
            "4 env os:getenv call import",
            "4 env os:getenv call import",
            "11 stream :print call global"
        ]
    );
}

#[test]
fn a_runtime_choice_of_config_reader_is_uncertain() {
    let files = real(&[(
        "names.py",
        r#"try:
    from os import getenv as setting
except ImportError:
    from other import get as setting
def load():
    return setting('PORT')
"#,
    )]);
    assert_eq!(
        lines(&of(&files, "names.py").facts),
        ["6 env os:getenv call import unsure"]
    );
}
