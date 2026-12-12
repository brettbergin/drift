//! Constants as evidence: a package whose own code writes the
//! constants of an algorithm or of a wire protocol (`packs/
//! constants.toml`: SHA-256's round constants, Blowfish's P-array,
//! Postgres's startup codes, MySQL's handshake, ChaCha's words) is
//! suggested for that set's capability, even where its names say no
//! word of one, before what only words suggest, with where drift saw
//! them. A suggestion is all it is: nothing blocks on it, and a stray
//! number, an unrelated table, or the folder's own code is no
//! evidence.

mod common;

use common::{Installed, installed_read, languages};
use drift_flow::{
    Constants, Evidence, Left, Reaches, Unclaimed, capability_census_of, summaries,
    unclaimed_packages, unconfirmed_packages,
};

/// SHA-256's round constants: the first 32 bits of the fractional
/// parts of the cube roots of the first 64 primes.
fn sha256_k() -> Vec<u64> {
    let mut primes: Vec<u128> = Vec::new();
    let mut candidate: u128 = 2;
    while primes.len() < 64 {
        if primes.iter().all(|prime| !candidate.is_multiple_of(*prime)) {
            primes.push(candidate);
        }
        candidate += 1;
    }
    let k: Vec<u64> = primes
        .iter()
        .map(|prime| {
            // floor(cbrt(prime) * 2^32), by halving.
            let target = prime << 96;
            let (mut low, mut high) = (0u128, 1u128 << 42);
            while low < high {
                let middle = (low + high).div_ceil(2);
                if middle * middle * middle <= target {
                    low = middle;
                } else {
                    high = middle - 1;
                }
            }
            (low & 0xffff_ffff) as u64
        })
        .collect();
    assert_eq!((k[0], k[63]), (0x428a_2f98, 0xc671_78f2));
    k
}

/// The CRC-32 table: 256 numbers of a checksum, in no set.
fn crc32_table() -> Vec<u64> {
    (0..256u64)
        .map(|n| {
            let mut c = n;
            for _ in 0..8 {
                c = if c & 1 == 1 {
                    0xedb8_8320 ^ (c >> 1)
                } else {
                    c >> 1
                };
            }
            c
        })
        .collect()
}

/// `values` as the lines of an array literal, eight to a line.
fn rows(values: &[u64]) -> String {
    values
        .chunks(8)
        .map(|chunk| {
            let line: Vec<String> = chunk.iter().map(|value| format!("0x{value:08x}")).collect();
            format!("  {},\n", line.join(", "))
        })
        .collect()
}

const BLOWFISH_P: &str = "\
\t0x243f6a88, 0x85a308d3, 0x13198a2e, 0x03707344, 0xa4093822, 0x299f31d0,
\t0x082efa98, 0xec4e6c89, 0x452821e6, 0x38d01377, 0xbe5466cf, 0x34e90c6c,
\t0xc0ac29b7, 0xc97c50dd, 0x3f84d5b5, 0xb5470917, 0x9216d5d9, 0x8979fb1b,
";

/// A folder of JavaScript: a digest written in JavaScript whose names
/// say nothing (its round constants do), a cipher whose names say
/// encrypt and decrypt, a package with one stray number of two sets,
/// one with a CRC-32 table, and the folder's own copy of the round
/// constants.
fn javascript(name: &str) -> Installed {
    let tinysha = format!(
        "'use strict';\n\nconst K = [\n{}];\n\nfunction compute(message) {{\n  let h = 0;\n  for (let i = 0; i < message.length; i++) {{\n    h = (h + K[i % 64] * message.charCodeAt(i)) | 0;\n  }}\n  return h;\n}}\n\nexports.compute = compute;\n",
        rows(&sha256_k())
    );
    let crcish = format!(
        "const TABLE = [\n{}];\n\nfunction check(text) {{\n  let c = 0xffffffff;\n  for (let i = 0; i < text.length; i++) {{\n    c = TABLE[(c ^ text.charCodeAt(i)) & 0xff] ^ (c >>> 8);\n  }}\n  return c ^ 0xffffffff;\n}}\n\nexports.check = check;\n",
        rows(&crc32_table())
    );
    let own = format!(
        "const K = [\n{}];\n\nfunction mine(text) {{\n  return K[text.length % 64];\n}}\n\nmodule.exports = {{ mine }};\n",
        rows(&sha256_k())
    );
    let written: Vec<(&str, &str)> = vec![
        (
            "app/node_modules/tinysha/package.json",
            "{\"name\": \"tinysha\", \"version\": \"1.0.0\", \"main\": \"index.js\"}\n",
        ),
        ("app/node_modules/tinysha/index.js", &tinysha),
        (
            "app/node_modules/cipherish/package.json",
            "{\"name\": \"cipherish\", \"version\": \"2.0.0\", \"main\": \"index.js\"}\n",
        ),
        (
            "app/node_modules/cipherish/index.js",
            "function encrypt(message, key) {\n  let out = '';\n  for (let i = 0; i < message.length; i++) {\n    out += String.fromCharCode(message.charCodeAt(i) ^ key.charCodeAt(i % key.length));\n  }\n  return out;\n}\n\nfunction decrypt(message, key) {\n  return encrypt(message, key);\n}\n\nexports.encrypt = encrypt;\nexports.decrypt = decrypt;\n",
        ),
        (
            "app/node_modules/stray/package.json",
            "{\"name\": \"stray\", \"version\": \"1.0.0\", \"main\": \"index.js\"}\n",
        ),
        (
            "app/node_modules/stray/index.js",
            "const SEED = 0x428a2f98;\nconst SALT = 0x243f6a88;\n\nfunction mix(text) {\n  return (text.length * SEED) ^ SALT;\n}\n\nexports.mix = mix;\n",
        ),
        (
            "app/node_modules/crcish/package.json",
            "{\"name\": \"crcish\", \"version\": \"1.0.0\", \"main\": \"index.js\"}\n",
        ),
        ("app/node_modules/crcish/index.js", &crcish),
        ("app/own.js", &own),
        (
            "app/sum.js",
            "const tinysha = require('tinysha');\nconst stray = require('stray');\nconst crcish = require('crcish');\nconst own = require('./own');\n\nfunction sum(text) {\n  return tinysha.compute(text) + stray.mix(text) + crcish.check(text) + own.mine(text);\n}\n\nmodule.exports = { sum };\n",
        ),
        (
            "app/seal.js",
            "const cipherish = require('cipherish');\n\nfunction seal(data, key) {\n  return cipherish.encrypt(data, key);\n}\n\nmodule.exports = { seal };\n",
        ),
        (
            "app/open.js",
            "const cipherish = require('cipherish');\n\nfunction unseal(data, key) {\n  return cipherish.decrypt(data, key);\n}\n\nmodule.exports = { unseal };\n",
        ),
    ];
    installed_read(name, &written)
}

fn suggested(read: &Installed) -> Vec<Unclaimed> {
    unclaimed_packages(&read.files, &read.packages, &read.capabilities)
}

fn one<'a>(found: &'a [Unclaimed], package: &str) -> &'a Unclaimed {
    found
        .iter()
        .find(|one| one.package == package)
        .unwrap_or_else(|| panic!("{package} is suggested: {found:#?}"))
}

fn offered(one: &Unclaimed) -> Vec<&str> {
    one.could
        .iter()
        .map(|could| could.capability.as_str())
        .collect()
}

/// The one piece of evidence of `one`, and that it is of `set`.
fn evidence<'a>(one: &'a Unclaimed, set: &str) -> &'a Evidence {
    assert_eq!(
        one.constants
            .iter()
            .map(|evidence| evidence.set.as_str())
            .collect::<Vec<_>>(),
        [set],
        "{one:#?}"
    );
    &one.constants[0]
}

#[test]
fn a_javascript_digest_with_the_round_constants_is_suggested_with_where_they_are() {
    let read = javascript("constants-js");
    let found = suggested(&read);
    let packages: Vec<&str> = found.iter().map(|one| one.package.as_str()).collect();
    // The digest's names say nothing, and it is suggested all the same,
    // before the cipher whose names say its words (called from more
    // files). The stray numbers, the CRC-32 table and the folder's own
    // copy of the constants are no evidence.
    assert_eq!(packages, ["tinysha", "cipherish"], "{found:#?}");

    let digest = one(&found, "tinysha");
    assert_eq!(digest.reaches, Reaches::Nothing);
    assert_eq!(offered(digest), ["hashing"]);
    assert_eq!(digest.could[0].constants, ["SHA-256 round constants"]);
    assert!(digest.could[0].words.is_empty(), "{digest:#?}");
    let seen = evidence(digest, "SHA-256 round constants");
    assert_eq!(seen.capability, "hashing");
    assert_eq!((seen.found, seen.needed, seen.of), (64, 16, 64));
    assert!(seen.file.ends_with("tinysha/index.js"), "{seen:#?}");
    // The first of them is on the fourth line.
    assert_eq!(seen.line, 3);
    assert_eq!(
        seen.said,
        format!(
            "contains 64 of 64 SHA-256 round constants ({}:4)",
            seen.file
        )
    );

    // What words alone suggest says no constants.
    let cipher = one(&found, "cipherish");
    assert!(cipher.constants.is_empty(), "{cipher:#?}");
    assert!(cipher.could.iter().all(|could| could.constants.is_empty()));

    // What drift read of each package says what its files write.
    let used = |name: &str| {
        read.packages
            .packages
            .iter()
            .find(|used| used.name == name)
            .unwrap_or_else(|| panic!("{name} is read"))
    };
    assert_eq!(used("tinysha").constants.len(), 1);
    assert!(used("stray").constants.is_empty());
    assert!(used("crcish").constants.is_empty());
    assert!(used("cipherish").constants.is_empty());
}

#[test]
fn evidence_never_makes_a_call_carry_a_capability() {
    let read = javascript("constants-js-never");
    // No call of the digest is a site of anything: it reaches no door,
    // and what its files write does not change that.
    for file in &read.files {
        for site in &file.facts.effects {
            assert!(site.module != "tinysha", "{site:#?}");
        }
    }
    let all = summaries(&read.files, &[], &drift_flow::Bounds::default());
    let census = capability_census_of(
        &read.files,
        &all,
        &read.capabilities,
        &read.packages,
        &Left::default(),
    );
    let hashing = census
        .capabilities
        .iter()
        .find(|ways| ways.name == "hashing")
        .map(|ways| ways.ways.len())
        .unwrap_or_default();
    assert_eq!(hashing, 0, "{:#?}", census.capabilities);
}

#[test]
fn a_go_module_with_a_blowfish_p_array_is_suggested_for_encryption() {
    let fish = format!(
        "package fish\n\nvar p = [18]uint32{{\n{BLOWFISH_P}}}\n\n// Box mixes blocks with its key.\ntype Box struct {{\n\tp [18]uint32\n}}\n\n// NewBox makes a Box of key.\nfunc NewBox(key []byte) *Box {{\n\tb := &Box{{p: p}}\n\tfor i := range b.p {{\n\t\tb.p[i] ^= uint32(key[i%len(key)])\n\t}}\n\treturn b\n}}\n"
    );
    let read = installed_read(
        "constants-go",
        &[
            (
                "app/go.mod",
                "module example.com/app\n\ngo 1.24\n\nrequire example.com/fish v1.0.0\n",
            ),
            (
                "app/.drift/flow.toml",
                "[dependencies]\ngo = [\"../gomod\"]\n",
            ),
            (
                "gomod/example.com/fish@v1.0.0/go.mod",
                "module example.com/fish\n\ngo 1.21\n",
            ),
            ("gomod/example.com/fish@v1.0.0/fish.go", &fish),
            (
                "app/main.go",
                "package main\n\nimport \"example.com/fish\"\n\nfunc main() {\n\tfish.NewBox([]byte(\"key\"))\n}\n",
            ),
        ],
    );
    let found = suggested(&read);
    assert_eq!(found.len(), 1, "{found:#?}");
    let box_ = &found[0];
    assert_eq!(box_.package, "example.com/fish");
    assert_eq!(offered(box_), ["encryption"]);
    let seen = evidence(box_, "Blowfish P-array values");
    assert_eq!((seen.found, seen.needed, seen.of), (18, 12, 18));
    assert!(seen.file.ends_with("fish.go"), "{seen:#?}");
    assert_eq!(seen.line, 3);
}

/// A Postgres driver written in Python: a socket, and the codes of
/// Postgres's startup.
const PGWIRE: &[(&str, &str)] = &[
    (
        "app/.drift/flow.toml",
        "[dependencies]\npython = [\"../site-packages\"]\n",
    ),
    (
        "site-packages/pgwire-1.0.0.dist-info/METADATA",
        "Metadata-Version: 2.1\nName: pgwire\nVersion: 1.0.0\n",
    ),
    (
        "site-packages/pgwire/__init__.py",
        "import socket\nimport struct\n\nSSL_CODE = 80877103\nPROTOCOL = 196608\n\n\nclass Link:\n    def __init__(self, host, port=5432):\n        self.sock = socket.create_connection((host, port))\n\n    def start(self, user):\n        self.sock.sendall(struct.pack(\"!ii\", 8, SSL_CODE))\n        self.sock.sendall(struct.pack(\"!ii\", 8, PROTOCOL))\n\n\ndef link(host):\n    return Link(host)\n",
    ),
    (
        "app/store.py",
        "import pgwire\n\n\ndef open_link(host):\n    return pgwire.link(host)\n",
    ),
];

#[test]
fn a_python_driver_writing_postgres_codes_is_suggested_for_the_database() {
    let read = installed_read("constants-python", PGWIRE);
    let found = suggested(&read);
    assert_eq!(found.len(), 1, "{found:#?}");
    let driver = &found[0];
    assert_eq!(driver.package, "pgwire");
    assert_eq!(driver.reaches, Reaches::Socket);
    // The evidence says database; with it, a socket is not offered
    // every heavier capability as a guess.
    assert_eq!(offered(driver), ["database"]);
    assert_eq!(driver.could[0].claims, ["net"]);
    let seen = evidence(driver, "Postgres startup codes");
    assert_eq!(seen.capability, "database");
    assert_eq!((seen.found, seen.needed, seen.of), (2, 2, 4));
    assert!(seen.file.ends_with("pgwire/__init__.py"), "{seen:#?}");
    assert_eq!(seen.line, 3);

    // What `drift capabilities review` lists has it too: the socket a
    // person would confirm, and what says it is a database.
    let waiting = unconfirmed_packages(&read.files, &read.packages, &read.capabilities);
    let review = waiting
        .iter()
        .find(|one| one.package == "pgwire")
        .unwrap_or_else(|| panic!("pgwire waits for a person: {waiting:#?}"));
    assert_eq!(review.constants, driver.constants);
}

/// A Redis client written in Python: a socket, and the error replies
/// a cluster and a script answer with. A job queue that writes one of
/// them (it reloads its script on `NOSCRIPT`) carries too few.
#[test]
fn a_python_client_with_redis_error_replies_is_suggested_for_the_database() {
    let read = installed_read(
        "constants-redis",
        &[
            (
                "app/.drift/flow.toml",
                "[dependencies]\npython = [\"../site-packages\"]\n",
            ),
            (
                "site-packages/respy-1.0.0.dist-info/METADATA",
                "Metadata-Version: 2.1\nName: respy\nVersion: 1.0.0\n",
            ),
            (
                "site-packages/respy/__init__.py",
                "import socket\n\nRETRY = {\n    \"TRYAGAIN\": True,\n    \"CLUSTERDOWN\": True,\n    \"CROSSSLOT\": False,\n}\n\n\nclass Link:\n    def __init__(self, host, port=6379):\n        self.sock = socket.create_connection((host, port))\n\n    def send(self, line):\n        self.sock.sendall(line)\n\n\ndef link(host):\n    return Link(host)\n",
            ),
            (
                "site-packages/jobsy-1.0.0.dist-info/METADATA",
                "Metadata-Version: 2.1\nName: jobsy\nVersion: 1.0.0\n",
            ),
            (
                "site-packages/jobsy/__init__.py",
                "import socket\n\n\ndef push(host, job):\n    sock = socket.create_connection((host, 6379))\n    try:\n        sock.sendall(job)\n    except OSError as error:\n        if str(error).startswith(\"NOSCRIPT\"):\n            sock.sendall(job)\n",
            ),
            (
                "app/store.py",
                "import jobsy\nimport respy\n\n\ndef open_link(host):\n    return respy.link(host)\n\n\ndef enqueue(host, job):\n    return jobsy.push(host, job)\n",
            ),
        ],
    );
    let found = suggested(&read);
    let client = one(&found, "respy");
    assert_eq!(offered(client), ["database"], "{found:#?}");
    let seen = evidence(client, "Redis error replies");
    assert_eq!(seen.capability, "database");
    assert_eq!((seen.found, seen.needed), (3, 3));
    assert!(seen.file.ends_with("respy/__init__.py"), "{seen:#?}");
    assert_eq!(seen.line, 3);
    // One reply alone is no evidence.
    let queue = found.iter().find(|one| one.package == "jobsy");
    assert!(
        queue.is_none_or(|queue| queue.constants.is_empty()),
        "{queue:#?}"
    );
}

#[test]
fn a_ruby_gem_with_mysqls_auth_plugin_and_flags_is_suggested_for_the_database() {
    let read = installed_read(
        "constants-ruby",
        &[
            (
                "app/Gemfile.lock",
                "GEM\n  remote: https://rubygems.org/\n  specs:\n    myproto (1.0.0)\n\nPLATFORMS\n  ruby\n\nDEPENDENCIES\n  myproto\n\nBUNDLED WITH\n   2.5.0\n",
            ),
            (
                "app/vendor/bundle/ruby/3.3.0/gems/myproto-1.0.0/lib/myproto.rb",
                "require \"socket\"\n\nmodule Myproto\n  PROTOCOL_41 = 0x00000200\n  SECURE_CONNECTION = 0x00008000\n  PLUGIN_AUTH = 0x00080000\n  AUTH_PLUGIN = \"mysql_native_password\"\n\n  class Link\n    def initialize(host)\n      @socket = TCPSocket.new(host, 3306)\n    end\n\n    def hello(user)\n      @socket.write([PROTOCOL_41 | SECURE_CONNECTION | PLUGIN_AUTH].pack(\"V\") + AUTH_PLUGIN)\n    end\n  end\nend\n",
            ),
            (
                "app/store.rb",
                "require \"myproto\"\n\nclass Store\n  def open(host)\n    Myproto::Link.new(host)\n  end\nend\n",
            ),
        ],
    );
    let found = suggested(&read);
    assert_eq!(found.len(), 1, "{found:#?}");
    let driver = &found[0];
    assert_eq!(driver.package, "myproto");
    assert_eq!(offered(driver), ["database"]);
    let seen = evidence(driver, "MySQL handshake values");
    // One auth plugin's name and three capability flags: what is
    // needed of each.
    assert_eq!((seen.found, seen.needed), (4, 4));
    assert!(seen.file.ends_with("myproto.rb"), "{seen:#?}");
}

#[test]
fn a_rust_crate_with_chachas_words_is_suggested_for_encryption() {
    let read = installed_read(
        "constants-rust",
        &[
            (
                "app/Cargo.toml",
                "[package]\nname = \"app\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\n[dependencies]\ntwenty = \"1\"\n",
            ),
            (
                "app/.drift/flow.toml",
                "[dependencies]\nrust = [\"../cargo/registry/src/index.example-1\"]\n",
            ),
            (
                "cargo/registry/src/index.example-1/twenty-1.0.0/Cargo.toml",
                "[package]\nname = \"twenty\"\nversion = \"1.0.0\"\nedition = \"2021\"\n",
            ),
            (
                "cargo/registry/src/index.example-1/twenty-1.0.0/src/lib.rs",
                "const SIGMA: [u32; 4] = [0x6170_7865, 0x3320_646e, 0x7962_2d32, 0x6b20_6574];\n\npub fn stream(key: &[u32; 8], out: &mut [u32; 16]) {\n    out[..4].copy_from_slice(&SIGMA);\n    out[4..12].copy_from_slice(key);\n}\n",
            ),
            (
                "app/src/main.rs",
                "fn main() {\n    let mut out = [0u32; 16];\n    twenty::stream(&[0; 8], &mut out);\n}\n",
            ),
        ],
    );
    let found = suggested(&read);
    assert_eq!(found.len(), 1, "{found:#?}");
    let crate_ = &found[0];
    assert_eq!(crate_.package, "twenty");
    assert_eq!(offered(crate_), ["encryption"]);
    let seen = evidence(crate_, "ChaCha and Salsa20 constant words");
    assert_eq!((seen.found, seen.of), (4, 4));
    assert!(seen.file.ends_with("lib.rs"), "{seen:#?}");
    assert_eq!(seen.line, 0);
}

#[test]
fn the_shipped_sets_are_read_whole() {
    let languages = languages();
    let (shipped, problems) = Constants::load(languages.packs());
    assert!(problems.is_empty(), "{problems:?}");
    let names = shipped.names();
    for wanted in [
        "SHA-1 round constants",
        "MD5 and SHA-1 initial values",
        "SHA-256 round constants",
        "SHA-256 initial values",
        "SHA-512 round constants",
        "SHA-512 initial values",
        "MD5 sine table",
        "AES S-box values",
        "AES T-table values",
        "Blowfish P-array values",
        "ChaCha and Salsa20 constant words",
        "ChaCha and Salsa20 constant strings",
        "bcrypt magic texts",
        "Postgres startup codes",
        "MySQL auth plugin names",
        "MySQL handshake values",
        "MongoDB wire protocol values",
        "SQLite file and schema names",
        "Redis error replies",
    ] {
        assert!(names.contains(&wanted), "{wanted} in {names:?}");
    }
}

#[test]
fn a_set_that_is_wrong_is_said_and_left_out() {
    let (read, problems) = Constants::parse(
        r#"
[[set]]
name = "Empty"
capability = "hashing"
at_least = 1

[[set]]
name = "Too few"
capability = "hashing"
integers = [0x1234_5678, 0x2345_6789]
at_least = 3

[[set]]
name = "Not a number"
capability = "hashing"
integers = ["0xnope"]
at_least = 1

[[set]]
name = "Good"
capability = "hashing"
integers = [0x6a09e667, "0xbb67ae85", 3144134277]
at_least = 2

[[set]]
name = "Good"
capability = "hashing"
strings = ["x"]
at_least = 1
"#,
    );
    assert_eq!(read.names(), ["Good"], "{problems:?}");
    assert_eq!(problems.len(), 4, "{problems:?}");
    assert!(problems[0].contains("\"Empty\""), "{problems:?}");
    assert!(problems[1].contains("\"Too few\""), "{problems:?}");
    assert!(problems[2].contains("0xnope"), "{problems:?}");
    assert!(
        problems[3].contains("two sets called \"Good\""),
        "{problems:?}"
    );

    // A key that is none of these refuses the whole file.
    let (read, problems) = Constants::parse(
        "[[set]]\nname = \"A\"\ncapability = \"x\"\nat_least = 1\nnumbers = [1]\n",
    );
    assert!(read.names().is_empty());
    assert_eq!(problems.len(), 1, "{problems:?}");
}
