//! Paths written out: as Markdown for a person, and as SARIF for the
//! tools that read it.

use std::fmt::Write as _;

use serde_json::{Value, json};

use crate::{End, Found, Hop, HopKind, Path, Place, Resolved, Verdict};

/// What every report says of itself.
const NOT_PROOF: &str = "This is reachability, not proof";

/// A function as a sentence names it after "to": `name`, between
/// `quote`s.
fn named(function: Option<&str>, quote: &str) -> String {
    match function {
        None => "the top of the file".to_string(),
        Some("") => "a function with no name".to_string(),
        Some(name) => format!("{quote}{name}{quote}"),
    }
}

/// Where an end of a path is, as a sentence says it: "in `search`".
fn placed(end: &End, quote: &str) -> String {
    match end.function.as_deref() {
        None => "at the top of the file".to_string(),
        function => format!("in {}", named(function, quote)),
    }
}

/// How a hop was worked out, as a sentence.
fn worked_out(hop: &Hop) -> String {
    match hop.resolved {
        Resolved::Name {
            candidates: 1,
            same_file: true,
        } => "By name: the function of that name in this file.".to_string(),
        Resolved::Name {
            candidates,
            same_file: true,
        } => {
            format!("By name: one of {candidates} functions of that name in this file.")
        }
        Resolved::Name {
            candidates: 1,
            same_file: false,
        } => "By name: the only function of that name.".to_string(),
        Resolved::Name {
            candidates,
            same_file: false,
        } => format!("By name: one of {candidates} functions of that name."),
        Resolved::Import { candidates: 1 } => {
            "By import: the function of that name in the file it is imported from.".to_string()
        }
        Resolved::Import { candidates } => format!(
            "By import: one of {candidates} functions of that name in the file it is imported from."
        ),
        Resolved::Written => "Written inside it.".to_string(),
        Resolved::Server { candidates: 1 } => "By the language server.".to_string(),
        Resolved::Server { candidates } => {
            format!("By the language server: one of {candidates} it says the call may reach.")
        }
    }
}

/// What a hop does, as the start of a sentence.
fn does(hop: &Hop) -> &'static str {
    match hop.kind {
        HopKind::Calls => "Calls",
        HopKind::Returns => "Hands back to",
        HopKind::Encloses => "Encloses",
    }
}

/// `count` of a thing, as a person writes it.
fn counted(count: usize, one: &str, many: &str) -> String {
    if count == 1 {
        format!("1 {one}")
    } else {
        format!("{count} {many}")
    }
}

/// The paths as a report in Markdown.
#[must_use]
pub fn markdown(found: &Found) -> String {
    let mut report = match found.paths.len() {
        0 => "# Flow: no paths from sources to sinks\n".to_string(),
        1 => "# Flow: 1 path from a source to a sink\n".to_string(),
        many => format!("# Flow: {many} paths from sources to sinks\n"),
    };
    let _ = write!(
        report,
        "\nEach path is a way, by calls, from a place a stranger's data comes in to a place it must not \
         reach unchecked. {NOT_PROOF}: no value is followed.\n"
    );
    if found.truncated {
        report.push_str("\nLooking stopped at a bound: there may be more paths than these.\n");
    }
    // A line of code, set apart under the step it belongs to.
    let code = |report: &mut String, text: &str| {
        if !text.is_empty() {
            let _ = write!(report, "\n       {text}\n");
        }
    };
    for (index, path) in found.paths.iter().enumerate() {
        let hops = match path.hops.len() {
            0 => "No hops: the source and the sink are in one function.".to_string(),
            count => format!("{}.", counted(count, "hop", "hops")),
        };
        let reviewed = path.review.as_ref().map_or_else(String::new, |review| {
            let note = review.note.trim();
            let note = if note.is_empty() {
                String::new()
            } else {
                format!(" {note}")
            };
            format!("Reviewed: {}.{note}\n\n", review.verdict.said())
        });
        let _ = write!(
            report,
            "\n## {}. {} to {}\n\n{reviewed}Trust {:.2}. {hops}\n",
            index + 1,
            path.source.rule,
            path.sink.rule,
            path.confidence
        );
        let end = |report: &mut String, step: usize, what: &str, end: &End| {
            let _ = writeln!(
                report,
                "\n{step}. **{what}**: {} ({}), `{}:{}`, {}",
                end.rule,
                end.kind,
                end.file,
                end.at.line + 1,
                placed(end, "`")
            );
            code(report, &end.text);
        };
        end(&mut report, 1, "Source", &path.source);
        for (step, hop) in path.hops.iter().enumerate() {
            let _ = writeln!(
                report,
                "\n{}. **{}** {}, `{}:{}`. {}",
                step + 2,
                does(hop),
                named(hop.to.as_deref(), "`"),
                hop.file,
                hop.at.line + 1,
                worked_out(hop)
            );
            code(&mut report, &hop.text);
        }
        end(&mut report, path.hops.len() + 2, "Sink", &path.sink);
    }
    report
}

/// `path` as a URI writes it: every byte that is not a letter, a
/// digit, or one of `-._~/` as `%` and its two hex digits.
fn as_uri(path: &str) -> String {
    let mut uri = String::new();
    for byte in path.bytes() {
        if byte.is_ascii_alphanumeric() || b"-._~/".contains(&byte) {
            uri.push(byte as char);
        } else {
            let _ = write!(uri, "%{byte:02X}");
        }
    }
    uri
}

/// The `file://` address of `folder`, a whole path, ending in `/`.
///
/// A path that does not begin with `/` is Windows's: with a drive
/// (`C:\work`) or on a share (`\\host\share`), either of them also as the
/// system names what it has resolved (`\\?\C:\work`,
/// `\\?\UNC\host\share`).
#[must_use]
pub fn folder_uri(folder: &str) -> String {
    if !folder.starts_with('/') {
        let path = folder.strip_prefix(r"\\?\").unwrap_or(folder);
        let path = path.replace('\\', "/");
        let path = path.trim_end_matches('/');
        if let Some(share) = path
            .strip_prefix("UNC/")
            .or_else(|| path.strip_prefix("//"))
        {
            return format!("file://{}/", as_uri(share));
        }
        if let Some((drive, rest)) = path.split_once(':')
            && drive.len() == 1
        {
            return format!("file:///{drive}:{}/", as_uri(rest));
        }
    }
    format!("file://{}/", as_uri(folder.trim_end_matches('/')))
}

/// A place in a file, as SARIF says one. Its lines and columns count
/// from 1, and its end is one past the last character.
fn location(file: &str, at: Place, text: &str, rooted: bool) -> Value {
    let mut artifact = json!({"uri": as_uri(file)});
    if rooted {
        artifact["uriBaseId"] = json!("SRCROOT");
    }
    let mut region = json!({
        "startLine": at.line + 1,
        "startColumn": at.column + 1,
        "endLine": at.end_line + 1,
        "endColumn": at.end_column + 1,
    });
    if !text.is_empty() {
        region["snippet"] = json!({"text": text});
    }
    json!({"physicalLocation": {"artifactLocation": artifact, "region": region}})
}

/// The rule a path is a result of: one for each kind of sink.
fn rule_id(path: &Path) -> String {
    format!("flow/{}", path.sink.kind)
}

/// What a result says of its path, in a sentence.
fn message(path: &Path) -> String {
    let (source, sink) = (&path.source, &path.sink);
    match path.hops.len() {
        0 => format!(
            "{} reaches {} {}, where it is read. {NOT_PROOF}.",
            source.rule,
            sink.rule,
            placed(sink, "")
        ),
        hops => format!(
            "{}, read {}, reaches {} {} by {}. {NOT_PROOF}.",
            source.rule,
            placed(source, ""),
            sink.rule,
            placed(sink, ""),
            counted(hops, "hop", "hops")
        ),
    }
}

/// The paths as a SARIF 2.1.0 log: a result for each path, at its
/// sink, with the path as its code flow. `root` is the folder the
/// files' paths are from, if they are from one; `version` is drift's.
#[must_use]
pub fn sarif(found: &Found, root: Option<&str>, version: &str) -> Value {
    let rooted = root.is_some();
    let mut rules: Vec<String> = Vec::new();
    let mut results = Vec::new();
    for path in &found.paths {
        let id = rule_id(path);
        let index = rules
            .iter()
            .position(|rule| *rule == id)
            .unwrap_or_else(|| {
                rules.push(id.clone());
                rules.len() - 1
            });
        let step = |file: &str, at: Place, text: &str, said: String| {
            let mut location = location(file, at, text, rooted);
            location["message"] = json!({"text": said});
            json!({"location": location})
        };
        let mut steps = vec![step(
            &path.source.file,
            path.source.at,
            &path.source.text,
            format!("Source: {}, {}", path.source.rule, placed(&path.source, "")),
        )];
        steps.extend(path.hops.iter().map(|hop| {
            let said = format!(
                "{} {}. {}",
                does(hop),
                named(hop.to.as_deref(), ""),
                worked_out(hop)
            );
            step(&hop.file, hop.at, &hop.text, said)
        }));
        steps.push(step(
            &path.sink.file,
            path.sink.at,
            &path.sink.text,
            format!("Sink: {}, {}", path.sink.rule, placed(&path.sink, "")),
        ));
        let mut result = json!({
            "ruleId": id,
            "ruleIndex": index,
            "level": "warning",
            "message": {"text": message(path)},
            "locations": [location(&path.sink.file, path.sink.at, &path.sink.text, rooted)],
            "codeFlows": [{"threadFlows": [{"locations": steps}]}],
            "partialFingerprints": {"driftFlow/v1": path.fingerprint},
            "properties": {"confidence": path.confidence, "hops": path.hops.len()},
        });
        // What a person said of it: a path looked at and found fine is
        // suppressed, as code scanning has it, with why.
        if let Some(review) = &path.review {
            result["properties"]["review"] = json!(review.verdict.said());
            if !review.note.trim().is_empty() {
                result["properties"]["note"] = json!(review.note.trim());
            }
            if review.verdict == Verdict::Fine {
                let mut suppression = json!({"kind": "external", "status": "accepted"});
                if !review.note.trim().is_empty() {
                    suppression["justification"] = json!(review.note.trim());
                }
                result["suppressions"] = json!([suppression]);
            }
        }
        results.push(result);
    }
    let rules: Vec<Value> = rules
        .iter()
        .map(|id| {
            let kind = id.trim_start_matches("flow/");
            json!({
                "id": id,
                "shortDescription": {"text": format!("A stranger's data reaches a sink of the kind {kind}")},
                "help": {"text": format!(
                    "Calls lead from a place a stranger's data comes in to a place of the kind {kind}, which it \
                     must not reach unchecked. {NOT_PROOF}: no value is followed, and each step of the flow \
                     says how it was worked out."
                )},
                "defaultConfiguration": {"level": "warning"},
            })
        })
        .collect();
    let mut run = json!({
        "tool": {"driver": {"name": "drift", "version": version, "rules": rules}},
        "columnKind": "utf16CodeUnits",
        "results": results,
        "properties": {"truncated": found.truncated},
    });
    if let Some(root) = root {
        run["originalUriBaseIds"] = json!({"SRCROOT": {"uri": folder_uri(root)}});
    }
    json!({
        "$schema": "https://json.schemastore.org/sarif-2.1.0.json",
        "version": "2.1.0",
        "runs": [run],
    })
}
