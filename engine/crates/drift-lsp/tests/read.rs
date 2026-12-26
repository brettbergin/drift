//! Reading what servers answer: the several shapes the protocol
//! allows for each thing, as the one shape drift uses, with files by
//! path.

use drift_lsp::read::{
    self, CallItem, CodeAction, CompletionItem, Diagnostic, FileEdit, FileOperation, Hover,
    Location, OperationKind, Severity, Signature, Span, TextEdit, Token,
};
use serde_json::{Value, json};

fn range(line: u64, column: u64, end_line: u64, end_column: u64) -> Value {
    json!({
        "start": {"line": line, "character": column},
        "end": {"line": end_line, "character": end_column},
    })
}

fn span(line: u64, column: u64, end_line: u64, end_column: u64) -> Span {
    Span {
        line,
        column,
        end_line,
        end_column,
    }
}

/// The file `name` of the folder the addresses here are in, as this
/// system writes it: one address names a file on Windows and elsewhere.
fn here(name: &str) -> String {
    if cfg!(windows) {
        format!(r"C:\p\{name}")
    } else {
        format!("/C:/p/{name}")
    }
}

// MARK: Places

#[test]
fn a_place_may_be_one_several_or_none() {
    let one = json!({"uri": "file:///C:/p/a.py", "range": range(3, 4, 3, 10)});
    let expected = Location {
        path: here("a.py"),
        span: span(3, 4, 3, 10),
    };
    assert_eq!(read::locations(&one), vec![expected.clone()]);
    assert_eq!(
        read::locations(
            &json!([one, {"uri": "file:///C:/p/b%20c.py", "range": range(0, 0, 0, 1)}])
        ),
        vec![
            expected,
            Location {
                path: here("b c.py"),
                span: span(0, 0, 0, 1)
            }
        ]
    );
    assert_eq!(read::locations(&Value::Null), vec![]);
    assert_eq!(read::locations(&json!([])), vec![]);
}

#[test]
fn a_link_is_a_place_at_the_name_it_points_to() {
    let link = json!([{
        "originSelectionRange": range(9, 0, 9, 3),
        "targetUri": "file:///C:/p/a.py",
        "targetRange": range(3, 0, 8, 0),
        "targetSelectionRange": range(3, 4, 3, 10),
    }]);
    assert_eq!(
        read::locations(&link),
        vec![Location {
            path: here("a.py"),
            span: span(3, 4, 3, 10)
        }]
    );
}

#[test]
fn a_place_that_is_not_a_file_here_is_left_out() {
    let places = json!([
        {"uri": "untitled:Untitled-1", "range": range(0, 0, 0, 1)},
        {"uri": "file:///C:/p/a.py", "range": range(1, 0, 1, 1)},
        {"uri": "jdt://contents/x.class", "range": range(0, 0, 0, 1)},
    ]);
    let found = read::locations(&places);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].path, here("a.py"));
}

#[test]
fn a_place_is_written_flat() {
    let place = Location {
        path: here("a.py"),
        span: span(3, 4, 3, 10),
    };
    assert_eq!(
        serde_json::to_value(&place).unwrap(),
        json!({"path": here("a.py"), "line": 3, "column": 4, "end_line": 3, "end_column": 10})
    );
}

// MARK: Hover

#[test]
fn what_a_hover_says_is_text_however_it_was_sent() {
    // Marked up, and said to be.
    assert_eq!(
        read::hover(
            &json!({"contents": {"kind": "markdown", "value": "**f**(x)"}, "range": range(1, 2, 1, 3)})
        ),
        Some(Hover {
            text: "**f**(x)".to_owned(),
            markdown: true,
            span: Some(span(1, 2, 1, 3)),
        })
    );
    // Plain, and said to be.
    assert_eq!(
        read::hover(&json!({"contents": {"kind": "plaintext", "value": "f(x) -> int"}})),
        Some(Hover {
            text: "f(x) -> int".to_owned(),
            markdown: false,
            span: None,
        })
    );
    // The old shapes: a string is marked up; code comes with its
    // language; a list is its parts with a line between.
    assert_eq!(
        read::hover(&json!({"contents": "a *thing*"})).map(|hover| (hover.text, hover.markdown)),
        Some(("a *thing*".to_owned(), true))
    );
    assert_eq!(
        read::hover(&json!({"contents": [{"language": "python", "value": "def f(x)"}, "Does f."]}))
            .map(|hover| hover.text),
        Some("```python\ndef f(x)\n```\n\nDoes f.".to_owned())
    );
}

#[test]
fn a_hover_with_nothing_to_say_is_no_hover() {
    assert_eq!(read::hover(&Value::Null), None);
    assert_eq!(read::hover(&json!({"contents": ""})), None);
    assert_eq!(read::hover(&json!({"contents": []})), None);
    assert_eq!(
        read::hover(&json!({"contents": {"kind": "markdown", "value": "  \n"}})),
        None
    );
}

// MARK: Diagnostics

#[test]
fn what_is_wrong_with_a_file_is_read_with_how_bad_it_is() {
    let params = json!({
        "uri": "file:///C:/p/a.py",
        "version": 4,
        "diagnostics": [
            {"range": range(2, 4, 2, 9), "severity": 1, "message": "undefined name", "source": "pyright", "code": "reportUndefinedVariable"},
            {"range": range(5, 0, 5, 1), "severity": 2, "message": "unused", "code": 6133},
            {"range": range(6, 0, 6, 1), "severity": 3, "message": "note"},
            {"range": range(7, 0, 7, 1), "severity": 4, "message": "could be shorter"},
            {"range": range(8, 0, 8, 1), "message": "no severity given"},
        ],
    });
    let published = read::published(&params).expect("a file's diagnostics");
    assert_eq!(published.path, here("a.py"));
    assert_eq!(published.version, Some(4));
    assert_eq!(
        published.diagnostics[0],
        Diagnostic {
            span: span(2, 4, 2, 9),
            severity: Severity::Error,
            message: "undefined name".to_owned(),
            source: Some("pyright".to_owned()),
            code: Some("reportUndefinedVariable".to_owned()),
        }
    );
    let severities: Vec<Severity> = published
        .diagnostics
        .iter()
        .map(|diagnostic| diagnostic.severity)
        .collect();
    assert_eq!(
        severities,
        vec![
            Severity::Error,
            Severity::Warning,
            Severity::Info,
            Severity::Hint,
            // What a server does not grade is taken for an error.
            Severity::Error,
        ]
    );
    assert_eq!(published.diagnostics[1].code.as_deref(), Some("6133"));
    assert_eq!(
        serde_json::to_value(published.diagnostics[1].severity).unwrap(),
        json!("warning")
    );
}

#[test]
fn diagnostics_for_what_is_not_a_file_are_nobodys() {
    assert!(read::published(&json!({"uri": "untitled:x", "diagnostics": []})).is_none());
    // One at a time, for whoever keeps the server's own copy beside it.
    let one = json!({"range": range(2, 4, 2, 9), "severity": 2, "message": "unused"});
    assert_eq!(
        read::diagnostic(&one).map(|found| (found.span, found.severity)),
        Some((span(2, 4, 2, 9), Severity::Warning))
    );
    assert_eq!(read::diagnostic(&json!({"message": "no place"})), None);
    let none = read::published(&json!({"uri": "file:///C:/p/a.py", "diagnostics": []})).unwrap();
    assert!(none.diagnostics.is_empty());
    assert_eq!(none.version, None);
}

// MARK: Edits

#[test]
fn edits_to_one_document_are_read_in_the_order_given() {
    let edits = json!([
        {"range": range(0, 0, 0, 3), "newText": "let"},
        {"range": range(2, 1, 2, 1), "newText": ";\n"},
    ]);
    assert_eq!(
        read::text_edits(&edits),
        vec![
            TextEdit {
                span: span(0, 0, 0, 3),
                text: "let".to_owned()
            },
            TextEdit {
                span: span(2, 1, 2, 1),
                text: ";\n".to_owned()
            },
        ]
    );
    assert_eq!(read::text_edits(&Value::Null), vec![]);
}

#[test]
fn an_edit_across_files_names_each_file_and_what_changes_in_it() {
    // The older shape: a table by address. Read in the order of the
    // files' paths, whatever order the table came in.
    let by_address = json!({"changes": {
        "file:///C:/p/b.py": [{"range": range(1, 0, 1, 3), "newText": "new"}],
        "file:///C:/p/a.py": [{"range": range(0, 4, 0, 7), "newText": "new"}],
    }});
    let edit = read::workspace_edit(&by_address);
    assert_eq!(
        edit.files,
        vec![
            FileEdit {
                version: None,
                path: here("a.py"),
                edits: vec![TextEdit {
                    span: span(0, 4, 0, 7),
                    text: "new".to_owned()
                }]
            },
            FileEdit {
                version: None,
                path: here("b.py"),
                edits: vec![TextEdit {
                    span: span(1, 0, 1, 3),
                    text: "new".to_owned()
                }]
            },
        ]
    );
    assert!(edit.unsupported.is_empty());
    // The newer shape, which wins if both are sent.
    let by_document = json!({
        "changes": {"file:///C:/p/ignored.py": []},
        "documentChanges": [
            {"textDocument": {"uri": "file:///C:/p/a.py", "version": 3},
             "edits": [{"range": range(0, 4, 0, 7), "newText": "new"}]},
        ],
    });
    let edit = read::workspace_edit(&by_document);
    assert_eq!(edit.files[0].version, Some(3));
    assert_eq!(edit.files.len(), 1);
    assert_eq!(edit.files[0].path, here("a.py"));
}

#[test]
fn two_lots_of_edits_to_one_file_are_one_lot() {
    let edit = read::workspace_edit(&json!({"documentChanges": [
        {"textDocument": {"uri": "file:///C:/p/a.py"}, "edits": [{"range": range(0, 0, 0, 1), "newText": "x"}]},
        {"textDocument": {"uri": "file:///C:/p/a.py"}, "edits": [{"range": range(4, 0, 4, 1), "newText": "y"}]},
    ]}));
    assert_eq!(edit.files.len(), 1);
    assert_eq!(edit.files[0].edits.len(), 2);
}

#[test]
fn what_an_edit_asks_that_drift_does_not_do_is_said_and_not_done() {
    // An address that is no file's: nothing here can be edited, made,
    // renamed, or deleted.
    let edit = read::workspace_edit(&json!({"documentChanges": [
        {"textDocument": {"uri": "untitled:x"}, "edits": []},
        {"kind": "create", "uri": "untitled:y"},
        {"kind": "rename", "oldUri": "file:///C:/p/a.py", "newUri": "untitled:z"},
        {"kind": "delete", "uri": "https://example.com/old.py"},
        {"textDocument": {"uri": "file:///C:/p/a.py"}, "edits": [{"range": range(0, 0, 0, 1), "newText": "x"}]},
    ]}));
    assert_eq!(edit.files.len(), 1);
    assert!(edit.operations.is_empty());
    let rename = format!("rename {} to untitled:z", here("a.py"));
    assert_eq!(
        edit.unsupported,
        vec![
            "edit untitled:x",
            "create untitled:y",
            rename.as_str(),
            "delete https://example.com/old.py",
        ]
    );
    assert_eq!(read::workspace_edit(&Value::Null).files, vec![]);
}

#[test]
fn an_edit_may_make_rename_and_delete_files() {
    let edit = read::workspace_edit(&json!({"documentChanges": [
        {"kind": "create", "uri": "file:///C:/p/new.py"},
        {"kind": "create", "uri": "file:///C:/p/over.py", "options": {"overwrite": true, "ignoreIfExists": true}},
        {"kind": "rename", "oldUri": "file:///C:/p/a.py", "newUri": "file:///C:/p/b.py",
         "options": {"ignoreIfExists": true}},
        {"kind": "delete", "uri": "file:///C:/p/old", "options": {"recursive": true, "ignoreIfNotExists": true}},
        {"kind": "delete", "uri": "file:///C:/p/old.py"},
    ]}));
    assert!(edit.unsupported.is_empty());
    assert!(edit.files.is_empty());
    let plain = FileOperation {
        kind: OperationKind::Create,
        path: here("new.py"),
        to: None,
        overwrite: false,
        ignore_if_exists: false,
        recursive: false,
        ignore_if_not_exists: false,
        before: 0,
    };
    assert_eq!(
        edit.operations,
        vec![
            plain.clone(),
            FileOperation {
                path: here("over.py"),
                overwrite: true,
                ignore_if_exists: true,
                ..plain.clone()
            },
            FileOperation {
                kind: OperationKind::Rename,
                path: here("a.py"),
                to: Some(here("b.py")),
                ignore_if_exists: true,
                ..plain.clone()
            },
            FileOperation {
                kind: OperationKind::Delete,
                path: here("old"),
                recursive: true,
                ignore_if_not_exists: true,
                ..plain.clone()
            },
            FileOperation {
                kind: OperationKind::Delete,
                path: here("old.py"),
                ..plain
            },
        ]
    );
}

#[test]
fn what_is_done_to_files_keeps_its_place_among_the_changes_to_text() {
    // Changed, then renamed, then what it is now called changed, and
    // a file of the old name made and written in: each lot of changes
    // is to the file that has the name when its turn comes.
    let change = |uri: &str, text: &str| json!({"textDocument": {"uri": uri}, "edits": [{"range": range(0, 0, 0, 0), "newText": text}]});
    let edit = read::workspace_edit(&json!({"documentChanges": [
        change("file:///C:/p/a.py", "one"),
        change("file:///C:/p/c.py", "two"),
        {"kind": "rename", "oldUri": "file:///C:/p/a.py", "newUri": "file:///C:/p/b.py"},
        change("file:///C:/p/b.py", "three"),
        change("file:///C:/p/c.py", "four"),
        {"kind": "create", "uri": "file:///C:/p/a.py"},
        change("file:///C:/p/a.py", "five"),
        change("file:///C:/p/b.py", "six"),
    ]}));
    let files: Vec<(String, Vec<&str>)> = edit
        .files
        .iter()
        .map(|file| {
            (
                file.path.clone(),
                file.edits.iter().map(|edit| edit.text.as_str()).collect(),
            )
        })
        .collect();
    assert_eq!(
        files,
        vec![
            (here("a.py"), vec!["one"]),
            (here("c.py"), vec!["two", "four"]),
            (here("b.py"), vec!["three", "six"]),
            (here("a.py"), vec!["five"]),
        ]
    );
    let places: Vec<(OperationKind, usize)> = edit
        .operations
        .iter()
        .map(|operation| (operation.kind, operation.before))
        .collect();
    assert_eq!(
        places,
        vec![(OperationKind::Rename, 2), (OperationKind::Create, 3)],
        "each is done once that many of the files have been changed"
    );
}

#[test]
fn an_edit_goes_back_to_the_engine_as_it_came() {
    let edit = read::workspace_edit(&json!({"documentChanges": [
        {"kind": "rename", "oldUri": "file:///C:/p/a.py", "newUri": "file:///C:/p/b.py", "options": {"overwrite": true}},
        {"textDocument": {"uri": "file:///C:/p/b.py"}, "edits": [{"range": range(0, 0, 0, 1), "newText": "x"}]},
        {"kind": "delete", "uri": "file:///C:/p/old.py"},
    ]}));
    let written = serde_json::to_value(&edit).unwrap();
    assert_eq!(written["operations"][0]["kind"], "rename");
    assert_eq!(written["operations"][1]["before"], 1);
    let read: drift_lsp::read::WorkspaceEdit = serde_json::from_value(written).unwrap();
    assert_eq!(read, edit);
    // And one written before files could be made, with no operations,
    // is still read.
    let old: drift_lsp::read::WorkspaceEdit = serde_json::from_value(json!({"files": []})).unwrap();
    assert!(old.operations.is_empty());
}

// MARK: Completion

#[test]
fn completions_come_as_a_list_or_as_a_list_that_may_grow() {
    let list = read::completions(&json!([{"label": "append"}, {"label": "clear"}]));
    assert_eq!(
        list.items
            .iter()
            .map(|item| item.label.as_str())
            .collect::<Vec<_>>(),
        vec!["append", "clear"]
    );
    assert!(!list.incomplete);
    let growing = read::completions(&json!({"isIncomplete": true, "items": [{"label": "append"}]}));
    assert!(growing.incomplete);
    assert_eq!(growing.items.len(), 1);
    assert!(read::completions(&Value::Null).items.is_empty());
}

#[test]
fn a_completion_says_what_to_insert_and_how_to_order_and_match_it() {
    // With nothing else said, the label is what is inserted, sorted
    // by, and matched.
    assert_eq!(
        read::completions(&json!([{"label": "append"}])).items[0],
        CompletionItem {
            label: "append".to_owned(),
            kind: None,
            detail: None,
            documentation: None,
            markdown: false,
            insert: "append".to_owned(),
            replace: None,
            sort: "append".to_owned(),
            filter: "append".to_owned(),
            extra: vec![],
            preselect: false,
        }
    );
    let full = json!([{
        "label": "append(object)",
        "kind": 2,
        "detail": "list.append",
        "documentation": {"kind": "markdown", "value": "Adds to the *end*."},
        "insertText": "append",
        "sortText": "0001",
        "filterText": "append",
        "preselect": true,
        "additionalTextEdits": [{"range": range(0, 0, 0, 0), "newText": "import x\n"}],
    }]);
    let item = &read::completions(&full).items[0];
    assert_eq!(item.kind.as_deref(), Some("method"));
    assert_eq!(item.detail.as_deref(), Some("list.append"));
    assert_eq!(item.documentation.as_deref(), Some("Adds to the *end*."));
    assert!(item.markdown);
    assert_eq!(item.insert, "append");
    assert_eq!(item.sort, "0001");
    assert_eq!(item.filter, "append");
    assert!(item.preselect);
    assert_eq!(item.extra.len(), 1);
}

#[test]
fn a_completions_documentation_is_markdown_only_if_it_says_so() {
    let docs = |documentation: Value| {
        let item = read::completions(&json!([{"label": "x", "documentation": documentation}]))
            .items
            .remove(0);
        (item.documentation, item.markdown)
    };
    // A string is plain text here, where in a hover it is Markdown.
    assert_eq!(docs(json!("a *b*")), (Some("a *b*".to_owned()), false));
    assert_eq!(
        docs(json!({"kind": "plaintext", "value": "a *b*"})),
        (Some("a *b*".to_owned()), false)
    );
    assert_eq!(
        docs(json!({"kind": "markdown", "value": "a *b*"})),
        (Some("a *b*".to_owned()), true)
    );
}

#[test]
fn a_completion_is_kept_as_the_server_gave_it_to_be_resolved() {
    let answer = json!({"items": [
        {"label": "append", "data": {"id": 7}},
        {"no": "label"},
        {"label": "clear", "kind": 2},
    ]});
    // The items a list keeps, as they were, in the same order.
    assert_eq!(
        read::completion_sources(&answer),
        vec![
            json!({"label": "append", "data": {"id": 7}}),
            json!({"label": "clear", "kind": 2}),
        ]
    );
    assert_eq!(read::completions(&answer).items.len(), 2);
    // And what resolving one answers is read as one.
    let resolved = read::resolved(&json!({
        "label": "append",
        "detail": "def append(x)",
        "documentation": {"kind": "markdown", "value": "Adds **x**."},
    }))
    .expect("an item");
    assert_eq!(resolved.detail.as_deref(), Some("def append(x)"));
    assert_eq!(resolved.documentation.as_deref(), Some("Adds **x**."));
    assert!(resolved.markdown);
    assert_eq!(read::resolved(&Value::Null), None);
}

#[test]
fn a_completion_that_replaces_text_says_which() {
    let item = &read::completions(&json!([{
        "label": "append",
        "insertText": "ignored",
        "textEdit": {"range": range(4, 2, 4, 5), "newText": "append"},
    }]))
    .items[0];
    assert_eq!(item.insert, "append");
    assert_eq!(item.replace, Some(span(4, 2, 4, 5)));
    // The shape with two ranges: the one that leaves what follows the
    // caret alone.
    let item = &read::completions(&json!([{
        "label": "append",
        "textEdit": {"insert": range(4, 2, 4, 5), "replace": range(4, 2, 4, 9), "newText": "append"},
    }]))
    .items[0];
    assert_eq!(item.replace, Some(span(4, 2, 4, 5)));
}

#[test]
fn a_snippet_sent_unasked_is_inserted_as_the_text_it_stands_for() {
    let insert = |text: &str| {
        read::completions(&json!([{"label": "x", "insertTextFormat": 2, "insertText": text}])).items
            [0]
        .insert
        .clone()
    };
    assert_eq!(insert("print($1)$0"), "print()");
    assert_eq!(insert("for ${1:item} in ${2:items}:"), "for item in items:");
    assert_eq!(insert("${1|one,two|}"), "one");
    assert_eq!(insert("cost: \\$5 \\} ${1:x}"), "cost: $5 } x");
    assert_eq!(insert("${TM_FILENAME}"), "");
    // Plain text is not read as a snippet.
    let plain = read::completions(&json!([{"label": "x", "insertText": "a$1b"}]));
    assert_eq!(plain.items[0].insert, "a$1b");
}

// MARK: Signatures

#[test]
fn a_signature_says_where_each_parameter_is_in_it() {
    let help = read::signature_help(&json!({
        "signatures": [{
            "label": "f(a: int, b: str) -> None",
            "documentation": "Does f.",
            "parameters": [{"label": "a: int"}, {"label": [10, 16]}],
        }],
        "activeSignature": 0,
        "activeParameter": 1,
    }))
    .expect("help");
    assert_eq!(
        help.signatures,
        vec![Signature {
            label: "f(a: int, b: str) -> None".to_owned(),
            documentation: Some("Does f.".to_owned()),
            parameters: vec![(2, 8), (10, 16)],
        }]
    );
    assert_eq!(help.active, 0);
    assert_eq!(help.active_parameter, Some(1));
}

#[test]
fn a_parameter_named_in_text_is_found_as_the_editor_counts() {
    // Before the parameter: a letter outside the basic plane, two
    // units wide.
    let help = read::signature_help(&json!({
        "signatures": [{"label": "\u{1d4d5}(x, y)", "parameters": [{"label": "y"}]}],
    }))
    .unwrap();
    assert_eq!(help.signatures[0].parameters, vec![(6, 7)]);
    assert_eq!(help.active, 0);
    assert_eq!(help.active_parameter, None);
}

#[test]
fn a_signature_may_say_for_itself_which_parameter_is_being_typed() {
    let help = read::signature_help(&json!({
        "signatures": [
            {"label": "f(a)", "parameters": [{"label": "a"}]},
            {"label": "f(a, b)", "parameters": [{"label": "a"}, {"label": "b"}], "activeParameter": 1},
        ],
        "activeSignature": 1,
        "activeParameter": 0,
    }))
    .unwrap();
    assert_eq!(help.active, 1);
    assert_eq!(help.active_parameter, Some(1));
    assert_eq!(read::signature_help(&Value::Null), None);
    assert_eq!(read::signature_help(&json!({"signatures": []})), None);
}

// MARK: Code actions

#[test]
fn an_action_is_an_edit_a_command_or_both() {
    let actions = read::code_actions(&json!([
        {"title": "Import os", "kind": "quickfix", "isPreferred": true,
         "edit": {"changes": {"file:///C:/p/a.py": [{"range": range(0, 0, 0, 0), "newText": "import os\n"}]}}},
        {"title": "Organize", "command": "x.organize", "arguments": ["file:///C:/p/a.py"]},
        {"title": "Extract", "kind": "refactor.extract",
         "command": {"title": "Extract", "command": "x.extract", "arguments": [1]}},
        {"title": "Not now", "disabled": {"reason": "nothing selected"}},
    ]));
    assert_eq!(actions.len(), 4);
    let CodeAction {
        title,
        kind,
        preferred,
        edit,
        command,
        disabled,
    } = &actions[0];
    assert_eq!(title, "Import os");
    assert_eq!(kind.as_deref(), Some("quickfix"));
    assert!(*preferred);
    assert_eq!(edit.as_ref().map(|edit| edit.files.len()), Some(1));
    assert_eq!(*command, None);
    assert_eq!(*disabled, None);
    // A bare command.
    assert_eq!(
        actions[1].command,
        Some(json!({"command": "x.organize", "arguments": ["file:///C:/p/a.py"]}))
    );
    assert!(actions[1].edit.is_none());
    // An action that carries one.
    assert_eq!(
        actions[2].command,
        Some(json!({"command": "x.extract", "arguments": [1]}))
    );
    assert_eq!(actions[3].disabled.as_deref(), Some("nothing selected"));
    assert!(read::code_actions(&Value::Null).is_empty());
}

// MARK: Call hierarchy

#[test]
fn a_call_hierarchy_item_is_a_named_place_kept_whole_to_ask_about_again() {
    let raw = json!({
        "name": "helper", "kind": 12, "detail": "app",
        "uri": "file:///C:/p/a.py",
        "range": range(5, 0, 7, 0),
        "selectionRange": range(5, 4, 5, 10),
        "data": {"opaque": 1},
    });
    let items = read::call_items(&json!([raw]));
    assert_eq!(
        items,
        vec![CallItem {
            name: "helper".to_owned(),
            kind: "function".to_owned(),
            detail: Some("app".to_owned()),
            path: here("a.py"),
            span: span(5, 4, 5, 10),
            raw: raw.clone(),
        }]
    );
    assert!(read::call_items(&Value::Null).is_empty());
}

#[test]
fn calls_in_and_out_say_who_and_from_where() {
    let caller = json!({
        "name": "run", "kind": 6, "uri": "file:///C:/p/a.py",
        "range": range(1, 4, 3, 0), "selectionRange": range(1, 8, 1, 11),
    });
    let incoming =
        read::incoming_calls(&json!([{"from": caller, "fromRanges": [range(2, 8, 2, 14)]}]));
    assert_eq!(incoming.len(), 1);
    assert_eq!(incoming[0].item.name, "run");
    assert_eq!(incoming[0].item.kind, "method");
    assert_eq!(incoming[0].sites, vec![span(2, 8, 2, 14)]);
    let outgoing = read::outgoing_calls(&json!([{"to": caller, "fromRanges": []}]));
    assert_eq!(outgoing[0].item.name, "run");
    assert!(outgoing[0].sites.is_empty());
    assert!(read::incoming_calls(&Value::Null).is_empty());
}

// MARK: Semantic tokens

#[test]
fn tokens_come_as_numbers_each_placed_from_the_one_before() {
    let legend = json!({
        "tokenTypes": ["keyword", "function", "variable"],
        "tokenModifiers": ["declaration", "readonly", "static"],
    });
    // def f(): at 0:0 and 0:4; then x on line 2 col 4, then y on the
    // same line 6 further on.
    let data = json!({"data": [
        0, 0, 3, 0, 0,
        0, 4, 1, 1, 1,
        2, 4, 1, 2, 6,
        0, 6, 1, 2, 0,
    ]});
    assert_eq!(
        read::semantic_tokens(&data, &legend),
        vec![
            Token {
                line: 0,
                column: 0,
                length: 3,
                kind: "keyword".to_owned(),
                modifiers: vec![]
            },
            Token {
                line: 0,
                column: 4,
                length: 1,
                kind: "function".to_owned(),
                modifiers: vec!["declaration".to_owned()]
            },
            Token {
                line: 2,
                column: 4,
                length: 1,
                kind: "variable".to_owned(),
                modifiers: vec!["readonly".to_owned(), "static".to_owned()]
            },
            Token {
                line: 2,
                column: 10,
                length: 1,
                kind: "variable".to_owned(),
                modifiers: vec![]
            },
        ]
    );
}

#[test]
fn tokens_of_a_kind_the_server_never_named_are_left_out() {
    let legend = json!({"tokenTypes": ["keyword"], "tokenModifiers": []});
    let data = json!({"data": [0, 0, 3, 0, 0, 0, 4, 1, 9, 0, 1, 0, 2, 0, 0]});
    let tokens = read::semantic_tokens(&data, &legend);
    // The one in the middle has no name, and still places the next.
    assert_eq!(tokens.len(), 2);
    assert_eq!((tokens[1].line, tokens[1].column), (1, 0));
    assert!(read::semantic_tokens(&Value::Null, &legend).is_empty());
    // A list that stops part way through a token stops there.
    assert_eq!(
        read::semantic_tokens(&json!({"data": [0, 0, 3, 0, 0, 0, 4]}), &legend).len(),
        1
    );
}

// MARK: Kinds

#[test]
fn kinds_have_names() {
    assert_eq!(read::symbol_kind(5), "class");
    assert_eq!(read::symbol_kind(6), "method");
    assert_eq!(read::symbol_kind(12), "function");
    assert_eq!(read::symbol_kind(13), "variable");
    assert_eq!(read::symbol_kind(999), "symbol");
    assert_eq!(read::completion_kind(3), Some("function"));
    assert_eq!(read::completion_kind(7), Some("class"));
    assert_eq!(read::completion_kind(14), Some("keyword"));
    assert_eq!(read::completion_kind(0), None);
    assert_eq!(read::completion_kind(999), None);
}
