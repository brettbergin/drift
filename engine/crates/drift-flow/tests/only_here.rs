//! Only Here: a requirement that the calls of a mark are made only in
//! the places it lists. Each call outside them breaks it, at the call,
//! whatever reaches it: it is about where calls are, not about paths.

mod common;

use common::{PYTHON, read_with, reader};
use drift_flow::{Bounds, Breaks, Catalog, Catalogs, File, Project, Reader, Requirement, check};

/// The test catalog, with a mark of a cipher.
fn catalog() -> String {
    format!(
        "{PYTHON}{}",
        r#"
[[mark]]
name = "Cipher"
kind = "cipher"
symbols = ["Fernet", "AES.new"]
"#
    )
}

fn files(sources: &[(&str, &str)]) -> Vec<File> {
    let reader = reader("python", &catalog());
    sources
        .iter()
        .map(|(path, source)| File {
            path: (*path).to_string(),
            family: "python".to_string(),
            facts: read_with(&reader, "python", source),
        })
        .collect()
}

fn only(calls: &str, only_in: &[&str]) -> Requirement {
    Requirement {
        name: "One way to encrypt".to_string(),
        calls: Some(calls.to_string()),
        only_in: only_in.iter().map(|place| (*place).to_string()).collect(),
        ..Requirement::default()
    }
}

/// What breaks `requirement` in `sources`: each as its file, its line
/// from 1, and what is said there.
fn broken(sources: &[(&str, &str)], requirement: &Requirement) -> Vec<String> {
    check(
        &files(sources),
        std::slice::from_ref(requirement),
        &Bounds::default(),
        &[],
    )
    .broken
    .iter()
    .map(|broken| {
        let (file, at) = broken.at();
        format!("{file}:{} {}", at.line + 1, broken.said())
    })
    .collect()
}

const CRYPTO: &str = "\
from cryptography.fernet import Fernet

def encrypt(key, data):
    return Fernet(key).encrypt(data)

class Vault:
    def seal(self, key, data):
        return AES.new(key).encrypt(data)

    def other(self, key):
        return AES.new(key)
";

const BILLING: &str = "\
def export(key, rows):
    # A fifth way to encrypt.
    sealed = Fernet(key).encrypt(rows)
    return sealed
";

#[test]
fn a_call_outside_the_places_listed_breaks_it_at_the_call() {
    assert_eq!(
        broken(
            &[
                ("app/security/crypto.py", CRYPTO),
                ("app/billing/export.py", BILLING)
            ],
            &only("cipher", &["app/security/crypto.py"])
        ),
        [
            "app/billing/export.py:3 One way to encrypt: Fernet is called here, outside \
          app/security/crypto.py"
        ]
    );
}

#[test]
fn what_it_says_is_its_message_if_it_has_one() {
    let requirement = Requirement {
        message: Some("encrypt with app.security.crypto.encrypt".to_string()),
        ..only("Cipher", &["app/security/crypto.py"])
    };
    assert_eq!(
        broken(&[("app/billing/export.py", BILLING)], &requirement),
        ["app/billing/export.py:3 One way to encrypt: encrypt with app.security.crypto.encrypt"]
    );
}

#[test]
fn a_call_where_it_may_be_is_fine() {
    assert!(
        broken(
            &[("app/security/crypto.py", CRYPTO)],
            &only("cipher", &["app/security/crypto.py"])
        )
        .is_empty()
    );
    // A folder names all that is in it, and a glob what it matches.
    assert!(
        broken(
            &[("app/security/crypto.py", CRYPTO)],
            &only("cipher", &["app/security"])
        )
        .is_empty()
    );
    assert!(
        broken(
            &[
                ("app/security/crypto.py", CRYPTO),
                ("app/billing/export.py", BILLING)
            ],
            &only("*", &["app/**/*.py"])
        )
        .is_empty()
    );
    assert_eq!(
        broken(
            &[
                ("app/security/crypto.py", CRYPTO),
                ("app/billing/export.py", BILLING)
            ],
            &only("cipher", &["app/*/crypto.py"])
        )
        .len(),
        1
    );
}

#[test]
fn a_function_named_is_a_place_and_the_rest_of_its_file_is_not() {
    let broken = broken(
        &[("app/security/crypto.py", CRYPTO)],
        &only(
            "cipher",
            &[
                "app/security/crypto.py::encrypt",
                "app/**/crypto.py::Vault.seal",
            ],
        ),
    );
    assert_eq!(
        broken,
        [
            "app/security/crypto.py:11 One way to encrypt: AES.new is called here, outside \
          app/security/crypto.py::encrypt and app/**/crypto.py::Vault.seal"
        ]
    );
    // A method is known by what it is written in: another class's
    // `seal` is not this one.
    assert_eq!(
        self::broken(
            &[("app/security/crypto.py", CRYPTO)],
            &only("cipher", &["app/security/crypto.py::Safe.seal"]),
        )
        .len(),
        3
    );
    assert_eq!(
        self::broken(
            &[("app/security/crypto.py", CRYPTO)],
            &only("cipher", &["app/security/crypto.py::seal"]),
        )
        .len(),
        2
    );
}

#[test]
fn a_break_is_known_by_its_fingerprint_while_lines_move() {
    let fingerprints = |billing: &str| -> Vec<String> {
        check(
            &files(&[("app/billing/export.py", billing)]),
            &[only("cipher", &["app/security/crypto.py"])],
            &Bounds::default(),
            &[],
        )
        .broken
        .into_iter()
        .map(|broken| broken.fingerprint)
        .collect()
    };
    let before = fingerprints(BILLING);
    let moved = fingerprints(&format!("import os\n\n\n{BILLING}"));
    assert_eq!(before.len(), 1);
    assert_eq!(before, moved);
    assert_eq!(before[0].len(), 16);
    // Another function is another break.
    let renamed = fingerprints(&BILLING.replace("def export", "def export_all"));
    assert_ne!(before, renamed);
    // Two calls in one function are two breaks, each its own.
    let twice = fingerprints(&BILLING.replace(
        "    return sealed",
        "    again = Fernet(key).encrypt(rows)\n    return sealed",
    ));
    assert_eq!(twice.len(), 2);
    assert_ne!(twice[0], twice[1]);
    assert_eq!(twice[0], before[0]);
}

#[test]
fn a_path_break_has_a_fingerprint_of_the_requirement_and_the_path() {
    let app = "\
def search():
    q = request.args.get('q')
    cursor.execute(q)
";
    let requirement = |name: &str| Requirement {
        name: name.to_string(),
        from: "request".to_string(),
        to: "sql".to_string(),
        ..Requirement::default()
    };
    let found = check(
        &files(&[("app.py", app)]),
        &[requirement("one"), requirement("two")],
        &Bounds::default(),
        &[],
    );
    assert_eq!(found.broken.len(), 2);
    assert!(matches!(found.broken[0].breaks, Breaks::Path(_)));
    assert_ne!(found.broken[0].fingerprint, found.broken[1].fingerprint);
    let moved = check(
        &files(&[("app.py", &format!("\n\n{app}"))]),
        &[requirement("one")],
        &Bounds::default(),
        &[],
    );
    assert_eq!(moved.broken[0].fingerprint, found.broken[0].fingerprint);
}

#[test]
fn it_is_read_from_a_folders_file() {
    let project = Project::parse(
        r#"
[[require]]
name = "One way to encrypt"
calls = "cipher"
only_in = ["app/security/crypto.py", "app/legacy.py::seal"]
message = "use app.security.crypto"
"#,
    )
    .expect("it reads");
    assert_eq!(
        project.requirements(),
        [Requirement {
            name: "One way to encrypt".to_string(),
            message: Some("use app.security.crypto".to_string()),
            calls: Some("cipher".to_string()),
            only_in: vec![
                "app/security/crypto.py".to_string(),
                "app/legacy.py::seal".to_string()
            ],
            ..Requirement::default()
        }]
    );
}

#[test]
fn what_cannot_mean_anything_is_refused() {
    let wrong = |body: &str| {
        Project::parse(&format!("[[require]]\nname = \"r\"\n{body}")).expect_err("it is refused")
    };
    let said = wrong("calls = \"cipher\"\nonly_in = [\"a.py\"]\nfrom = \"request\"");
    assert!(said.contains("calls") && said.contains("from"), "{said}");
    let said = wrong("calls = \"cipher\"\nonly_in = [\"a.py\"]\nthrough = \"auth\"");
    assert!(said.contains("goes alone"), "{said}");
    let said = wrong("calls = \"cipher\"\nonly_in = []");
    assert!(said.contains("only_in"), "{said}");
    let said = wrong("calls = \"cipher\"");
    assert!(said.contains("only_in"), "{said}");
    let said = wrong("calls = \"\"\nonly_in = [\"a.py\"]");
    assert!(said.contains("empty"), "{said}");
    let said = wrong("calls = \"cipher\"\nonly_in = [\"a.py::\"]");
    assert!(said.contains("names no place"), "{said}");
    let said = wrong("from = \"request\"\nto = \"sql\"\nonly_in = [\"a.py\"]");
    assert!(said.contains("only_in and no calls"), "{said}");
    let said = wrong("calls = \"cipher\"\nonly_in = [\"a.py\"]\nby = \"value\"");
    assert!(said.contains("goes alone"), "{said}");
    // No `from` at all is every call of the sink; one written empty is
    // a slip, and so is no sink.
    let said = wrong("from = \"\"\nto = \"sql\"");
    assert!(said.contains("no source"), "{said}");
    let said = wrong("from = \"request\"");
    assert!(said.contains("no sink"), "{said}");
}

#[test]
fn calls_of_what_no_mark_is_is_said() {
    let catalog = Catalog::parse(&catalog()).expect("it reads");
    assert!(only("cipher", &["a.py"]).unknown(&[&catalog]).is_empty());
    assert!(only("Cipher", &["a.py"]).unknown(&[&catalog]).is_empty());
    let said = only("cypher", &["a.py"]).unknown(&[&catalog]);
    assert_eq!(said.len(), 1);
    assert!(said[0].contains("\"cypher\"") && said[0].contains("no mark"));
}

/// The file a test of `pack`'s families is written in.
fn file_of(pack: &str) -> &'static str {
    match pack {
        "python" => "app/f.py",
        "javascript" => "app/f.js",
        "typescript" => "app/f.ts",
        "tsx" => "app/f.tsx",
        "go" => "app/f.go",
        "rust" => "app/src/main.rs",
        "ruby" => "app/f.rb",
        other => panic!("no file for {other}"),
    }
}

/// The marks of `source`, in `pack`'s language, as the engine makes
/// them with `packages` installed beside it and what drift read of them
/// confirmed by a person (`common::installed_confirmed`): the packs'
/// own (`deserialize`), and the families, made of the calls that carry
/// their capabilities. Each is its kind and its line from 1; the kind
/// of a mark that does not hold, which is said and never blocks (a
/// method of a value of a type drift does not know, matched by its
/// name alone), ends with `?`.
fn families_in(pack: &str, source: &str, packages: &[(&str, &str)]) -> Vec<(String, u32)> {
    marks_in(pack, source, packages, true)
}

/// As [`families_in`], with what drift read of the packages confirmed
/// where `confirmed` says, and otherwise read where they are installed.
fn marks_in(
    pack: &str,
    source: &str,
    packages: &[(&str, &str)],
    confirmed: bool,
) -> Vec<(String, u32)> {
    let file = file_of(pack);
    let mut written = vec![(file, source)];
    written.extend_from_slice(packages);
    let name = format!("only-here-{pack}");
    let files = if confirmed {
        common::installed_confirmed(&name, &written)
    } else {
        common::installed(&name, &written)
    };
    let path = file.strip_prefix("app/").expect("under app");
    files
        .iter()
        .find(|read| read.path == path)
        .unwrap_or_else(|| panic!("{path} is not read"))
        .facts
        .marks
        .iter()
        .map(|site| {
            let holds = site.derived.as_ref().is_none_or(|derived| derived.holds);
            let kind = if holds {
                site.kind.clone()
            } else {
                format!("{}?", site.kind)
            };
            (kind, site.at.line + 1)
        })
        .collect()
}

/// Each line of `source` that ends with `# kind` or `// kind` is to be
/// found as that family (`kind?`: found and not holding), and every
/// other line is to be found as none.
fn holds(pack: &str, source: &str, comment: &str) {
    holds_with(pack, source, comment, &[]);
}

/// As [`holds`], with `packages` installed beside the file.
fn holds_with(pack: &str, source: &str, comment: &str, packages: &[(&str, &str)]) {
    let wanted: Vec<(String, u32)> = source
        .lines()
        .enumerate()
        .filter_map(|(at, line)| {
            let (_, kind) = line.rsplit_once(comment)?;
            let kind = kind.trim();
            (!kind.is_empty() && !kind.contains(' '))
                .then(|| (kind.to_string(), u32::try_from(at).unwrap_or(0) + 1))
        })
        .collect();
    let mut found = families_in(pack, source, packages);
    found.sort_by_key(|(kind, line)| (*line, kind.clone()));
    assert_eq!(found, wanted, "{pack}");
}

/// Python packages installed for the families' tests, each a sketch
/// of what the real one does at the runtime's edge: what it does
/// there, and not its name, is what makes a call of it a family's.
const PYTHON_PACKAGES: &[(&str, &str)] = &[
    (
        "app/.drift/flow.toml",
        "[dependencies]\npython = [\"../site-packages\"]\n",
    ),
    (
        "site-packages/requests-2.32.0.dist-info/METADATA",
        "Metadata-Version: 2.1\nName: requests\nVersion: 2.32.0\n",
    ),
    (
        "site-packages/requests/__init__.py",
        "from requests.api import get\n",
    ),
    (
        "site-packages/requests/api.py",
        "import http.client\n\n\ndef get(url):\n    return http.client.HTTPSConnection(url)\n",
    ),
    (
        "site-packages/httpx-0.27.2.dist-info/METADATA",
        "Metadata-Version: 2.1\nName: httpx\nVersion: 0.27.2\n",
    ),
    (
        "site-packages/httpx/__init__.py",
        "import http.client\n\n\ndef AsyncClient():\n    return http.client.HTTPSConnection('host')\n",
    ),
    (
        "site-packages/aiohttp-3.9.0.dist-info/METADATA",
        "Metadata-Version: 2.1\nName: aiohttp\nVersion: 3.9.0\n",
    ),
    (
        "site-packages/aiohttp/__init__.py",
        "import http.client\n\n\ndef ClientSession():\n    return http.client.HTTPConnection('host')\n",
    ),
    (
        "site-packages/PyJWT-2.8.0.dist-info/METADATA",
        "Metadata-Version: 2.1\nName: PyJWT\nVersion: 2.8.0\n",
    ),
    ("site-packages/PyJWT-2.8.0.dist-info/top_level.txt", "jwt\n"),
    (
        "site-packages/jwt/__init__.py",
        "import hmac\n\n\ndef encode(claims, key):\n    return hmac.new(key, claims, 'sha256')\n\n\ndef decode(token, key):\n    return hmac.digest(key, token, 'sha256')\n",
    ),
    (
        "site-packages/itsdangerous-2.1.0.dist-info/METADATA",
        "Metadata-Version: 2.1\nName: itsdangerous\nVersion: 2.1.0\n",
    ),
    (
        "site-packages/itsdangerous/__init__.py",
        "import hmac\n\n\ndef URLSafeTimedSerializer(key):\n    return hmac.new(key, b'', 'sha1')\n",
    ),
    (
        "site-packages/Werkzeug-3.0.0.dist-info/METADATA",
        "Metadata-Version: 2.1\nName: Werkzeug\nVersion: 3.0.0\n",
    ),
    (
        "site-packages/Werkzeug-3.0.0.dist-info/top_level.txt",
        "werkzeug\n",
    ),
    ("site-packages/werkzeug/__init__.py", ""),
    (
        "site-packages/werkzeug/security.py",
        "import hashlib\n\n\ndef generate_password_hash(password):\n    return hashlib.scrypt(password, salt=b'', n=2, r=8, p=1)\n",
    ),
];

#[test]
fn a_family_call_through_a_package_holds_only_once_a_person_confirms_it() {
    // The runtime's own door holds as it is; a call of a package holds
    // once a person confirmed what drift read of it, and until then is
    // said and never blocks.
    let source = "import hashlib\nimport requests\n\n\ndef f(url):\n    hashlib.sha256(b\"\")\n    return requests.get(url)\n";
    let found = |confirmed| {
        let mut found = marks_in("python", source, PYTHON_PACKAGES, confirmed);
        found.sort_by_key(|(kind, line)| (*line, kind.clone()));
        found
    };
    assert_eq!(
        found(false),
        [("hash".to_string(), 6), ("http-client?".to_string(), 7)]
    );
    assert_eq!(
        found(true),
        [("hash".to_string(), 6), ("http-client".to_string(), 7)]
    );
}

#[test]
fn the_python_families_find_the_libraries_and_not_lookalikes() {
    // What a call does decides, not its name: the runtime's doors and
    // the compiled packages the table names by their imports, the
    // packages written in Python as they are installed. `hmac` signs
    // (`crypto.sign`), so it is `token`, where the list said `hash`.
    holds_with(
        "python",
        "\
import bcrypt
import hashlib
import hmac
import os
import random
import secrets
import sqlite3
import subprocess
import urllib.request

import aiohttp
import httpx
import jwt
import nacl.secret
import psycopg2
import requests
from argon2 import PasswordHasher
from Crypto.Cipher import AES
from cryptography.fernet import Fernet
from cryptography.hazmat.primitives.ciphers.aead import AESGCM
from itsdangerous import URLSafeTimedSerializer
from werkzeug.security import generate_password_hash

def f(key, data, pw, url, cmd, blob):
    Fernet(key) # cipher
    AES.new(key, AES.MODE_GCM) # cipher
    AESGCM(key) # cipher
    nacl.secret.SecretBox(key) # cipher
    bcrypt.hashpw(pw, salt) # password-hash
    hashlib.pbkdf2_hmac('sha256', pw, salt, 1000) # password-hash
    generate_password_hash(pw) # password-hash
    PasswordHasher() # password-hash
    hashlib.sha256(data) # hash
    hashlib.md5(data).hexdigest() # hash
    hashlib.new('sha1', data) # hash
    hashlib.blake2b(data) # hash
    hmac.new(key, data, 'sha256') # token
    hmac.digest(key, data, 'sha256') # token
    jwt.encode(claims, key) # token
    jwt.decode(token, key) # token
    URLSafeTimedSerializer(key) # token
    secrets.token_hex(16) # random
    os.urandom(16) # random
    random.randint(1, 6) # random
    sqlite3.connect(path) # sql-connect
    psycopg2.connect(url) # sql-connect
    requests.get(url) # http-client
    httpx.AsyncClient() # http-client
    urllib.request.urlopen(url) # http-client
    aiohttp.ClientSession() # http-client
    subprocess.run(cmd) # subprocess
    os.system(cmd) # subprocess
    os.popen(cmd) # subprocess
    pickle.loads(blob) # deserialize
    yaml.load(blob) # deserialize
    marshal.loads(blob) # deserialize
    my_obj.encrypt(data)
    self.cipher.encrypt(data)
    encrypt(data)
    hash_password(pw)
    token.encode()
    random_name()
    connect(url)
    db.connect()
    session.get(url)
    get(url)
    run(cmd)
    json.loads(blob)
    yaml.safe_load(blob)
    sha256(data)
    md5(data)
    digest(key, data)
    self.hasher.sha256(data)
    hmac.compare_digest(a, b)
    hash(data)
    zlib.crc32(data)
",
        "#",
        PYTHON_PACKAGES,
    );
}

/// JavaScript packages installed for the families' tests, sketches
/// of what the real ones do at the runtime's edge.
const JAVASCRIPT_PACKAGES: &[(&str, &str)] = &[
    (
        "app/node_modules/axios/package.json",
        "{\"name\": \"axios\", \"version\": \"1.6.0\", \"main\": \"index.js\"}\n",
    ),
    (
        "app/node_modules/axios/index.js",
        "const https = require('https');\n\nexports.get = function get(url) {\n  return https.request(url);\n};\n",
    ),
    (
        "app/node_modules/jsonwebtoken/package.json",
        "{\"name\": \"jsonwebtoken\", \"version\": \"9.0.0\", \"main\": \"index.js\"}\n",
    ),
    (
        "app/node_modules/jsonwebtoken/index.js",
        "const crypto = require('crypto');\n\nexports.sign = function sign(claims, key) {\n  return crypto.createSign('RSA-SHA256');\n};\n\nexports.verify = function verify(token, key) {\n  return crypto.createVerify('RSA-SHA256');\n};\n\nexports.decode = function decode(token) {\n  return crypto.createVerify('RSA-SHA256');\n};\n",
    ),
];

#[test]
fn the_javascript_families_find_the_libraries_and_not_lookalikes() {
    // Node's own doors and the compiled packages the table names, by
    // their imports, and packages written in JavaScript as they are
    // installed. A library that does its work in JavaScript itself
    // (crypto-js) reaches no door, and a database driver written in
    // JavaScript (pg, mysql, Sequelize over them) reaches a socket,
    // which is other network: neither is a family's any more, and the
    // database is found at the drivers that are compiled.
    let source = "\
import crypto from 'crypto';
import https from 'https';
import child_process, { execSync } from 'child_process';
import bcrypt from 'bcrypt';
import argon2 from 'argon2';
import Database from 'better-sqlite3';
import sqlite3 from 'sqlite3';
import axios from 'axios';
import jwt from 'jsonwebtoken';
function f(key, iv, pw, url, cmd, blob) {
  crypto.createCipheriv('aes-256-gcm', key, iv); // cipher
  crypto.subtle.encrypt(alg, key, data); // cipher
  bcrypt.hash(pw, 10); // password-hash
  crypto.scryptSync(pw, salt, 64); // password-hash
  argon2.hash(pw); // password-hash
  crypto.createHash('sha256').update(blob).digest('hex'); // hash
  crypto.createHmac('sha256', key); // hash
  crypto.subtle.digest('SHA-256', blob); // hash
  jwt.sign(claims, key); // token
  jwt.verify(token, key); // token
  crypto.randomBytes(16); // random
  Math.random(); // random
  new Database(path); // sql-connect
  new sqlite3.Database(path); // sql-connect
  axios.get(url); // http-client
  fetch(url); // http-client
  https.request(url); // http-client
  child_process.exec(cmd); // subprocess
  execSync(cmd); // subprocess
  serialize.unserialize(blob); // deserialize
  CryptoJS.AES.encrypt(data, key);
  CryptoJS.SHA256(blob);
  myObj.encrypt(data);
  this.cipher.encrypt(data);
  user.hash();
  token.sign();
  db.connect();
  api.get(url);
  regex.exec(text);
  JSON.parse(blob);
  random();
  createHash('sha256');
  createHmac('sha256', key);
  hasher.createHash('sha256');
  store.hash(key);
  sum.digest('hex');
}
";
    holds_with("javascript", source, "//", JAVASCRIPT_PACKAGES);
    holds_with("typescript", source, "//", JAVASCRIPT_PACKAGES);
    holds_with("tsx", source, "//", JAVASCRIPT_PACKAGES);
}

#[test]
fn the_go_families_find_the_libraries_and_not_lookalikes() {
    // The standard library's doors by the file's imports, and a module
    // written in Go (golang-jwt) as the module cache has it. What does
    // its work in Go itself (x/crypto's bcrypt, argon2 and chacha20poly1305)
    // reaches no door; pgx reaches a socket, which is other network;
    // and `http.NewRequest` sends nothing: none is a family's now.
    holds_with(
        "go",
        "\
package main

import (
	\"crypto/aes\"
	\"crypto/cipher\"
	\"crypto/hmac\"
	\"crypto/md5\"
	\"crypto/pbkdf2\"
	\"crypto/rand\"
	\"crypto/sha1\"
	\"crypto/sha256\"
	\"crypto/sha512\"
	\"database/sql\"
	mrand \"math/rand\"
	\"net/http\"
	\"os/exec\"

	\"github.com/golang-jwt/jwt/v5\"
)

func f(key []byte, pw []byte, url string) {
	aes.NewCipher(key) // cipher
	cipher.NewGCM(block) // cipher
	pbkdf2.Key(sha256.New, string(pw), salt, 4096, 32) // password-hash
	md5.Sum(data) // hash
	md5.New() // hash
	sha1.New() // hash
	sha256.Sum256(data) // hash
	sha256.New() // hash
	sha512.Sum512(data) // hash
	hmac.New(sha256.New, key) // hash
	jwt.NewWithClaims(method, claims) // token
	jwt.Parse(token, keyFunc) // token
	rand.Read(buf) // random
	mrand.Intn(6) // random
	sql.Open(\"postgres\", url) // sql-connect
	sql.OpenDB(connector) // sql-connect
	http.Get(url) // http-client
	http.Post(url, \"text/plain\", nil) // http-client
	exec.Command(\"ls\") // subprocess
	http.NewRequest(\"GET\", url, nil)
	v.Encrypt(data)
	s.Seal(data)
	user.Hash()
	db.Open()
	client.Get(url) // http-client?
	cmd.Run() // subprocess?
	strings.NewReader(url)
	h.Sum(nil)
	hasher.New()
	fnv.New32a()
	hmac.Equal(a, b)
	checksum.Sum256(data)
}
",
        "//",
        &[
            (
                "app/go.mod",
                "module example.com/app\n\ngo 1.24\n\nrequire github.com/golang-jwt/jwt/v5 v5.2.0\n",
            ),
            (
                "app/.drift/flow.toml",
                "[dependencies]\ngo = [\"../gomod\"]\n",
            ),
            (
                "gomod/github.com/golang-jwt/jwt/v5@v5.2.0/go.mod",
                "module github.com/golang-jwt/jwt/v5\n\ngo 1.21\n",
            ),
            (
                "gomod/github.com/golang-jwt/jwt/v5@v5.2.0/token.go",
                "package jwt\n\nimport (\n\t\"crypto\"\n\t\"crypto/rsa\"\n)\n\n// NewWithClaims makes a token and signs it.\nfunc NewWithClaims(method any, claims any) []byte {\n\tsigned, _ := rsa.SignPKCS1v15(nil, nil, crypto.SHA256, nil)\n\treturn signed\n}\n\n// Parse checks a token's signature.\nfunc Parse(token string, keyFunc any) error {\n\treturn rsa.VerifyPKCS1v15(nil, crypto.SHA256, nil, nil)\n}\n",
            ),
        ],
    );
}

#[test]
fn the_rust_families_find_the_libraries_and_not_lookalikes() {
    // std has no cipher, digest, randomness, HTTP or database: a Rust
    // program's are crates. The compiled ones the table names (ring,
    // openssl, rusqlite) are doors by the path written; one written in
    // Rust is read where cargo put it (jsonwebtoken, rand). Crypto
    // written in Rust itself (RustCrypto's aes-gcm, sha2, hmac, argon2,
    // bcrypt) reaches no door, and an HTTP client (reqwest) or a
    // driver written in Rust (sqlx) reaches only a socket, which is
    // other network: none of those is a family's now, and Rust has no
    // `http-client` left.
    holds_with(
        "rust",
        "\
use openssl::symm::Cipher;
use ring::{aead, hmac, pbkdf2};
use rusqlite::Connection;
use std::process::Command;
fn f() {
    aead::UnboundKey::new(&aead::AES_256_GCM, &key); // cipher
    Cipher::aes_256_cbc(); // cipher
    pbkdf2::derive(alg, iterations, &salt, pw, &mut out); // password-hash
    openssl::pkcs5::pbkdf2_hmac(pw, &salt, 10_000, md, &mut out); // password-hash
    ring::digest::digest(&ring::digest::SHA256, &data); // hash
    openssl::sha::sha256(&data); // hash
    hmac::sign(&key, &data); // hash
    jsonwebtoken::encode(&header, &claims, &key); // token
    jsonwebtoken::decode::<Claims>(&token, &key, &validation); // token
    rand::thread_rng(); // random
    ring::rand::SystemRandom::new(); // random
    rusqlite::Connection::open(path); // sql-connect
    Connection::open_in_memory(); // sql-connect
    std::process::Command::new(\"ls\"); // subprocess
    Command::new(\"ls\").arg(\"-l\").output(); // subprocess
    clap::Command::new(\"app\").arg(arg).get_matches();
    Aes256Gcm::new(&key);
    Sha256::digest(&data);
    Argon2::default();
    reqwest::get(url);
    vault.encrypt(&data);
    user.hash();
    token.encode();
    db.connect();
    client.get(url);
    Client::new();
    rng.gen::<u8>();
    hasher.update(&data);
    hasher.finalize();
    DefaultHasher::new();
    HmacSha256::new_from_slice(&key);
    map.hash(&mut state);
    Digest::new();
}
",
        "//",
        &[
            (
                "app/Cargo.toml",
                "[package]\nname = \"app\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\n[dependencies]\njsonwebtoken = \"9\"\nrand = \"0.8\"\n",
            ),
            (
                "app/.drift/flow.toml",
                "[dependencies]\nrust = [\"../cargo/registry/src/index.example-1\"]\n",
            ),
            (
                "cargo/registry/src/index.example-1/jsonwebtoken-9.2.0/Cargo.toml",
                "[package]\nname = \"jsonwebtoken\"\nversion = \"9.2.0\"\nedition = \"2021\"\n\n[dependencies]\nring = \"0.17\"\n",
            ),
            (
                "cargo/registry/src/index.example-1/jsonwebtoken-9.2.0/src/lib.rs",
                "use ring::signature;\n\npub fn encode<H, C, K>(header: &H, claims: &C, key: &K) -> Vec<u8> {\n    signature::RsaKeyPair::from_pkcs8(&[]).sign()\n}\n\npub fn decode<C>(token: &str, key: &[u8], validation: &[u8]) -> bool {\n    signature::UnparsedPublicKey::new(&signature::RSA_PKCS1_2048_8192_SHA256, key).verify()\n}\n",
            ),
            (
                "cargo/registry/src/index.example-1/rand-0.8.5/Cargo.toml",
                "[package]\nname = \"rand\"\nversion = \"0.8.5\"\nedition = \"2021\"\n\n[dependencies]\nlibc = \"0.2\"\n",
            ),
            (
                "cargo/registry/src/index.example-1/rand-0.8.5/src/lib.rs",
                "pub struct ThreadRng;\n\npub fn thread_rng() -> ThreadRng {\n    let mut seed = [0u8; 32];\n    unsafe { libc::getrandom(seed.as_mut_ptr().cast(), seed.len(), 0) };\n    ThreadRng\n}\n",
            ),
        ],
    );
}

/// Gems installed for the Ruby families' tests, under the folder's
/// `vendor/bundle` as bundler leaves them: sketches of what the real
/// ones do at Ruby's edge (JWT and JOSE make or read a key, Faraday's
/// adapter is Net::HTTP, ActiveSupport's MessageEncryptor makes an
/// OpenSSL cipher and its MessageVerifier an HMAC, Devise hashes with
/// BCrypt), each with a method or two that reaches nothing.
const RUBY_GEMS: &[(&str, &str)] = &[
    (
        "app/Gemfile.lock",
        "GEM\n  remote: https://rubygems.org/\n  specs:\n    activerecord (7.1.0)\n    activesupport (7.1.0)\n    devise (4.9.0)\n    devise-pbkdf2-encryptable (0.0.3)\n    encryptor (3.0.0)\n    faraday (2.9.0)\n    httpclient (2.8.3)\n    jose (1.2.0)\n    json-jwt (1.16.0)\n    jwt (2.7.0)\n    lockbox (1.3.0)\n    rest-client (2.1.0)\n    typhoeus (1.4.1)\n\nPLATFORMS\n  ruby\n\nDEPENDENCIES\n  activerecord\n  activesupport\n  devise\n  devise-pbkdf2-encryptable\n  encryptor\n  faraday\n  httpclient\n  jose\n  json-jwt\n  jwt\n  lockbox\n  rest-client\n  typhoeus\n\nBUNDLED WITH\n   2.5.0\n",
    ),
    (
        "app/vendor/bundle/ruby/3.3.0/gems/activerecord-7.1.0/lib/active_record.rb",
        "require \"openssl\"\n\nmodule ActiveRecord\n  module Encryption\n    def self.encryptor\n      Encryptor.new\n    end\n\n    def self.config\n      @config\n    end\n\n    class Encryptor\n      def self.new\n        OpenSSL::Cipher.new(\"aes-256-gcm\")\n      end\n    end\n\n    class Key\n      def initialize(secret)\n        @secret = secret\n      end\n    end\n  end\nend\n",
    ),
    (
        "app/vendor/bundle/ruby/3.3.0/gems/activesupport-7.1.0/lib/active_support.rb",
        "require \"openssl\"\n\nmodule ActiveSupport\n  class MessageEncryptor\n    def self.new(secret, cipher: \"aes-256-gcm\")\n      OpenSSL::Cipher.new(cipher)\n    end\n\n    def self.key_len(cipher)\n      32\n    end\n  end\n\n  class EncryptedFile\n    def self.new(content_path:, key_path:)\n      MessageEncryptor.new(key_path)\n    end\n  end\n\n  class MessageVerifier\n    def self.new(secret)\n      OpenSSL::HMAC.new(secret, \"SHA256\")\n    end\n  end\n\n  module Digest\n    def self.hexdigest(data)\n      OpenSSL::Digest.hexdigest(\"SHA256\", data)\n    end\n\n    def self.hash_digest_class\n      OpenSSL::Digest::SHA256\n    end\n  end\nend\n",
    ),
    (
        "app/vendor/bundle/ruby/3.3.0/gems/devise-4.9.0/lib/devise.rb",
        "require \"bcrypt\"\n\nmodule Devise\n  def self.friendly_token\n    \"token\"\n  end\n\n  module Encryptor\n    def self.digest(klass, password)\n      BCrypt::Password.create(password)\n    end\n\n    def self.compare(klass, hashed, password)\n      BCrypt::Password.new(hashed)\n    end\n  end\nend\n",
    ),
    (
        "app/vendor/bundle/ruby/3.3.0/gems/devise-pbkdf2-encryptable-0.0.3/lib/devise/pbkdf2_encryptable.rb",
        "require \"openssl\"\n\nmodule Devise\n  module Pbkdf2Encryptable\n    module Encryptors\n      class Pbkdf2Sha512\n        def self.digest(password, stretches, salt)\n          OpenSSL::PKCS5.pbkdf2_hmac(password, salt, stretches, 64, \"sha512\")\n        end\n\n        def self.compare(encrypted, password)\n          OpenSSL::PKCS5.pbkdf2_hmac(password, \"\", 20_000, 64, \"sha512\")\n        end\n\n        def self.split_digest(hash)\n          hash.split(\"$\")\n        end\n      end\n    end\n  end\nend\n",
    ),
    (
        "app/vendor/bundle/ruby/3.3.0/gems/encryptor-3.0.0/lib/encryptor.rb",
        "require \"openssl\"\n\nmodule Encryptor\n  def self.default_options\n    {}\n  end\n\n  def self.encrypt(*args)\n    crypt(:encrypt, *args)\n  end\n\n  def self.decrypt(*args)\n    crypt(:decrypt, *args)\n  end\n\n  def self.crypt(cipher_method, *args)\n    OpenSSL::Cipher.new(\"aes-256-gcm\")\n  end\nend\n",
    ),
    (
        "app/vendor/bundle/ruby/3.3.0/gems/faraday-2.9.0/lib/faraday.rb",
        "require \"net/http\"\n\nmodule Faraday\n  def self.new(url)\n    Net::HTTP.new(url)\n  end\nend\n",
    ),
    (
        "app/vendor/bundle/ruby/3.3.0/gems/httpclient-2.8.3/lib/httpclient.rb",
        "require \"net/http\"\n\nclass HTTPClient\n  def self.new\n    Net::HTTP.new(\"localhost\")\n  end\nend\n",
    ),
    (
        "app/vendor/bundle/ruby/3.3.0/gems/jose-1.2.0/lib/jose.rb",
        "require \"openssl\"\n\nmodule JOSE\n  class JWT\n    def self.sign(key, header, claims)\n      OpenSSL::PKey.read(key)\n    end\n  end\nend\n",
    ),
    (
        "app/vendor/bundle/ruby/3.3.0/gems/json-jwt-1.16.0/lib/json/jwt.rb",
        "require \"openssl\"\n\nmodule JSON\n  class JWT\n    def self.decode(input, key)\n      OpenSSL::PKey.read(key)\n    end\n  end\n\n  class JWK\n    def initialize(key)\n      @key = key\n    end\n  end\nend\n",
    ),
    (
        "app/vendor/bundle/ruby/3.3.0/gems/jwt-2.7.0/lib/jwt.rb",
        "require \"openssl\"\n\nmodule JWT\n  def self.encode(payload, key, algorithm = \"RS256\")\n    OpenSSL::PKey::RSA.new(key)\n  end\n\n  def self.decode(token, key, verify = true)\n    OpenSSL::PKey::RSA.new(key)\n  end\n\n  class JWK\n    def initialize(key)\n      @key = key\n    end\n  end\nend\n",
    ),
    (
        "app/vendor/bundle/ruby/3.3.0/gems/lockbox-1.3.0/lib/lockbox.rb",
        "require \"openssl\"\n\nclass Lockbox\n  def self.new(key:, encode: true)\n    OpenSSL::Cipher.new(\"aes-256-gcm\")\n  end\n\n  def self.master_key\n    @master_key\n  end\n\n  class DecryptionError < StandardError\n  end\nend\n",
    ),
    (
        "app/vendor/bundle/ruby/3.3.0/gems/rest-client-2.1.0/lib/restclient.rb",
        "require \"net/http\"\n\nmodule RestClient\n  class Request\n    def self.execute(args)\n      Net::HTTP.start(args[:url])\n    end\n  end\nend\n",
    ),
    (
        "app/vendor/bundle/ruby/3.3.0/gems/typhoeus-1.4.1/lib/typhoeus.rb",
        "require \"net/http\"\n\nmodule Typhoeus\n  def self.get(url)\n    Net::HTTP.get(URI(url))\n  end\n\n  class Request\n    def self.new(url)\n      Net::HTTP.new(url)\n    end\n  end\n\n  module Config\n    def self.verbose\n      false\n    end\n  end\nend\n",
    ),
];

#[test]
fn the_ruby_families_find_the_libraries_and_not_lookalikes() {
    // Ruby's own doors (OpenSSL, Digest, SecureRandom, Net::HTTP,
    // Kernel's), the compiled gems the table names (bcrypt, pg,
    // sqlite3), and gems written in Ruby (JWT, Faraday) as bundler
    // installed them.
    holds_with(
        "ruby",
        "\
def f(key, pw, url, cmd, blob)
  OpenSSL::Cipher.new('aes-256-gcm') # cipher
  OpenSSL::Cipher::AES.new(256, :GCM) # cipher
  BCrypt::Password.create(pw) # password-hash
  Digest::MD5.hexdigest(blob) # hash
  Digest::SHA1.digest(blob) # hash
  Digest::SHA256.new # hash
  Digest::SHA256.hexdigest(blob) # hash
  OpenSSL::HMAC.hexdigest('SHA256', key, blob) # hash
  OpenSSL::Digest.new('SHA256') # hash
  JWT.encode(payload, key) # token
  JWT.decode(token, key) # token
  SecureRandom.hex(16) # random
  rand(6) # random
  PG.connect(url) # sql-connect
  SQLite3::Database.new(path) # sql-connect
  Net::HTTP.get(URI(url)) # http-client
  Faraday.new(url) # http-client
  system(cmd) # subprocess
  `ls` # subprocess
  Open3.capture3(cmd) # subprocess
  Marshal.load(blob) # deserialize
  YAML.load(blob) # deserialize
  my_obj.encrypt(data)
  user.password.create(pw)
  token.encode
  conn.connect(url)
  client.get(url)
  obj.system(cmd)
  JSON.parse(blob)
  YAML.safe_load(blob)
  blob.hash
  sum.hexdigest
  Digest::MD5.name
  My::Digest.hexdigest(blob)
  OpenSSL::HMAC
end
",
        "#",
        RUBY_GEMS,
    );
}

#[test]
fn a_ruby_library_named_from_the_top_is_the_library() {
    // `::OpenSSL::Digest` is `OpenSSL::Digest` said from the top; a
    // name that only ends as a library's does is another's. Of the
    // gems too. ActiveRecord connects by the adapter's name, which is
    // data, so `establish_connection` is no family's now; PG's own
    // connection is.
    holds_with(
        "ruby",
        "\
def f(key, pw, url, cmd, blob)
  ::OpenSSL::Cipher.new('aes-256-gcm') # cipher
  ::Lockbox.new(key: key) # cipher
  ::BCrypt::Password.new(pw) # password-hash
  ::OpenSSL::Digest::SHA256.hexdigest(blob) # hash
  ::OpenSSL::Digest.new('SHA256') # hash
  ::OpenSSL::HMAC.hexdigest('SHA256', key, blob) # hash
  ::Digest::MD5.file(path) # hash
  ::SecureRandom.hex(16) # random
  ::Kernel.rand(6) # random
  ::PG.connect(url) # sql-connect
  ::Net::HTTP.start(host) # http-client
  ::Faraday.new(url) # http-client
  ::Open3.capture3(cmd) # subprocess
  ::Process.spawn(cmd) # subprocess
  ::Marshal.load(blob) # deserialize
  ::YAML.load(blob) # deserialize
  My::OpenSSL::Cipher.new('aes-256-gcm')
  Vault::Lockbox.new(key: key)
  Authn::TokenField::Digest.new(model)
  App::SecureRandom.hex(16)
  Clients::Faraday.new(url)
  Jobs::Open3.capture3(cmd)
  Store::Marshal.load(blob)
  ::Process.pid
  ::ActiveRecord::Base.establish_connection(url)
end
",
        "#",
        RUBY_GEMS,
    );
}

#[test]
fn the_ruby_ciphers_real_code_used_are_found_and_not_lookalikes() {
    // What GitLab encrypts with (docs/assertions-proof.md, Ruby
    // again): the encryptor gem, Rails' own encryption, Lockbox, each
    // read where it is installed, and RbNaCl, compiled. The table
    // names RbNaCl's `SimpleBox` too, which the list did not. It names
    // OpenSSL's cipher classes one by one, so the error class is none.
    holds_with(
        "ruby",
        "\
def f(key, iv, value, cipher)
  Encryptor.encrypt(value: value, key: key, iv: iv) # cipher
  Encryptor.decrypt(value: value, key: key, iv: iv) # cipher
  ::Encryptor.encrypt(value, key: key) # cipher
  ActiveSupport::MessageEncryptor.new(key, cipher: cipher) # cipher
  ActiveSupport::EncryptedFile.new(content_path: path, key_path: key) # cipher
  ActiveRecord::Encryption.encryptor # cipher
  ActiveRecord::Encryption::Encryptor.new # cipher
  Lockbox.new(key: key, encode: false) # cipher
  RbNaCl::SecretBox.new(key) # cipher
  RbNaCl::SimpleBox.from_secret_key(key) # cipher
  Devise::Encryptor.digest(User, value) # password-hash
  Gitlab::Encryptor.encrypt(value)
  My::Encryptor.decrypt(value)
  encryptor.encrypt(value)
  @encryptor.decrypt(value)
  Encryptor.default_options
  Encryptor.new(key)
  ActiveSupport::MessageEncryptor.key_len(cipher)
  ActiveSupport::MessageEncryptor::NullSerializer
  ActiveRecord::Encryption.config
  ActiveRecord::Encryption::Key.new(key)
  OpenSSL::Cipher::CipherError.new('bad decrypt')
  Lockbox.master_key
  Lockbox::DecryptionError.new
end
",
        "#",
        RUBY_GEMS,
    );
}

#[test]
fn the_ruby_libraries_two_rails_apps_used_are_found_and_not_lookalikes() {
    // GitLab and Discourse, read for what the pack missed: Devise's
    // password hashing, Oj where it makes objects, a YAML stream, and
    // the clients the pack did not name, the gems read where they are
    // installed. ActiveSupport's MessageVerifier makes an HMAC, which
    // Ruby's table says is a digest: `hash` now, where the list said
    // `token`. `Process.fork` starts a process, as the table says.
    // `Random.random_bytes` is not a door of Ruby's table, and is no
    // family's.
    holds_with(
        "ruby",
        "\
def f(pw, kept, url, blob, key, claims, seed)
  Devise::Encryptor.digest(User, pw) # password-hash
  Devise::Encryptor.compare(User, kept, pw) # password-hash
  Devise::Pbkdf2Encryptable::Encryptors::Pbkdf2Sha512.digest(pw, 20_000, salt) # password-hash
  Devise::Pbkdf2Encryptable::Encryptors::Pbkdf2Sha512.compare(kept, pw) # password-hash
  BCrypt::Engine.hash_secret(pw, salt) # password-hash
  ActiveSupport::Digest.hexdigest(blob) # hash
  JSON::JWT.decode(blob, key) # token
  JOSE::JWT.sign(key, header, claims) # token
  ActiveSupport::MessageVerifier.new(key) # hash
  Random.random_bytes(8)
  OpenSSL::Random.random_bytes(32) # random
  Random.new_seed # random
  Random.new(seed) # random
  Trilogy.new(host: url) # sql-connect
  Typhoeus.get(url) # http-client
  Typhoeus::Request.new(url) # http-client
  RestClient::Request.execute(method: :get, url: url) # http-client
  HTTPClient.new # http-client
  OpenURI.open_uri(url) # http-client
  Oj.load(blob) # deserialize
  Oj.load_file(path, symbol_keys: true) # deserialize
  Oj.object_load(blob) # deserialize
  YAML.load_stream(blob) # deserialize
  Oj.load(blob, mode: :strict)
  Oj.load(blob, mode: :rails, symbol_keys: true)
  Oj.load(blob, :mode => :compat)
  Oj.safe_load(blob)
  Oj.dump(blob)
  Oj.sc_parse(handler, blob)
  MultiJson.load(blob)
  JSON.parse(blob)
  YAML.safe_load_file(path)
  Devise::Encryptor.name
  Devise::Pbkdf2Encryptable::Encryptors::Pbkdf2Sha512.split_digest(kept)
  Pbkdf2.hash_password(pw, salt, 600_000)
  Devise.friendly_token
  BCrypt::Engine.cost
  ActiveSupport::Digest.hash_digest_class
  Digest::UUID.uuid_v5(namespace, blob)
  JWT::JWK.new(key)
  JSON::JWK.new(key)
  JSONWebToken::HMACToken.new(key)
  ActiveSupport::MessageVerifier::InvalidSignature
  Random.new_seed_for(seed)
  OpenSSL::Random.status?
  Process.fork # subprocess
  Process.pid
  Kernel.format('%d', 1)
  Kernel.sleep(1)
  Typhoeus::Config.verbose
  Gitlab::HTTP.get(url)
  Clients::HTTP.post(url)
  HTTP.get(url)
  Net::IMAP.new(url)
  Redis.new(url: url)
  Aws::S3::Client.new
  ApplicationRecord.connection
  ActiveRecord::Base.connection
end
",
        "#",
        RUBY_GEMS,
    );
}

#[test]
fn a_python_cipher_real_code_used_is_found_and_not_its_lookalike() {
    // sqlmap's RSA-OAEP. `PKCS1_v1_5` is a cipher in one module of
    // PyCryptodome and a signature in another: the module the file
    // imports it from says which, where the list could name neither.
    holds(
        "python",
        "\
import Crypto.Cipher.PKCS1_OAEP
from Crypto.Cipher import PKCS1_OAEP
from Crypto.Signature import PKCS1_v1_5

def f(key, blob):
    PKCS1_OAEP.new(key, hashAlgo=SHA256) # cipher
    Crypto.Cipher.PKCS1_OAEP.new(key) # cipher
    PKCS1_v1_5.new(key) # token
    PKCS1_OAEP.name
    oaep.new(key)
",
        "#",
    );
}

#[test]
fn a_pack_family_is_there_in_any_folder_without_a_mark_written() {
    // `calls = "cipher"` names a family in any folder: made of the
    // calls that carry its capability, or a pack's mark (`deserialize`).
    let languages = common::languages();
    let (catalogs, _) = Catalogs::load(languages.packs());
    let every: Vec<&Catalog> = catalogs
        .packs()
        .into_iter()
        .filter_map(|pack| catalogs.get(pack))
        .collect();
    for family in [
        "cipher",
        "password-hash",
        "hash",
        "token",
        "random",
        "sql-connect",
        "http-client",
        "subprocess",
        "deserialize",
    ] {
        assert!(
            only(family, &["a"]).unknown(&every).is_empty(),
            "no pack has {family}"
        );
    }
}

// A family's bare names, and whose they are (`src/own.rs`). The shapes
// are the ones real code had: a test file's own `exec` step runner, a
// vendored library's `var exec = uncurry(...)`, a method handed a
// `fetch` to run, and a component taking `fetch` out of its props.

#[test]
fn a_bare_name_the_file_makes_itself_is_not_the_librarys() {
    let source = "\
const exec = async (description, fn) => { await fn(); };
var randomBytes = uncurry(hex.bytes);
function steps() {
  exec('open the page', () => {});
  randomBytes(4);
}
class Coalesced {
  run(fetch, force) {
    this.current = fetch().finally(() => {});
  }
}
function List({ fetch, options }) {
  return fetch(options);
}
function Other(props) {
  const { fetch } = props;
  return fetch({});
}
const load = (url) => fetch(url); // http-client
function real(url) {
  return fetch(url); // http-client
}
class Store {
  async fetch(id) {
    return fetch('/api/' + id); // http-client
  }
}
class Client {
  fetch = async (path) => {
    return fetch(path); // http-client
  };
}
";
    holds("javascript", source, "//");
    holds("typescript", source, "//");
}

#[test]
fn a_bare_name_imported_from_a_file_beside_is_not_the_librarys() {
    holds(
        "javascript",
        "\
import { execSync } from './steps';
import { randomBytes } from 'node:crypto';
function f(cmd) {
  execSync(cmd);
  randomBytes(16); // random
}
",
        "//",
    );
    holds(
        "python",
        "\
from .net import urlopen
from cryptography.fernet import Fernet

def create_engine(url):
    return url

def f(url, key):
    urlopen(url)
    create_engine(url)
    Fernet(key) # cipher
",
        "#",
    );
    // The library's own, put under a name by an assignment, was the
    // library's by the list's name. A door is a call the file's
    // imports say is of it, and an assignment is no import: what the
    // name is bound to is not followed, so this is no family's now.
    holds(
        "python",
        "import urllib.request

try:
    urlopen = urllib.request.urlopen
except ImportError:
    urlopen = urllib2.urlopen

def f(url):
    urlopen(url)
",
        "#",
    );
}

#[test]
fn a_name_imported_from_a_library_is_the_librarys_whatever_it_is_called() {
    // Python's `hmac` signs (`crypto.sign`): `token`, where the list
    // said `hash`.
    holds_with(
        "javascript",
        "\
import JWT from 'jsonwebtoken';
import { exec } from 'node:child_process';
const { spawn: start } = require('child_process');
import { exec as step } from './steps';
import { createHash, createHmac as keyed } from 'node:crypto';
import { createHash as ours } from './digest';
function f(token, cmd, key) {
  JWT.decode(token); // token
  exec(cmd); // subprocess
  start(cmd); // subprocess
  step(cmd);
  createHash('sha256'); // hash
  keyed('sha256', key); // hash
  ours('sha256');
}
",
        "//",
        JAVASCRIPT_PACKAGES,
    );
    holds(
        "python",
        "\
import subprocess as sp
from subprocess import Popen
from hashlib import pbkdf2_hmac
from Crypto.Cipher import AES as A
from hashlib import sha256, md5 as fast
import hmac as mac

def g(data, key):
    sha256(data) # hash
    fast(data) # hash
    mac.new(key, data, 'sha256') # token

def f(cmd, pw, salt, key):
    sp.run(cmd) # subprocess
    Popen(cmd) # subprocess
    pbkdf2_hmac('sha256', pw, salt, 1000) # password-hash
    A.new(key, A.MODE_GCM) # cipher
",
        "#",
    );
}

#[test]
fn a_bare_exec_no_library_was_imported_as_is_not_a_subprocess() {
    holds(
        "javascript",
        "\
import { exec } from 'k6/execution';
function f(text) {
  exec(text);
}
",
        "//",
    );
}

#[test]
fn the_calls_real_code_made_that_were_missed_are_found() {
    // sqlmap's `urlopen` under a name of its own, and a key derivation
    // imported by its name. sqlmap takes urllib through six's `moves`,
    // which six makes by data, and Python 2's urllib2 is no module of
    // the runtime the table is of: neither is a family's now.
    holds(
        "python",
        "\
import urllib.request as _request
from hashlib import pbkdf2_hmac
from thirdparty.six.moves import urllib as _urllib

def f(req, url, pw, salt):
    _request.urlopen(req) # http-client
    pbkdf2_hmac('sha256', pw, salt, 1000) # password-hash
    _urllib.request.urlopen(req)
    urllib2.urlopen(url)
",
        "#",
    );
    // A request made and not yet sent (`Net::HTTP::Post.new`) is left
    // out of Ruby's table on purpose: what sends it is the door.
    holds_with(
        "ruby",
        "\
def f(uri, payload, key, token)
  ::JWT.encode(payload, key, 'RS256') # token
  ::JWT.decode(token, key) # token
  Net::HTTP.start(uri.host) # http-client
  Net::HTTP::Post.new(uri)
  Net::HTTP::Get.new(uri)
  Net::HTTPSuccess.new(uri)
end
",
        "#",
        RUBY_GEMS,
    );
}

#[test]
fn a_folders_own_mark_names_the_folders_own_function_where_it_is_defined() {
    // What a file makes itself is not a library's; a mark the folder
    // wrote means the folder's own `encrypt`, in the file that defines
    // it too.
    let project = Project::parse(
        "[[mark]]\nname = \"Field encryption\"\nkind = \"encrypt\"\nsymbols = [\"encrypt\"]\n",
    )
    .expect("it reads");
    let languages = common::languages();
    let (catalogs, problems) = Catalogs::load(languages.packs());
    assert!(problems.is_empty(), "{problems:?}");
    let catalog = project.over(
        catalogs.get("typescript").expect("a catalog").clone(),
        "typescript",
    );
    let mut languages = common::languages();
    let loaded = languages.get("typescript").expect("the pack loads");
    let (reader, problems) = Reader::new(&loaded, &catalog);
    assert!(problems.is_empty(), "{problems:?}");
    let source = "\
function encrypt(text: string) {
  return text;
}
export function set(model: Model, key: string, value: string) {
  model.setDataValue(key, encrypt(value));
}
";
    let found: Vec<(String, u32)> = read_with(&reader, "typescript", source)
        .marks
        .iter()
        .filter(|site| site.kind == "encrypt")
        .map(|site| (site.rule.clone(), site.at.line + 1))
        .collect();
    assert_eq!(found, [("Field encryption".to_string(), 5)]);
}
