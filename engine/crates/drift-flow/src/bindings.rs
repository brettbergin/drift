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

/// PHP imports can rename a function for the current namespace. Method
/// dispatch through a variable does not establish a free function call.
pub(crate) fn php(syntax: &Syntax, text: &Rope, calls: &[Call]) -> Bindings {
    let Some(tree) = syntax.tree() else {
        return Bindings::new();
    };
    let source = |bytes| text.slice_to_string(bytes);
    let mut rules = Vec::new();
    let mut cursor = tree.walk();
    let mut namespace = tree.root_node().byte_range();
    let mut explicit = Bindings::new();
    'walk: loop {
        let node = cursor.node();
        let field = |key: &str| {
            node.child_by_field_name(key)
                .map(|n| source(n.byte_range()))
        };
        match node.kind() {
            "namespace_definition" => {
                namespace = node.byte_range();
                if node.child_by_field_name("body").is_none() {
                    let mut next = node.next_named_sibling();
                    while let Some(sibling) = next {
                        if sibling.kind() == "namespace_definition" {
                            break;
                        }
                        next = sibling.next_named_sibling();
                    }
                    namespace.end = next.map_or(tree.root_node().end_byte(), |s| s.start_byte());
                }
            }
            "namespace_use_clause"
                if source(node.byte_range())
                    .split_whitespace()
                    .next()
                    .is_some_and(|kind| kind.eq_ignore_ascii_case("function")) =>
            {
                if let Some(imported) = node.named_child(0) {
                    let path = source(imported.byte_range());
                    let name = field("alias")
                        .unwrap_or_else(|| path.rsplit('\\').next().unwrap_or("").to_owned());
                    let meaning = if path.trim_start_matches('\\').eq_ignore_ascii_case("getenv") {
                        Binding::Direct("getenv".into())
                    } else {
                        Binding::Local
                    };
                    rules.push(Rule {
                        scope: namespace.clone(),
                        name,
                        meaning,
                    });
                }
            }
            "function_definition"
                if field("name").is_some_and(|s| s.eq_ignore_ascii_case("getenv")) =>
            {
                rules.push(Rule {
                    scope: namespace.clone(),
                    name: "getenv".into(),
                    meaning: Binding::Local,
                });
            }
            "function_call_expression"
                if field("function").is_some_and(|s| s.eq_ignore_ascii_case("\\getenv")) =>
            {
                explicit.insert(node.start_byte(), Binding::Direct("getenv".into()));
            }
            "assignment_expression"
                if field("right")
                    .is_some_and(|s| matches!(s.as_str(), "'getenv'" | "\"getenv\"")) =>
            {
                if let Some(name) = field("left")
                    && let Some(block) = node.parent().and_then(|p| p.parent())
                {
                    rules.push(Rule {
                        scope: node.end_byte()..block.end_byte(),
                        name,
                        meaning: Binding::Possible("getenv".into()),
                    });
                }
            }
            "member_call_expression" | "scoped_call_expression"
                if field("name").is_some_and(|s| s.eq_ignore_ascii_case("getenv")) =>
            {
                explicit.insert(node.start_byte(), Binding::Local);
            }
            _ => {}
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
    let mut result = resolve(&rules, calls);
    result.extend(explicit);
    result
}

/// A using directive can import a framework type by another name or
/// bring its static methods into scope. An arbitrary receiver with the
/// same method name is only a possible match.
pub(crate) fn dotnet(syntax: &Syntax, text: &Rope, calls: &[Call]) -> Bindings {
    const TYPE: &str = "System.Environment";
    const METHOD: &str = "GetEnvironmentVariable";
    const FULL: &str = "System.Environment.GetEnvironmentVariable";
    let Some(tree) = syntax.tree() else {
        return Bindings::new();
    };
    let mut rules = Vec::new();
    let source = |bytes| text.slice_to_string(bytes);
    let mut cursor = tree.walk();
    'walk: loop {
        let node = cursor.node();
        let name = || {
            node.child_by_field_name("name")
                .map(|n| source(n.byte_range()))
        };
        if let Some(parent) = node.parent() {
            match node.kind() {
                "using_directive" => {
                    let raw = source(node.byte_range());
                    let compact = raw.split_whitespace().collect::<String>();
                    let scope = parent.byte_range();
                    if let Some(local) = name()
                        && let Some((_, value)) = compact.split_once('=')
                    {
                        let target = value.trim_end_matches(';').trim_start_matches("global::");
                        let meaning = if target == TYPE {
                            Binding::Direct(FULL.into())
                        } else {
                            Binding::Local
                        };
                        rules.push(Rule {
                            scope,
                            name: format!("{local}.{METHOD}"),
                            meaning,
                        });
                    } else if compact.trim_start_matches("global")
                        == "usingstaticSystem.Environment;"
                    {
                        rules.push(Rule {
                            scope,
                            name: METHOD.into(),
                            meaning: Binding::Direct(FULL.into()),
                        });
                    }
                }
                "parameter"
                | "class_declaration"
                | "struct_declaration"
                | "variable_declarator"
                    if name().is_some_and(|name| name == "Environment") =>
                {
                    let scope = if node.kind() == "parameter" {
                        parent.parent().unwrap_or(parent)
                    } else if node.kind() == "variable_declarator" {
                        parent
                            .parent()
                            .and_then(|stmt| stmt.parent())
                            .unwrap_or(parent)
                    } else {
                        parent
                    };
                    rules.push(Rule {
                        scope: scope.byte_range(),
                        name: format!("Environment.{METHOD}"),
                        meaning: Binding::Possible(FULL.into()),
                    });
                }
                _ => {}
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
    let mut result = resolve(&rules, calls);
    for call in calls {
        if let Some((receiver, METHOD)) = call.callee.rsplit_once('.')
            && !matches!(receiver, "Environment" | TYPE)
        {
            result
                .entry(call.bytes.start)
                .or_insert_with(|| Binding::Possible(FULL.into()));
        }
    }
    result
}

/// Java static imports and Kotlin import aliases. The syntax tree
/// identifies declarations, so comments and strings cannot supply one.
pub(crate) fn jvm(syntax: &Syntax, text: &Rope, calls: &[Call]) -> Bindings {
    const TYPE: &str = "java.lang.System";
    const FULL: &str = "java.lang.System.getenv";
    let Some(tree) = syntax.tree() else {
        return Bindings::new();
    };
    let file = tree.root_node().byte_range();
    let mut rules = Vec::new();
    let source = |range| text.slice_to_string(range);
    let mut cursor = tree.walk();
    'walk: loop {
        let node = cursor.node();
        match node.kind() {
            "import_declaration" | "import_header" => {
                let raw = source(node.byte_range());
                let mut parts = raw.trim_end_matches(';').split_whitespace().skip(1);
                let mut path = parts.next().unwrap_or_default();
                if path == "static" {
                    path = parts.next().unwrap_or_default();
                }
                let alias = parts
                    .next()
                    .filter(|s| *s == "as")
                    .and_then(|_| parts.next());
                let local = alias.unwrap_or_else(|| path.rsplit('.').next().unwrap_or(path));
                let name = if path == TYPE || local == "System" {
                    format!("{local}.getenv")
                } else {
                    local.to_string()
                };
                let meaning = if matches!(path, TYPE | FULL) {
                    Binding::Direct(FULL.into())
                } else {
                    Binding::Local
                };
                rules.push(Rule {
                    scope: file.clone(),
                    name,
                    meaning,
                });
            }
            "formal_parameter"
            | "parameter"
            | "variable_declarator"
            | "variable_declaration"
            | "class_declaration" => {
                let name = node
                    .child_by_field_name("name")
                    .or_else(|| node.named_child(0));
                if name.is_some_and(|n| source(n.byte_range()) == "System") {
                    let scope = if node.kind() == "class_declaration" {
                        node.parent()
                    } else {
                        node.parent().and_then(|n| n.parent())
                    };
                    rules.push(Rule {
                        scope: scope.map_or(file.clone(), |n| n.byte_range()),
                        name: "System.getenv".into(),
                        meaning: Binding::Possible(FULL.into()),
                    });
                }
            }
            _ => {}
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
    let mut result = resolve(&rules, calls);
    for call in calls {
        if let Some((receiver, "getenv")) = call.callee.rsplit_once('.')
            && !matches!(receiver, "System" | TYPE)
        {
            result
                .entry(call.bytes.start)
                .or_insert_with(|| Binding::Possible(FULL.into()));
        }
    }
    result
}
