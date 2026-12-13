//! File-local names that change how an environment call should be
//! read. Keep the call's original spelling and location for evidence.
use crate::Call;
use drift_rope::Rope;
use drift_syntax::Syntax;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::ops::Range;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum Binding {
    Local,
    Direct(String),
    Possible(String),
}

pub(crate) type Bindings = BTreeMap<usize, Binding>;

struct Rule {
    scope: Range<usize>,
    name: String,
    meaning: Binding,
}

fn resolve(rules: &[Rule], calls: &[Call]) -> Bindings {
    let mut result = Bindings::new();
    for call in calls {
        let at = call.bytes.start;
        let name = call.callee.split_whitespace().collect::<String>();
        if let Some(rule) = rules
            .iter()
            .rev()
            .filter(|r| r.name == name && r.scope.contains(&at))
            .min_by_key(|r| r.scope.len())
        {
            result.insert(at, rule.meaning.clone());
        }
    }
    result
}

pub(crate) fn native(syntax: &Syntax, text: &Rope, calls: &[Call]) -> Bindings {
    let Some(tree) = syntax.tree() else {
        return Bindings::new();
    };
    let mut rules = Vec::new();
    let source = |bytes| text.slice_to_string(bytes);
    let mut cursor = tree.walk();
    'walk: loop {
        let node = cursor.node();
        let kind = node.kind();
        if matches!(
            kind,
            "preproc_function_def"
                | "preproc_def"
                | "namespace_alias_definition"
                | "init_declarator"
                | "parameter_declaration"
                | "function_definition"
                | "using_declaration"
        ) {
            let mut scope = node.parent();
            while let Some(parent) = scope {
                if matches!(
                    parent.kind(),
                    "compound_statement"
                        | "translation_unit"
                        | "namespace_definition"
                        | "function_definition"
                ) {
                    break;
                }
                scope = parent.parent();
            }
            let scope = scope.unwrap_or(tree.root_node());
            let mut add = |name, meaning| {
                rules.push(Rule {
                    scope: node.start_byte()..scope.end_byte(),
                    name,
                    meaning,
                })
            };
            match kind {
                "namespace_alias_definition" => {
                    if let Some(name) = node.child_by_field_name("name")
                        && node
                            .named_child(1)
                            .is_some_and(|target| source(target.byte_range()) == "std")
                    {
                        add(
                            format!("{}::getenv", source(name.byte_range())),
                            Binding::Direct("std.getenv".into()),
                        );
                    }
                }
                "preproc_function_def" | "preproc_def" => {
                    if let Some(name) = node.child_by_field_name("name") {
                        let name = source(name.byte_range());
                        if name == "getenv"
                            || node.child_by_field_name("value").is_some_and(|value| {
                                source(value.byte_range())
                                    .split(|c: char| !c.is_alphanumeric() && c != '_')
                                    .any(|s| s == "getenv")
                            })
                        {
                            add(name, Binding::Possible("getenv".into()));
                        }
                    }
                }
                "using_declaration" => {
                    if let Some(target) = node.named_child(0) {
                        let path = source(target.byte_range());
                        if path.ends_with("::getenv") {
                            let binding = if path == "std::getenv" {
                                Binding::Direct("std.getenv".into())
                            } else {
                                Binding::Possible("getenv".into())
                            };
                            add("getenv".into(), binding);
                        }
                    }
                }
                _ => {
                    let mut current = node.child_by_field_name("declarator");
                    while let Some(part) = current {
                        if part.kind() == "identifier" {
                            let name = source(part.byte_range());
                            let indirect = node.child_by_field_name("value").is_some_and(|value| {
                                matches!(
                                    source(value.byte_range()).trim_start_matches('&'),
                                    "getenv" | "std::getenv"
                                )
                            });
                            if indirect || (name == "getenv" && kind == "parameter_declaration") {
                                add(name, Binding::Possible("getenv".into()));
                            } else if name == "getenv" {
                                add(name, Binding::Local);
                            }
                            break;
                        }
                        current = if part.kind() == "parenthesized_declarator" {
                            part.named_child(0)
                        } else {
                            part.child_by_field_name("declarator")
                        };
                    }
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
    resolve(&rules, calls)
}
