//! The families, retired into capabilities.
//!
//! A family was a mark the packs shipped, of a kind a person need not
//! write (`cipher`, `http-client`), that named the libraries each
//! language uses most, a list kept by hand. They are now capabilities
//! (docs/capabilities.md): what makes a call one is what it does at the
//! edge of the language's runtime, read from the runtime's table and
//! from the packages the folder imports, not a name on a list.
//!
//! A folder that already says `calls = "cipher"` keeps working. Its
//! marks are made here, of the calls that carry the family's
//! capability (`crate::Capabilities::carried`, as a requirement over a
//! capability decides it) with an effect of the family's: each such
//! call is a mark of kind `cipher`, at the call, and what holds Only
//! Here (`crate::only`), the census (`crate::census`) and what choosing
//! a way would break (`crate::propose`) go on as they did over the
//! packs' marks.
//!
//! **What a break was known by, it is still known by.** A call of
//! Only Here is known by its requirement, its rule's name, its file,
//! the functions it is in, and what is called. A mark made here is
//! given the rule's name the pack's mark of its family and language had
//! (below), so a call that the packs' list found and its capability
//! finds too is known as it was, and what was accepted of it still is.
//! Where a language had two or three rules of one family, the one is
//! chosen by the effect where that tells them apart (randomness for
//! secrets from the other), and the break is known by the others too
//! (`also`). This table is of those names alone: no library is in it.
//!
//! **What is sure.** A mark made here holds as the call's sites hold
//! (`crate::EffectSite::holds`): the call is sure to be of the door,
//! and what the door does is the table's, worked out by imports alone
//! (read now or as the folder's effects lock records it), or declared
//! there by a person. One that does not hold is
//! said, and never blocks (`uncertain`), where a pack's list blocked
//! on the name alone.
//!
//! `deserialize` is not retired. Loading what is unsafe to load is a
//! property of an interface, not an effect at the runtime's edge, and
//! the packs still ship its marks.

use std::collections::BTreeMap;
use std::ops::Range;

use crate::capability::Capabilities;
use crate::facts::Derived;
use crate::graph::File;
use crate::{Requirement, Site, names_rule};

/// A family retired into a capability: its kind, the capability its
/// calls carry, and the effects of that capability that are the
/// family's. Two families of one capability (`hash` and
/// `password-hash`, both `hashing`) are told apart by the effect; a
/// call that is both is the first's.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Retired {
    /// The marks' kind: `cipher`.
    pub kind: &'static str,
    /// The capability, by its name in `packs/capabilities.toml`.
    pub capability: &'static str,
    /// Its effects that are the family's, each with what is under it.
    pub effects: &'static [&'static str],
}

/// The families retired, in the order the census says them.
pub const RETIRED: [Retired; 8] = [
    Retired {
        kind: "cipher",
        capability: "encryption",
        effects: &["crypto.cipher"],
    },
    Retired {
        kind: "password-hash",
        capability: "hashing",
        effects: &["crypto.kdf"],
    },
    Retired {
        kind: "hash",
        capability: "hashing",
        effects: &["crypto.digest"],
    },
    Retired {
        kind: "token",
        capability: "signing",
        effects: &["crypto.sign"],
    },
    Retired {
        kind: "random",
        capability: "random",
        effects: &["random"],
    },
    Retired {
        kind: "sql-connect",
        capability: "database",
        effects: &["db"],
    },
    Retired {
        kind: "http-client",
        capability: "http",
        effects: &["net.http"],
    },
    Retired {
        kind: "subprocess",
        capability: "subprocess",
        effects: &["proc"],
    },
];

/// The name each family's rule had in each language's pack, for what
/// a break is known by: the family, the language (a file's family),
/// the rule's name, and the effect that picks it where a language had
/// more than one rule of a family. The first of a family and language
/// is the one where nothing picks.
const LEGACY: &[(&str, &str, &str, Option<&str>)] = &[
    (
        "cipher",
        "python",
        "Python cipher (cryptography, PyCryptodome, PyNaCl)",
        None,
    ),
    (
        "password-hash",
        "python",
        "Python password hashing (bcrypt, argon2, passlib, hashlib, werkzeug, Django)",
        None,
    ),
    ("hash", "python", "Python hashing (hashlib, hmac)", None),
    (
        "token",
        "python",
        "Python tokens (PyJWT, python-jose, itsdangerous)",
        None,
    ),
    (
        "random",
        "python",
        "Python random module (not for secrets)",
        Some("random"),
    ),
    (
        "random",
        "python",
        "Python randomness for secrets (secrets, os.urandom, SystemRandom)",
        Some("random.secure"),
    ),
    ("sql-connect", "python", "Python database connections", None),
    (
        "http-client",
        "python",
        "Python HTTP clients (requests, httpx, urllib, aiohttp, urllib3)",
        None,
    ),
    (
        "subprocess",
        "python",
        "Python subprocesses (subprocess, os.system)",
        None,
    ),
    (
        "cipher",
        "javascript",
        "JavaScript cipher (node:crypto, Web Crypto, crypto-js, tweetnacl, libsodium)",
        None,
    ),
    (
        "password-hash",
        "javascript",
        "JavaScript password hashing (bcrypt, argon2, node:crypto scrypt and pbkdf2)",
        None,
    ),
    (
        "hash",
        "javascript",
        "JavaScript hashing (node:crypto, Web Crypto, crypto-js)",
        None,
    ),
    (
        "token",
        "javascript",
        "JavaScript tokens (jsonwebtoken, jose)",
        None,
    ),
    (
        "random",
        "javascript",
        "JavaScript Math.random (not for secrets)",
        Some("random"),
    ),
    (
        "random",
        "javascript",
        "JavaScript randomness for secrets (node:crypto, Web Crypto)",
        Some("random.secure"),
    ),
    (
        "sql-connect",
        "javascript",
        "JavaScript database connections",
        None,
    ),
    (
        "http-client",
        "javascript",
        "JavaScript HTTP clients (fetch, axios, node:http, got, superagent)",
        None,
    ),
    (
        "subprocess",
        "javascript",
        "JavaScript subprocesses (child_process, execa, shelljs)",
        None,
    ),
    (
        "cipher",
        "go",
        "Go cipher (crypto/aes, crypto/cipher, x/crypto)",
        None,
    ),
    (
        "password-hash",
        "go",
        "Go password hashing (x/crypto bcrypt, argon2, scrypt, pbkdf2)",
        None,
    ),
    (
        "hash",
        "go",
        "Go hashing (crypto/md5, sha1, sha256, sha512, hmac, x/crypto)",
        None,
    ),
    ("token", "go", "Go tokens (golang-jwt, jwt-go)", None),
    (
        "random",
        "go",
        "Go rand (crypto/rand or math/rand, as the file imports)",
        None,
    ),
    (
        "sql-connect",
        "go",
        "Go database connections (database/sql, sqlx, pgx, gorm)",
        None,
    ),
    (
        "http-client",
        "go",
        "Go HTTP clients (net/http, resty)",
        None,
    ),
    (
        "subprocess",
        "go",
        "Go subprocesses (os/exec, syscall)",
        None,
    ),
    (
        "cipher",
        "rust",
        "Rust cipher (RustCrypto, ring, openssl, sodiumoxide)",
        None,
    ),
    (
        "password-hash",
        "rust",
        "Rust password hashing (argon2, bcrypt, scrypt, pbkdf2)",
        None,
    ),
    (
        "hash",
        "rust",
        "Rust hashing (sha2, sha1, md-5, sha3, blake, hmac, ring)",
        None,
    ),
    ("token", "rust", "Rust tokens (jsonwebtoken)", None),
    (
        "random",
        "rust",
        "Rust randomness (rand, getrandom, ring)",
        None,
    ),
    (
        "sql-connect",
        "rust",
        "Rust database connections (rusqlite, sqlx, postgres, diesel)",
        None,
    ),
    (
        "http-client",
        "rust",
        "Rust HTTP clients (reqwest, ureq, hyper)",
        None,
    ),
    (
        "subprocess",
        "rust",
        "Rust subprocesses (std::process, tokio::process)",
        None,
    ),
    (
        "cipher",
        "ruby",
        "Ruby cipher (OpenSSL::Cipher, RbNaCl, MessageEncryptor, Lockbox)",
        None,
    ),
    (
        "cipher",
        "ruby",
        "Ruby encryptor gem (Encryptor.encrypt, Encryptor.decrypt)",
        None,
    ),
    (
        "cipher",
        "ruby",
        "Ruby encrypted attributes (attr_encrypted, Rails encrypts, Lockbox has_encrypted)",
        None,
    ),
    (
        "password-hash",
        "ruby",
        "Ruby password hashing (BCrypt, Argon2, SCrypt, OpenSSL KDF)",
        None,
    ),
    (
        "password-hash",
        "ruby",
        "Ruby Devise password hashing (Devise::Encryptor, Pbkdf2Encryptable)",
        None,
    ),
    (
        "password-hash",
        "ruby",
        "Ruby has_secure_password (Rails, bcrypt)",
        None,
    ),
    (
        "hash",
        "ruby",
        "Ruby hashing (Digest, OpenSSL::Digest, OpenSSL::HMAC)",
        None,
    ),
    ("token", "ruby", "Ruby tokens (JWT)", None),
    (
        "token",
        "ruby",
        "Ruby tokens (JSON::JWT, JOSE, MessageVerifier)",
        None,
    ),
    (
        "random",
        "ruby",
        "Ruby rand and Random (not for secrets)",
        Some("random"),
    ),
    (
        "random",
        "ruby",
        "Ruby SecureRandom (for secrets)",
        Some("random.secure"),
    ),
    (
        "sql-connect",
        "ruby",
        "Ruby database connections (pg, sqlite3, mysql2, Sequel, ActiveRecord)",
        None,
    ),
    (
        "http-client",
        "ruby",
        "Ruby HTTP clients (Net::HTTP, Faraday, HTTParty, RestClient, open-uri)",
        None,
    ),
    (
        "http-client",
        "ruby",
        "Ruby HTTP clients (Typhoeus, HTTPClient, curb, RestClient::Request)",
        None,
    ),
    (
        "subprocess",
        "ruby",
        "Ruby subprocesses (system, backticks, Open3, spawn)",
        None,
    ),
];

/// The family retired as `kind`, if one was.
#[must_use]
pub fn retired(kind: &str) -> Option<&'static Retired> {
    RETIRED.iter().find(|family| family.kind == kind)
}

/// Whether `rule` is the name a pack's rule of a retired family had.
#[must_use]
pub fn legacy(rule: &str) -> bool {
    LEGACY.iter().any(|(_, _, name, _)| *name == rule)
}

/// Whether `word`, a requirement's `calls`, names a retired family: by
/// its kind, by the name its rule had in a pack, or as `*`.
#[must_use]
pub fn named(word: &str) -> bool {
    let word = word.trim();
    word == "*" || retired(word).is_some() || legacy(word)
}

/// Whether any of `requirements` is about the calls of a retired
/// family, and so needs the folder's marks made of capabilities
/// ([`apply`]) before it is checked.
#[must_use]
pub fn wanted(requirements: &[Requirement]) -> bool {
    requirements
        .iter()
        .filter(|requirement| requirement.capability.is_none())
        .filter_map(|requirement| requirement.calls.as_deref())
        .any(named)
}

/// The rule's name for a mark of `kind` in a file of `language` whose
/// call has `effects`, and the other names its family had there: the
/// name a pack's rule had, or, where the language had none, the
/// family's own (`cipher`).
fn names_for(kind: &str, language: &str, effects: &[&str]) -> (String, Vec<String>) {
    let of: Vec<&(&str, &str, &str, Option<&str>)> = LEGACY
        .iter()
        .filter(|(family, lang, _, _)| *family == kind && *lang == language)
        .collect();
    let picked = of
        .iter()
        .find(|(_, _, _, by)| by.is_some_and(|by| effects.contains(&by)))
        .or_else(|| of.first());
    let Some(picked) = picked else {
        return (kind.to_string(), Vec::new());
    };
    let also = of
        .iter()
        .filter(|other| other.2 != picked.2)
        .map(|other| other.2.to_string())
        .collect();
    (picked.2.to_string(), also)
}

/// Whether `effect` is `wanted` or under it.
fn under(wanted: &str, effect: &str) -> bool {
    effect == wanted
        || effect
            .strip_prefix(wanted)
            .is_some_and(|rest| rest.starts_with('.'))
}

/// The marks of the retired families in `file`, made of its calls that
/// carry each family's capability, one a call and family, in the order
/// of the file. A capability `capabilities` does not have makes none.
#[must_use]
pub fn marks_of(file: &File, capabilities: &Capabilities) -> Vec<Site> {
    let sites = &file.facts.effects;
    if sites.is_empty() {
        return Vec::new();
    }
    let carried = capabilities.carried(sites);
    let all = capabilities.all();
    // Each call's sites, by its bytes: a call of a package's name has
    // one a reached effect.
    let mut calls: BTreeMap<(usize, usize), Vec<usize>> = BTreeMap::new();
    for (index, site) in sites.iter().enumerate() {
        calls
            .entry((site.bytes.start, site.bytes.end))
            .or_default()
            .push(index);
    }
    let mut made = Vec::new();
    for indices in calls.values() {
        // Of a capability two families share, a call is the first's.
        let mut taken: Vec<&str> = Vec::new();
        for family in &RETIRED {
            let Some(at) = all
                .iter()
                .position(|capability| capability.name == family.capability)
            else {
                continue;
            };
            let of: Vec<usize> = indices
                .iter()
                .copied()
                .filter(|index| {
                    carried[*index].contains(&at)
                        && family
                            .effects
                            .iter()
                            .any(|wanted| under(wanted, &sites[*index].effect))
                })
                .collect();
            if of.is_empty() || taken.contains(&family.capability) {
                continue;
            }
            taken.push(family.capability);
            let first = &sites[of[0]];
            let effects: Vec<&str> = of
                .iter()
                .map(|index| sites[*index].effect.as_str())
                .collect();
            let (rule, also) = names_for(family.kind, &file.family, &effects);
            made.push(Site {
                rule,
                kind: family.kind.to_string(),
                bytes: first.bytes.clone(),
                at: first.at,
                text: first.text.clone(),
                indent: first.indent,
                derived: Some(Derived {
                    capability: family.capability.to_string(),
                    holds: of.iter().any(|index| carried.holds(sites, *index)),
                    also,
                }),
                ..Site::default()
            });
        }
    }
    made.sort_by_key(|site| site.bytes.start);
    made
}

/// Makes the marks of the retired families in each of `files`
/// ([`marks_of`]), among its own in the order of the file. The
/// packages a folder imports are to be made sites of its files first
/// (`crate::Packages::apply`), so that a call of one is a mark too.
///
/// A mark a pack's list made (packs from before the lists were taken
/// out) is not made twice: where its call is one made here, the one
/// made here takes its rule's name, so that it is known exactly as it
/// was; where the capability does not find its call (a library drift
/// has not read, a name the file never imports), it stays as the list
/// made it.
pub fn apply(files: &mut [File], capabilities: &Capabilities) {
    for file in files {
        let mut made = marks_of(file, capabilities);
        let marks = &mut file.facts.marks;
        marks.retain(|site| site.derived.is_none());
        marks.retain(|site| {
            if !legacy(&site.rule) {
                return true;
            }
            let Some(one) = made
                .iter_mut()
                .find(|one| one.kind == site.kind && same_call(&one.bytes, &site.bytes))
            else {
                // What a list names and no effect confirms blocks as it
                // did, while the packs still have the lists.
                return true;
            };
            if let Some(derived) = &mut one.derived
                && one.rule != site.rule
            {
                derived.also.retain(|name| *name != site.rule);
                derived
                    .also
                    .push(std::mem::replace(&mut one.rule, site.rule.clone()));
            }
            false
        });
        marks.extend(made);
        // Stable: what was in the order of the file stays so.
        marks.sort_by_key(|site| site.bytes.start);
    }
}

/// Whether two places are of one call: the same, or one inside the
/// other (a table's door is all of a call; a list's mark may be the
/// call or what it is sent to).
fn same_call(one: &Range<usize>, other: &Range<usize>) -> bool {
    (one.start <= other.start && other.end <= one.end)
        || (other.start <= one.start && one.end <= other.end)
}

/// Whether `site`, a mark, is one `word` names, as a requirement's
/// `calls` names marks ([`names_rule`]), or by a name `site`'s family
/// also had.
#[must_use]
pub fn names_site(word: &str, site: &Site) -> bool {
    names_rule(word, &site.rule, &site.kind)
        || site
            .derived
            .as_ref()
            .is_some_and(|derived| derived.also.iter().any(|name| name == word))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_language_with_two_rules_of_a_family_picks_one_by_the_effect() {
        assert_eq!(
            names_for("random", "python", &["random.secure"]).0,
            "Python randomness for secrets (secrets, os.urandom, SystemRandom)"
        );
        assert_eq!(
            names_for("random", "python", &["random"]).0,
            "Python random module (not for secrets)"
        );
        let (rule, also) = names_for("cipher", "ruby", &["crypto.cipher"]);
        assert_eq!(
            rule,
            "Ruby cipher (OpenSSL::Cipher, RbNaCl, MessageEncryptor, Lockbox)"
        );
        assert_eq!(also.len(), 2);
        // A language the packs listed none for: the family's own name.
        assert_eq!(names_for("cipher", "swift", &[]), ("cipher".into(), vec![]));
    }

    #[test]
    fn a_family_is_named_by_its_kind_its_old_rule_or_star() {
        assert!(named("cipher"));
        assert!(named("Python hashing (hashlib, hmac)"));
        assert!(named("*"));
        assert!(!named("deserialize"));
        assert!(!named("auth"));
        assert!(under("random", "random.secure"));
        assert!(!under("random", "randomness"));
    }
}
