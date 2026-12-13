//! Python built-ins whose arguments decide whether they write to a
//! standard stream. Record just the exceptions while the tree is live.

use std::collections::BTreeMap;

use drift_rope::Rope;
use drift_syntax::Syntax;
use serde::{Deserialize, Serialize};

use crate::{Call, Import, own};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum Output {
    Silent,
    Unknown,
}

pub(crate) fn exceptions(
    syntax: &Syntax,
    text: &Rope,
    calls: &[Call],
    imports: &[Import],
) -> BTreeMap<usize, Output> {
    let mut exceptions = BTreeMap::new();
    let Some(tree) = syntax.tree() else {
        return exceptions;
    };
    let imported = |name: &str| {
        let head = name.split('.').next()?;
        let mut matches = imports.iter().filter(|i| i.local == head);
        matches.next()?;
        if matches.next().is_some() {
            return None;
        }
        Some(own::imported_as(name, imports).unwrap_or_else(|| name.to_string()))
    };
    for call in calls {
        let name = own::imported_as(&call.callee, imports);
        let function = name.as_deref().unwrap_or(&call.callee);
        if !matches!(
            function,
            "print" | "builtins.print" | "input" | "builtins.input"
        ) {
            continue;
        }
        let Some(args) = tree
            .root_node()
            .named_descendant_for_byte_range(call.arguments.start, call.arguments.end)
        else {
            continue;
        };
        if args.kind() != "argument_list" {
            continue;
        }
        let mut cursor = args.walk();
        let mut arguments = args
            .named_children(&mut cursor)
            .filter(|arg| arg.kind() != "comment");
        let at = call.bytes.start;
        if function.ends_with("input") {
            match arguments.next() {
                None => {
                    exceptions.insert(at, Output::Silent);
                }
                Some(arg) if matches!(arg.kind(), "list_splat" | "dictionary_splat") => {
                    exceptions.insert(at, Output::Unknown);
                }
                Some(arg)
                    if matches!(
                        text.slice_to_string(arg.byte_range()).as_str(),
                        "''" | "\"\""
                    ) =>
                {
                    exceptions.insert(at, Output::Silent);
                }
                _ => {}
            }
            continue;
        }
        for arg in arguments {
            if arg.kind() == "dictionary_splat" {
                exceptions.insert(at, Output::Unknown);
                continue;
            }
            if arg.kind() != "keyword_argument"
                || !arg
                    .child_by_field_name("name")
                    .is_some_and(|key| text.slice_to_string(key.byte_range()) == "file")
            {
                continue;
            }
            let Some(mut value) = arg.child_by_field_name("value") else {
                continue;
            };
            // Follow a simple local assignment only inside the same block.
            // Stop at control flow or another potential binding.
            if value.kind() == "identifier" {
                let local = text.slice_to_string(value.byte_range());
                let mut statement = args;
                while let Some(parent) = statement.parent() {
                    if matches!(parent.kind(), "module" | "block") {
                        break;
                    }
                    statement = parent;
                }
                while let Some(prev) = statement.prev_named_sibling() {
                    statement = prev;
                    if prev.kind() == "comment" {
                        continue;
                    }
                    if prev.kind() != "expression_statement" {
                        break;
                    }
                    let Some(expr) = prev.named_child(0) else {
                        break;
                    };
                    if expr.kind() == "call" {
                        continue;
                    }
                    if expr.kind() != "assignment" {
                        break;
                    }
                    let Some(left) = expr.child_by_field_name("left") else {
                        break;
                    };
                    if left.kind() != "identifier" {
                        break;
                    }
                    if text.slice_to_string(left.byte_range()) == local {
                        if let Some(right) = expr.child_by_field_name("right") {
                            value = right;
                        }
                        break;
                    }
                }
            }
            let name = text.slice_to_string(value.byte_range());
            if name == "None"
                || matches!(
                    imported(&name).as_deref(),
                    Some("sys.stdout" | "sys.stderr")
                )
            {
                exceptions.remove(&at);
            } else if value.kind() == "call"
                && value.child_by_field_name("function").is_some_and(|f| {
                    imported(&text.slice_to_string(f.byte_range())).as_deref()
                        == Some("io.StringIO")
                })
            {
                exceptions.insert(at, Output::Silent);
            } else {
                exceptions.insert(at, Output::Unknown);
            }
            break;
        }
    }
    exceptions
}
