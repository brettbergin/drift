//! Packages held to where they are imported (docs/capabilities.md,
//! "Imports of a package"): where a folder says `[packages] imports`,
//! its own code may not import a package its effects lock does not
//! record, nor, outside a requirement's places, one the lock records
//! only in them; with `places`, nor one the lock records in a single
//! file anywhere else. Each is a lookup of the folder's own imports in
//! what an owner sealed: no package is read, and none is named by
//! drift.

mod common;

use std::collections::BTreeSet;

use common::real;
use drift_flow::imports::{Holding, held_places, places};
use drift_flow::{
    Breaks, Broken, Edit, File, ImportKind, Imports, Left, Lock, PACKAGE_IMPORTS, Project,
    Requirement, check_imports, edit,
};

const CLIENT: &str = "\
import json
import logging

import requests
import structlog


def request(url):
    logging.info(json.dumps({\"url\": url}))
    return requests.get(url)
";

fn http() -> Requirement {
    Requirement {
        name: "one way to call out over HTTP".to_string(),
        capability: Some("http".to_string()),
        only_in: vec!["app/net/client.py::request".to_string()],
        message: Some("use app.net.client.request".to_string()),
        ..Requirement::default()
    }
}

/// A lock that records each `(name, places)` of Python, read.
fn lock(packages: &[(&str, Option<&[&str]>)]) -> Lock {
    let mut text = String::from("version = 2\n");
    for (name, places) in packages {
        text.push_str(&format!(
            "\n[[package]]\nlanguage = \"python\"\nname = \"{name}\"\nhow = \"read\"\nreaches = []\n"
        ));
        if let Some(places) = places {
            let quoted: Vec<String> = places.iter().map(|place| format!("\"{place}\"")).collect();
            text.push_str(&format!("imported_in = [{}]\n", quoted.join(", ")));
        }
    }
    let (lock, problems) = Lock::parse(&text);
    assert_eq!(problems, Vec::<String>::new());
    lock
}

fn broken(
    files: &[File],
    hold: Imports,
    lock: Option<&Lock>,
    requirements: &[Requirement],
) -> Vec<Broken> {
    check_imports(
        files,
        &Holding {
            hold,
            lock,
            requirements,
            left: &Left::default(),
            folder: None,
            read: &|_| None,
            tabled: &BTreeSet::new(),
        },
    )
}

/// Each break as its place from 1, the package, why, and the
/// requirement it breaks.
fn said(found: &[Broken]) -> Vec<String> {
    found
        .iter()
        .map(|broken| {
            let Breaks::Import(import) = &broken.breaks else {
                panic!("not an import's break: {broken:?}");
            };
            assert!(!broken.uncertain);
            let kind = match import.kind {
                ImportKind::Unrecorded => "unrecorded",
                ImportKind::Capability => "capability",
                ImportKind::Place => "place",
            };
            format!(
                "{}:{} {} {kind}: {}",
                import.site.file,
                import.site.at.line + 1,
                import.name,
                broken.requirement
            )
        })
        .collect()
}

#[test]
fn a_package_only_the_sanctioned_place_imports_blocks_outside_it() {
    let files = real(&[
        ("app/net/client.py", CLIENT),
        (
            "app/billing/charge.py",
            "import requests\n\n\ndef charge(url, body):\n    return requests.post(url, json=body)\n",
        ),
    ]);
    let lock = lock(&[
        ("requests", Some(&["app/net/client.py"])),
        ("structlog", Some(&["app/net/client.py", "app/log.py"])),
    ]);
    let found = broken(&files, Imports::Recorded, Some(&lock), &[http()]);
    assert_eq!(
        said(&found),
        ["app/billing/charge.py:1 requests capability: one way to call out over HTTP"]
    );
    let words = found[0].said();
    assert!(
        words.contains("app/billing/charge.py:1 imports requests")
            && words.contains("records only in app/net/client.py")
            && words.contains("use app.net.client.request"),
        "{words}"
    );
}

#[test]
fn what_the_sanctioned_place_shares_with_the_folder_is_held_nowhere() {
    // The runtime's modules, a package recorded in more places than
    // the requirement's, and the folder's own modules: all free.
    let files = real(&[
        ("app/net/client.py", CLIENT),
        ("app/__init__.py", ""),
        (
            "app/billing/charge.py",
            "import json\nimport logging\n\nimport structlog\n\nfrom app.net import client\nfrom . import helpers\n\n\ndef charge(url):\n    structlog.get_logger().info(json.dumps(url))\n    return client.request(url)\n",
        ),
    ]);
    let lock = lock(&[
        ("requests", Some(&["app/net/client.py"])),
        ("structlog", Some(&["app/net/client.py", "app/log.py"])),
    ]);
    for hold in [Imports::Recorded, Imports::Places] {
        assert_eq!(
            said(&broken(&files, hold, Some(&lock), &[http()])),
            Vec::<String>::new()
        );
    }
}

#[test]
fn a_package_the_lock_does_not_record_blocks_once() {
    let files = real(&[
        ("app/net/client.py", CLIENT),
        (
            "app/billing/a.py",
            "import urllib3\n\n\ndef ping(url):\n    return urllib3.request(\"GET\", url)\n",
        ),
        ("app/billing/b.py", "from urllib3 import PoolManager\n"),
    ]);
    let lock = lock(&[("requests", None), ("structlog", None)]);
    let found = broken(&files, Imports::Recorded, Some(&lock), &[http()]);
    assert_eq!(
        said(&found),
        [format!(
            "app/billing/a.py:1 urllib3 unrecorded: {PACKAGE_IMPORTS}"
        )]
    );
    assert_eq!(
        found[0].said(),
        "package not recorded: app/billing/a.py:1 imports urllib3, which .drift/effects.lock \
         does not record: run drift capabilities sync, or drift capabilities record urllib3 --none"
    );
    // It is known by the package, not by the file: a second file that
    // imports what the folder imported already is no new break.
    let before = real(&[("app/billing/b.py", "from urllib3 import PoolManager\n")]);
    let was = broken(&before, Imports::Recorded, Some(&lock), &[]);
    assert_eq!(was.len(), 1);
    assert_eq!(was[0].fingerprint, found[0].fingerprint);
}

#[test]
fn a_package_recorded_in_one_file_blocks_in_another_only_with_places() {
    let files = real(&[
        (
            "app/rates.py",
            "import requests\n\n\ndef rates(url):\n    return requests.get(url)\n",
        ),
        (
            "app/billing/charge.py",
            "import requests\n\n\ndef charge(url):\n    return requests.Session().post(url)\n",
        ),
    ]);
    let lock = lock(&[("requests", Some(&["app/rates.py"]))]);
    assert_eq!(
        said(&broken(&files, Imports::Places, Some(&lock), &[http()])),
        [format!(
            "app/billing/charge.py:1 requests place: {PACKAGE_IMPORTS}"
        )]
    );
    assert_eq!(
        said(&broken(&files, Imports::Recorded, Some(&lock), &[http()])),
        Vec::<String>::new()
    );
    // Recorded in two files, it is the folder's everyday material.
    let two = self::lock(&[("requests", Some(&["app/rates.py", "app/other.py"]))]);
    assert_eq!(
        said(&broken(&files, Imports::Places, Some(&two), &[http()])),
        Vec::<String>::new()
    );
}

#[test]
fn a_folder_that_does_not_say_and_a_lock_that_says_no_places_hold_nothing() {
    let files = real(&[
        ("app/net/client.py", CLIENT),
        (
            "app/billing/charge.py",
            "import requests\nimport httpx\n\n\ndef charge():\n    return httpx\n",
        ),
    ]);
    let placed = lock(&[("requests", Some(&["app/net/client.py"]))]);
    assert_eq!(
        said(&broken(&files, Imports::Allow, Some(&placed), &[http()])),
        Vec::<String>::new()
    );
    // A lock written before places were: only what it does not record
    // at all is held.
    let old = lock(&[("requests", None), ("structlog", None)]);
    assert_eq!(
        said(&broken(&files, Imports::Places, Some(&old), &[http()])),
        [format!(
            "app/billing/charge.py:2 httpx unrecorded: {PACKAGE_IMPORTS}"
        )]
    );
}

#[test]
fn a_module_taken_in_by_a_call_that_names_it_is_an_import() {
    let files = real(&[
        ("app/net/client.py", CLIENT),
        (
            "app/billing/charge.py",
            "import importlib\n\n\ndef charge(url):\n    return importlib.import_module(\"requests\").post(url)\n",
        ),
    ]);
    let lock = lock(&[
        ("requests", Some(&["app/net/client.py"])),
        ("structlog", None),
    ]);
    let found = broken(&files, Imports::Recorded, Some(&lock), &[http()]);
    assert_eq!(
        said(&found),
        ["app/billing/charge.py:5 requests capability: one way to call out over HTTP"]
    );
    assert!(
        found[0].said().contains("takes in requests"),
        "{}",
        found[0].said()
    );
}

#[test]
fn an_import_only_for_types_is_none() {
    let files = real(&[
        ("app/net/client.py", CLIENT),
        (
            "app/billing/charge.py",
            "from typing import TYPE_CHECKING\n\nif TYPE_CHECKING:\n    import requests\n\n\ndef charge(session: \"requests.Session\"):\n    return session\n",
        ),
        (
            "web/charge.ts",
            "import type { AxiosResponse } from \"axios\";\n\nexport function ok(r: AxiosResponse) {\n  return r.status;\n}\n",
        ),
        (
            "web/shapes.ts",
            "import type {\n  KyResponse,\n} from \"ky\";\nimport { type Got, type Options } from \"got\";\n\nexport function ok(r: KyResponse, g: Got, o: Options) {\n  return [r, g, o];\n}\n",
        ),
    ]);
    let lock = lock(&[
        ("requests", Some(&["app/net/client.py"])),
        ("structlog", None),
    ]);
    assert_eq!(
        said(&broken(&files, Imports::Places, Some(&lock), &[http()])),
        Vec::<String>::new()
    );
}

#[test]
fn typescript_and_javascript_imports_are_held_and_aliases_are_not_packages() {
    let files = real(&[
        (
            "web/charge.ts",
            "import axios from \"axios\";\nimport { helper } from \"@/lib/helper\";\nimport fs from \"node:fs\";\nimport \"virtual:pwa-register\";\nimport { local } from \"./local\";\n\nexport async function charge(url: string) {\n  return axios.get(url);\n}\n",
        ),
        (
            "web/old.js",
            "const got = require(\"got\");\n\nasync function later() {\n  return (await import(\"ky\")).default;\n}\n\nmodule.exports = { got, later };\n",
        ),
    ]);
    let found = broken(&files, Imports::Recorded, None, &[]);
    assert_eq!(
        said(&found),
        [
            format!("web/charge.ts:1 axios unrecorded: {PACKAGE_IMPORTS}"),
            format!("web/old.js:1 got unrecorded: {PACKAGE_IMPORTS}"),
            format!("web/old.js:4 ky unrecorded: {PACKAGE_IMPORTS}"),
        ]
    );
}

#[test]
fn what_the_folder_leaves_out_is_not_held() {
    let files = real(&[("vendor/lib/x.py", "import httpx\n")]);
    let found = check_imports(
        &files,
        &Holding {
            hold: Imports::Places,
            lock: None,
            requirements: &[],
            left: &Left::of(None),
            folder: None,
            read: &|_| None,
            tabled: &BTreeSet::new(),
        },
    );
    assert_eq!(said(&found), Vec::<String>::new());
}

#[test]
fn where_each_package_is_imported_is_what_a_lock_records() {
    let files = real(&[
        ("app/net/client.py", CLIENT),
        ("app/log.py", "import structlog\nimport os\n"),
    ]);
    let found = places(&files, &Left::default(), None, &|_| None);
    let of = |name: &str| -> Vec<String> {
        found
            .get(&("python".to_string(), name.to_string()))
            .map(|files| files.iter().cloned().collect())
            .unwrap_or_default()
    };
    assert_eq!(of("requests"), ["app/net/client.py"]);
    assert_eq!(of("structlog"), ["app/log.py", "app/net/client.py"]);
    assert_eq!(of("json"), Vec::<String>::new());
    assert_eq!(of("os"), Vec::<String>::new());
    // Written to the lock only of a package that is held: the one
    // way's own, and with `places` one imported in a single file.
    let names = |hold: Imports, requirements: &[Requirement]| -> Vec<String> {
        held_places(found.clone(), hold, requirements)
            .into_keys()
            .map(|(_, name)| name)
            .collect()
    };
    assert_eq!(names(Imports::Recorded, &[http()]), ["requests"]);
    assert_eq!(names(Imports::Recorded, &[]), Vec::<String>::new());
    assert_eq!(names(Imports::Places, &[]), ["requests"]);
    assert_eq!(names(Imports::Allow, &[http()]), Vec::<String>::new());
}

#[test]
fn the_lock_writes_and_reads_where_a_package_is_imported() {
    let lock = lock(&[
        ("requests", Some(&["app/net/client.py"])),
        ("structlog", None),
    ]);
    let written = lock.written();
    assert!(
        written.contains(
            "name = \"requests\"\nhow = \"read\"\nreaches = []\nimported_in = [\"app/net/client.py\"]\n"
        ),
        "{written}"
    );
    assert_eq!(written.matches("imported_in").count(), 1);
    let (again, problems) = Lock::parse(&written);
    assert_eq!(problems, Vec::<String>::new());
    assert_eq!(again, lock);
    // What an owner seals when the places change is said.
    let after = self::lock(&[
        (
            "requests",
            Some(&["app/billing/charge.py", "app/net/client.py"]),
        ),
        ("structlog", None),
    ]);
    assert_eq!(
        after.changes(&lock).lines,
        [
            "requests was imported in app/net/client.py and is imported in app/billing/charge.py, app/net/client.py"
        ]
    );
}

#[test]
fn the_folder_says_what_it_holds_of_imports() {
    assert_eq!(Project::parse("").unwrap().imports(), Imports::Allow);
    let on = Project::parse("[packages]\nimports = \"places\"\n").unwrap();
    assert_eq!(on.imports(), Imports::Places);
    let some = Project::parse("[packages]\nimports = \"recorded\"\n").unwrap();
    assert_eq!(some.imports(), Imports::Recorded);
    let wrong = Project::parse("[packages]\nimports = \"sometimes\"\n").unwrap_err();
    assert!(wrong.contains("places, recorded or allow"), "{wrong}");
    let written = edit(
        "[packages]\nunrecorded = \"block\"\n",
        &[Edit::Imports {
            hold: "places".to_string(),
        }],
    )
    .unwrap();
    assert_eq!(
        written,
        "[packages]\nunrecorded = \"block\"\nimports = \"places\"\n"
    );
    let back = edit(
        &written,
        &[Edit::Imports {
            hold: "allow".to_string(),
        }],
    )
    .unwrap();
    assert_eq!(back, "[packages]\nunrecorded = \"block\"\n");
}

#[test]
fn a_file_with_no_function_is_read_for_where_its_imports_are() {
    // Its text is not kept with what was found in it: it is asked for.
    let source = "export type { Shape } from \"./shape\";\nimport type { AxiosResponse } from \"axios\";\nimport ky from \"ky\";\n\nexport type Got = AxiosResponse;\nexport default ky;\n";
    let files = real(&[("web/types.ts", source)]);
    let found = check_imports(
        &files,
        &Holding {
            hold: Imports::Recorded,
            lock: None,
            requirements: &[],
            left: &Left::default(),
            folder: None,
            read: &|path| (path == "web/types.ts").then(|| source.to_string()),
            tabled: &BTreeSet::new(),
        },
    );
    assert_eq!(
        said(&found),
        [format!("web/types.ts:3 ky unrecorded: {PACKAGE_IMPORTS}")]
    );
}

#[test]
fn a_package_the_runtimes_table_names_as_a_door_is_the_tables() {
    let files = real(&[(
        "app/security/crypto.py",
        "from cryptography.fernet import Fernet\nimport httpx\n\n\ndef seal(key, data):\n    return Fernet(key).encrypt(data)\n",
    )]);
    let tabled: BTreeSet<String> = ["cryptography.fernet".to_string()].into();
    let found = check_imports(
        &files,
        &Holding {
            hold: Imports::Places,
            lock: None,
            requirements: &[],
            left: &Left::default(),
            folder: None,
            read: &|_| None,
            tabled: &tabled,
        },
    );
    assert_eq!(
        said(&found),
        [format!(
            "app/security/crypto.py:2 httpx unrecorded: {PACKAGE_IMPORTS}"
        )]
    );
}
