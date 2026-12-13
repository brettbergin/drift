//! Reading what servers answer.
//!
//! The protocol lets a server answer most things in several shapes,
//! and names files by address. What comes out of here has one shape
//! each and names files by path, with positions as the editor counts
//! them: a line from 0 and a column in UTF-16 units.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::uri::uri_path;

/// The kinds of token drift tells a server it knows, in the order it
/// tells them.
pub const TOKEN_TYPES: &[&str] = &[
    "namespace",
    "type",
    "class",
    "enum",
    "interface",
    "struct",
    "typeParameter",
    "parameter",
    "variable",
    "property",
    "enumMember",
    "event",
    "function",
    "method",
    "macro",
    "keyword",
    "modifier",
    "comment",
    "string",
    "number",
    "regexp",
    "operator",
    "decorator",
];

/// What drift tells a server a token can also be.
pub const TOKEN_MODIFIERS: &[&str] = &[
    "declaration",
    "definition",
    "readonly",
    "static",
    "deprecated",
    "abstract",
    "async",
    "modification",
    "documentation",
    "defaultLibrary",
];

/// A stretch of text: from a line and column up to another.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Span {
    /// The line it starts on, from 0.
    pub line: u64,
    /// Where on that line, in UTF-16 units.
    pub column: u64,
    /// The line it ends on.
    pub end_line: u64,
    /// Where on that line it ends: the column after its last unit.
    pub end_column: u64,
}

/// A stretch of a file.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Location {
    /// The file, by its whole path.
    pub path: String,
    /// Where in it.
    #[serde(flatten)]
    pub span: Span,
}

/// What a server says about the thing under the caret.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Hover {
    /// What it says.
    pub text: String,
    /// Whether that is Markdown, and not text to show as it is.
    pub markdown: bool,
    /// The stretch of text it is about, if the server said.
    pub span: Option<Span>,
}

/// How bad something wrong is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    /// It will not run, or build.
    Error,
    /// It will, and should not be left.
    Warning,
    /// Worth knowing.
    Info,
    /// A suggestion.
    Hint,
}

/// Something wrong with a stretch of text.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Diagnostic {
    /// Where.
    #[serde(flatten)]
    pub span: Span,
    /// How bad.
    pub severity: Severity,
    /// What, in the server's words.
    pub message: String,
    /// Who says: the tool's name.
    pub source: Option<String>,
    /// The tool's name or number for this kind of thing.
    pub code: Option<String>,
}

/// Everything a server finds wrong with one file, as of one version
/// of it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Published {
    /// The file.
    pub path: String,
    /// The version of the document it was found in, if the server
    /// said.
    pub version: Option<i64>,
    /// What is wrong.
    pub diagnostics: Vec<Diagnostic>,
}

/// One change to a document: a stretch of it, and what goes there.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TextEdit {
    /// The stretch to replace; empty to insert.
    #[serde(flatten)]
    pub span: Span,
    /// What goes there; empty to delete.
    pub text: String,
}

/// The changes to one file.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileEdit {
    /// The version of the open document the edits were written for.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<i64>,
    /// The file.
    pub path: String,
    /// What changes in it, each placed in the text as it is before
    /// any of them.
    pub edits: Vec<TextEdit>,
}

/// What can be done to a file itself, as part of an edit.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OperationKind {
    /// Make a file, empty.
    Create,
    /// Give a file or a folder another name, or another place.
    Rename,
    /// Delete a file or a folder.
    Delete,
}

/// Something an edit does to a file itself: makes it, renames it, or
/// deletes it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileOperation {
    /// Which of the three.
    pub kind: OperationKind,
    /// The file made or deleted, or the name a renamed one has now.
    pub path: String,
    /// The name a renamed file is to have.
    #[serde(default)]
    pub to: Option<String>,
    /// Making or renaming: a file already there is replaced.
    #[serde(default)]
    pub overwrite: bool,
    /// Making or renaming: a file already there is left, and nothing
    /// is done. `overwrite` wins over it.
    #[serde(default)]
    pub ignore_if_exists: bool,
    /// Deleting: a folder goes with all that is in it.
    #[serde(default)]
    pub recursive: bool,
    /// Deleting: it is no failure for there to be nothing there.
    #[serde(default)]
    pub ignore_if_not_exists: bool,
    /// How many of the edit's `files` are changed before this is done:
    /// its place in the order the server gave.
    #[serde(default)]
    pub before: usize,
}

/// Changes across files: a rename, a fix.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkspaceEdit {
    /// The originating server, filled in by the engine for versioned edits.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub server: Option<u64>,
    /// The files whose text changes, in the order to change them. A
    /// file is here twice if something is done to a file of its name
    /// between two lots of changes.
    pub files: Vec<FileEdit>,
    /// What is done to files themselves, in order, each saying where
    /// among `files` it comes.
    #[serde(default)]
    pub operations: Vec<FileOperation>,
    /// What the server asked for that drift does not do, in words:
    /// anything to an address that is not a file's.
    #[serde(default)]
    pub unsupported: Vec<String>,
}

/// One thing a completion offers.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct CompletionItem {
    /// What the list shows.
    pub label: String,
    /// What kind of thing it is: `function`, `class`.
    pub kind: Option<String>,
    /// A line more about it: a type, a module.
    pub detail: Option<String>,
    /// What it is for.
    pub documentation: Option<String>,
    /// Whether `documentation` is Markdown.
    pub markdown: bool,
    /// What choosing it inserts.
    pub insert: String,
    /// The stretch that what is inserted replaces; where none is
    /// given, the word being typed.
    pub replace: Option<Span>,
    /// What the list is ordered by.
    pub sort: String,
    /// What typing is matched against.
    pub filter: String,
    /// Changes elsewhere that come with it: an import.
    pub extra: Vec<TextEdit>,
    /// Whether the server would pick this one.
    pub preselect: bool,
}

/// What a completion offers.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Completions {
    /// The offers, in the order the server gave them.
    pub items: Vec<CompletionItem>,
    /// Whether typing more should ask again: the server held some
    /// back.
    pub incomplete: bool,
}

/// One way a function can be called.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Signature {
    /// The call, as it would be written.
    pub label: String,
    /// What it does.
    pub documentation: Option<String>,
    /// Where each parameter is in the label: from a UTF-16 unit up to
    /// another.
    pub parameters: Vec<(u64, u64)>,
}

/// The ways the function being called can be called.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct SignatureHelp {
    /// Every way.
    pub signatures: Vec<Signature>,
    /// Which of them fits what has been typed.
    pub active: u64,
    /// Which of its parameters is being typed, if that is known.
    pub active_parameter: Option<u64>,
}

/// Something a server offers to do about a stretch of text.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct CodeAction {
    /// What it is called.
    pub title: String,
    /// What kind of thing: `quickfix`, `refactor.extract`.
    pub kind: Option<String>,
    /// Whether the server would pick this one.
    pub preferred: bool,
    /// The changes it makes, if it is changes.
    pub edit: Option<WorkspaceEdit>,
    /// What to ask the server to run, if it is that: `command` and
    /// `arguments`, as `workspace/executeCommand` takes them.
    pub command: Option<Value>,
    /// Why it cannot be done now, if it cannot.
    pub disabled: Option<String>,
}

/// A function, as a call hierarchy knows it.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct CallItem {
    /// What it is called.
    pub name: String,
    /// What kind of thing it is.
    pub kind: String,
    /// A line more about it.
    pub detail: Option<String>,
    /// The file it is in.
    pub path: String,
    /// Where its name is.
    #[serde(flatten)]
    pub span: Span,
    /// The item as the server sent it, which is what the server is
    /// asked about again.
    pub raw: Value,
}

/// A function that calls, or is called by, another.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Call {
    /// The other function.
    pub item: CallItem,
    /// Where the calls are: in the caller, whichever way it runs.
    pub sites: Vec<Span>,
}

/// A stretch of a line that a server knows the meaning of.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Token {
    /// Its line.
    pub line: u64,
    /// Where on the line it starts, in UTF-16 units.
    pub column: u64,
    /// How long it is, in UTF-16 units.
    pub length: u64,
    /// What it is, in the server's word: `function`, `parameter`.
    pub kind: String,
    /// What else it is: `readonly`, `declaration`.
    pub modifiers: Vec<String>,
}

fn text_of(value: &Value) -> Option<String> {
    value.as_str().map(str::to_owned)
}

/// A range as the protocol writes it.
fn span_of(range: &Value) -> Option<Span> {
    Some(Span {
        line: range["start"]["line"].as_u64()?,
        column: range["start"]["character"].as_u64()?,
        end_line: range["end"]["line"].as_u64()?,
        end_column: range["end"]["character"].as_u64()?,
    })
}

/// The path of a file's address, as text.
fn path_of(uri: &Value) -> Option<String> {
    uri_path(uri.as_str()?).map(|path| path.to_string_lossy().into_owned())
}

/// What a list holds, or the one thing, or nothing: the shapes "one,
/// several, or none" comes in.
fn each(answer: &Value) -> Vec<&Value> {
    match answer {
        Value::Null => Vec::new(),
        Value::Array(items) => items.iter().collect(),
        one => vec![one],
    }
}

/// The places in an answer to "where": one, several, or none, as
/// places or as links.
#[must_use]
pub fn locations(answer: &Value) -> Vec<Location> {
    each(answer)
        .into_iter()
        .filter_map(|place| {
            if place.get("targetUri").is_some() {
                // A link: where its name is, if it says, and all of it
                // if not.
                let span = span_of(&place["targetSelectionRange"])
                    .or_else(|| span_of(&place["targetRange"]))?;
                Some(Location {
                    path: path_of(&place["targetUri"])?,
                    span,
                })
            } else {
                Some(Location {
                    path: path_of(&place["uri"])?,
                    span: span_of(&place["range"])?,
                })
            }
        })
        .collect()
}

/// Text that came marked up or plain: what it says, and whether it is
/// Markdown.
fn marked(value: &Value) -> Option<(String, bool)> {
    match value {
        // The old shape: a string is Markdown.
        Value::String(text) => Some((text.clone(), true)),
        Value::Object(_) => {
            let text = value["value"].as_str()?;
            if let Some(language) = value["language"].as_str() {
                // The old shape for code: its language and its text.
                Some((format!("```{language}\n{text}\n```"), true))
            } else {
                Some((text.to_owned(), value["kind"] != "plaintext"))
            }
        }
        _ => None,
    }
}

/// What a hover says, or None if it says nothing.
#[must_use]
pub fn hover(answer: &Value) -> Option<Hover> {
    let contents = &answer["contents"];
    let (text, markdown) = match contents {
        Value::Array(parts) => {
            let parts: Vec<String> = parts
                .iter()
                .filter_map(marked)
                .map(|(text, _)| text)
                .filter(|text| !text.trim().is_empty())
                .collect();
            (parts.join("\n\n"), true)
        }
        other => marked(other)?,
    };
    if text.trim().is_empty() {
        return None;
    }
    Some(Hover {
        text,
        markdown,
        span: span_of(&answer["range"]),
    })
}

/// What a server has found wrong with a file: the parameters of
/// `textDocument/publishDiagnostics`. None for what is not a file.
#[must_use]
pub fn published(params: &Value) -> Option<Published> {
    let path = path_of(&params["uri"])?;
    let diagnostics = each(&params["diagnostics"])
        .into_iter()
        .filter_map(diagnostic)
        .collect();
    Some(Published {
        path,
        version: params["version"].as_i64(),
        diagnostics,
    })
}

/// One thing a server found wrong, as it wrote it. None for one with
/// no place.
#[must_use]
pub fn diagnostic(found: &Value) -> Option<Diagnostic> {
    Some(Diagnostic {
        span: span_of(&found["range"])?,
        severity: match found["severity"].as_u64() {
            Some(2) => Severity::Warning,
            Some(3) => Severity::Info,
            Some(4) => Severity::Hint,
            // What a server does not grade is for the client to grade;
            // an error is the grade that is not missed.
            _ => Severity::Error,
        },
        message: text_of(&found["message"]).unwrap_or_default(),
        source: text_of(&found["source"]),
        code: match &found["code"] {
            Value::String(code) => Some(code.clone()),
            Value::Number(code) => Some(code.to_string()),
            _ => None,
        },
    })
}

fn text_edit(edit: &Value) -> Option<TextEdit> {
    // One range, or the two a completion may give: of those, the one
    // that leaves what follows the caret alone.
    let span = span_of(&edit["range"]).or_else(|| span_of(&edit["insert"]))?;
    Some(TextEdit {
        span,
        text: text_of(&edit["newText"])?,
    })
}

/// The changes to one document: what formatting answers.
#[must_use]
pub fn text_edits(answer: &Value) -> Vec<TextEdit> {
    each(answer).into_iter().filter_map(text_edit).collect()
}

/// A file's address as words, for saying what was not done to it.
fn named(uri: &Value) -> String {
    path_of(uri).unwrap_or_else(|| uri.as_str().unwrap_or("?").to_owned())
}

/// What a change says is to be done to a file itself, if it is one of
/// the three things that can be and every address in it is a file's.
/// Otherwise what was asked, in words.
fn file_operation(change: &Value, kind: &str, before: usize) -> Result<FileOperation, String> {
    let options = &change["options"];
    let flag = |name: &str| options[name].as_bool().unwrap_or(false);
    let (kind, from, to) = match kind {
        "create" => (OperationKind::Create, &change["uri"], None),
        "delete" => (OperationKind::Delete, &change["uri"], None),
        _ => (
            OperationKind::Rename,
            &change["oldUri"],
            Some(&change["newUri"]),
        ),
    };
    let said = || match to {
        Some(to) => format!("rename {} to {}", named(from), named(to)),
        None if kind == OperationKind::Create => format!("create {}", named(from)),
        None => format!("delete {}", named(from)),
    };
    let path = path_of(from).ok_or_else(said)?;
    let to = match to {
        Some(to) => Some(path_of(to).ok_or_else(said)?),
        None => None,
    };
    Ok(FileOperation {
        kind,
        path,
        to,
        overwrite: flag("overwrite"),
        ignore_if_exists: flag("ignoreIfExists"),
        recursive: flag("recursive"),
        ignore_if_not_exists: flag("ignoreIfNotExists"),
        before,
    })
}

/// Changes across files, in either of the shapes they come in.
#[must_use]
pub fn workspace_edit(answer: &Value) -> WorkspaceEdit {
    let mut edit = WorkspaceEdit::default();
    // For each path something has been done to the file of, the first
    // of `files` that is changes to the file as it is after that.
    let mut since: HashMap<String, usize> = HashMap::new();
    let add = |edit: &mut WorkspaceEdit,
               since: &HashMap<String, usize>,
               uri: &Value,
               version: Option<i64>,
               edits: &Value| {
        let Some(path) = path_of(uri) else {
            edit.unsupported.push(format!("edit {}", named(uri)));
            return;
        };
        let edits = text_edits(edits);
        let from = since.get(&path).copied().unwrap_or(0);
        match edit
            .files
            .iter_mut()
            .skip(from)
            .find(|file| file.path == path && file.version == version)
        {
            Some(file) => file.edits.extend(edits),
            None => edit.files.push(FileEdit {
                path,
                version,
                edits,
            }),
        }
    };
    if let Some(changes) = answer["documentChanges"].as_array() {
        for change in changes {
            match change["kind"].as_str() {
                Some(kind @ ("create" | "rename" | "delete")) => {
                    match file_operation(change, kind, edit.files.len()) {
                        Ok(operation) => {
                            since.insert(operation.path.clone(), edit.files.len());
                            if let Some(to) = &operation.to {
                                since.insert(to.clone(), edit.files.len());
                            }
                            edit.operations.push(operation);
                        }
                        Err(asked) => edit.unsupported.push(asked),
                    }
                }
                _ => add(
                    &mut edit,
                    &since,
                    &change["textDocument"]["uri"],
                    change["textDocument"]["version"].as_i64(),
                    &change["edits"],
                ),
            }
        }
    } else if let Some(changes) = answer["changes"].as_object() {
        for (uri, edits) in changes {
            add(&mut edit, &since, &Value::String(uri.clone()), None, edits);
        }
        // A table has no order worth keeping.
        edit.files.sort_by(|a, b| a.path.cmp(&b.path));
    }
    edit
}

/// What a snippet inserts when nothing in it is filled in: its
/// placeholders' own text, and nothing for its stops and variables.
fn without_snippet_marks(snippet: &str) -> String {
    fn read(chars: &mut std::iter::Peekable<std::str::Chars>, out: &mut String, inside: bool) {
        while let Some(ch) = chars.next() {
            match ch {
                '\\' => {
                    if let Some(next) = chars.next() {
                        out.push(next);
                    }
                }
                '}' if inside => return,
                '$' => match chars.peek() {
                    Some(next) if next.is_ascii_digit() => {
                        while chars.peek().is_some_and(char::is_ascii_digit) {
                            chars.next();
                        }
                    }
                    Some('{') => {
                        chars.next();
                        // Its number or name, then what kind it is.
                        while chars
                            .peek()
                            .is_some_and(|ch| ch.is_ascii_alphanumeric() || *ch == '_')
                        {
                            chars.next();
                        }
                        match chars.next() {
                            // A placeholder: its text is what is inserted.
                            Some(':') => read(chars, out, true),
                            // A choice: the first.
                            Some('|') => {
                                let mut first = true;
                                for ch in chars.by_ref() {
                                    match ch {
                                        '|' => break,
                                        ',' => first = false,
                                        _ if first => out.push(ch),
                                        _ => {}
                                    }
                                }
                                if chars.peek() == Some(&'}') {
                                    chars.next();
                                }
                            }
                            // A stop or a variable with nothing to say,
                            // or one with a transform: nothing.
                            Some('}') | None => {}
                            Some(_) => {
                                let mut depth = 1;
                                for ch in chars.by_ref() {
                                    match ch {
                                        '{' => depth += 1,
                                        '}' => {
                                            depth -= 1;
                                            if depth == 0 {
                                                break;
                                            }
                                        }
                                        _ => {}
                                    }
                                }
                            }
                        }
                    }
                    Some(next) if next.is_ascii_alphabetic() || *next == '_' => {
                        // A variable.
                        while chars
                            .peek()
                            .is_some_and(|ch| ch.is_ascii_alphanumeric() || *ch == '_')
                        {
                            chars.next();
                        }
                    }
                    _ => out.push('$'),
                },
                other => out.push(other),
            }
        }
    }
    let mut out = String::new();
    read(&mut snippet.chars().peekable(), &mut out, false);
    out
}

/// The items of a completion's answer, whichever shape it has.
fn completion_items(answer: &Value) -> (Vec<&Value>, bool) {
    match answer {
        Value::Object(_) => (each(&answer["items"]), answer["isIncomplete"] == true),
        other => (each(other), false),
    }
}

/// A completion's documentation, and whether it is Markdown. Unlike a
/// hover's, a bare string is plain text.
fn documentation(value: &Value) -> Option<(String, bool)> {
    let (text, markdown) = match value {
        Value::String(text) => (text.clone(), false),
        Value::Object(_) => (
            value["value"].as_str()?.to_owned(),
            value["kind"] == "markdown",
        ),
        _ => return None,
    };
    (!text.trim().is_empty()).then_some((text, markdown))
}

/// One thing a completion offers, or None for what has no label.
fn completion_item(item: &Value) -> Option<CompletionItem> {
    let label = text_of(&item["label"])?;
    let edit = text_edit(&item["textEdit"]);
    let mut insert = edit
        .as_ref()
        .map(|edit| edit.text.clone())
        .or_else(|| text_of(&item["insertText"]))
        .unwrap_or_else(|| label.clone());
    if item["insertTextFormat"] == 2 {
        insert = without_snippet_marks(&insert);
    }
    let documented = documentation(&item["documentation"]);
    Some(CompletionItem {
        kind: item["kind"]
            .as_u64()
            .and_then(completion_kind)
            .map(str::to_owned),
        detail: text_of(&item["detail"]),
        markdown: documented.as_ref().is_some_and(|(_, markdown)| *markdown),
        documentation: documented.map(|(text, _)| text),
        insert,
        replace: edit.map(|edit| edit.span),
        sort: text_of(&item["sortText"]).unwrap_or_else(|| label.clone()),
        filter: text_of(&item["filterText"]).unwrap_or_else(|| label.clone()),
        extra: text_edits(&item["additionalTextEdits"]),
        preselect: item["preselect"] == true,
        label,
    })
}

/// What a completion offers.
#[must_use]
pub fn completions(answer: &Value) -> Completions {
    let (items, incomplete) = completion_items(answer);
    let items = items.into_iter().filter_map(completion_item).collect();
    Completions { items, incomplete }
}

/// The items `completions` keeps, in its order, as the server gave
/// them: what a server is handed back to say more about one
/// (`completionItem/resolve`).
#[must_use]
pub fn completion_sources(answer: &Value) -> Vec<Value> {
    completion_items(answer)
        .0
        .into_iter()
        .filter(|item| item["label"].is_string())
        .cloned()
        .collect()
}

/// What a server said more about a completion, or None if it said
/// nothing that is one.
#[must_use]
pub fn resolved(answer: &Value) -> Option<CompletionItem> {
    completion_item(answer)
}

/// How many UTF-16 units `text` is.
fn units(text: &str) -> u64 {
    text.encode_utf16().count() as u64
}

/// The ways the function being called can be called, or None if the
/// server knows of none.
#[must_use]
pub fn signature_help(answer: &Value) -> Option<SignatureHelp> {
    let listed = answer["signatures"].as_array()?;
    if listed.is_empty() {
        return None;
    }
    let active = answer["activeSignature"].as_u64().unwrap_or(0);
    let mut active_parameter = answer["activeParameter"].as_u64();
    let mut signatures = Vec::new();
    for (index, signature) in listed.iter().enumerate() {
        let label = text_of(&signature["label"]).unwrap_or_default();
        // A parameter named in text is looked for after the one
        // before it, so that `a` in `f(a, a2)` is not found twice.
        let mut from = 0;
        let parameters = each(&signature["parameters"])
            .into_iter()
            .filter_map(|parameter| match &parameter["label"] {
                Value::Array(pair) => Some((pair.first()?.as_u64()?, pair.get(1)?.as_u64()?)),
                Value::String(name) => {
                    let at = from + label.get(from..)?.find(name.as_str())?;
                    from = at + name.len();
                    let start = units(&label[..at]);
                    Some((start, start + units(name)))
                }
                _ => None,
            })
            .collect();
        // A signature may say for itself which parameter is being
        // typed, and is believed over what is said for them all.
        if index as u64 == active
            && let Some(own) = signature["activeParameter"].as_u64()
        {
            active_parameter = Some(own);
        }
        signatures.push(Signature {
            label,
            documentation: marked(&signature["documentation"])
                .map(|(text, _)| text)
                .filter(|text| !text.trim().is_empty()),
            parameters,
        });
    }
    Some(SignatureHelp {
        signatures,
        active,
        active_parameter,
    })
}

/// What to ask a server to run, as `workspace/executeCommand` takes
/// it.
fn command_of(command: &Value) -> Option<Value> {
    let name = command["command"].as_str()?;
    let mut run = json!({"command": name});
    if let Some(arguments) = command.get("arguments") {
        run["arguments"] = arguments.clone();
    }
    Some(run)
}

/// What a server offers to do.
#[must_use]
pub fn code_actions(answer: &Value) -> Vec<CodeAction> {
    each(answer)
        .into_iter()
        .filter_map(|action| {
            let title = text_of(&action["title"])?;
            // A bare command names what to run where an action would
            // hold a command.
            let command = if action["command"].is_string() {
                command_of(action)
            } else {
                command_of(&action["command"])
            };
            Some(CodeAction {
                title,
                kind: text_of(&action["kind"]),
                preferred: action["isPreferred"] == true,
                edit: action
                    .get("edit")
                    .filter(|edit| edit.is_object())
                    .map(workspace_edit),
                command,
                disabled: text_of(&action["disabled"]["reason"]),
            })
        })
        .collect()
}

fn call_item(raw: &Value) -> Option<CallItem> {
    Some(CallItem {
        name: text_of(&raw["name"])?,
        kind: symbol_kind(raw["kind"].as_u64().unwrap_or(0)).to_owned(),
        detail: text_of(&raw["detail"]),
        path: path_of(&raw["uri"])?,
        span: span_of(&raw["selectionRange"]).or_else(|| span_of(&raw["range"]))?,
        raw: raw.clone(),
    })
}

/// The functions a call hierarchy can start from.
#[must_use]
pub fn call_items(answer: &Value) -> Vec<CallItem> {
    each(answer).into_iter().filter_map(call_item).collect()
}

fn calls(answer: &Value, other: &str) -> Vec<Call> {
    each(answer)
        .into_iter()
        .filter_map(|call| {
            Some(Call {
                item: call_item(&call[other])?,
                sites: each(&call["fromRanges"])
                    .into_iter()
                    .filter_map(span_of)
                    .collect(),
            })
        })
        .collect()
}

/// Who calls a function.
#[must_use]
pub fn incoming_calls(answer: &Value) -> Vec<Call> {
    calls(answer, "from")
}

/// Whom a function calls.
#[must_use]
pub fn outgoing_calls(answer: &Value) -> Vec<Call> {
    calls(answer, "to")
}

/// A document's tokens, read with the `legend` the server gave when
/// it said what it can do.
///
/// They come as numbers, five to a token: how many lines after the
/// one before, how far along (from the one before, if on its line),
/// how long, what kind, and what else, a bit for each.
#[must_use]
pub fn semantic_tokens(answer: &Value, legend: &Value) -> Vec<Token> {
    let names =
        |list: &Value| -> Vec<String> { each(list).into_iter().filter_map(text_of).collect() };
    let kinds = names(&legend["tokenTypes"]);
    let modifiers = names(&legend["tokenModifiers"]);
    let data: Vec<u64> = each(&answer["data"])
        .into_iter()
        .map_while(Value::as_u64)
        .collect();
    let mut tokens = Vec::new();
    let (mut line, mut column) = (0_u64, 0_u64);
    for token in data.as_chunks::<5>().0 {
        let [lines_on, along, length, kind, also] = *token;
        if lines_on > 0 {
            line += lines_on;
            column = along;
        } else {
            column += along;
        }
        let Some(kind) = usize::try_from(kind).ok().and_then(|at| kinds.get(at)) else {
            continue;
        };
        tokens.push(Token {
            line,
            column,
            length,
            kind: kind.clone(),
            modifiers: modifiers
                .iter()
                .enumerate()
                .filter(|(bit, _)| *bit < 64 && also & (1 << bit) != 0)
                .map(|(_, name)| name.clone())
                .collect(),
        });
    }
    tokens
}

/// The protocol's number for a kind of symbol, as a word.
#[must_use]
pub fn symbol_kind(number: u64) -> &'static str {
    match number {
        1 => "file",
        2 => "module",
        3 => "namespace",
        4 => "package",
        5 => "class",
        6 => "method",
        7 => "property",
        8 => "field",
        9 => "constructor",
        10 => "enum",
        11 => "interface",
        12 => "function",
        13 => "variable",
        14 => "constant",
        15 => "string",
        16 => "number",
        17 => "boolean",
        18 => "array",
        19 => "object",
        20 => "key",
        21 => "null",
        22 => "enum member",
        23 => "struct",
        24 => "event",
        25 => "operator",
        26 => "type parameter",
        _ => "symbol",
    }
}

/// The protocol's number for a kind of completion, as a word.
#[must_use]
pub fn completion_kind(number: u64) -> Option<&'static str> {
    Some(match number {
        1 => "text",
        2 => "method",
        3 => "function",
        4 => "constructor",
        5 => "field",
        6 => "variable",
        7 => "class",
        8 => "interface",
        9 => "module",
        10 => "property",
        11 => "unit",
        12 => "value",
        13 => "enum",
        14 => "keyword",
        15 => "snippet",
        16 => "color",
        17 => "file",
        18 => "reference",
        19 => "folder",
        20 => "enum member",
        21 => "constant",
        22 => "struct",
        23 => "event",
        24 => "operator",
        25 => "type parameter",
        _ => return None,
    })
}
