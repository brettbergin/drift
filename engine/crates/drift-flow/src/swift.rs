//! Resolve Foundation's environment property from syntax. A protocol
//! receiver with the same members is possible evidence only.
use crate::effects::Use;
use drift_rope::Rope;
use drift_syntax::Syntax;
use std::ops::Range;

const OWNER: &str = "Foundation.ProcessInfo";

pub(crate) fn properties(syntax: &Syntax, text: &Rope, ranges: Vec<Range<usize>>) -> Vec<Use> {
    let Some(tree) = syntax.tree() else {
        return Vec::new();
    };
    let mut names = Vec::new();
    let mut imported = false;
    let mut cursor = tree.walk();
    'walk: loop {
        let node = cursor.node();
        let kind = node.kind();
        let source = |range| text.slice_to_string(range);
        if kind == "import_declaration" {
            let line = source(node.byte_range());
            imported |= matches!(
                line.split_whitespace().collect::<Vec<_>>().as_slice(),
                ["import", "Foundation"] | ["import", "class", "Foundation.ProcessInfo"]
            );
        }
        if matches!(
            kind,
            "class_declaration" | "typealias_declaration" | "parameter" | "property_declaration"
        ) && let Some(name) = node.child_by_field_name("name")
            && let Some(parent) = node.parent()
            && !(kind == "class_declaration" && name.kind() == "user_type")
        {
            let alias = if kind == "typealias_declaration" {
                node.named_child(1)
                    .map(|target| source(target.byte_range()))
            } else {
                None
            };
            names.push((source(name.byte_range()), parent.byte_range(), alias));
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
    let mut found = Vec::new();
    for bytes in ranges {
        let expression: String = text
            .slice_to_string(bytes.clone())
            .split_whitespace()
            .collect();
        let Some(head) = expression.strip_suffix(".processInfo.environment") else {
            continue;
        };
        let bound = |name: &str| {
            names
                .iter()
                .filter(|(n, scope, _)| n == name && scope.contains(&bytes.start))
                .min_by_key(|(_, scope, _)| scope.len())
        };
        let qualified = bound("Foundation").is_none();
        let implicit = imported && bound("ProcessInfo").is_none();
        let sure = match head {
            "Foundation.ProcessInfo" => qualified,
            "ProcessInfo" if implicit => true,
            _ => match bound(head) {
                Some((_, _, Some(path))) if path == OWNER => qualified,
                Some((_, _, Some(path))) if path == "ProcessInfo" => implicit,
                Some(_) if head == "ProcessInfo" => continue,
                _ => false,
            },
        };
        found.push(Use {
            written: format!("{OWNER}.processInfo.environment"),
            bytes,
            uncertain: !sure,
            ..Use::default()
        });
    }
    found
}
