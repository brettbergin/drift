//! Unclaimed packages: the census suggests a claim of a package whose
//! calls carry no capability but other network (a database driver
//! written in the language, which reaches only a socket), or none (a
//! cipher written in the language, which reaches no door), by what is
//! read of it and never by its name. And a claim, once written, holds:
//! a package that reaches no door is the capability where the folder
//! says so.

mod common;

use common::{Installed, installed_read};
use drift_flow::{
    Bounds, Left, Reaches, Unclaimed, capability_census_of, summaries, unclaimed_packages,
};

/// A database driver written in JavaScript: it opens a socket, and
/// queries over it.
const PG: &[(&str, &str)] = &[
    (
        "app/node_modules/pg/package.json",
        "{\"name\": \"pg\", \"version\": \"8.11.0\", \"main\": \"index.js\"}\n",
    ),
    (
        "app/node_modules/pg/index.js",
        "const net = require('net');\n\nclass Client {\n  connect(port) {\n    this.stream = net.connect(port);\n    return this.stream;\n  }\n\n  query(text) {\n    return this.stream.write(text);\n  }\n}\n\nexports.Client = Client;\n",
    ),
];

/// A cipher and a digest written in JavaScript: arithmetic, and no
/// door.
const CIPHERS: &[(&str, &str)] = &[
    (
        "app/node_modules/crypto-js/package.json",
        "{\"name\": \"crypto-js\", \"version\": \"4.2.0\", \"main\": \"index.js\"}\n",
    ),
    (
        "app/node_modules/crypto-js/index.js",
        "function encrypt(message, key) {\n  let out = '';\n  for (let i = 0; i < message.length; i++) {\n    out += String.fromCharCode(message.charCodeAt(i) ^ key.charCodeAt(i % key.length));\n  }\n  return out;\n}\n\nfunction decrypt(message, key) {\n  return encrypt(message, key);\n}\n\nfunction SHA256(message) {\n  let h = 7;\n  for (let i = 0; i < message.length; i++) {\n    h = (h * 31 + message.charCodeAt(i)) | 0;\n  }\n  return h;\n}\n\nfunction MD5(message) {\n  return SHA256(message) & 0xffff;\n}\n\nexports.encrypt = encrypt;\nexports.decrypt = decrypt;\nexports.SHA256 = SHA256;\nexports.MD5 = MD5;\n",
    ),
];

/// What else the folder uses: a helper of its own kind with no word a
/// capability has, a middleware whose names say HTTP's words but which
/// opens no socket, and an HTTP client, which carries HTTP already.
const OTHERS: &[(&str, &str)] = &[
    (
        "app/node_modules/corsish/package.json",
        "{\"name\": \"corsish\", \"version\": \"2.8.5\", \"main\": \"index.js\"}\n",
    ),
    (
        "app/node_modules/corsish/index.js",
        "function setHeaders(response, headers) {\n  for (const name of Object.keys(headers)) {\n    response.headers[name] = headers[name];\n  }\n}\n\nfunction handleRequest(request, response) {\n  setHeaders(response, {origin: request.url});\n  return response;\n}\n\nexports.handleRequest = handleRequest;\n",
    ),
    (
        "app/node_modules/leftpad/package.json",
        "{\"name\": \"leftpad\", \"version\": \"1.0.0\", \"main\": \"index.js\"}\n",
    ),
    (
        "app/node_modules/leftpad/index.js",
        "exports.pad = function pad(text, width) {\n  while (text.length < width) {\n    text = ' ' + text;\n  }\n  return text;\n};\n",
    ),
    (
        "app/node_modules/axios/package.json",
        "{\"name\": \"axios\", \"version\": \"1.6.0\", \"main\": \"index.js\"}\n",
    ),
    (
        "app/node_modules/axios/index.js",
        "const https = require('https');\n\nexports.get = function get(url) {\n  return https.request(url);\n};\n",
    ),
];

/// The folder's own code: it calls each package, and a cipher of its
/// own.
const APP: &[(&str, &str)] = &[
    (
        "app/store.js",
        "const { Client } = require('pg');\nconst pad = require('leftpad');\nconst cors = require('corsish');\n\nfunction open(port) {\n  const client = new Client();\n  return client.connect(port);\n}\n\nfunction label(text) {\n  return pad.pad(text, 10);\n}\n\nfunction allow(request, response) {\n  return cors.handleRequest(request, response);\n}\n\nmodule.exports = { open, label, allow };\n",
    ),
    (
        "app/seal.js",
        "const CryptoJS = require('crypto-js');\nconst own = require('./cipher');\n\nfunction seal(data, key) {\n  return CryptoJS.encrypt(data, key);\n}\n\nfunction mine(data, key) {\n  return own.encrypt(data, key);\n}\n\nmodule.exports = { seal, mine };\n",
    ),
    (
        "app/open.js",
        "const CryptoJS = require('crypto-js');\nconst axios = require('axios');\n\nfunction unseal(data, key) {\n  return CryptoJS.decrypt(data, key);\n}\n\nfunction digest(data) {\n  return CryptoJS.SHA256(data);\n}\n\nfunction fetchIt(url) {\n  return axios.get(url);\n}\n\nmodule.exports = { unseal, digest, fetchIt };\n",
    ),
    (
        "app/cipher.js",
        "function encrypt(message, key) {\n  let out = '';\n  for (let i = 0; i < message.length; i++) {\n    out += String.fromCharCode(message.charCodeAt(i) ^ key.charCodeAt(i % key.length));\n  }\n  return out;\n}\n\nmodule.exports = { encrypt };\n",
    ),
];

fn folder(name: &str, rules: Option<&str>) -> Installed {
    let mut written: Vec<(&str, &str)> = Vec::new();
    written.extend(PG);
    written.extend(CIPHERS);
    written.extend(OTHERS);
    written.extend(APP);
    if let Some(rules) = rules {
        written.push(("app/.drift/flow.toml", rules));
    }
    installed_read(name, &written)
}

fn suggested(read: &Installed) -> Vec<Unclaimed> {
    unclaimed_packages(&read.files, &read.packages, &read.capabilities)
}

fn offered(one: &Unclaimed) -> Vec<&str> {
    one.could
        .iter()
        .map(|could| could.capability.as_str())
        .collect()
}

#[test]
fn a_driver_that_reaches_only_a_socket_and_a_cipher_that_reaches_no_door_are_suggested() {
    let read = folder("unclaimed-suggested", None);
    let found = suggested(&read);
    let packages: Vec<&str> = found.iter().map(|one| one.package.as_str()).collect();
    // Not the folder's own cipher (no package), not the helper whose
    // names say no capability's words, not the middleware whose names
    // say HTTP's (what reaches no door opens no socket), and not axios,
    // which is HTTP.
    assert_eq!(packages, ["crypto-js", "pg"], "{found:#?}");

    let cipher = &found[0];
    assert_eq!(cipher.reaches, Reaches::Nothing);
    assert_eq!(cipher.known, "reaches no door: code of its own");
    assert_eq!((cipher.files, cipher.calls), (2, 3));
    // Its own names say encrypt and decrypt (encryption), and SHA256
    // (hashing); a claim of either stands for the capability's effect.
    assert_eq!(offered(cipher), ["encryption", "hashing"]);
    assert_eq!(cipher.could[0].words, ["decrypt", "encrypt"]);
    assert_eq!(cipher.could[0].names, 2);
    assert_eq!(cipher.could[1].words, ["md5", "sha"]);
    assert!(cipher.could.iter().all(|could| could.claims.is_empty()));

    let driver = &found[1];
    assert_eq!(driver.reaches, Reaches::Socket);
    assert_eq!(driver.known, "reaches only a socket");
    assert!(driver.certain);
    assert_eq!(driver.effects, ["net.raw"]);
    assert_eq!((driver.files, driver.calls), (1, 1));
    assert_eq!(driver.names, ["pg.Client"]);
    // `query` is a word of database's; network is what it is now, and
    // is not offered.
    assert_eq!(offered(driver), ["database"]);
    assert_eq!(driver.could[0].words, ["query"]);
    assert_eq!(driver.could[0].claims, ["net"]);
    let first = driver.first.as_ref().expect("a call");
    assert_eq!((first.file.as_str(), first.at.line), ("store.js", 5));
}

#[test]
fn a_claimed_package_is_not_suggested_and_its_calls_carry_the_capability() {
    let rules = "\
[[capability]]
name = \"encryption\"
packages = [\"crypto-js\"]

[[capability]]
name = \"database\"
packages = [\"pg\"]
claims = [\"net\"]
";
    let read = folder("unclaimed-claimed", Some(rules));
    assert!(suggested(&read).is_empty(), "{:#?}", suggested(&read));
    let all = summaries(&read.files, &[], &Bounds::default());
    let census = capability_census_of(
        &read.files,
        &all,
        &read.capabilities,
        &read.packages,
        &Left::default(),
    );
    let ways = |name: &str| -> Vec<(String, String, usize)> {
        census
            .capabilities
            .iter()
            .find(|ways| ways.name == name)
            .map(|ways| {
                ways.ways
                    .iter()
                    .map(|way| (way.place.clone(), way.via.clone(), way.sure_sites))
                    .collect()
            })
            .unwrap_or_default()
    };
    // Each call of crypto-js is encryption, declared by the folder, and
    // holds; the folder's own cipher is not.
    let mut encryption = ways("encryption");
    encryption.sort();
    assert_eq!(
        encryption,
        [
            ("open.js::digest".to_string(), "crypto-js".to_string(), 1),
            ("open.js::unseal".to_string(), "crypto-js".to_string(), 1),
            ("seal.js::seal".to_string(), "crypto-js".to_string(), 1),
        ]
    );
    // pg's socket is the database, and no longer other network.
    assert_eq!(
        ways("database"),
        [("store.js::open".to_string(), "pg".to_string(), 1)]
    );
    assert!(ways("network").is_empty(), "{:?}", ways("network"));
}

#[test]
fn a_dismissed_package_is_not_suggested_for_that_capability_again() {
    let rules = "\
[[capability]]
name = \"encryption\"
dismissed_packages = [\"crypto-js\"]

[[capability]]
name = \"database\"
dismissed_packages = [\"pg\"]
";
    let read = folder("unclaimed-dismissed", Some(rules));
    let found = suggested(&read);
    let said: Vec<(&str, Vec<&str>)> = found
        .iter()
        .map(|one| (one.package.as_str(), offered(one)))
        .collect();
    // crypto-js is still offered for hashing, which its names say too;
    // pg's names say no other capability, so a socket is offered for
    // the heavier kinds of work it might be, as a guess.
    assert_eq!(
        said,
        [("crypto-js", vec!["hashing"]), ("pg", vec!["http"])],
        "{found:#?}"
    );
}

#[test]
fn a_python_driver_and_cipher_written_in_python_are_suggested_too() {
    let read = installed_read(
        "unclaimed-python",
        &[
            (
                "app/.drift/flow.toml",
                "[dependencies]\npython = [\"../site-packages\"]\n",
            ),
            (
                "site-packages/pymysql-1.1.0.dist-info/METADATA",
                "Metadata-Version: 2.1\nName: PyMySQL\nVersion: 1.1.0\n",
            ),
            (
                "site-packages/pymysql/__init__.py",
                "import socket\n\n\nclass Connection:\n    def __init__(self, host):\n        self.sock = socket.create_connection((host, 3306))\n\n    def cursor(self):\n        return Cursor(self)\n\n\nclass Cursor:\n    def __init__(self, conn):\n        self.conn = conn\n\n    def execute(self, sql):\n        return self.conn.sock.sendall(sql)\n\n\ndef connect(host):\n    return Connection(host)\n",
            ),
            (
                "site-packages/pyaes-1.6.1.dist-info/METADATA",
                "Metadata-Version: 2.1\nName: pyaes\nVersion: 1.6.1\n",
            ),
            (
                "site-packages/pyaes/__init__.py",
                "class AESModeOfOperationCTR:\n    def __init__(self, key):\n        self.key = key\n\n    def encrypt(self, data):\n        return bytes(b ^ self.key[i % len(self.key)] for i, b in enumerate(data))\n\n    def decrypt(self, data):\n        return self.encrypt(data)\n",
            ),
            (
                "app/store.py",
                "import pymysql\nimport pyaes\n\n\ndef open_db(host):\n    return pymysql.connect(host)\n\n\ndef seal(key, data):\n    return pyaes.AESModeOfOperationCTR(key).encrypt(data)\n",
            ),
        ],
    );
    let found = suggested(&read);
    let said: Vec<(&str, Reaches, Vec<&str>)> = found
        .iter()
        .map(|one| (one.package.as_str(), one.reaches, offered(one)))
        .collect();
    // Both are called from one file: what reaches no door, so called,
    // comes after.
    assert_eq!(
        said,
        [
            ("pymysql", Reaches::Socket, vec!["database"]),
            ("pyaes", Reaches::Nothing, vec!["encryption"]),
        ],
        "{found:#?}"
    );
}
