//! Ruby's gems: where they are installed, which gem a constant the
//! folder calls is of, and what each name of a gem reaches. No
//! program is run: not `ruby`, not `bundle`, not `gem`.
//!
//! Ruby has no import that says where a name comes from: a file
//! writes `Faraday.get(url)` and `require` only loads a file. So what
//! is looked up is the **constant** a call is sent to, and which gem
//! opens it:
//!
//! - The folder's `Gemfile.lock` says which gems it uses and at
//!   which version (its `GEM`, `GIT` and `PATH` sections). A gem is
//!   found as bundler and rubygems leave one (`<name>-<version>` in a
//!   `gems` folder: the folder's `vendor/bundle`, `$BUNDLE_PATH`,
//!   `$GEM_HOME`, `$GEM_PATH`, a person's own gems and a version
//!   manager's, the system's), or as `[dependencies] ruby = [...]`
//!   of `.drift/flow.toml` lists. Without a `Gemfile.lock`, a gem is
//!   what the listed folders hold, at its highest version.
//! - A cheap pass over each installed gem's `lib` (its text, line by
//!   line, kept by its files' names and sizes) says which classes and
//!   modules it opens, and over its C extension which constants that
//!   defines. A constant path the folder calls whose first name the
//!   folder does not open, and that one gem opens at its top, is
//!   that gem's. Where several do, the longest part of the path that
//!   one of them defines decides: one that has the file of its name
//!   (`Net::HTTP::Persistent` and `lib/net/http/persistent.rb`), or
//!   failing that the one that opens it. Still several, and the call
//!   is of each and not sure. What Ruby's runtime and the pack's
//!   table name (`Net::HTTP`, `File`, `JSON`) is never a gem's.
//! - Only a gem that owns a constant the folder calls is read
//!   through, and what it calls of other gems' constants, as far as
//!   [`PackageBounds`] lets: by the reader that reads the folder,
//!   kept by its files' content.
//!
//! **Inside a gem** a call is followed where its text says what it
//! is: sent to a constant of the gem's (`Client.new`, `Request.get`:
//! the class's method of its own, by what it is made from, what it
//! extends and what the modules it takes in hand it), sent to nothing
//! or to `self` (a method of the same class, of the same kind), and
//! sent to what the class makes (`new.get`, `Client.new(..).get`).
//! A call of a method of a value is followed by its name alone among
//! the gem's methods, where few have it, and is then not certain.
//! What a class hands on to another (`def_delegators`,
//! `def_delegator`, `delegate ... to:`) is a call of the same name,
//! by name. A class made from outside has the effects of all its
//! methods and those of what it is made from in the gem.
//!
//! What a gem's C extension defines cannot be read: a name of it is
//! `native`.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;

use drift_syntax::Languages;
use serde::{Deserialize, Serialize};

use super::{
    Asked, CallOf, Edge, Environment, Handing, Held, Located, Locator, NameEffect, Outline,
    PackageBounds, Packages, PlaceRead, Seed, Source, Sources, Stale, StepHow, Typed, Used,
    UsedName, Within, configures, line_of, merged, spread, texts,
};
use crate::lock::{Locked, LockedHow};
use crate::{EffectHow, EffectSite, File, Kept, Origin, Readers};

/// What changes what [`GemRead`] and [`Opened`] hold: kept ones of
/// another number are read again.
const READ: u32 = 1;

/// The top constants of Ruby's own: its core classes and modules and
/// those of its standard library, which the pack's table speaks for.
/// A call sent to one is no gem's unless a longer path that a gem
/// defines says so (`Net::HTTP::Persistent`).
const RUNTIME: &[&str] = &[
    "ARGF",
    "ARGV",
    "Abbrev",
    "Addrinfo",
    "ArgumentError",
    "Array",
    "Base64",
    "BasicObject",
    "BasicSocket",
    "Benchmark",
    "BigDecimal",
    "BigMath",
    "Binding",
    "CGI",
    "CSV",
    "Class",
    "ClosedQueueError",
    "Comparable",
    "Complex",
    "ConditionVariable",
    "Coverage",
    "DBM",
    "DRb",
    "Data",
    "Date",
    "DateTime",
    "Delegator",
    "Digest",
    "Dir",
    "ENV",
    "EOFError",
    "ERB",
    "Encoding",
    "EncodingError",
    "Enumerable",
    "Enumerator",
    "Errno",
    "Etc",
    "Exception",
    "FalseClass",
    "Fcntl",
    "Fiber",
    "FiberError",
    "Fiddle",
    "File",
    "FileTest",
    "FileUtils",
    "Find",
    "Float",
    "FloatDomainError",
    "Forwardable",
    "FrozenError",
    "GC",
    "Gem",
    "GetoptLong",
    "Hash",
    "IO",
    "IOError",
    "IPAddr",
    "IPSocket",
    "IndexError",
    "Integer",
    "Interrupt",
    "JSON",
    "Kernel",
    "KeyError",
    "LoadError",
    "LocalJumpError",
    "Logger",
    "Marshal",
    "MatchData",
    "Math",
    "Matrix",
    "Method",
    "Module",
    "Monitor",
    "MonitorMixin",
    "Mutex",
    "Net",
    "NameError",
    "NilClass",
    "NoMatchingPatternError",
    "NoMatchingPatternKeyError",
    "NoMemoryError",
    "NoMethodError",
    "NotImplementedError",
    "Numeric",
    "OUTPUT",
    "Object",
    "ObjectSpace",
    "Observable",
    "Open3",
    "OpenSSL",
    "OpenStruct",
    "OpenURI",
    "OptionParser",
    "PP",
    "PStore",
    "PTY",
    "Pathname",
    "Prime",
    "Proc",
    "Process",
    "Psych",
    "Queue",
    "RUBY_COPYRIGHT",
    "RUBY_DESCRIPTION",
    "RUBY_ENGINE",
    "RUBY_PATCHLEVEL",
    "RUBY_PLATFORM",
    "RUBY_RELEASE_DATE",
    "RUBY_VERSION",
    "Racc",
    "Ractor",
    "Random",
    "Range",
    "RangeError",
    "Rational",
    "RbConfig",
    "Readline",
    "Refinement",
    "Regexp",
    "RegexpError",
    "Resolv",
    "Ripper",
    "RubyVM",
    "RuntimeError",
    "STDERR",
    "STDIN",
    "STDOUT",
    "ScriptError",
    "SecureRandom",
    "SecurityError",
    "Set",
    "Shellwords",
    "Signal",
    "SignalException",
    "SimpleDelegator",
    "SingleForwardable",
    "Singleton",
    "SizedQueue",
    "Socket",
    "SocketError",
    "SortedSet",
    "StandardError",
    "StopIteration",
    "String",
    "StringIO",
    "StringScanner",
    "Struct",
    "Symbol",
    "SyntaxError",
    "Syslog",
    "SystemCallError",
    "SystemExit",
    "SystemStackError",
    "TCPServer",
    "TCPSocket",
    "Tempfile",
    "Thread",
    "ThreadError",
    "ThreadGroup",
    "Time",
    "Timeout",
    "TracePoint",
    "TrueClass",
    "TSort",
    "TypeError",
    "UDPSocket",
    "UNIXServer",
    "UNIXSocket",
    "URI",
    "UnboundMethod",
    "UncaughtThrowError",
    "Vector",
    "Warning",
    "WeakRef",
    "YAML",
    "ZeroDivisionError",
    "Zlib",
];

/// The gems that are Ruby's own standard library, as a gem too (a
/// default or a bundled gem): what they define is the runtime's, which
/// the pack's table speaks for, whatever the lock says.
pub(crate) const RUNTIME_GEMS: &[&str] = &[
    "base64",
    "benchmark",
    "bigdecimal",
    "cgi",
    "csv",
    "date",
    "delegate",
    "digest",
    "drb",
    "erb",
    "etc",
    "fcntl",
    "fiddle",
    "fileutils",
    "find",
    "forwardable",
    "getoptlong",
    "io-console",
    "ipaddr",
    "json",
    "logger",
    "matrix",
    "net-ftp",
    "net-http",
    "net-imap",
    "net-pop",
    "net-protocol",
    "net-smtp",
    "observer",
    "open-uri",
    "open3",
    "openssl",
    "optparse",
    "ostruct",
    "pathname",
    "pp",
    "prime",
    "pstore",
    "psych",
    "racc",
    "readline",
    "resolv",
    "securerandom",
    "set",
    "shellwords",
    "singleton",
    "stringio",
    "strscan",
    "syslog",
    "tempfile",
    "time",
    "timeout",
    "tmpdir",
    "tsort",
    "uri",
    "weakref",
    "yaml",
    "zlib",
];

/// Methods Ruby's own values have that a gem's classes often have
/// too: a call of one by its name alone says nothing of whose it is.
const COMMON: &[&str] = &[
    "<<",
    "==",
    "[]",
    "[]=",
    "all?",
    "any?",
    "call",
    "clear",
    "close",
    "count",
    "delete",
    "dig",
    "dup",
    "each",
    "empty?",
    "eql?",
    "fetch",
    "find",
    "first",
    "flush",
    "freeze",
    "hash",
    "include?",
    "inspect",
    "is_a?",
    "join",
    "key?",
    "keys",
    "last",
    "length",
    "map",
    "merge",
    "merge!",
    "new",
    "pop",
    "push",
    "read",
    "reject",
    "respond_to?",
    "select",
    "send",
    "shift",
    "size",
    "store",
    "tap",
    "then",
    "to_a",
    "to_h",
    "to_json",
    "to_s",
    "to_str",
    "to_sym",
    "update",
    "values",
    "write",
];

/// The variables that say where gems are.
const VARIABLES: &[&str] = &["BUNDLE_PATH", "GEM_HOME", "GEM_PATH"];

/// Ruby's locator.
#[derive(Default)]
pub(crate) struct Ruby;

// ---- Gemfile.lock ----

/// Where a gem in the lock comes from.
#[derive(Clone, Debug, PartialEq, Eq)]
enum From {
    /// A gem server.
    Gems,
    /// A git checkout, at a revision.
    Git(String),
    /// A folder, as the lock writes it (from the folder).
    Path(String),
}

/// One gem of a `Gemfile.lock`.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Spec {
    name: String,
    /// Its version, without a platform.
    version: String,
    /// Each version written for it, platform and all
    /// (`1.7.1-x86_64-linux`), the plain one first.
    written: Vec<String>,
    from: From,
    /// The gems it depends on.
    needs: Vec<String>,
}

/// The gems a `Gemfile.lock` names, in order, one each.
fn gemfile_lock(text: &str) -> Vec<Spec> {
    let mut specs: Vec<Spec> = Vec::new();
    let mut section = "";
    let (mut revision, mut remote) = (String::new(), String::new());
    let mut in_specs = false;
    for line in text.lines() {
        let line = line.trim_end();
        if line.is_empty() {
            continue;
        }
        if !line.starts_with(' ') {
            section = match line {
                "GEM" => "gem",
                "GIT" => "git",
                "PATH" => "path",
                _ => "",
            };
            in_specs = false;
            revision.clear();
            remote.clear();
            continue;
        }
        if section.is_empty() {
            continue;
        }
        let indent = line.len() - line.trim_start().len();
        let said = line.trim_start();
        if indent == 2 {
            in_specs = said == "specs:";
            if let Some(value) = said.strip_prefix("revision:") {
                revision = value.trim().to_string();
            }
            if let Some(value) = said.strip_prefix("remote:") {
                remote = value.trim().to_string();
            }
            continue;
        }
        if !in_specs {
            continue;
        }
        let (name, version) = match said.split_once(" (") {
            Some((name, rest)) => (name.trim(), rest.trim_end_matches(')').trim()),
            None => (said, ""),
        };
        if indent == 4 {
            let plain = version.split('-').next().unwrap_or(version).to_string();
            let from = match section {
                "git" => From::Git(revision.clone()),
                "path" => From::Path(remote.clone()),
                _ => From::Gems,
            };
            match specs.iter_mut().find(|spec| spec.name == name) {
                Some(had) => {
                    if !had.written.iter().any(|one| one == version) {
                        had.written.push(version.to_string());
                    }
                }
                None => specs.push(Spec {
                    name: name.to_string(),
                    version: plain,
                    written: vec![version.to_string()],
                    from,
                    needs: Vec::new(),
                }),
            }
        } else if indent == 6
            && let Some(last) = specs.last_mut()
            && !last.needs.iter().any(|need| need == name)
        {
            last.needs.push(name.to_string());
        }
    }
    for spec in &mut specs {
        // The plain version first: what is installed may be either.
        spec.written.sort_by_key(|one| one.contains('-'));
    }
    specs
}

// ---- Where gems are ----

/// The folders under `top` that `pattern` names, `*` a name each, in
/// order.
fn matching(top: &Path, pattern: &str) -> Vec<PathBuf> {
    let mut found = vec![top.to_path_buf()];
    for part in pattern.split('/').filter(|part| !part.is_empty()) {
        let mut next = Vec::new();
        for at in &found {
            if part == "*" {
                let mut entries: Vec<PathBuf> = fs::read_dir(at)
                    .into_iter()
                    .flatten()
                    .flatten()
                    .map(|entry| entry.path())
                    .filter(|path| path.is_dir())
                    .collect();
                entries.sort();
                next.extend(entries);
            } else {
                let path = at.join(part);
                if path.is_dir() {
                    next.push(path);
                }
            }
        }
        found = next;
    }
    found
}

/// The `BUNDLE_PATH` a folder's `.bundle/config` sets, if it does.
fn bundle_config(folder: &Path) -> Option<String> {
    let text = fs::read_to_string(folder.join(".bundle/config")).ok()?;
    text.lines().find_map(|line| {
        let value = line.trim().strip_prefix("BUNDLE_PATH:")?;
        Some(
            value
                .trim()
                .trim_matches(|c| c == '"' || c == '\'')
                .to_string(),
        )
    })
}

/// A gem's folder name as its name and version: `faraday-net_http-
/// 3.5.0` is `faraday-net_http` at `3.5.0`, `pg-1.7.1-x86_64-linux`
/// is `pg` at `1.7.1-x86_64-linux`.
fn split_dir(dir: &str) -> Option<(&str, &str)> {
    let mut at = 0;
    while let Some(dash) = dir[at..].find('-') {
        let cut = at + dash;
        if dir[cut + 1..].starts_with(|c: char| c.is_ascii_digit()) && cut > 0 {
            return Some((&dir[..cut], &dir[cut + 1..]));
        }
        at = cut + 1;
    }
    None
}

/// Of two versions, the order: by their numbers, part by part.
fn version_order(a: &str, b: &str) -> std::cmp::Ordering {
    let parts = |version: &str| -> Vec<(u64, String)> {
        version
            .split(['.', '-'])
            .map(|part| {
                let digits: String = part.chars().take_while(char::is_ascii_digit).collect();
                (digits.parse().unwrap_or(0), part.to_string())
            })
            .collect()
    };
    parts(a).cmp(&parts(b))
}

impl Ruby {
    /// The folders of gems for the folder at `folder`, and of those
    /// the ones its own rules list.
    fn gem_dirs(
        folder: &Path,
        listed: &[String],
        environment: &Environment,
    ) -> (Vec<PathBuf>, Vec<PathBuf>) {
        let mut homes: Vec<PathBuf> = Vec::new();
        let mut loose: Vec<PathBuf> = Vec::new();
        let add = |list: &mut Vec<PathBuf>, path: PathBuf| {
            if !list.contains(&path) {
                list.push(path);
            }
        };
        // What bundler puts in the folder.
        let mut bundles: Vec<PathBuf> = vec![folder.join("vendor/bundle")];
        if let Some(path) = bundle_config(folder) {
            bundles.push(folder.join(path));
        }
        if let Some(path) = environment.variables.get("BUNDLE_PATH") {
            bundles.push(folder.join(path));
        }
        for bundle in &bundles {
            for home in matching(bundle, "ruby/*") {
                add(&mut homes, home);
            }
        }
        // What the folder lists: a home of gems, a bundle, or a
        // folder of gems.
        let mut listed_dirs: Vec<PathBuf> = Vec::new();
        for path in listed {
            let path = folder.join(path);
            if path.join("gems").is_dir() {
                add(&mut homes, path.clone());
                listed_dirs.push(path.join("gems"));
            } else if !matching(&path, "ruby/*").is_empty() {
                for home in matching(&path, "ruby/*") {
                    listed_dirs.push(home.join("gems"));
                    add(&mut homes, home);
                }
            } else if path.is_dir() {
                add(&mut loose, path.clone());
                listed_dirs.push(path);
            }
        }
        for name in ["GEM_HOME", "GEM_PATH"] {
            if let Some(value) = environment.variables.get(name) {
                for path in std::env::split_paths(value) {
                    if !path.as_os_str().is_empty() {
                        add(&mut homes, path);
                    }
                }
            }
        }
        if let Some(home) = &environment.home {
            for pattern in [
                ".gem/ruby/*",
                ".local/share/gem/ruby/*",
                ".rbenv/versions/*/lib/ruby/gems/*",
                ".rvm/gems/*",
                ".asdf/installs/ruby/*/lib/ruby/gems/*",
            ] {
                for found in matching(home, pattern) {
                    add(&mut homes, found);
                }
            }
        }
        if let Some(top) = &environment.system {
            for pattern in [
                "usr/lib/ruby/gems/*",
                "usr/local/lib/ruby/gems/*",
                "var/lib/gems/*",
            ] {
                for found in matching(top, pattern) {
                    add(&mut homes, found);
                }
            }
        }
        let mut dirs: Vec<PathBuf> = homes
            .into_iter()
            .map(|home| home.join("gems"))
            .filter(|gems| gems.is_dir())
            .collect();
        for one in loose {
            if !dirs.contains(&one) {
                dirs.push(one);
            }
        }
        listed_dirs.retain(|dir| dir.is_dir());
        (dirs, listed_dirs)
    }

    /// Where `spec` is installed, in the first of `dirs` that has it,
    /// for the folder at `folder`. None for one that is not, and for
    /// a gem the folder holds itself.
    fn find(dirs: &[PathBuf], folder: &Path, spec: &Spec) -> Option<(PathBuf, PathBuf)> {
        match &spec.from {
            From::Path(path) => {
                let at = folder.join(path);
                let inside = fs::canonicalize(&at)
                    .ok()
                    .zip(fs::canonicalize(folder).ok())
                    .is_some_and(|(at, folder)| at.starts_with(folder));
                if inside {
                    return None;
                }
                [at.join(&spec.name), at.clone()]
                    .into_iter()
                    .find(|dir| dir.join("lib").is_dir())
                    .map(|dir| (dir, at))
            }
            From::Git(revision) => {
                let short: String = revision.chars().take(12).collect();
                dirs.iter().find_map(|dir| {
                    let gems = dir.parent()?.join("bundler/gems");
                    let checkout = gems.join(format!("{}-{short}", spec.name));
                    [checkout.join(&spec.name), checkout.clone()]
                        .into_iter()
                        .find(|found| found.join("lib").is_dir())
                        .map(|found| (found, gems.clone()))
                })
            }
            From::Gems => dirs.iter().find_map(|dir| {
                spec.written.iter().find_map(|version| {
                    let at = dir.join(format!("{}-{version}", spec.name));
                    at.is_dir().then(|| (at, dir.clone()))
                })
            }),
        }
    }

    /// Every gem in `dirs`, at its highest version: for a folder with
    /// no `Gemfile.lock`.
    fn every(dirs: &[PathBuf]) -> Vec<Spec> {
        let mut best: BTreeMap<String, String> = BTreeMap::new();
        for dir in dirs {
            let mut entries: Vec<String> = fs::read_dir(dir)
                .into_iter()
                .flatten()
                .flatten()
                .filter(|entry| entry.path().is_dir())
                .map(|entry| entry.file_name().to_string_lossy().into_owned())
                .collect();
            entries.sort();
            for entry in entries {
                let Some((name, version)) = split_dir(&entry) else {
                    continue;
                };
                let better = best
                    .get(name)
                    .is_none_or(|had| version_order(version, had) == std::cmp::Ordering::Greater);
                if better {
                    best.insert(name.to_string(), version.to_string());
                }
            }
        }
        best.into_iter()
            .map(|(name, version)| Spec {
                name,
                version: version.split('-').next().unwrap_or(&version).to_string(),
                written: vec![version],
                from: From::Gems,
                needs: Vec::new(),
            })
            .collect()
    }
}

// ---- What a gem opens: the cheap pass ----

fn word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// Whether `written` is a constant or a path of them.
fn constant(written: &str) -> bool {
    let path = written.strip_prefix("::").unwrap_or(written);
    !path.is_empty()
        && path.split("::").all(|part| {
            part.starts_with(|first: char| first.is_ascii_uppercase()) && part.chars().all(word)
        })
}

/// A name as a file or a gem would spell it, to compare: lower case,
/// without `_` and `-`.
fn plain(name: &str) -> String {
    name.chars()
        .filter(|c| *c != '_' && *c != '-')
        .flat_map(char::to_lowercase)
        .collect()
}

/// The constants `text` sets (`ALL = [...]`, `Error = Class.new`), at
/// any depth, by the name written.
fn assigned_in(text: &str) -> Vec<String> {
    let mut names = Vec::new();
    for line in text.lines() {
        let line = line.trim_start();
        let Some(first) = line.chars().next() else {
            continue;
        };
        if !first.is_ascii_uppercase() {
            continue;
        }
        let end = line
            .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
            .unwrap_or(line.len());
        let rest = line[end..].trim_start();
        if rest.starts_with('=') && !rest.starts_with("==") && !rest.starts_with("=~") {
            names.push(line[..end].to_string());
        }
    }
    names
}

/// The classes and modules `text`, a file of Ruby, opens, each by its
/// whole name, as its lines and their indents say. A guess where a
/// file is not indented as it nests, which is rare.
fn opens_in(text: &str) -> Vec<String> {
    let mut found: Vec<String> = Vec::new();
    let mut open: Vec<(usize, String)> = Vec::new();
    let mut in_doc = false;
    for line in text.lines() {
        if in_doc {
            in_doc = !line.starts_with("=end");
            continue;
        }
        if line.starts_with("=begin") {
            in_doc = true;
            continue;
        }
        if line.starts_with("__END__") {
            break;
        }
        let said = line.trim_start();
        let indent = line.len() - said.len();
        if said == "end" || said.starts_with("end ") || said.starts_with("end;") {
            if open.last().is_some_and(|(at, _)| *at == indent) {
                open.pop();
            }
            continue;
        }
        let (rest, assigned) = match said
            .strip_prefix("class ")
            .or_else(|| said.strip_prefix("module "))
        {
            Some(rest) => (rest.trim_start(), false),
            None => (said, true),
        };
        if rest.starts_with("<<") {
            continue;
        }
        let end = rest
            .find(|c: char| !(word(c) || c == ':'))
            .unwrap_or(rest.len());
        let name = rest[..end].trim_end_matches(':');
        if !constant(name) {
            continue;
        }
        if assigned {
            // `Name = Class.new(..)`, `Name = Struct.new(..)`.
            let after = rest[end..].trim_start();
            let Some(value) = after.strip_prefix('=').map(str::trim_start) else {
                continue;
            };
            if after.starts_with("==")
                || !["Class.new", "Module.new", "Struct.new", "Data.define"]
                    .iter()
                    .any(|made| value.starts_with(made))
            {
                continue;
            }
        }
        while open.last().is_some_and(|(at, _)| *at > indent) {
            open.pop();
        }
        let whole = match (name.strip_prefix("::"), open.last()) {
            (Some(top), _) => top.to_string(),
            (None, Some((_, around))) => format!("{around}::{name}"),
            (None, None) => name.to_string(),
        };
        let closed = said.ends_with(" end") || said.ends_with(";end") || said.contains("; end");
        if !assigned && !closed {
            open.push((indent, whole.clone()));
        }
        if !found.contains(&whole) {
            found.push(whole);
        }
    }
    found
}

/// The constants at the top that `text`, a file of C, defines for
/// Ruby (`rb_define_module("Oj")`, `rb_define_class("PG", ..)`).
fn defined_in_c(text: &str) -> Vec<String> {
    let mut found = Vec::new();
    for call in ["rb_define_module(\"", "rb_define_class(\""] {
        let mut rest = text;
        while let Some(at) = rest.find(call) {
            rest = &rest[at + call.len()..];
            let end = rest.find('"').unwrap_or(0);
            let name = &rest[..end];
            if constant(name) && !found.iter().any(|had: &String| had == name) {
                found.push(name.to_string());
            }
        }
    }
    found
}

/// What the cheap pass found of one gem.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
struct Opened {
    /// Each class and module it opens, by whole name, and whether it
    /// has the file of that name (`lib/net/http/persistent.rb`).
    opens: Vec<(String, bool)>,
    /// The constants at the top its C extension defines.
    in_c: Vec<String>,
    /// Whether it has compiled code: a C extension to build, or one
    /// built in its `lib`.
    native: bool,
}

impl Opened {
    fn opens(&self, whole: &str) -> bool {
        self.opens.iter().any(|(name, _)| name == whole)
    }

    /// Whether it opens `whole` in the file of that name.
    fn defines(&self, whole: &str) -> bool {
        self.opens
            .iter()
            .any(|(name, named)| *named && name == whole)
    }

    fn tops(&self) -> impl Iterator<Item = &str> {
        self.opens
            .iter()
            .map(|(name, _)| name.split("::").next().unwrap_or(name))
            .chain(self.in_c.iter().map(String::as_str))
    }
}

/// The files under `dir` whose names end in one of `ends`, nearest
/// first, as paths from `dir`, at most `most`.
fn files_under(dir: &Path, ends: &[&str], most: usize) -> (Vec<(String, PathBuf)>, usize) {
    let mut found = Vec::new();
    let mut left_out = 0;
    let mut level = vec![dir.to_path_buf()];
    while !level.is_empty() {
        let mut next = Vec::new();
        for folder in &level {
            let mut entries: Vec<PathBuf> = fs::read_dir(folder)
                .into_iter()
                .flatten()
                .flatten()
                .map(|entry| entry.path())
                .collect();
            entries.sort();
            for path in entries {
                let name = path
                    .file_name()
                    .map(|name| name.to_string_lossy().into_owned())
                    .unwrap_or_default();
                if path.is_dir() {
                    if !name.starts_with('.') {
                        next.push(path);
                    }
                } else if ends.iter().any(|end| name.ends_with(end)) {
                    if found.len() >= most {
                        left_out += 1;
                        continue;
                    }
                    let inside = path
                        .strip_prefix(dir)
                        .unwrap_or(&path)
                        .to_string_lossy()
                        .replace('\\', "/");
                    found.push((inside, path));
                }
            }
        }
        level = next;
    }
    (found, left_out)
}

/// The cheap pass over the gem at `dir`: from what is kept of it by
/// its files' names and sizes, or through its text.
fn opened(dir: &Path, bounds: &PackageBounds, lasting: Option<&Arc<dyn crate::Lasting>>) -> Opened {
    let (ruby, _) = files_under(&dir.join("lib"), &[".rb"], bounds.files);
    let (compiled, _) = files_under(&dir.join("lib"), &[".so", ".bundle"], bounds.files);
    let (ext, _) = files_under(&dir.join("ext"), &[".c", "extconf.rb"], bounds.files);
    let mut manifest = format!(
        "{READ}\0{}\n",
        dir.file_name().unwrap_or_default().to_string_lossy()
    );
    for (inside, path) in ruby.iter().chain(&compiled).chain(&ext) {
        let size = fs::metadata(path).map_or(0, |data| data.len());
        manifest.push_str(&format!("{inside}\0{size}\n"));
    }
    let (high, low) = crate::lasting::stable(&manifest);
    let key = format!("gem-opens-{high:016x}{low:016x}");
    if let Some(lasting) = lasting
        && let Some(Some(bytes)) = lasting.find(std::slice::from_ref(&key)).into_iter().next()
        && let Ok(found) = serde_json::from_slice::<Opened>(&bytes)
    {
        return found;
    }
    let mut found = Opened {
        native: !compiled.is_empty()
            || ext.iter().any(|(inside, _)| inside.ends_with("extconf.rb")),
        ..Opened::default()
    };
    let mut bytes = 0u64;
    for (inside, path) in &ruby {
        let Ok(text) = fs::read_to_string(path) else {
            continue;
        };
        bytes += text.len() as u64;
        if bytes > bounds.bytes {
            break;
        }
        // `net/http/persistent.rb` is the file of `Net::HTTP::Persistent`.
        let named: Vec<String> = inside
            .trim_end_matches(".rb")
            .split('/')
            .map(plain)
            .collect();
        for whole in opens_in(&text) {
            let is_named = whole.split("::").map(plain).eq(named.iter().cloned());
            match found.opens.iter_mut().find(|(name, _)| *name == whole) {
                Some(had) => had.1 |= is_named,
                None => found.opens.push((whole, is_named)),
            }
        }
    }
    for (inside, path) in &ext {
        if inside.ends_with(".c")
            && let Ok(text) = fs::read_to_string(path)
        {
            for name in defined_in_c(&text) {
                if !found.in_c.contains(&name) {
                    found.in_c.push(name);
                }
            }
        }
    }
    if let Some(lasting) = lasting
        && let Ok(bytes) = serde_json::to_vec(&found)
    {
        lasting.keep(vec![(key, bytes)]);
    }
    found
}

// ---- Which gem a constant is of ----

/// One gem of the folder's that is installed.
struct Installed {
    spec: Spec,
    dir: PathBuf,
    root: PathBuf,
    opened: Opened,
}

/// Who a constant path is of.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Owner {
    /// Ruby's own, or the pack's table's.
    Runtime,
    /// These gems, by their index, and whether it is one for sure.
    Gems(Vec<usize>, bool),
    /// No gem installed opens it.
    Nobody,
}

/// The installed gems, by the constants they open at their top.
struct Index {
    gems: Vec<Installed>,
    by_top: HashMap<String, Vec<usize>>,
    /// The modules of the pack's doors (`Net::HTTP`, `Digest::*`).
    doors: Vec<String>,
}

impl Index {
    fn new(gems: Vec<Installed>, doors: Vec<String>) -> Self {
        let mut by_top: HashMap<String, Vec<usize>> = HashMap::new();
        for (index, gem) in gems.iter().enumerate() {
            for top in gem.opened.tops() {
                let list = by_top.entry(top.to_string()).or_default();
                if !list.contains(&index) {
                    list.push(index);
                }
            }
        }
        Self {
            gems,
            by_top,
            doors,
        }
    }

    /// Whether `path` is the module of one of the pack's doors.
    fn door(&self, path: &str) -> bool {
        self.doors.iter().any(|module| {
            module == path
                || module.strip_suffix("::*").is_some_and(|under| {
                    path.strip_prefix(under)
                        .and_then(|rest| rest.strip_prefix("::"))
                        .is_some_and(|rest| !rest.contains("::"))
                })
        })
    }

    fn position(&self, name: &str) -> Option<usize> {
        self.gems.iter().position(|gem| gem.spec.name == name)
    }

    /// Who the constant path `path` (with no `::` before it) is of.
    fn owner(&self, path: &str) -> Owner {
        if self.door(path) {
            return Owner::Runtime;
        }
        let parts: Vec<&str> = path.split("::").collect();
        let runtime = RUNTIME.contains(&parts[0]);
        let openers: &[usize] = self.by_top.get(parts[0]).map_or(&[], Vec::as_slice);
        if !runtime {
            match openers.len() {
                0 => return Owner::Nobody,
                1 => return Owner::Gems(openers.to_vec(), true),
                _ => {}
            }
        }
        // Several: the longest part of the path one of them defines.
        let shortest = if runtime { 2 } else { 1 };
        for length in (shortest..=parts.len()).rev() {
            let part = parts[..length].join("::");
            if runtime && self.door(&part) {
                return Owner::Runtime;
            }
            let defines: Vec<usize> = openers
                .iter()
                .copied()
                .filter(|gem| self.gems[*gem].opened.defines(&part))
                .collect();
            let chosen = if defines.is_empty() {
                openers
                    .iter()
                    .copied()
                    .filter(|gem| self.gems[*gem].opened.opens(&part))
                    .collect()
            } else {
                defines
            };
            if !chosen.is_empty() {
                let sure = chosen.len() == 1;
                return Owner::Gems(chosen, sure);
            }
        }
        if runtime {
            Owner::Runtime
        } else {
            Owner::Nobody
        }
    }
}

/// The gem of `specs` whose name spells a part of `path` from its
/// start (`rest-client` of `RestClient`, `net-http-persistent` of
/// `Net::HTTP::Persistent`), the longest part first.
fn guess<'a>(specs: impl Iterator<Item = &'a Spec> + Clone, path: &str) -> Option<&'a Spec> {
    let parts: Vec<&str> = path.split("::").collect();
    (1..=parts.len()).rev().find_map(|length| {
        let wanted: String = parts[..length].iter().map(|part| plain(part)).collect();
        specs.clone().find(|spec| plain(&spec.name) == wanted)
    })
}

// ---- Reading one gem through ----

/// A class or a module of a gem.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
struct Space {
    /// Whether it is a class.
    class: bool,
    /// What it is made from, written out where it is the gem's, as
    /// written otherwise.
    superclass: Option<String>,
    /// Its own methods (`def self.x`, `class << self`, `extend self`,
    /// `module_function`): which place each is.
    singleton: BTreeMap<String, u32>,
    /// Its instances' methods.
    instance: BTreeMap<String, u32>,
    /// The modules it takes in, and those it extends: written out
    /// where they are the gem's.
    includes: Vec<String>,
    extends: Vec<String>,
    /// The modules a class that takes it in extends, as its
    /// `self.included` says (`base.extend ClassMethods`).
    on_include: Vec<String>,
}

/// What reading one gem through came to.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
struct GemRead {
    /// Its classes and modules, by whole name.
    spaces: BTreeMap<String, Space>,
    /// Its methods written at the top of a file: Object's.
    top: BTreeMap<String, Vec<u32>>,
    /// Its places: each method, and the top of each file.
    places: Vec<PlaceRead>,
    /// Its compiled files.
    natives: Vec<String>,
    /// The constants at the top its C extension defines.
    in_c: Vec<String>,
    /// The effects of the sure sites anywhere in it.
    reaches: Vec<String>,
    /// The constant paths of others it calls.
    calls_out: Vec<String>,
    files: usize,
    bytes: u64,
    cut: Option<String>,
    dropped: usize,
    /// What its files write of the constants of algorithms and wire
    /// protocols, enough to count.
    #[serde(default)]
    constants: Vec<crate::constants::Evidence>,
}

impl GemRead {
    fn native(&self) -> bool {
        !self.natives.is_empty() || !self.in_c.is_empty()
    }

    /// The method `name` of `whole`'s own, by what it is, extends, is
    /// made from and takes in.
    fn singleton(&self, whole: &str, name: &str, hops: usize) -> Option<u32> {
        if hops > 12 {
            return None;
        }
        let space = self.spaces.get(whole)?;
        if let Some(place) = space.singleton.get(name) {
            return Some(*place);
        }
        for extended in &space.extends {
            if let Some(place) = self.instance(extended, name, hops + 1) {
                return Some(place);
            }
        }
        for taken in &space.includes {
            if let Some(module) = self.spaces.get(taken) {
                for extended in &module.on_include {
                    if let Some(place) = self.instance(extended, name, hops + 1) {
                        return Some(place);
                    }
                }
            }
        }
        space
            .superclass
            .as_ref()
            .and_then(|above| self.singleton(above, name, hops + 1))
    }

    /// The method `name` of `whole`'s instances.
    fn instance(&self, whole: &str, name: &str, hops: usize) -> Option<u32> {
        if hops > 12 {
            return None;
        }
        let space = self.spaces.get(whole)?;
        if let Some(place) = space.instance.get(name) {
            return Some(*place);
        }
        for taken in &space.includes {
            if let Some(place) = self.instance(taken, name, hops + 1) {
                return Some(place);
            }
        }
        space
            .superclass
            .as_ref()
            .and_then(|above| self.instance(above, name, hops + 1))
    }

    /// Every method of `whole`'s instances, and what it is made from
    /// outside the gem, if it is.
    fn all_instance(
        &self,
        whole: &str,
        hops: usize,
        places: &mut Vec<u32>,
        outside: &mut Vec<String>,
    ) {
        if hops > 12 {
            return;
        }
        let Some(space) = self.spaces.get(whole) else {
            return;
        };
        for place in space.instance.values() {
            if !places.contains(place) {
                places.push(*place);
            }
        }
        for taken in &space.includes {
            self.all_instance(taken, hops + 1, places, outside);
        }
        if let Some(above) = &space.superclass {
            if self.spaces.contains_key(above) {
                self.all_instance(above, hops + 1, places, outside);
            } else if constant(above) && !outside.contains(above) {
                outside.push(above.clone());
            }
        }
    }
}

/// Whether `space` is a module, of a name, in the file's layout.
fn named_module(space: &crate::Space) -> bool {
    space.kind == crate::SpaceKind::Module && !space.name.is_empty()
}

/// The whole name of each of a file's spaces that is a class or a
/// module: empty for one that is not.
fn whole_names(layout: &crate::Layout) -> Vec<String> {
    let mut whole: Vec<String> = Vec::with_capacity(layout.spaces.len());
    let mut around: Vec<usize> = Vec::new();
    for (at, space) in layout.spaces.iter().enumerate() {
        if !named_module(space) {
            whole.push(String::new());
            continue;
        }
        while around
            .last()
            .is_some_and(|last| layout.spaces[*last].bytes.end <= space.bytes.start)
        {
            around.pop();
        }
        let name = match (space.name.strip_prefix("::"), around.last()) {
            (Some(top), _) => top.to_string(),
            (None, Some(last)) => format!("{}::{}", whole[*last], space.name),
            (None, None) => space.name.clone(),
        };
        whole.push(name);
        around.push(at);
    }
    whole
}

/// The names `opened` has, and every name one of them is in.
fn with_outer(opened: impl Iterator<Item = String>) -> HashSet<String> {
    let mut all = HashSet::new();
    for name in opened {
        let mut end = name.len();
        loop {
            all.insert(name[..end].to_string());
            match name[..end].rfind("::") {
                Some(cut) => end = cut,
                None => break,
            }
        }
    }
    all
}

/// The constant `written` means where `around` are the whole names of
/// the classes and modules it is written in, the innermost last, as
/// Ruby looks it up: from the innermost outward, then the top. None
/// where `known` has no such name.
fn lexical(known: &HashSet<String>, around: &[&str], written: &str) -> Option<String> {
    if let Some(top) = written.strip_prefix("::") {
        return known.contains(top).then(|| top.to_string());
    }
    let first = written.split("::").next().unwrap_or(written);
    for at in around.iter().rev() {
        if known.contains(&format!("{at}::{first}")) {
            return Some(format!("{at}::{written}"));
        }
    }
    known.contains(first).then(|| written.to_string())
}

/// The symbols and constants of an argument list, as written: `:get`,
/// `Forwardable`, `to: :client` (as `to` and `client`).
fn arguments(text: &str) -> (Vec<String>, Option<String>) {
    let inside = text
        .trim()
        .trim_start_matches('(')
        .trim_end_matches(')')
        .trim();
    let mut said = Vec::new();
    let mut to = None;
    for part in inside.split(',') {
        let part = part.trim();
        if let Some(target) = part
            .strip_prefix("to:")
            .or_else(|| part.strip_prefix(":to =>"))
        {
            to = Some(target.trim().trim_start_matches(':').to_string());
            continue;
        }
        if part.contains(':') && !part.starts_with(':') && !constant(part) {
            continue;
        }
        let name = part
            .trim_start_matches(':')
            .trim_matches(|c| c == '"' || c == '\'');
        if !name.is_empty() {
            said.push(name.to_string());
        }
    }
    (said, to)
}

/// Ruby's words that are no method's name.
const KEYWORDS: &[&str] = &[
    "BEGIN",
    "END",
    "__FILE__",
    "__LINE__",
    "__method__",
    "alias",
    "and",
    "begin",
    "break",
    "case",
    "class",
    "def",
    "defined?",
    "do",
    "else",
    "elsif",
    "end",
    "ensure",
    "false",
    "for",
    "if",
    "in",
    "module",
    "next",
    "nil",
    "not",
    "or",
    "redo",
    "rescue",
    "retry",
    "return",
    "self",
    "super",
    "then",
    "true",
    "undef",
    "unless",
    "until",
    "when",
    "while",
    "yield",
];

/// The names of `body`, a method's text after its first line, that are
/// written alone: not after a `.`, `::`, `@`, `$` or `:`, not followed
/// by a `(`, a `:` or a value put in it, outside strings and comments.
/// Each with where it is in `body`.
fn bare_names(body: &str) -> Vec<(usize, &str)> {
    let mut found = Vec::new();
    let start = body.find('\n').map_or(body.len(), |end| end + 1);
    let bytes = body.as_bytes();
    let mut at = start;
    let mut quote: Option<u8> = None;
    while at < bytes.len() {
        let byte = bytes[at];
        if let Some(open) = quote {
            if byte == b'\\' {
                at += 2;
                continue;
            }
            if byte == open || byte == b'\n' {
                quote = None;
            }
            at += 1;
            continue;
        }
        match byte {
            b'"' | b'\'' | b'`' => {
                quote = Some(byte);
                at += 1;
                continue;
            }
            b'#' => {
                at = body[at..].find('\n').map_or(bytes.len(), |end| at + end);
                continue;
            }
            _ => {}
        }
        if byte.is_ascii_lowercase() || byte == b'_' {
            let end = body[at..]
                .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
                .map_or(bytes.len(), |end| at + end);
            let end = if matches!(bytes.get(end), Some(b'?' | b'!')) {
                end + 1
            } else {
                end
            };
            let name = &body[at..end];
            let before = body[..at].trim_end_matches([' ', '\t']);
            let after = body[end..].trim_start_matches([' ', '\t']);
            let led = before.ends_with(['.', '@', '$', ':']) || before.ends_with("&.");
            let put = after.starts_with('=')
                && !after.starts_with("==")
                && !after.starts_with("=~")
                && !after.starts_with("=>");
            let followed = after.starts_with('(')
                || (after.starts_with(':') && !after.starts_with("::"))
                || put
                || after.starts_with("||=")
                || after.starts_with("+=")
                || after.starts_with("-=");
            let word_before =
                at > 0 && (bytes[at - 1].is_ascii_alphanumeric() || bytes[at - 1] == b'_');
            if !led && !followed && !word_before && !KEYWORDS.contains(&name) {
                found.push((at, name));
            }
            at = end;
            continue;
        }
        if byte.is_ascii_alphanumeric() {
            let end = body[at..]
                .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
                .map_or(bytes.len(), |end| at + end);
            at = end;
            continue;
        }
        at += 1;
    }
    found
}

/// The names a method's text puts values in, or is handed: its
/// parameters, those of its blocks, and what it assigns.
fn locals(body: &str) -> HashSet<&str> {
    fn names(text: &str) -> impl Iterator<Item = &str> {
        text.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
            .filter(|name| name.starts_with(|c: char| c.is_ascii_lowercase() || c == '_'))
    }
    // What its first line names: its parameters among them.
    let mut found: HashSet<&str> = names(body.lines().next().unwrap_or_default()).collect();
    let mut rest = body;
    while let Some(open) = rest.find('|') {
        let after = &rest[open + 1..];
        let Some(close) = after.find('|') else {
            break;
        };
        if !after[..close].contains('\n') {
            found.extend(names(&after[..close]));
        }
        rest = &after[close + 1..];
    }
    for line in body.lines() {
        let said = line.trim_start();
        let end = said
            .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
            .unwrap_or(said.len());
        let after = said[end..].trim_start();
        let put = after.starts_with("||=")
            || after.starts_with("+=")
            || after.starts_with(',')
            || (after.starts_with('=') && !after.starts_with("==") && !after.starts_with("=~"));
        if end > 0 && put {
            found.insert(&said[..end]);
        }
    }
    found
}

/// Where `body` says `super`, if it does.
fn super_at(body: &str) -> Option<usize> {
    let mut from = 0;
    while let Some(found) = body[from..].find("super") {
        let at = from + found;
        let before = body[..at].chars().next_back();
        let after = body[at + 5..].chars().next();
        let alone = !before
            .is_some_and(|c| c.is_alphanumeric() || c == '_' || c == '.' || c == ':')
            && !after.is_some_and(|c| c.is_alphanumeric() || c == '_');
        let line = &body[body[..at].rfind('\n').map_or(0, |end| end + 1)..at];
        if alone && !line.contains('#') && !line.contains('"') && !line.contains('\'') {
            return Some(at);
        }
        from = at + 5;
    }
    None
}

/// What `class` is made from outside the gem, through the classes of
/// the gem it is made from, if that is no class of Ruby's own.
fn outside_above(read: &GemRead, class: &str) -> Option<String> {
    let mut at = class.to_string();
    for _ in 0..12 {
        let above = read.spaces.get(&at)?.superclass.clone()?;
        if !read.spaces.contains_key(&above) {
            let first = above.split("::").next().unwrap_or(&above);
            return (constant(&above) && !RUNTIME.contains(&first)).then_some(above);
        }
        at = above;
    }
    None
}

/// What a function of a file is: its place, the whole name of the
/// class or module it is a method of, and whether it is that one's
/// own (`def self.x`) or its instances'.
#[derive(Clone)]
struct Method {
    place: u32,
    of: Option<String>,
    own: bool,
}

/// What is called, without space.
fn spaced(callee: &str) -> String {
    callee.chars().filter(|c| !c.is_whitespace()).collect()
}

/// Reads the files of one gem into what it comes to.
#[allow(clippy::too_many_lines)]
fn build(sources: &Sources, files: &[Arc<File>], bounds: &PackageBounds) -> GemRead {
    let mut read = GemRead {
        natives: sources.natives.clone(),
        cut: sources.cut.clone(),
        ..GemRead::default()
    };
    let by_path: HashMap<&str, &File> = files
        .iter()
        .map(|file| (file.path.as_str(), file.as_ref()))
        .collect();
    let readings: Vec<(&Source, &File)> = sources
        .files
        .iter()
        .filter_map(|source| Some((source, *by_path.get(source.path.as_str())?)))
        .collect();
    // Its classes and modules.
    let mut wholes: Vec<Vec<String>> = Vec::new();
    for (_, file) in &readings {
        let layout = &file.facts.layout;
        let whole = whole_names(layout);
        let text: &str = &file.facts.text;
        for (at, space) in layout.spaces.iter().enumerate() {
            if whole[at].is_empty() {
                continue;
            }
            let head = text.get(space.bytes.clone()).unwrap_or_default();
            let class = head.starts_with("class");
            let entry = read.spaces.entry(whole[at].clone()).or_default();
            entry.class |= class;
            if class
                && entry.superclass.is_none()
                && let Some((_, after)) = head.lines().next().unwrap_or_default().split_once('<')
            {
                let after = after.trim_start();
                let end = after
                    .find(|c: char| !(word(c) || c == ':'))
                    .unwrap_or(after.len());
                if constant(&after[..end]) {
                    entry.superclass = Some(after[..end].to_string());
                }
            }
        }
        wholes.push(whole);
    }
    let known = with_outer(read.spaces.keys().cloned());
    // Where a byte of a file is: the whole names of the spaces round
    // it, the innermost last.
    let around_of = |layout: &crate::Layout, whole: &[String], at: usize| -> Vec<String> {
        layout
            .spaces
            .iter()
            .enumerate()
            .filter(|(index, space)| {
                !whole[*index].is_empty() && space.bytes.start <= at && at < space.bytes.end
            })
            .map(|(index, _)| whole[index].clone())
            .collect()
    };
    // What the superclasses are, written out.
    let mut supers: Vec<(String, String)> = Vec::new();
    for ((_, file), whole) in readings.iter().zip(&wholes) {
        let layout = &file.facts.layout;
        for (at, space) in layout.spaces.iter().enumerate() {
            if whole[at].is_empty() {
                continue;
            }
            if let Some(above) = read
                .spaces
                .get(&whole[at])
                .and_then(|space| space.superclass.clone())
            {
                let outer = around_of(layout, whole, space.bytes.start);
                let outer: Vec<&str> = outer
                    .iter()
                    .map(String::as_str)
                    .filter(|one| *one != whole[at])
                    .collect();
                if let Some(found) = lexical(&known, &outer, &above)
                    && found != whole[at]
                {
                    supers.push((whole[at].clone(), found));
                }
            }
        }
    }
    for (class, above) in supers {
        if let Some(space) = read.spaces.get_mut(&class) {
            space.superclass = Some(above);
        }
    }
    let mut reaches: BTreeSet<String> = BTreeSet::new();
    let mut calls_out: BTreeSet<String> = BTreeSet::new();
    let mut seeds: Vec<Seed> = Vec::new();
    let mut edges: Vec<Edge> = Vec::new();
    // Its methods, file by file.
    let mut methods_of: Vec<Vec<Option<Method>>> = Vec::new();
    let mut tops: Vec<u32> = Vec::new();
    for ((source, file), whole) in readings.iter().zip(&wholes) {
        read.files += 1;
        let text: &str = &file.facts.text;
        read.bytes += text.len() as u64;
        let layout = &file.facts.layout;
        let top = read.places.len() as u32;
        read.places.push(PlaceRead {
            module: source.path.clone(),
            ..PlaceRead::default()
        });
        tops.push(top);
        let mut methods: Vec<Option<Method>> = Vec::new();
        for function in &file.facts.functions {
            if function.name.is_empty() {
                methods.push(None);
                continue;
            }
            let at = function.bytes.start;
            let module = layout
                .spaces
                .iter()
                .enumerate()
                .rposition(|(index, space)| {
                    !whole[index].is_empty() && space.bytes.start <= at && at < space.bytes.end
                });
            let head = text.get(function.bytes.clone()).unwrap_or_default();
            // `def self.x`, `def Name.x`.
            let receiver = head
                .strip_prefix("def ")
                .map(str::trim_start)
                .and_then(|rest| rest.split(['(', ' ', '=', '\n']).next())
                .is_some_and(|said| said.contains('.'));
            let own_space = module.is_some_and(|module| {
                let of = &layout.spaces[module];
                of.own
                    || layout.spaces.iter().any(|space| {
                        space.kind == crate::SpaceKind::Own
                            && space.bytes.start <= at
                            && at < space.bytes.end
                            && of.bytes.start <= space.bytes.start
                            && !(space.bytes == function.bytes && !receiver)
                    })
            });
            let own = receiver || own_space;
            let of = module.map(|module| whole[module].clone());
            let place = read.places.len() as u32;
            let shown = match &of {
                Some(of) if own => format!("{of}.{}", function.name),
                Some(of) => format!("{of}#{}", function.name),
                None => function.name.clone(),
            };
            read.places.push(PlaceRead {
                module: source.path.clone(),
                name: shown,
                line: function.at.line,
                ..PlaceRead::default()
            });
            match &of {
                Some(of) => {
                    let space = read.spaces.entry(of.clone()).or_default();
                    let both = module.is_some_and(|module| layout.spaces[module].own);
                    if own {
                        space
                            .singleton
                            .entry(function.name.clone())
                            .or_insert(place);
                    }
                    if !own || both {
                        space.instance.entry(function.name.clone()).or_insert(place);
                    }
                }
                None => read
                    .top
                    .entry(function.name.clone())
                    .or_default()
                    .push(place),
            }
            methods.push(Some(Method { place, of, own }));
        }
        methods_of.push(methods);
    }
    // What each class says of itself: what it takes in, extends, hands
    // on to another, and what a class that takes it in extends.
    let mut handed: Vec<(String, bool, String, Option<String>, u32, String)> = Vec::new();
    for (((source, file), whole), methods) in readings.iter().zip(&wholes).zip(&methods_of) {
        let text: &str = &file.facts.text;
        let layout = &file.facts.layout;
        let functions = &file.facts.functions;
        for call in &file.facts.calls {
            let said = call.callee.trim();
            if !matches!(
                said,
                "include"
                    | "extend"
                    | "prepend"
                    | "def_delegators"
                    | "def_delegator"
                    | "delegate"
                    | "def_instance_delegators"
                    | "def_instance_delegator"
                    | "module_function"
            ) {
                continue;
            }
            let Some(before) = call
                .arguments
                .start
                .checked_sub(said.len())
                .and_then(|start| text.get(call.bytes.start..start))
            else {
                continue;
            };
            let at = call.bytes.start;
            let inside = functions
                .iter()
                .enumerate()
                .filter(|(_, function)| function.bytes.start <= at && at < function.bytes.end)
                .max_by_key(|(_, function)| function.bytes.start)
                .map(|(index, _)| index);
            let around = around_of(layout, whole, at);
            let Some(of) = around.last().cloned() else {
                continue;
            };
            let outer: Vec<&str> = around.iter().map(String::as_str).collect();
            let in_own = layout.spaces.iter().any(|space| {
                space.kind == crate::SpaceKind::Own
                    && space.bytes.start <= at
                    && at < space.bytes.end
            });
            let (named, to) = arguments(text.get(call.arguments.clone()).unwrap_or_default());
            let before = before.trim();
            // `base.extend ClassMethods` in `def self.included(base)`.
            if let Some(index) = inside {
                let method = methods.get(index).cloned().flatten();
                if said == "extend"
                    && method
                        .as_ref()
                        .is_some_and(|method| method.own && functions[index].name == "included")
                {
                    for module in &named {
                        let found =
                            lexical(&known, &outer, module).unwrap_or_else(|| module.clone());
                        read.spaces
                            .entry(of.clone())
                            .or_default()
                            .on_include
                            .push(found);
                    }
                }
                continue;
            }
            if !before.is_empty() {
                continue;
            }
            let line = call.at.line;
            match said {
                "include" | "prepend" | "extend" if !in_own => {
                    for module in &named {
                        if module == "self" {
                            continue;
                        }
                        let found =
                            lexical(&known, &outer, module).unwrap_or_else(|| module.clone());
                        let space = read.spaces.entry(of.clone()).or_default();
                        if said == "extend" {
                            space.extends.push(found);
                        } else {
                            space.includes.push(found);
                        }
                    }
                }
                "module_function" => {
                    let space = read.spaces.entry(of.clone()).or_default();
                    for method in &named {
                        if let Some(place) = space.instance.get(method).copied() {
                            space.singleton.entry(method.clone()).or_insert(place);
                        }
                    }
                }
                "def_delegators" | "def_instance_delegators" if named.len() > 1 => {
                    for method in &named[1..] {
                        handed.push((
                            of.clone(),
                            in_own,
                            method.clone(),
                            Some(named[0].clone()),
                            line,
                            source.path.clone(),
                        ));
                    }
                }
                "def_delegator" | "def_instance_delegator" if named.len() > 1 => {
                    let alias = named.get(2).unwrap_or(&named[1]);
                    handed.push((
                        of.clone(),
                        in_own,
                        alias.clone(),
                        Some(format!("{}\0{}", named[0], named[1])),
                        line,
                        source.path.clone(),
                    ));
                }
                "delegate" if to.is_some() => {
                    for method in &named {
                        handed.push((
                            of.clone(),
                            in_own,
                            method.clone(),
                            to.clone(),
                            line,
                            source.path.clone(),
                        ));
                    }
                }
                _ => {}
            }
        }
    }
    // Each name handed on is a method of its own, which calls what it
    // is handed to and the method of the name, by name.
    let mut by_name_handed: Vec<(u32, String, u32, String)> = Vec::new();
    for (of, own, method, to, line, path) in handed {
        let space = read.spaces.entry(of.clone()).or_default();
        let list = if own {
            &space.singleton
        } else {
            &space.instance
        };
        if list.contains_key(&method) {
            continue;
        }
        let place = read.places.len() as u32;
        read.places.push(PlaceRead {
            module: path,
            name: format!("{of}{}{method}", if own { "." } else { "#" }),
            line,
            ..PlaceRead::default()
        });
        let space = read.spaces.entry(of.clone()).or_default();
        if own {
            space.singleton.insert(method.clone(), place);
        } else {
            space.instance.insert(method.clone(), place);
        }
        let (target, called) = match to.as_deref().and_then(|to| to.split_once('\0')) {
            Some((target, called)) => (target.to_string(), called.to_string()),
            None => (to.unwrap_or_default(), method.clone()),
        };
        if !target.starts_with('@') && !target.is_empty() {
            let reader = if own {
                read.singleton(&of, &target, 0)
            } else {
                read.instance(&of, &target, 0)
            };
            if let Some(reader) = reader {
                edges.push(Edge {
                    from: place,
                    to: reader,
                    line,
                    callee: target.clone(),
                    how: StepHow::Own,
                    within: None,
                });
            }
        }
        by_name_handed.push((place, called, line, format!("{target}.{method}")));
    }
    // The methods of each name, for a call by name alone: each with
    // the class it is of.
    let mut by_name: HashMap<String, Vec<(u32, String)>> = HashMap::new();
    for (whole, space) in &read.spaces {
        for (method, place) in &space.instance {
            by_name
                .entry(method.clone())
                .or_default()
                .push((*place, whole.clone()));
        }
    }
    // The class furthest up what `class` is made from that has the
    // method: classes that share one have one method between them.
    let family = |read: &GemRead, class: &str, method: &str| -> String {
        let mut at = class.to_string();
        for _ in 0..12 {
            // What it is made from, or a module it takes in, that has
            // the method too.
            let above = read.spaces.get(&at).and_then(|space| {
                space
                    .superclass
                    .iter()
                    .chain(&space.includes)
                    .find(|above| read.instance(above, method, 0).is_some())
                    .cloned()
            });
            match above {
                Some(above) => at = above,
                None => break,
            }
        }
        at
    };
    let mut dropped = 0usize;
    // A call by name alone: to the methods of that name, where few
    // classes have one, those of the calling file first.
    let mut by_name_edges = |from: u32,
                             method: &str,
                             line: u32,
                             callee: &str,
                             file: &str,
                             read: &GemRead,
                             edges: &mut Vec<Edge>,
                             within: Option<&Within>| {
        let Some(all) = by_name.get(method) else {
            return;
        };
        let families: Vec<(u32, String)> = all
            .iter()
            .map(|(place, class)| (*place, family(read, class, method)))
            .collect();
        let near: BTreeSet<&String> = families
            .iter()
            .filter(|(place, _)| read.places[*place as usize].module == file)
            .map(|(_, family)| family)
            .collect();
        let chosen: BTreeSet<&String> = if near.is_empty() {
            families.iter().map(|(_, family)| family).collect()
        } else {
            near
        };
        let candidates: Vec<u32> = families
            .iter()
            .filter(|(_, family)| chosen.contains(family))
            .map(|(place, _)| *place)
            .collect();
        if chosen.len() > bounds.candidates || candidates.len() > 16 {
            dropped += 1;
            return;
        }
        for to in candidates {
            if to != from {
                edges.push(Edge {
                    from,
                    to,
                    line,
                    callee: callee.to_string(),
                    how: StepHow::Name,
                    within: within.cloned(),
                });
            }
        }
    };
    for (place, method, line, callee) in by_name_handed {
        let file = read.places[place as usize].module.clone();
        by_name_edges(
            place, &method, line, &callee, &file, &read, &mut edges, None,
        );
    }
    // The classes by the last name of each.
    let mut by_last: HashMap<String, Vec<String>> = HashMap::new();
    for whole in read.spaces.keys() {
        let last = whole.rsplit("::").next().unwrap_or(whole);
        by_last
            .entry(last.to_string())
            .or_default()
            .push(whole.clone());
    }
    // Each call.
    for (file_index, ((((source, file), whole), methods), top)) in readings
        .iter()
        .zip(&wholes)
        .zip(&methods_of)
        .zip(&tops)
        .enumerate()
    {
        let facts = &file.facts;
        let text: &str = &facts.text;
        let layout = &facts.layout;
        let functions = &facts.functions;
        // The named function a byte is in.
        let named_at = |at: usize| -> Option<usize> {
            functions
                .iter()
                .enumerate()
                .filter(|(index, function)| {
                    function.bytes.start <= at
                        && at < function.bytes.end
                        && methods[*index].is_some()
                })
                .max_by_key(|(_, function)| function.bytes.start)
                .map(|(index, _)| index)
        };
        // Where a door or a call at `bytes` is written: in the method
        // round it. None at the top of a file.
        let within_of = |bytes: &std::ops::Range<usize>| -> Option<Within> {
            let index = named_at(bytes.start)?;
            Some(Within {
                file: file_index as u32,
                bytes: bytes.clone(),
                scope: functions[index].bytes.clone(),
            })
        };
        let mut own_doors: HashSet<usize> = HashSet::new();
        for site in &facts.effects {
            if site.sure {
                reaches.insert(site.effect.clone());
            }
            if site.call {
                own_doors.insert(site.bytes.start);
            }
            let place = named_at(site.bytes.start)
                .and_then(|index| methods[index].as_ref())
                .map_or(*top, |method| method.place);
            seeds.push(Seed {
                place,
                what: site.effect.clone(),
                certain: site.sure,
                door: if site.module.is_empty() {
                    site.name.clone()
                } else {
                    format!("{}.{}", site.module, site.name)
                },
                line: site.at.line,
                outside: false,
                within: within_of(&site.bytes),
            });
        }
        for call in &facts.calls {
            if own_doors.contains(&call.bytes.start) {
                continue;
            }
            let method = call.callee.trim();
            let Some(before) = call
                .arguments
                .start
                .checked_sub(method.len())
                .and_then(|start| text.get(call.bytes.start..start))
                .map(str::trim)
            else {
                continue;
            };
            if !method.chars().all(|c| word(c) || "?!=".contains(c)) {
                continue;
            }
            let at = call.bytes.start;
            let caller = named_at(at).and_then(|index| methods[index].clone());
            let from = caller.as_ref().map_or(*top, |caller| caller.place);
            let line = call.at.line;
            let callee = spaced(&format!("{before}{method}"));
            let around = around_of(layout, whole, at);
            let outer: Vec<&str> = around.iter().map(String::as_str).collect();
            let within = within_of(&call.bytes);
            let edge = |to: Option<u32>, how: StepHow, edges: &mut Vec<Edge>| -> bool {
                match to {
                    Some(to) => {
                        if to != from {
                            edges.push(Edge {
                                from,
                                to,
                                line,
                                callee: callee.clone(),
                                how,
                                within: within.clone(),
                            });
                        }
                        true
                    }
                    None => false,
                }
            };
            // Sent to nothing, or to `self`.
            let on_self = before.is_empty() || before == "self." || before == "self&.";
            if on_self {
                let found = match &caller {
                    Some(Method {
                        of: Some(of), own, ..
                    }) => {
                        if *own && method == "new" {
                            read.instance(of, "initialize", 0)
                        } else if *own {
                            read.singleton(of, method, 0)
                        } else {
                            read.instance(of, method, 0)
                        }
                    }
                    _ => None,
                };
                if edge(found, StepHow::Own, &mut edges) {
                    continue;
                }
                // A method written at the top of a file is Object's.
                if let Some(all) = read.top.get(method) {
                    let how = if all.len() == 1 {
                        StepHow::Import
                    } else {
                        StepHow::Name
                    };
                    for to in all.clone() {
                        edge(Some(to), how, &mut edges);
                    }
                }
                continue;
            }
            // Sent to a constant.
            if let Some(on) = layout.sent_to(call) {
                match lexical(&known, &outer, on) {
                    Some(class) => {
                        let found = if method == "new"
                            && read
                                .spaces
                                .get(&class)
                                .is_none_or(|space| !space.singleton.contains_key("new"))
                        {
                            read.instance(&class, "initialize", 0)
                        } else {
                            read.singleton(&class, method, 0)
                        };
                        let made = edge(found, StepHow::Import, &mut edges);
                        if method == "new" {
                            // What it is made from outside the gem is
                            // made too (`class Client < ::RedisClient`).
                            let (mut places, mut outside) = (Vec::new(), Vec::new());
                            read.all_instance(&class, 0, &mut places, &mut outside);
                            for above in outside {
                                let first = above.split("::").next().unwrap_or(&above);
                                if RUNTIME.contains(&first) {
                                    continue;
                                }
                                calls_out.insert(above.clone());
                                seeds.push(Seed {
                                    place: from,
                                    what: format!("{above}.new"),
                                    certain: true,
                                    door: callee.clone(),
                                    line,
                                    outside: true,
                                    within: within.clone(),
                                });
                            }
                            // Made by a class's own `new` and handed
                            // on (`Faraday.new` makes a
                            // `Faraday::Connection`): what it makes is
                            // taken hold of, whose methods are called
                            // later.
                            if caller.as_ref().is_some_and(|caller| {
                                caller.own
                                    && read.places[caller.place as usize].name.ends_with(".new")
                            }) {
                                let (mut places, mut outside) = (Vec::new(), Vec::new());
                                read.all_instance(&class, 0, &mut places, &mut outside);
                                for place in places {
                                    edge(Some(place), StepHow::Value, &mut edges);
                                }
                            }
                            continue;
                        }
                        if made {
                            continue;
                        }
                        // Had from what it is made from outside the
                        // gem (`Client.config` of `Client < ::RedisClient`).
                        if let Some(above) = outside_above(&read, &class) {
                            calls_out.insert(above.clone());
                            seeds.push(Seed {
                                place: from,
                                what: format!("{above}.{method}"),
                                certain: true,
                                door: callee.clone(),
                                line,
                                outside: true,
                                within: within.clone(),
                            });
                            continue;
                        }
                        let missing_here = read
                            .spaces
                            .get(&class)
                            .is_some_and(|space| space.singleton.contains_key("method_missing"));
                        if read.native() && !missing_here {
                            seeds.push(Seed {
                                place: from,
                                what: "native".to_string(),
                                certain: false,
                                door: format!("{class}.{method}"),
                                line,
                                outside: false,
                                within: within.clone(),
                            });
                            continue;
                        }
                        // Made some way the text does not say
                        // (`method_missing`, `class_eval`): by name.
                        if !call.builtin && !COMMON.contains(&method) {
                            by_name_edges(
                                from,
                                method,
                                line,
                                &callee,
                                &source.path,
                                &read,
                                &mut edges,
                                within.as_ref(),
                            );
                        }
                    }
                    None => {
                        let path = on.trim_start_matches("::");
                        let first = path.split("::").next().unwrap_or(path);
                        if read.in_c.iter().any(|defined| defined == first) {
                            seeds.push(Seed {
                                place: from,
                                what: "native".to_string(),
                                certain: true,
                                door: format!("{path}.{method}"),
                                line,
                                outside: false,
                                within: within.clone(),
                            });
                        } else if !RUNTIME.contains(&first) || path.contains("::") {
                            calls_out.insert(path.to_string());
                            seeds.push(Seed {
                                place: from,
                                what: format!("{path}.{method}"),
                                certain: true,
                                door: callee.clone(),
                                line,
                                outside: true,
                                within: within.clone(),
                            });
                        }
                    }
                }
                continue;
            }
            // Sent to what its class makes: `new.get`, `Client.new(..).get`.
            let made = before
                .strip_suffix('.')
                .or_else(|| before.strip_suffix("&."))
                .map(str::trim);
            if let Some(made) = made {
                let made = match made.strip_suffix(')') {
                    Some(open) => open.rfind('(').map_or(made, |start| &made[..start]),
                    None => made,
                };
                let class = if made == "new" {
                    caller
                        .as_ref()
                        .filter(|caller| caller.own)
                        .and_then(|caller| caller.of.clone())
                } else {
                    made.strip_suffix(".new")
                        .filter(|on| constant(on))
                        .and_then(|on| lexical(&known, &outer, on))
                };
                if let Some(class) = class
                    && edge(read.instance(&class, method, 0), StepHow::Typed, &mut edges)
                {
                    continue;
                }
            }
            // A value named for a class of the gem's
            // (`connection_adapter.call`, `@session.fetch`): that
            // class's method, by name.
            let receiver = before
                .strip_suffix("&.")
                .or_else(|| before.strip_suffix('.'))
                .map(|receiver| receiver.trim_start_matches('@'))
                .filter(|receiver| {
                    !receiver.is_empty()
                        && receiver
                            .chars()
                            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
                });
            if let Some(receiver) = receiver {
                let camel: String = receiver
                    .split('_')
                    .map(|part| {
                        let mut chars = part.chars();
                        chars.next().map_or(String::new(), |first| {
                            first.to_ascii_uppercase().to_string() + chars.as_str()
                        })
                    })
                    .collect();
                let class = lexical(&known, &outer, &camel).or_else(|| {
                    by_last
                        .get(&camel)
                        .filter(|all| all.len() == 1)
                        .map(|all| all[0].clone())
                });
                if let Some(class) = class {
                    let found = read
                        .instance(&class, method, 0)
                        .or_else(|| read.singleton(&class, method, 0));
                    if edge(found, StepHow::Name, &mut edges) {
                        continue;
                    }
                }
            }
            // A method of a value: by its name alone.
            if call.builtin || COMMON.contains(&method) || method.ends_with('=') {
                continue;
            }
            by_name_edges(
                from,
                method,
                line,
                &callee,
                &source.path,
                &read,
                &mut edges,
                within.as_ref(),
            );
        }
    }
    // A method called by its name alone, handed nothing and with no
    // brackets (`current = http`), is no call in the tree: it is one
    // where the name is a method of the same class, of the same kind,
    // and nothing in the method is put in a name of it.
    for (file_index, ((file, methods), _)) in readings
        .iter()
        .map(|(_, file)| *file)
        .zip(&methods_of)
        .zip(&tops)
        .enumerate()
    {
        let text: &str = &file.facts.text;
        for (index, function) in file.facts.functions.iter().enumerate() {
            let Some(Method {
                place,
                of: Some(of),
                own,
            }) = methods[index].clone()
            else {
                continue;
            };
            let Some(body) = text.get(function.bytes.clone()) else {
                continue;
            };
            let locals = locals(body);
            // `super`: the method of the class it is made from, in the
            // gem or outside it.
            let first_line = body.find('\n').unwrap_or(body.len());
            if let Some(at) = super_at(&body[first_line..]) {
                let byte = function.bytes.start + first_line + at;
                let line = text[..byte].matches('\n').count() as u32;
                let above = read
                    .spaces
                    .get(&of)
                    .and_then(|space| space.superclass.clone());
                let inside = above.as_ref().and_then(|above| {
                    if own {
                        read.singleton(above, &function.name, 0)
                    } else {
                        read.instance(above, &function.name, 0)
                    }
                });
                let within = Some(Within {
                    file: file_index as u32,
                    bytes: byte..byte + "super".len(),
                    scope: function.bytes.clone(),
                });
                if let Some(to) = inside {
                    edges.push(Edge {
                        from: place,
                        to,
                        line,
                        callee: "super".to_string(),
                        how: StepHow::Own,
                        within,
                    });
                } else if let Some(above) = outside_above(&read, &of) {
                    let what = format!("{above}{}{}", if own { "." } else { "#" }, function.name);
                    calls_out.insert(above);
                    seeds.push(Seed {
                        place,
                        what,
                        certain: true,
                        door: "super".to_string(),
                        line,
                        outside: true,
                        within,
                    });
                }
            }
            for (at, name) in bare_names(body) {
                if locals.contains(name) {
                    continue;
                }
                let found = if own {
                    read.singleton(&of, name, 0)
                } else {
                    read.instance(&of, name, 0)
                };
                if let Some(to) = found
                    && to != place
                {
                    let byte = function.bytes.start + at;
                    edges.push(Edge {
                        from: place,
                        to,
                        line: text[..byte].matches('\n').count() as u32,
                        callee: name.to_string(),
                        how: StepHow::Own,
                        within: Some(Within {
                            file: file_index as u32,
                            bytes: byte..byte + name.len(),
                            scope: function.bytes.clone(),
                        }),
                    });
                }
            }
        }
    }
    read.dropped = dropped;
    // Each thing up the calls: by certain calls from certain seeds,
    // then by any; of a read of the environment, whether what is read
    // is handed out of the method along the way.
    let texts: Vec<&str> = readings
        .iter()
        .map(|(_, file)| &file.facts.text[..])
        .collect();
    spread(&mut read.places, &edges, &seeds, &Handing::ruby(texts));
    read.calls_out = calls_out.into_iter().collect();
    read.reaches = reaches.into_iter().collect();
    read
}

// ---- The locator ----

impl Locator for Ruby {
    fn language(&self) -> &'static str {
        "ruby"
    }

    fn family(&self) -> &'static str {
        "ruby"
    }

    fn roots(&self, folder: &Path, listed: &[String], environment: &Environment) -> Vec<PathBuf> {
        Self::gem_dirs(folder, listed, environment).0
    }

    fn locate(&self, roots: &[PathBuf], name: &str) -> Option<Located> {
        let spec = Self::every(roots)
            .into_iter()
            .find(|spec| spec.name == name)?;
        let (dir, root) = Self::find(roots, Path::new(""), &spec)?;
        Some(located(&spec, dir, root))
    }

    fn package_of(&self, _module: &str) -> Option<String> {
        // `require` names a file, not a gem: a gem is found by the
        // constants the folder calls (`read_folder`).
        None
    }

    fn runtime(&self, name: &str) -> bool {
        RUNTIME.contains(&name)
    }

    fn own(&self, _name: &str, _paths: &mut dyn Iterator<Item = &str>) -> (bool, bool) {
        (false, false)
    }

    fn sources(&self, located: &Located, bounds: &PackageBounds) -> Sources {
        let Held::Folder(dir) = &located.held else {
            return Sources::default();
        };
        let mut sources = Sources::default();
        let (ruby, left_out) = files_under(&dir.join("lib"), &[".rb"], bounds.files);
        let mut bytes = 0u64;
        let mut over = 0usize;
        for (inside, file) in ruby {
            let size = fs::metadata(&file).map_or(0, |data| data.len());
            if bytes + size > bounds.bytes {
                over += 1;
                continue;
            }
            bytes += size;
            let path = format!("lib/{inside}");
            sources.files.push(Source {
                module: path.clone(),
                path,
                package: false,
                file,
            });
        }
        let (compiled, _) = files_under(&dir.join("lib"), &[".so", ".bundle"], bounds.files);
        sources.natives.extend(
            compiled
                .into_iter()
                .map(|(inside, _)| format!("lib/{inside}")),
        );
        let (ext, _) = files_under(&dir.join("ext"), &["extconf.rb"], bounds.files);
        sources
            .natives
            .extend(ext.into_iter().map(|(inside, _)| format!("ext/{inside}")));
        sources.natives.sort();
        if left_out + over > 0 {
            sources.cut = Some(format!(
                "{} of its files were not read: a gem is read up to {} files and {} bytes",
                left_out + over,
                bounds.files,
                bounds.bytes
            ));
        }
        sources
    }

    fn absolute(&self, _from: &str, _package: bool, module: &str) -> Option<String> {
        Some(module.to_string())
    }

    fn outline(&self, _text: &str) -> Outline {
        Outline::default()
    }

    fn typed(&self, _body: &str) -> Vec<Typed> {
        Vec::new()
    }

    fn variables(&self) -> &'static [&'static str] {
        VARIABLES
    }

    fn name_of(&self, _package: &str, name: &str) -> bool {
        // A gem's names are its constants' (`Faraday.get` of
        // `faraday`), not written out from the gem's name.
        name.split_once(['.', '#']).is_some_and(|(path, method)| {
            constant(path) && !path.starts_with("::") && !method.is_empty()
        })
    }

    fn read_folder(
        &self,
        asked: &Asked<'_>,
        listed: &[String],
        files: &[File],
        languages: &mut Languages,
        readers: &mut Readers,
        go_on: &(dyn Fn() -> bool + Sync),
        progress: &dyn Fn(&str, usize, usize),
        all: &mut Packages,
    ) -> bool {
        read(
            self, asked, listed, files, languages, readers, go_on, progress, all,
        );
        true
    }
}

fn located(spec: &Spec, dir: PathBuf, root: PathBuf) -> Located {
    Located {
        name: spec.name.clone(),
        version: Some(spec.version.clone()),
        distribution: None,
        root,
        held: Held::Folder(dir),
    }
}

// ---- A gem read where it is installed ----

/// One gem read where it is installed.
struct Live {
    located: Located,
    read: GemRead,
    digest: Option<String>,
    parsed: usize,
    cached: bool,
    millis: u64,
}

/// Reads one gem: from what is kept of it by its content, or through
/// its files.
fn read_gem(
    locator: &Ruby,
    located: Located,
    asked: &Asked<'_>,
    languages: &mut Languages,
    readers: &mut Readers,
    go_on: &(dyn Fn() -> bool + Sync),
) -> Option<Live> {
    let started = Instant::now();
    let (sources, by_path, digest) = texts(locator, &located, &asked.bounds);
    let key = digest.as_ref().map(|digest| {
        format!(
            "gem-{digest}-{}-{READ}-{}",
            readers.tag("ruby"),
            asked.bounds.candidates
        )
    });
    if let (Some(lasting), Some(key)) = (&asked.lasting, &key)
        && let Some(Some(bytes)) = lasting.find(std::slice::from_ref(key)).into_iter().next()
        && let Ok(read) = serde_json::from_slice::<GemRead>(&bytes)
    {
        return Some(Live {
            located,
            read,
            digest,
            parsed: 0,
            cached: true,
            millis: started.elapsed().as_millis() as u64,
        });
    }
    let wanted: Vec<(String, String)> = sources
        .files
        .iter()
        .filter(|source| by_path.contains_key(&source.path))
        .map(|source| (source.path.clone(), "ruby".to_string()))
        .collect();
    let mut kept = Kept::lasting(asked.lasting.clone());
    let text_of = |path: &str| by_path.get(path).cloned();
    let read_all = readers.read_all(languages, &wanted, &text_of, &mut kept, go_on);
    if read_all.stopped {
        return None;
    }
    let mut read = build(&sources, &read_all.files, &asked.bounds);
    read.constants = super::evidence_of(readers, &read_all.files);
    // What its C extension defines, which the cheap pass read.
    if let Held::Folder(dir) = &located.held {
        read.in_c = opened(dir, &asked.bounds, asked.lasting.as_ref()).in_c;
    }
    if let (Some(lasting), Some(key)) = (&asked.lasting, key)
        && let Ok(bytes) = serde_json::to_vec(&read)
    {
        lasting.keep(vec![(key, bytes)]);
    }
    Some(Live {
        located,
        read,
        digest,
        parsed: read_all.parsed,
        cached: false,
        millis: started.elapsed().as_millis() as u64,
    })
}

// ---- What a name reaches, across the gems read ----

/// A name of a gem: the gem, and the name.
type NameOf = (String, String);

struct Linker<'a> {
    live: &'a BTreeMap<String, Live>,
    index: &'a Index,
    bounds: PackageBounds,
    known: RefCell<HashMap<NameOf, Arc<Vec<NameEffect>>>>,
    going: RefCell<HashSet<(String, String)>>,
}

impl Linker<'_> {
    /// The calls from `place` of `gem` towards `what`, as lines, and
    /// the door at the end with its line.
    fn walk(
        &self,
        gem: &str,
        mut place: u32,
        what: &str,
        outside: bool,
    ) -> (Vec<String>, Option<(String, u32, u32)>) {
        let Some(live) = self.live.get(gem) else {
            return (Vec::new(), None);
        };
        let read = &live.read;
        let mut lines = Vec::new();
        for _ in 0..read.places.len().min(64) {
            let at = &read.places[place as usize];
            let list = if outside { &at.refs } else { &at.effects };
            let Some(got) = list.iter().find(|got| got.what == what) else {
                return (lines, None);
            };
            let name = if at.name.is_empty() {
                "the file".to_string()
            } else {
                at.name.clone()
            };
            match (&got.step, &got.door) {
                (Some(step), _) => {
                    let how = match step.how {
                        StepHow::Name => " (by name, not sure)",
                        StepHow::Value => " (what it makes, not sure)",
                        StepHow::Made => " (not sure)",
                        _ => "",
                    };
                    lines.push(format!(
                        "{gem}/{}:{}  {name} calls {}{how}",
                        at.module,
                        step.line + 1,
                        step.callee
                    ));
                    place = step.to;
                }
                (None, Some((door, line))) => {
                    return (lines, Some((door.clone(), *line, place)));
                }
                (None, None) => return (lines, None),
            }
        }
        (lines, None)
    }

    /// What `place` of `gem` reaches, in it and through the gems it
    /// calls.
    fn place(&self, gem: &str, place: u32, depth: usize) -> Vec<NameEffect> {
        let Some(live) = self.live.get(gem) else {
            return Vec::new();
        };
        let at = &live.read.places[place as usize];
        let mut all: Vec<NameEffect> = Vec::new();
        for got in &at.effects {
            let (mut lines, end) = self.walk(gem, place, &got.what, false);
            let Some((door, line, last)) = end else {
                continue;
            };
            let here = &live.read.places[last as usize];
            let name = if here.name.is_empty() {
                "the file"
            } else {
                here.name.as_str()
            };
            lines.push(format!(
                "{gem}/{}:{}  {name} reaches {door}: {}",
                here.module,
                line + 1,
                got.what
            ));
            merged(
                &mut all,
                [NameEffect {
                    effect: got.what.clone(),
                    certain: got.certain && !got.inside,
                    via: door,
                    chain: lines,
                    inside: got.inside,
                }],
            );
        }
        if depth >= self.bounds.depth {
            return all;
        }
        for got in &at.refs {
            let Some(cut) = got.what.rfind(['.', '#']) else {
                continue;
            };
            let path = &got.what[..cut];
            let Owner::Gems(owners, sure) = self.index.owner(path) else {
                continue;
            };
            let (mut lines, end) = self.walk(gem, place, &got.what, true);
            if let Some((door, line, last)) = end {
                let here = &live.read.places[last as usize];
                let name = if here.name.is_empty() {
                    "the file"
                } else {
                    here.name.as_str()
                };
                lines.push(format!(
                    "{gem}/{}:{}  {name} calls {door}",
                    here.module,
                    line + 1
                ));
            }
            for owner in owners {
                let other = self.index.gems[owner].spec.name.as_str();
                if other == gem {
                    continue;
                }
                for one in self.name(other, &got.what, depth + 1).iter() {
                    let mut chain = lines.clone();
                    chain.extend(one.chain.iter().cloned());
                    // Certain all the way, but what is read is used
                    // inside on one side or the other.
                    let way = got.certain && sure && (one.certain || one.inside);
                    let inside = way && configures(&one.effect) && (got.inside || one.inside);
                    merged(
                        &mut all,
                        [NameEffect {
                            effect: one.effect.clone(),
                            certain: way && !inside,
                            via: one.via.clone(),
                            chain,
                            inside,
                        }],
                    );
                }
            }
        }
        all
    }

    /// Where `name` (`Const::Path.method`, `Const::Path#method`) is in
    /// `gem`: its places, how they are reached, and whether a method
    /// of that name is made some way the text does not say.
    fn places(&self, gem: &str, name: &str) -> Option<(Vec<u32>, Vec<String>, bool)> {
        let read = &self.live.get(gem)?.read;
        let at = name.rfind(['.', '#'])?;
        let (path, method, own) = (&name[..at], &name[at + 1..], &name[at..=at] == ".");
        let space = read.spaces.get(path)?;
        if own && method == "new" && !space.singleton.contains_key("new") {
            let (mut places, mut outside) = (Vec::new(), Vec::new());
            read.all_instance(path, 0, &mut places, &mut outside);
            return Some((places, outside, false));
        }
        let found = if own {
            read.singleton(path, method, 0)
        } else {
            read.instance(path, method, 0)
        };
        if let Some(place) = found {
            return Some((vec![place], Vec::new(), false));
        }
        let missing = own && read.singleton(path, "method_missing", 0).is_some();
        missing.then(|| (Vec::new(), Vec::new(), true))
    }

    /// What `name` of `gem` reaches.
    fn name(&self, gem: &str, name: &str, depth: usize) -> Arc<Vec<NameEffect>> {
        let key = (gem.to_string(), name.to_string());
        if let Some(known) = self.known.borrow().get(&key) {
            return known.clone();
        }
        if !self.going.borrow_mut().insert(key.clone()) {
            return Arc::default();
        }
        let mut all: Vec<NameEffect> = Vec::new();
        if let Some(live) = self.live.get(gem) {
            let read = &live.read;
            match self.places(gem, name) {
                Some((places, outside, missing)) => {
                    // A class made (`Client.new` with no `new` of its
                    // own) is all of its methods; which are called on
                    // what it makes is not followed, so what only one
                    // other than `initialize` reaches is not certain,
                    // as a Go or Rust constructor's type is.
                    let made = name
                        .strip_suffix(".new")
                        .filter(|class| {
                            read.spaces
                                .get(*class)
                                .is_some_and(|space| !space.singleton.contains_key("new"))
                        })
                        .map(|class| (class, read.instance(class, "initialize", 0)));
                    for place in places {
                        let mut reached = self.place(gem, place, depth);
                        if let Some((class, initialize)) = made
                            && Some(place) != initialize
                        {
                            let method = &read.places[place as usize].name;
                            for one in &mut reached {
                                if one.certain || one.inside {
                                    one.chain.insert(
                                        0,
                                        format!(
                                            "{name} calls {method} (of the {class} it makes, not sure)"
                                        ),
                                    );
                                }
                                one.certain = false;
                                one.inside = false;
                            }
                        }
                        merged(&mut all, reached);
                    }
                    for above in outside {
                        if let Owner::Gems(owners, sure) = self.index.owner(&above)
                            && depth < self.bounds.depth
                        {
                            for owner in owners {
                                let other = &self.index.gems[owner].spec.name;
                                for one in
                                    self.name(other, &format!("{above}.new"), depth + 1).iter()
                                {
                                    let mut one = one.clone();
                                    one.certain &= sure;
                                    one.inside &= sure;
                                    merged(&mut all, [one]);
                                }
                            }
                        }
                    }
                    if missing {
                        // `method_missing` hands it on: the methods
                        // of its name, by name.
                        let method = name.rsplit(['.', '#']).next().unwrap_or(name);
                        let mut candidates: Vec<(&String, u32)> = read
                            .spaces
                            .iter()
                            .filter_map(|(whole, space)| {
                                Some((whole, *space.instance.get(method)?))
                            })
                            .collect();
                        candidates.truncate(16);
                        if candidates.len() <= self.bounds.candidates {
                            for (whole, place) in candidates {
                                for mut one in self.place(gem, place, depth) {
                                    one.certain = false;
                                    one.inside = false;
                                    one.chain.insert(
                                        0,
                                        format!(
                                            "{name} is no method written out; method_missing hands it on: {whole}#{method} (by name, not sure)"
                                        ),
                                    );
                                    merged(&mut all, [one]);
                                }
                            }
                        }
                    }
                }
                None => {
                    let path = name.split(['.', '#']).next().unwrap_or(name);
                    let top = path.split("::").next().unwrap_or(path);
                    let only_c = read.in_c.iter().any(|defined| defined == top)
                        && !read.spaces.contains_key(path);
                    if only_c || read.native() {
                        all.push(NameEffect {
                            effect: "native".to_string(),
                            certain: only_c,
                            via: name.to_string(),
                            chain: vec![format!(
                                "{name} is not written in Ruby in {gem}, which is compiled: what it does is not read"
                            )],
                            inside: false,
                        });
                    }
                }
            }
        }
        all.sort_by(|a, b| a.effect.cmp(&b.effect));
        self.going.borrow_mut().remove(&key);
        let all = Arc::new(all);
        if self.going.borrow().is_empty() || depth == 0 {
            self.known.borrow_mut().insert(key, all.clone());
        }
        all
    }

    /// Whether `name` is anything in `gem` as read.
    fn found(&self, gem: &str, name: &str) -> bool {
        self.places(gem, name).is_some()
            || self.live.get(gem).is_some_and(|live| live.read.native())
    }

    /// Every effect `gem` reaches: its own, and those of the gems it
    /// calls that were read.
    fn reaches(&self, gem: &str) -> Vec<String> {
        let mut seen: BTreeSet<String> = BTreeSet::new();
        let mut effects: BTreeSet<String> = BTreeSet::new();
        let mut queue = vec![gem.to_string()];
        while let Some(at) = queue.pop() {
            if !seen.insert(at.clone()) {
                continue;
            }
            if let Some(live) = self.live.get(&at) {
                effects.extend(live.read.reaches.iter().cloned());
                if live.read.native() {
                    effects.insert("native".to_string());
                }
                queue.extend(self.calls(&at));
            }
        }
        effects.into_iter().collect()
    }

    /// The gems `gem` calls that were read.
    fn calls(&self, gem: &str) -> Vec<String> {
        let Some(live) = self.live.get(gem) else {
            return Vec::new();
        };
        let mut found: BTreeSet<String> = BTreeSet::new();
        for path in &live.read.calls_out {
            if let Owner::Gems(owners, _) = self.index.owner(path) {
                for owner in owners {
                    let other = &self.index.gems[owner].spec.name;
                    if other != gem && self.live.contains_key(other) {
                        found.insert(other.clone());
                    }
                }
            }
        }
        found.into_iter().collect()
    }
}

// ---- A folder's gems ----

/// Who the effects lock says a constant path is of: the ruby
/// packages that have `name` itself, or the one whose names share the
/// longest part of the path with it; or one a person declared whose
/// name spells the path.
fn lock_owners<'a>(lock: Option<&'a crate::Lock>, path: &str, name: &str) -> Vec<&'a Locked> {
    let Some(lock) = lock else {
        return Vec::new();
    };
    let ruby: Vec<&Locked> = lock
        .packages
        .iter()
        .filter(|package| package.language == "ruby")
        .collect();
    let having: Vec<&Locked> = ruby
        .iter()
        .copied()
        .filter(|package| package.names.iter().any(|had| had.name == name))
        .collect();
    if !having.is_empty() {
        return having;
    }
    let parts: Vec<&str> = path.split("::").collect();
    for length in (1..=parts.len()).rev() {
        let part = parts[..length].join("::");
        let having: Vec<&Locked> = ruby
            .iter()
            .copied()
            .filter(|package| {
                package.names.iter().any(|had| {
                    had.name
                        .split(['.', '#'])
                        .next()
                        .is_some_and(|of| of == part || of.starts_with(&format!("{part}::")))
                })
            })
            .collect();
        if !having.is_empty() {
            return having;
        }
    }
    (1..=parts.len())
        .rev()
        .find_map(|length| {
            let wanted: String = parts[..length].iter().map(|part| plain(part)).collect();
            ruby.iter()
                .find(|package| plain(&package.name) == wanted)
                .copied()
        })
        .into_iter()
        .collect()
}

/// What the folder's gems come to, into `all`.
#[allow(clippy::too_many_arguments, clippy::too_many_lines)]
fn read(
    locator: &Ruby,
    asked: &Asked<'_>,
    record: &[String],
    files: &[File],
    languages: &mut Languages,
    readers: &mut Readers,
    go_on: &(dyn Fn() -> bool + Sync),
    progress: &dyn Fn(&str, usize, usize),
    all: &mut Packages,
) {
    let language = locator.language();
    let written: Vec<usize> = (0..files.len())
        .filter(|index| files[*index].family == locator.family())
        .filter(|index| !asked.left.out(&files[*index].path))
        .collect();
    if written.is_empty() && record.is_empty() {
        return;
    }
    let empty: Vec<String> = Vec::new();
    let listed = asked.listed.get(language).unwrap_or(&empty);
    let (dirs, listed_dirs) = Ruby::gem_dirs(asked.folder, listed, asked.environment);
    all.roots
        .extend(dirs.iter().map(|dir| dir.to_string_lossy().into_owned()));
    let lockfile = fs::read_to_string(asked.folder.join("Gemfile.lock")).ok();
    let specs: Vec<Spec> = match &lockfile {
        Some(text) => gemfile_lock(text),
        None => Ruby::every(&listed_dirs),
    };
    if lockfile.is_none() && !specs.is_empty() {
        all.problems.push(
            "there is no Gemfile.lock: each gem in the folders [dependencies] ruby lists is \
             taken at the highest version there"
                .to_string(),
        );
    }
    // What the folder opens: its own files', and its own gems'.
    let mut opens: Vec<String> = Vec::new();
    let mut wholes: HashMap<usize, Vec<String>> = HashMap::new();
    for &index in &written {
        let whole = whole_names(&files[index].facts.layout);
        opens.extend(whole.iter().filter(|name| !name.is_empty()).cloned());
        wholes.insert(index, whole);
    }
    for spec in &specs {
        if let From::Path(path) = &spec.from
            && Ruby::find(&dirs, asked.folder, spec).is_none()
        {
            let (ruby, _) = files_under(
                &asked.folder.join(path).join("lib"),
                &[".rb"],
                asked.bounds.files,
            );
            for (_, file) in ruby {
                if let Ok(text) = fs::read_to_string(file) {
                    opens.extend(opens_in(&text));
                }
            }
        }
    }
    // The last name of each, for what is said unknown below.
    let mut anywhere: HashSet<String> = opens
        .iter()
        .filter_map(|name| name.rsplit("::").next())
        .map(str::to_string)
        .collect();
    let folders = with_outer(opens.into_iter());
    // The constant paths the folder calls, and the names of each.
    let mut used: BTreeMap<String, BTreeMap<String, Vec<(usize, usize)>>> = BTreeMap::new();
    for &index in &written {
        let facts = &files[index].facts;
        let layout = &facts.layout;
        let whole = &wholes[&index];
        for (at, call) in facts.calls.iter().enumerate() {
            let Some(on) = layout.sent_to(call) else {
                continue;
            };
            let method = call.callee.trim();
            if method.is_empty() || !method.chars().all(|c| word(c) || "?!".contains(c)) {
                continue;
            }
            let around: Vec<&str> = layout
                .spaces
                .iter()
                .enumerate()
                .filter(|(space, found)| {
                    !whole[*space].is_empty()
                        && found.bytes.start <= call.bytes.start
                        && call.bytes.end <= found.bytes.end
                })
                .map(|(space, _)| whole[space].as_str())
                .collect();
            if lexical(&folders, &around, on).is_some() {
                continue;
            }
            let path = on.trim_start_matches("::").to_string();
            used.entry(path.clone())
                .or_default()
                .entry(format!("{path}.{method}"))
                .or_default()
                .push((index, at));
        }
    }
    if used.is_empty() && record.is_empty() {
        return;
    }
    // The gems installed, and what each opens.
    let mut installed: Vec<Installed> = Vec::new();
    let mut missing: Vec<&Spec> = Vec::new();
    for spec in &specs {
        if !go_on() {
            all.truncated = true;
            return;
        }
        if RUNTIME_GEMS.contains(&spec.name.as_str()) {
            continue;
        }
        match Ruby::find(&dirs, asked.folder, spec) {
            Some((dir, root)) => {
                let opened = opened(&dir, &asked.bounds, asked.lasting.as_ref());
                installed.push(Installed {
                    spec: spec.clone(),
                    dir,
                    root,
                    opened,
                });
            }
            None if matches!(spec.from, From::Path(_)) => {}
            None => missing.push(spec),
        }
    }
    let doors: Vec<String> = readers
        .doors(language)
        .iter()
        .filter(|door| !door.module.is_empty())
        .map(|door| door.module.clone())
        .collect();
    let index = Index::new(installed, doors);
    // Which gem each name is of.
    let mut calls: BTreeMap<String, BTreeMap<String, Vec<CallOf>>> = BTreeMap::new();
    let mut unknown_names: BTreeMap<String, BTreeMap<String, usize>> = BTreeMap::new();
    let mut assigned_read = false;
    for (path, names) in &used {
        let owners: Vec<(String, bool)> = match index.owner(path) {
            Owner::Runtime => continue,
            Owner::Gems(gems, sure) => gems
                .into_iter()
                .map(|gem| (index.gems[gem].spec.name.clone(), sure))
                .collect(),
            Owner::Nobody => {
                let first = names.keys().next().map_or("", String::as_str);
                let locked = lock_owners(asked.lock, path, first);
                if !locked.is_empty() {
                    let sure = locked.len() == 1;
                    locked
                        .into_iter()
                        .map(|locked| (locked.name.clone(), sure))
                        .collect()
                } else {
                    // Not installed: said by the gem its name guesses,
                    // or by the constant. A first name the folder
                    // opens or sets anywhere (`ALL = [...]` in a
                    // class, a class Rails loads by its file) is
                    // taken as the folder's and not said.
                    if specs.is_empty() && asked.lock.is_none() {
                        continue;
                    }
                    if !assigned_read {
                        assigned_read = true;
                        for &index in &written {
                            let path = asked.folder.join(&files[index].path);
                            if let Ok(text) = fs::read_to_string(path) {
                                anywhere.extend(assigned_in(&text));
                            }
                        }
                    }
                    if anywhere.contains(path.split("::").next().unwrap_or(path)) {
                        continue;
                    }
                    let group = match guess(missing.iter().copied(), path) {
                        Some(spec) => spec.name.clone(),
                        None if missing.is_empty() => continue,
                        None => path.split("::").next().unwrap_or(path).to_string(),
                    };
                    let list = unknown_names.entry(group).or_default();
                    for (name, of) in names {
                        *list.entry(name.clone()).or_default() += of.len();
                    }
                    continue;
                }
            }
        };
        for (gem, sure) in owners {
            let entry = calls.entry(gem).or_default();
            for (name, of) in names {
                entry
                    .entry(name.clone())
                    .or_default()
                    .extend(of.iter().map(|(file, call)| CallOf {
                        file: *file,
                        call: *call,
                        sure,
                    }));
            }
        }
    }
    super::record_calls(all, language, &calls);
    // Which are the lock's, and which are read.
    let mut from_lock: BTreeMap<String, &Locked> = BTreeMap::new();
    let mut wanted: VecDeque<String> = VecDeque::new();
    for (gem, names) in &calls {
        let found = index.position(gem).is_some();
        let locked = asked.lock.and_then(|lock| lock.package(language, gem));
        let declared = locked.is_some_and(|locked| locked.how == LockedHow::Declared);
        match locked {
            Some(locked) if declared || !asked.live || !found => {
                from_lock.insert(gem.clone(), locked);
                let lacking = names
                    .keys()
                    .any(|name| !locked.names.iter().any(|had| had.name == *name));
                if lacking && locked.effects.is_empty() && found {
                    wanted.push_back(gem.clone());
                }
            }
            _ => {
                if asked.lock.is_some() && locked.is_none() {
                    all.unrecorded.push(gem.clone());
                }
                if found {
                    wanted.push_back(gem.clone());
                }
            }
        }
    }
    // What the Gemfile lists that nothing calls, to be recorded: read
    // where it is installed.
    let mut listed_only: BTreeSet<String> = BTreeSet::new();
    for gem in record {
        if calls.contains_key(gem)
            || RUNTIME_GEMS.contains(&gem.as_str())
            || index.position(gem).is_none()
        {
            continue;
        }
        let locked = asked.lock.and_then(|lock| lock.package(language, gem));
        if locked.is_some_and(|locked| locked.how == LockedHow::Declared || !asked.live) {
            continue;
        }
        if listed_only.insert(gem.clone()) {
            wanted.push_back(gem.clone());
        }
    }
    // Read them, and the gems they call.
    let mut live: BTreeMap<String, Live> = BTreeMap::new();
    let mut total = wanted.len();
    let mut depth_of: HashMap<String, usize> = wanted.iter().map(|gem| (gem.clone(), 0)).collect();
    while let Some(gem) = wanted.pop_front() {
        if live.contains_key(&gem) {
            continue;
        }
        if !go_on() {
            all.truncated = true;
            break;
        }
        if live.len() >= asked.bounds.packages {
            all.truncated = true;
            all.problems.push(format!(
                "{gem} and what is after it were not read: at most {} gems are read for one \
                 folder",
                asked.bounds.packages
            ));
            break;
        }
        let Some(at) = index.position(&gem) else {
            continue;
        };
        progress(&gem, live.len(), total);
        let one = &index.gems[at];
        let found = located(&one.spec, one.dir.clone(), one.root.clone());
        let Some(read) = read_gem(locator, found, asked, languages, readers, go_on) else {
            all.truncated = true;
            break;
        };
        all.parsed += read.parsed;
        if read.read.cut.is_some() {
            all.truncated = true;
        }
        let depth = depth_of.get(&gem).copied().unwrap_or(0);
        if depth < asked.bounds.depth {
            for path in &read.read.calls_out {
                if let Owner::Gems(owners, _) = index.owner(path) {
                    for owner in owners {
                        let other = index.gems[owner].spec.name.clone();
                        if other != gem && !live.contains_key(&other) && !wanted.contains(&other) {
                            depth_of.entry(other.clone()).or_insert(depth + 1);
                            wanted.push_back(other);
                            total += 1;
                        }
                    }
                }
            }
        }
        live.insert(gem, read);
    }
    all.problems.extend(readers.take_problems());
    for (gem, found) in &live {
        if calls.contains_key(gem) {
            all.exported.insert(
                (language.to_string(), gem.clone()),
                super::exported(
                    &found.read.places,
                    found.read.spaces.keys().map(String::as_str),
                ),
            );
        }
    }
    let linker = Linker {
        live: &live,
        index: &index,
        bounds: asked.bounds,
        known: RefCell::default(),
        going: RefCell::default(),
    };
    let mut sites: Vec<(usize, EffectSite)> = Vec::new();
    let mut site =
        |name: &str, effect: &NameEffect, origin: Origin, confirmed: bool, of: &CallOf| {
            let file = &files[of.file];
            let call = &file.facts.calls[of.call];
            // A pack's table speaks first for a call it names.
            if file
                .facts
                .effects
                .iter()
                .any(|site| site.call && site.bytes.start == call.bytes.start)
            {
                return;
            }
            let (module, last) = name.rsplit_once('.').unwrap_or(("", name));
            let (text, indent) = line_of(&file.facts.text, call.at.line);
            sites.push((
                of.file,
                EffectSite {
                    effect: effect.effect.clone(),
                    module: module.to_string(),
                    name: last.to_string(),
                    bytes: call.bytes.clone(),
                    at: call.at,
                    text,
                    indent,
                    sure: of.sure,
                    how: EffectHow::Global,
                    call: true,
                    native: effect.effect == "native",
                    origin,
                    certain: effect.certain,
                    inside: effect.inside,
                    confirmed,
                },
            ));
        };
    let version_of = |gem: &str| {
        specs
            .iter()
            .find(|spec| spec.name == gem)
            .map(|spec| spec.version.clone())
    };
    for (gem, names) in &calls {
        let installed = live.get(gem);
        if let Some(locked) = from_lock.get(gem) {
            let declared = locked.how == LockedHow::Declared;
            let origin = if declared {
                Origin::Declared
            } else {
                Origin::Lock
            };
            // Whether it is what is installed.
            let found = installed
                .map(|live| (live.located.clone(), live.digest.clone()))
                .or_else(|| {
                    let at = index.position(gem)?;
                    let one = &index.gems[at];
                    let found = located(&one.spec, one.dir.clone(), one.root.clone());
                    let digest = if declared {
                        None
                    } else {
                        texts(locator, &found, &asked.bounds).2
                    };
                    Some((found, digest))
                });
            if let Some((found, digest)) = &found
                && !declared
            {
                let why = if locked.version.is_some()
                    && found.version.is_some()
                    && locked.version != found.version
                {
                    Some(format!(
                        "the lock has {gem} {} and {} is installed",
                        locked.version.as_deref().unwrap_or_default(),
                        found.version.as_deref().unwrap_or_default()
                    ))
                } else if locked.digest.is_some() && digest.is_some() && locked.digest != *digest {
                    Some(format!(
                        "the lock has other files of {gem} than are installed, of the same version"
                    ))
                } else {
                    None
                };
                if let Some(why) = why {
                    all.stale.push(Stale {
                        name: gem.clone(),
                        locked: locked.version.clone(),
                        installed: found.version.clone(),
                        why,
                    });
                }
            }
            let mut names_used: Vec<UsedName> = Vec::new();
            for (name, of) in names {
                let entry = locked.names.iter().find(|had| had.name == *name);
                let one = match entry {
                    Some(entry) => UsedName {
                        name: name.clone(),
                        effects: entry
                            .effects
                            .iter()
                            .map(|effect| NameEffect {
                                effect: effect.effect.clone(),
                                certain: effect.certain,
                                via: effect.via.clone(),
                                chain: Vec::new(),
                                inside: effect.inside,
                            })
                            .collect(),
                        origin,
                        calls: of.len(),
                        unresolved: entry.unresolved,
                        recorded: true,
                    },
                    None if !locked.effects.is_empty() => UsedName {
                        name: name.clone(),
                        effects: locked
                            .effects
                            .iter()
                            .map(|effect| NameEffect {
                                effect: effect.clone(),
                                certain: true,
                                via: String::new(),
                                chain: Vec::new(),
                                inside: false,
                            })
                            .collect(),
                        origin,
                        calls: of.len(),
                        unresolved: false,
                        recorded: true,
                    },
                    None => {
                        all.unrecorded_names.push(name.clone());
                        match installed {
                            Some(_) => UsedName {
                                name: name.clone(),
                                effects: linker.name(gem, name, 0).to_vec(),
                                origin: Origin::Read,
                                calls: of.len(),
                                unresolved: !linker.found(gem, name),
                                recorded: false,
                            },
                            None => UsedName {
                                name: name.clone(),
                                effects: Vec::new(),
                                origin,
                                calls: of.len(),
                                unresolved: true,
                                recorded: false,
                            },
                        }
                    }
                };
                for effect in &one.effects {
                    // What a person confirmed of the package covers each
                    // of its names: one recorded holds by it.
                    let confirmed = locked.confirms(&effect.effect);
                    for call in of {
                        site(name, effect, one.origin, confirmed, call);
                    }
                }
                names_used.push(one);
            }
            all.packages.push(Used {
                language: language.to_string(),
                name: gem.clone(),
                direct: true,
                version: locked.version.clone(),
                distribution: None,
                found: found
                    .as_ref()
                    .map(|(found, _)| found.root.to_string_lossy().into_owned()),
                how: if declared { "declared" } else { "lock" }.to_string(),
                digest: locked.digest.clone(),
                reaches: if locked.reaches.is_empty() {
                    locked.effects.clone()
                } else {
                    locked.reaches.clone()
                },
                names: names_used,
                native: locked.reaches.iter().any(|effect| effect == "native"),
                imports: Vec::new(),
                not_found: Vec::new(),
                files: 0,
                parsed: 0,
                cached: false,
                millis: 0,
                cut: None,
                dropped: 0,
                confirmed: locked.confirmed.clone(),
                // Of what was read now, where a name the lock does not
                // have had it read.
                constants: installed
                    .map(|live| live.read.constants.clone())
                    .unwrap_or_default(),
            });
            continue;
        }
        let Some(found) = installed else {
            continue;
        };
        let mut names_used: Vec<UsedName> = Vec::new();
        for (name, of) in names {
            let reached = linker.name(gem, name, 0);
            for effect in reached.iter() {
                for call in of {
                    site(name, effect, Origin::Read, false, call);
                }
            }
            names_used.push(UsedName {
                name: name.clone(),
                effects: reached.to_vec(),
                origin: Origin::Read,
                calls: of.len(),
                unresolved: !linker.found(gem, name),
                recorded: false,
            });
        }
        all.packages
            .push(used_live(language, gem, found, true, names_used, &linker));
    }
    all.sites.extend(sites);
    // What was read only because a gem calls it, or only because the
    // Gemfile lists it (which the folder uses directly).
    for (gem, found) in &live {
        if calls.contains_key(gem) {
            continue;
        }
        let direct = listed_only.contains(gem);
        all.packages
            .push(used_live(language, gem, found, direct, Vec::new(), &linker));
    }
    // What is in no lock and not installed.
    for (group, names) in unknown_names {
        all.unknown.push(group.clone());
        all.packages.push(Used {
            language: language.to_string(),
            version: version_of(&group),
            name: group,
            direct: true,
            distribution: None,
            found: None,
            how: "unknown".to_string(),
            digest: None,
            reaches: Vec::new(),
            names: names
                .into_iter()
                .map(|(name, calls)| UsedName {
                    name,
                    effects: Vec::new(),
                    origin: Origin::Read,
                    calls,
                    unresolved: true,
                    recorded: false,
                })
                .collect(),
            native: false,
            imports: Vec::new(),
            not_found: Vec::new(),
            files: 0,
            parsed: 0,
            cached: false,
            millis: 0,
            cut: None,
            dropped: 0,
            confirmed: Vec::new(),
            constants: Vec::new(),
        });
    }
}

fn used_live(
    language: &str,
    gem: &str,
    found: &Live,
    direct: bool,
    names: Vec<UsedName>,
    linker: &Linker<'_>,
) -> Used {
    Used {
        language: language.to_string(),
        name: gem.to_string(),
        direct,
        version: found.located.version.clone(),
        distribution: None,
        found: Some(found.located.root.to_string_lossy().into_owned()),
        how: "read".to_string(),
        digest: found.digest.clone(),
        reaches: linker.reaches(gem),
        names,
        native: found.read.native(),
        imports: linker.calls(gem),
        not_found: Vec::new(),
        files: found.read.files,
        parsed: found.parsed,
        cached: found.cached,
        millis: found.millis,
        cut: found.read.cut.clone(),
        dropped: found.read.dropped,
        confirmed: Vec::new(),
        constants: found.read.constants.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_gemfile_lock_says_each_gem_once_with_where_it_is_from() {
        let text = "GIT\n  remote: https://example.com/a.git\n  revision: 0123456789abcdef\n  \
                    specs:\n    a (0.1.0)\n\nPATH\n  remote: engines/b\n  specs:\n    b (1.0)\n      \
                    c (>= 1)\n\nGEM\n  remote: https://rubygems.org/\n  specs:\n    c (2.0)\n    \
                    pg (1.7.1)\n    pg (1.7.1-x86_64-linux)\n    pg (1.7.1-arm64-darwin)\n\n\
                    PLATFORMS\n  ruby\n\nDEPENDENCIES\n  a!\n  b!\n  pg\n\nBUNDLED WITH\n   2.5.0\n";
        let specs = gemfile_lock(text);
        let said: Vec<String> = specs
            .iter()
            .map(|spec| {
                format!(
                    "{} {} {:?} {:?} {:?}",
                    spec.name, spec.version, spec.written, spec.from, spec.needs
                )
            })
            .collect();
        assert_eq!(
            said,
            vec![
                "a 0.1.0 [\"0.1.0\"] Git(\"0123456789abcdef\") []",
                "b 1.0 [\"1.0\"] Path(\"engines/b\") [\"c\"]",
                "c 2.0 [\"2.0\"] Gems []",
                "pg 1.7.1 [\"1.7.1\", \"1.7.1-x86_64-linux\", \"1.7.1-arm64-darwin\"] Gems []",
            ]
        );
    }

    #[test]
    fn what_a_file_opens_is_read_from_its_lines() {
        let text = "module Net\n  class HTTP\n    class Persistent < Base\n      def x\n      \
                    end\n    end\n  end\nend\n\nmodule Flat\nclass Inner\nend\nend\n\
                    class ::Top::Thing; end\nError = Class.new(StandardError)\n=begin\nclass Hidden\n=end\n";
        assert_eq!(
            opens_in(text),
            vec![
                "Net",
                "Net::HTTP",
                "Net::HTTP::Persistent",
                "Flat",
                "Flat::Inner",
                "Top::Thing",
                "Error",
            ]
        );
        assert_eq!(
            defined_in_c(
                "rb_define_module(\"Oj\"); rb_define_class(\"PG\", x); rb_define_class_under(m, \"C\", x);"
            ),
            vec!["Oj", "PG"]
        );
        assert_eq!(
            assigned_in("class A\n  ALL = [1].freeze\n  X == 1\n  Y =~ /a/\n  Z ||= 2\nend\n"),
            vec!["ALL"]
        );
    }

    #[test]
    fn a_folder_of_a_gem_is_its_name_and_version() {
        assert_eq!(
            split_dir("faraday-net_http-3.5.0"),
            Some(("faraday-net_http", "3.5.0"))
        );
        assert_eq!(
            split_dir("pg-1.7.1-x86_64-linux"),
            Some(("pg", "1.7.1-x86_64-linux"))
        );
        assert_eq!(split_dir("nothing"), None);
        assert_eq!(
            version_order("1.10.0", "1.9.2"),
            std::cmp::Ordering::Greater
        );
    }

    fn gem(name: &str, opens: &[(&str, bool)]) -> Installed {
        Installed {
            spec: Spec {
                name: name.to_string(),
                version: "1".to_string(),
                written: vec!["1".to_string()],
                from: From::Gems,
                needs: Vec::new(),
            },
            dir: PathBuf::new(),
            root: PathBuf::new(),
            opened: Opened {
                opens: opens
                    .iter()
                    .map(|(name, named)| ((*name).to_string(), *named))
                    .collect(),
                ..Opened::default()
            },
        }
    }

    #[test]
    fn a_constant_is_of_the_gem_that_defines_the_longest_part_of_it() {
        let index = Index::new(
            vec![
                gem("net-http", &[("Net", false), ("Net::HTTP", true)]),
                gem(
                    "net-http-persistent",
                    &[
                        ("Net", false),
                        ("Net::HTTP", false),
                        ("Net::HTTP::Persistent", true),
                    ],
                ),
                gem(
                    "faraday",
                    &[("Faraday", true), ("Faraday::Connection", true)],
                ),
                gem(
                    "faraday-net_http",
                    &[("Faraday", false), ("Faraday::NetHttp", true)],
                ),
                gem("one", &[("Shared", false)]),
                gem("two", &[("Shared", false)]),
                gem("activesupport", &[("String", false)]),
            ],
            vec!["Net::HTTP".to_string(), "Digest::*".to_string()],
        );
        let of = |path: &str| match index.owner(path) {
            Owner::Gems(gems, sure) => format!(
                "{} {sure}",
                gems.iter()
                    .map(|gem| index.gems[*gem].spec.name.as_str())
                    .collect::<Vec<_>>()
                    .join(",")
            ),
            other => format!("{other:?}"),
        };
        assert_eq!(of("Net::HTTP"), "Runtime");
        assert_eq!(of("Net::HTTP::Persistent"), "net-http-persistent true");
        assert_eq!(of("Digest::SHA256"), "Runtime");
        assert_eq!(of("Faraday"), "faraday true");
        assert_eq!(of("Faraday::Connection"), "faraday true");
        assert_eq!(of("Faraday::NetHttp"), "faraday-net_http true");
        assert_eq!(of("Shared"), "one,two false");
        // Ruby's own, though a gem opens it.
        assert_eq!(of("String"), "Runtime");
        assert_eq!(of("JSON"), "Runtime");
        assert_eq!(of("Nowhere"), "Nobody");
        let specs = [
            gem("rest-client", &[]).spec,
            gem("net-http-persistent", &[]).spec,
        ];
        assert_eq!(
            guess(specs.iter(), "RestClient").unwrap().name,
            "rest-client"
        );
        assert_eq!(
            guess(specs.iter(), "Net::HTTP::Persistent::Pool")
                .unwrap()
                .name,
            "net-http-persistent"
        );
        assert!(guess(specs.iter(), "Rails").is_none());
    }
}
