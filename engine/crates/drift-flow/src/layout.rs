//! Where a file's names are: what its tree and its text say beyond
//! its functions and calls, kept with the scan ([`crate::Scanned`])
//! so that no file is read through again for it.
//!
//! - The **spaces** a catalog's `spaces` query finds: what functions
//!   are written in. A module of names (Rust's `mod name { }`, Ruby's
//!   `class` and `module`), a type (Rust's `impl Type`, a Go method's
//!   own extent), and what makes a function the thing's own and not
//!   its values' (Ruby's `class << self`, `def self.name`).
//! - The **package** a Go file says it is of.
//! - What a Rust file **says** of its names ([`Said`]): its `use`s,
//!   its items and its macros.
//! - What each call is **sent** to, where what is called is kept
//!   without it and that is a constant (Ruby's `Billing::Invoice` of
//!   `Billing::Invoice.create(..)`).
//!
//! Which function of the folder a call is to is worked out from these
//! (`crate::resolve`); nothing here looks beyond the one file.

use std::ops::Range;

use serde::{Deserialize, Serialize};

use crate::Call;
pub use crate::rust_names::Said;

/// What a space is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SpaceKind {
    /// Names are written in it, and known from outside by its name
    /// before theirs: captured as `@module`.
    #[default]
    Module,
    /// A type, and what is written in it is the type's: captured as
    /// `@type`.
    Type,
    /// What is written in it is the own of the module it is in, and
    /// not of the values that module makes: captured as `@own`.
    Own,
}

/// Something functions are written in.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Space {
    /// What it is.
    pub kind: SpaceKind,
    /// Its name, as written: `store`, `Billing::Invoice`. Of a type,
    /// the last name of its path without what it is made over
    /// (`Vault` of `impl<T> crypto::Vault<T>`). Empty if it has none.
    pub name: String,
    /// All of it, as bytes of the file.
    pub bytes: Range<usize>,
    /// Whether every function written in it is the module's own too:
    /// a Ruby module that says `extend self` or `module_function`.
    #[serde(default)]
    pub own: bool,
}

/// Where a file's names are.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Layout {
    /// Local aliases and ambiguous calls, by their original byte offset.
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub(crate) bindings: crate::bindings::Bindings,
    /// Exported and local identifiers of JavaScript named aliases.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(crate) exports: Vec<(String, String)>,
    /// Ruby constant bindings, in source order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(crate) ruby_environment: Vec<Environment>,
    /// Calls with a nonstandard or uncertain Python output destination.
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub(crate) python_output: std::collections::BTreeMap<usize, crate::python_output::Output>,
    /// Python comprehension targets and the ranges where each is local.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub local_targets: Vec<(Range<usize>, String)>,
    /// The package the file says it is of (Go's `package store`).
    #[serde(default)]
    pub package: Option<String>,
    /// Its spaces, in the order they start, one around another first.
    #[serde(default)]
    pub spaces: Vec<Space>,
    /// What it says of its names, if it is Rust.
    #[serde(default)]
    pub said: Option<Said>,
    /// The calls sent to a constant: where the call starts and ends,
    /// as bytes of the file, and the constant as written. In the
    /// order of the calls.
    #[serde(default)]
    pub sent: Vec<(usize, usize, String)>,
}

impl Layout {
    /// The constant the call `call` is sent to, if it is sent to one.
    #[must_use]
    pub fn sent_to(&self, call: &Call) -> Option<&str> {
        let key = (call.bytes.start, std::cmp::Reverse(call.bytes.end));
        self.sent
            .binary_search_by_key(&key, |(start, end, _)| (*start, std::cmp::Reverse(*end)))
            .ok()
            .map(|index| self.sent[index].2.as_str())
    }

    /// The spaces `bytes` are in, the outermost first.
    pub fn around<'a>(&'a self, bytes: &'a Range<usize>) -> impl Iterator<Item = &'a Space> {
        self.spaces
            .iter()
            .take_while(|space| space.bytes.start <= bytes.start)
            .filter(|space| bytes.end <= space.bytes.end)
    }
}

/// A type's name as a path ends in it: `Vault` of `crypto::Vault<T>`,
/// of `&mut Vault`. Empty for what is no name (`[u8]`, `(A, B)`).
pub(crate) fn type_name(written: &str) -> String {
    let written = written.trim().trim_start_matches(['&', '*']).trim();
    let written = written.strip_prefix("mut ").unwrap_or(written).trim();
    let plain = written.split('<').next().unwrap_or(written).trim();
    let last = plain.rsplit("::").next().unwrap_or(plain).trim();
    let named = !last.is_empty()
        && last
            .chars()
            .all(|character| character.is_alphanumeric() || character == '_');
    if named {
        last.to_string()
    } else {
        String::new()
    }
}

/// Whether `written` is a constant, or a path of them:
/// `Billing::Invoice`, `::Rails`.
fn constant(written: &str) -> bool {
    let path = written.strip_prefix("::").unwrap_or(written);
    !path.is_empty()
        && path.split("::").all(|part| {
            part.starts_with(|first: char| first.is_ascii_uppercase())
                && part
                    .chars()
                    .all(|character| character.is_alphanumeric() || character == '_')
        })
}

/// The calls of `calls` that are sent to a constant, where what is
/// called is kept without what it is sent to.
pub(crate) fn sent(text: &str, calls: &[Call]) -> Vec<(usize, usize, String)> {
    let mut found = Vec::new();
    for call in calls {
        let Some(before) = call
            .arguments
            .start
            .checked_sub(call.callee.len())
            .and_then(|start| text.get(call.bytes.start..start))
        else {
            continue;
        };
        let before = before.trim();
        let Some(on) = before
            .strip_suffix("&.")
            .or_else(|| before.strip_suffix('.'))
            .or_else(|| before.strip_suffix("::"))
        else {
            continue;
        };
        let on = on.trim_end();
        if constant(on) {
            found.push((call.bytes.start, call.bytes.end, on.to_string()));
        }
    }
    found
}

/// Says of each module of `spaces` whether `text` says in it, and in
/// no module inside it, that its functions are its own too: a line
/// that is `extend self`, or `module_function` with no names after.
pub(crate) fn extended(text: &str, spaces: &mut [Space]) {
    if !text.contains("extend self") && !text.contains("module_function") {
        return;
    }
    let mut at = 0;
    for line in text.split_inclusive('\n') {
        let said = line.trim();
        if said == "extend self" || said == "module_function" {
            let inner = spaces
                .iter_mut()
                .filter(|space| {
                    space.kind == SpaceKind::Module
                        && space.bytes.start <= at
                        && at < space.bytes.end
                })
                .min_by_key(|space| space.bytes.len());
            if let Some(space) = inner {
                space.own = true;
            }
        }
        at += line.len();
    }
}

/// A Python comprehension evaluates its result after all the clauses,
/// even though it is written first. A target is also visible to clauses
/// after its own iterable. It never binds the surrounding function.
pub(crate) fn python_bindings(
    syntax: &drift_syntax::Syntax,
    text: &drift_rope::Rope,
) -> Vec<(Range<usize>, String)> {
    let Some(tree) = syntax.tree() else {
        return Vec::new();
    };
    let mut scopes = Vec::new();
    let mut cursor = tree.walk();
    'walk: loop {
        let clause = cursor.node();
        if clause.kind() == "for_in_clause"
            && let Some(expression) = clause.parent()
            && let Some(target) = clause.child_by_field_name("left")
            && let Some(body) = expression.child_by_field_name("body")
        {
            let mut targets = vec![target];
            while let Some(part) = targets.pop() {
                match part.kind() {
                    "identifier" => {
                        let name = text.slice_to_string(part.byte_range());
                        scopes.push((body.byte_range(), name.clone()));
                        scopes.push((part.byte_range(), name.clone()));
                        scopes.push((clause.end_byte()..expression.end_byte(), name));
                    }
                    "pattern_list" | "tuple_pattern" | "list_pattern" | "list_splat_pattern" => {
                        targets.extend(part.named_children(&mut part.walk()));
                    }
                    _ => {}
                }
            }
        }
        if cursor.goto_first_child() {
            continue;
        }
        loop {
            if cursor.goto_next_sibling() {
                continue 'walk;
            }
            if !cursor.goto_parent() {
                break 'walk;
            }
        }
    }
    scopes
}

/// An ENV assignment directly inside a Ruby class or module binds a
/// constant in that body. Keep its assignment and later bare reads
/// separate from explicit lookups starting at the top (::ENV).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Environment {
    pub(crate) binding: Range<usize>,
    pub(crate) scope: Range<usize>,
    /// A literal hash is local. An explicit alias is the global object.
    /// A value obtained by other means is unresolved.
    pub(crate) global: Option<bool>,
}

pub(crate) fn ruby_environment(
    syntax: &drift_syntax::Syntax,
    text: &drift_rope::Rope,
) -> Vec<Environment> {
    let Some(tree) = syntax.tree() else {
        return Vec::new();
    };
    let mut entries = Vec::new();
    let mut cursor = tree.walk();
    'walk: loop {
        let assignment = cursor.node();
        if assignment.kind() == "assignment"
            && let Some(body) = assignment.parent()
            && body.kind() == "body_statement"
            && body
                .parent()
                .is_some_and(|node| matches!(node.kind(), "module" | "class"))
            && let Some(left) = assignment.child_by_field_name("left")
            && left.kind() == "constant"
            && text.slice_to_string(left.byte_range()) == "ENV"
            && let Some(right) = assignment.child_by_field_name("right")
        {
            let global = match right.kind() {
                "hash" => Some(false),
                "scope_resolution" if text.slice_to_string(right.byte_range()) == "::ENV" => {
                    Some(true)
                }
                _ => None,
            };
            entries.push(Environment {
                binding: left.byte_range(),
                scope: assignment.end_byte()..body.end_byte(),
                global,
            });
        }
        if cursor.goto_first_child() {
            continue;
        }
        loop {
            if cursor.goto_next_sibling() {
                continue 'walk;
            }
            if !cursor.goto_parent() {
                break 'walk;
            }
        }
    }
    entries
}

/// Local named exports only. An export with a source module is a
/// re-export and cannot identify a function in this file.
pub(crate) fn exports(
    syntax: &drift_syntax::Syntax,
    text: &drift_rope::Rope,
) -> Vec<(String, String)> {
    let Some(tree) = syntax.tree() else {
        return Vec::new();
    };
    let mut exports = Vec::new();
    let root = tree.root_node();
    for statement in root.named_children(&mut root.walk()) {
        if statement.kind() != "export_statement"
            || statement.child_by_field_name("source").is_some()
        {
            continue;
        }
        for clause in statement
            .named_children(&mut statement.walk())
            .filter(|node| node.kind() == "export_clause")
        {
            for spec in clause.named_children(&mut clause.walk()) {
                if let Some(alias) = spec.child_by_field_name("alias")
                    && let Some(name) = spec.child_by_field_name("name")
                    && name.kind() == "identifier"
                    && alias.kind() == "identifier"
                    && !spec
                        .children(&mut spec.walk())
                        .any(|part| part.kind() == "type")
                    && !statement
                        .children(&mut statement.walk())
                        .any(|part| part.kind() == "type")
                {
                    exports.push((
                        text.slice_to_string(alias.byte_range()),
                        text.slice_to_string(name.byte_range()),
                    ));
                }
            }
        }
    }
    exports
}
