//! Calls the exported C symbols the way the Swift shell does.

use std::ffi::{CStr, CString};

use drift::{
    DriftLine, DriftRowEstimate, DriftViewport, drift_abi_version, drift_engine_free,
    drift_engine_new, drift_engine_version, drift_line_slice, drift_row_estimate, drift_send,
    drift_viewport, drift_viewport_for,
};
use serde_json::{Value, json};

#[test]
fn engine_version_is_a_c_string_equal_to_the_kernel_version() {
    let ptr = drift_engine_version();
    assert!(!ptr.is_null());
    // SAFETY: the contract is a static NUL-terminated string.
    let text = unsafe { CStr::from_ptr(ptr) }
        .to_str()
        .expect("the version is UTF-8");
    assert_eq!(text, env!("CARGO_PKG_VERSION"));
    assert_eq!(text, drift_kernel::version());
}

#[test]
fn engine_version_pointer_is_stable_across_calls() {
    assert_eq!(drift_engine_version(), drift_engine_version());
}

#[test]
fn abi_version_matches_the_kernel() {
    assert_eq!(drift_abi_version(), drift_kernel::ABI_VERSION);
    // 8: a line says how it stands against git's index.
    assert_eq!(drift_abi_version(), 8);
}

/// A viewport as read back through its pointers: the header, the text of
/// each line, and the carets as (line index, column, primary).
type Screen = (DriftViewport, Vec<String>, Vec<(usize, u32, bool)>);

/// An engine that frees itself, and the calls on it as safe methods.
struct Handle(*mut drift::DriftEngine);

impl Handle {
    fn new() -> Self {
        let engine = drift_engine_new();
        assert!(!engine.is_null());
        Self(engine)
    }

    fn send(&self, request: &Value) -> Value {
        let request = CString::new(request.to_string()).expect("no NUL in the request");
        // SAFETY: a live engine and a NUL-terminated request.
        let response = unsafe { drift_send(self.0, request.as_ptr()) };
        assert!(!response.is_null());
        // SAFETY: the response is a NUL-terminated string valid until the next call.
        let text = unsafe { CStr::from_ptr(response) }
            .to_str()
            .expect("the response is UTF-8");
        serde_json::from_str(text).expect("the response is JSON")
    }

    fn result(&self, cmd: &str, args: Value) -> Value {
        let response = self.send(&json!({"cmd": cmd, "args": args}));
        assert_eq!(response["ok"], true, "{cmd}: {response}");
        response["result"].clone()
    }

    /// The text of each line in the viewport, and the carets as
    /// (line index, column, primary).
    fn viewport(&self, doc: u64, first: u64, count: u32) -> Option<Screen> {
        let mut viewport = DriftViewport::default();
        // SAFETY: a live engine and a viewport to fill.
        if !unsafe { drift_viewport(self.0, doc, first, count, &mut viewport) } {
            return None;
        }
        let mut texts = Vec::new();
        let mut carets = Vec::new();
        for index in 0..viewport.line_count as usize {
            // SAFETY: `lines` holds `line_count` entries until the next call on this engine.
            let line = unsafe { &*viewport.lines.add(index) };
            // SAFETY: `text` holds `text_len` bytes of UTF-8 for as long.
            let bytes = unsafe { std::slice::from_raw_parts(line.text, line.text_len as usize) };
            texts.push(
                std::str::from_utf8(bytes)
                    .expect("lines are UTF-8")
                    .to_owned(),
            );
            for caret in 0..line.caret_count as usize {
                // SAFETY: `carets` holds `caret_count` entries for as long.
                let caret = unsafe { &*line.carets.add(caret) };
                carets.push((index, caret.column, caret.primary));
            }
        }
        Some((viewport, texts, carets))
    }
}

impl Drop for Handle {
    fn drop(&mut self) {
        // SAFETY: created by drift_engine_new and freed once.
        unsafe { drift_engine_free(self.0) };
    }
}

#[test]
fn commands_run_through_the_c_interface() {
    let engine = Handle::new();
    let doc = engine.result("doc.new", json!({}))["id"]
        .as_u64()
        .expect("an id");
    let change = engine.result(
        "edit.insert",
        json!({"doc": doc, "text": "one\ntwo \u{1F600}"}),
    );
    assert_eq!(change["lines"], 2);
    assert_eq!(change["caret"], json!({"line": 1, "column": 6}));
}

#[test]
fn errors_come_back_as_responses() {
    let engine = Handle::new();
    let response = engine.send(&json!({"cmd": "edit.insert", "args": {"doc": 99, "text": "x"}}));
    assert_eq!(response["ok"], false);
    assert_eq!(response["error"]["code"], "no_such_document");

    let not_json = CString::new("not json").expect("no NUL");
    // SAFETY: a live engine and a NUL-terminated request.
    let response = unsafe { CStr::from_ptr(drift_send(engine.0, not_json.as_ptr())) };
    let response: Value = serde_json::from_str(response.to_str().expect("UTF-8")).expect("JSON");
    assert_eq!(response["error"]["code"], "bad_request");

    // SAFETY: null arguments are answered, not dereferenced.
    let response = unsafe { CStr::from_ptr(drift_send(engine.0, std::ptr::null())) };
    let response: Value = serde_json::from_str(response.to_str().expect("UTF-8")).expect("JSON");
    assert_eq!(response["error"]["code"], "bad_request");
    // SAFETY: as above.
    assert!(unsafe { drift_send(std::ptr::null_mut(), not_json.as_ptr()) }.is_null());
}

#[test]
fn the_viewport_is_readable_through_pointers() {
    let engine = Handle::new();
    let doc = engine.result("doc.new", json!({}))["id"]
        .as_u64()
        .expect("an id");
    engine.result(
        "edit.insert",
        json!({"doc": doc, "text": "zero\n\u{e9}\u{1F600}x\ntwo"}),
    );
    engine.result("cursor.set", json!({"doc": doc, "line": 1, "column": 3}));

    let (viewport, texts, carets) = engine.viewport(doc, 0, 10).expect("the document exists");
    assert_eq!(texts, ["zero", "\u{e9}\u{1F600}x", "two"]);
    assert_eq!(carets, [(1, 3, true)]);
    assert_eq!(viewport.total_lines, 3);
    assert_eq!(viewport.first_line, 0);
    assert_eq!((viewport.primary_line, viewport.primary_column), (1, 3));
    assert!(viewport.revision > 0);

    let (viewport, texts, _) = engine.viewport(doc, 2, 10).expect("the document exists");
    assert_eq!(texts, ["two"]);
    assert_eq!(viewport.first_line, 2);
}

#[test]
fn the_colors_of_a_line_are_readable_through_pointers() {
    // No packs here, so these are the colors any text has.
    let engine = Handle::new();
    let doc = engine.result("doc.new", json!({"text": "x = \"\u{e9}\" # 42\n"}))["id"]
        .as_u64()
        .expect("an id");
    let mut viewport = DriftViewport::default();
    // SAFETY: a live engine and a viewport to fill.
    assert!(unsafe { drift_viewport(engine.0, doc, 0, 1, &mut viewport) });
    assert!(!viewport.pending, "nothing is being parsed");
    // SAFETY: `lines` holds one entry until the next call on this engine.
    let line = unsafe { &*viewport.lines };
    // SAFETY: `styles` holds `style_count` entries for as long.
    let styles = unsafe { std::slice::from_raw_parts(line.styles, line.style_count as usize) };
    let role = |name: &str| {
        drift_kernel::roles()
            .iter()
            .position(|known| *known == name)
            .expect("a role") as u8
    };
    let found: Vec<(u32, u32, u8)> = styles
        .iter()
        .map(|style| (style.start, style.end, style.role))
        .collect();
    assert_eq!(
        found,
        vec![(4, 7, role("string")), (8, 12, role("comment"))]
    );
}

#[test]
fn the_marks_of_a_line_are_readable_through_pointers() {
    // The bracket by the caret and its partner; no packs here, so they
    // pair by counting.
    let engine = Handle::new();
    let doc = engine.result("doc.new", json!({"text": "\u{e9}(a)\n"}))["id"]
        .as_u64()
        .expect("an id");
    engine.result("cursor.set", json!({"doc": doc, "line": 0, "column": 1}));
    let mut viewport = DriftViewport::default();
    // SAFETY: a live engine and a viewport to fill.
    assert!(unsafe { drift_viewport(engine.0, doc, 0, 1, &mut viewport) });
    // SAFETY: `lines` holds one entry until the next call on this engine.
    let line = unsafe { &*viewport.lines };
    assert_eq!(line.mark_count, 2);
    // SAFETY: `marks` holds `mark_count` entries for as long.
    let marks = unsafe { std::slice::from_raw_parts(line.marks, line.mark_count as usize) };
    let found: Vec<(u32, u32, u8)> = marks
        .iter()
        .map(|mark| (mark.start, mark.end, mark.kind))
        .collect();
    assert_eq!(
        found,
        vec![
            (1, 2, drift_kernel::MARK_BRACKET),
            (3, 4, drift_kernel::MARK_BRACKET)
        ]
    );
}

#[test]
fn a_line_says_which_it_is_and_whether_a_fold_starts_on_it() {
    let engine = Handle::new();
    let doc = engine.result("doc.new", json!({"text": "a\n  b\n  c\nd\n"}))["id"]
        .as_u64()
        .expect("an id");
    // The number of each line a viewport of three lines holds, and what
    // it says of folding there.
    let lines = || -> Vec<(u64, u8)> {
        let mut viewport = DriftViewport::default();
        // SAFETY: a live engine and a viewport to fill.
        assert!(unsafe { drift_viewport(engine.0, doc, 0, 3, &mut viewport) });
        (0..viewport.line_count as usize)
            // SAFETY: `lines` holds `line_count` entries until the next
            // call on this engine.
            .map(|index| unsafe { &*viewport.lines.add(index) })
            .map(|line| (line.number, line.fold))
            .collect()
    };
    assert_eq!(
        lines(),
        vec![
            (0, drift_kernel::FOLD_CAN),
            (1, drift_kernel::FOLD_NONE),
            (2, drift_kernel::FOLD_NONE)
        ]
    );
    engine.result("fold.at", json!({"doc": doc, "line": 0}));
    assert_eq!(
        lines(),
        vec![
            (0, drift_kernel::FOLD_FOLDED),
            (3, drift_kernel::FOLD_NONE),
            (4, drift_kernel::FOLD_NONE)
        ],
        "what is folded is left out, and the lines after it keep their numbers"
    );
}

#[test]
fn a_line_says_how_it_stands_against_what_gits_index_holds() {
    // A repository of one file, made with none of this machine's own
    // git settings, with a line changed and a line added since.
    let folder = std::env::temp_dir().join(format!("drift-ffi-lines-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(folder.join("home")).unwrap();
    std::fs::create_dir_all(folder.join("repo")).unwrap();
    let folder = std::fs::canonicalize(&folder).unwrap();
    let home = folder.join("home").to_string_lossy().into_owned();
    let told = [
        ("HOME", home.as_str()),
        ("GIT_CONFIG_NOSYSTEM", "1"),
        ("GIT_CONFIG_GLOBAL", "/dev/null"),
        ("GIT_AUTHOR_NAME", "Ada"),
        ("GIT_AUTHOR_EMAIL", "ada@example.com"),
        ("GIT_COMMITTER_NAME", "Ada"),
        ("GIT_COMMITTER_EMAIL", "ada@example.com"),
    ];
    let git = |args: &[&str]| {
        let ran = std::process::Command::new("git")
            .current_dir(folder.join("repo"))
            .args(args)
            .envs(told)
            .output()
            .expect("git runs");
        assert!(
            ran.status.success(),
            "git {args:?}: {}",
            String::from_utf8_lossy(&ran.stderr)
        );
    };
    let file = folder.join("repo/a.txt");
    git(&["init", "-q", "-b", "main"]);
    std::fs::write(&file, "one\ntwo\nthree\n").unwrap();
    git(&["add", "-A"]);
    git(&["commit", "-q", "-m", "first"]);
    std::fs::write(&file, "one\n2\nthree\nfour\n").unwrap();

    let engine = Handle::new();
    let env: serde_json::Map<String, Value> = told
        .iter()
        .map(|(key, value)| ((*key).to_string(), json!(value)))
        .collect();
    engine.result("git.configure", json!({"env": env}));
    let workspace = engine.result("workspace.open", json!({"path": folder.join("repo")}))["id"]
        .as_u64()
        .expect("an id");
    let doc = engine.result("doc.open", json!({"path": file}))["id"]
        .as_u64()
        .expect("an id");
    let asked = engine.result("git.track", json!({"workspace": workspace, "doc": doc}));
    engine.result(
        "git.wait",
        json!({"request": asked["request"], "timeout_ms": 30_000}),
    );
    for _ in 0..200 {
        if engine.result("git.lines", json!({"doc": doc}))["current"] == true {
            break;
        }
        engine.result("git.wait", json!({"lines": doc, "timeout_ms": 100}));
    }

    let mut viewport = DriftViewport::default();
    // SAFETY: a live engine and a viewport to fill.
    assert!(unsafe { drift_viewport(engine.0, doc, 0, 10, &mut viewport) });
    let changes: Vec<u8> = (0..viewport.line_count as usize)
        // SAFETY: `lines` holds `line_count` entries until the next call
        // on this engine.
        .map(|index| unsafe { &*viewport.lines.add(index) }.change)
        .collect();
    let _ = std::fs::remove_dir_all(&folder);
    assert_eq!(
        changes,
        vec![
            drift_kernel::CHANGE_NONE,
            drift_kernel::CHANGE_MODIFIED,
            drift_kernel::CHANGE_NONE,
            drift_kernel::CHANGE_ADDED,
            drift_kernel::CHANGE_NONE,
        ]
    );
}

#[test]
fn the_viewport_reports_selections() {
    let engine = Handle::new();
    let doc = engine.result("doc.new", json!({}))["id"]
        .as_u64()
        .expect("an id");
    engine.result("edit.insert", json!({"doc": doc, "text": "first\nsecond"}));
    engine.result("cursor.set", json!({"doc": doc, "line": 0, "column": 2}));
    engine.result(
        "cursor.set",
        json!({"doc": doc, "line": 1, "column": 3, "extend": true}),
    );
    let (viewport, _, _) = engine.viewport(doc, 0, 10).expect("the document exists");
    let mut spans = Vec::new();
    for index in 0..viewport.line_count as usize {
        // SAFETY: as in `Handle::viewport`.
        let line = unsafe { &*viewport.lines.add(index) };
        for span in 0..line.span_count as usize {
            // SAFETY: `spans` holds `span_count` entries until the next call.
            let span = unsafe { &*line.spans.add(span) };
            spans.push((index, span.start, span.end, span.through_line_end));
        }
    }
    assert_eq!(spans, [(0, 2, 5, true), (1, 0, 3, false)]);
}

#[test]
fn a_viewport_of_nothing_is_refused_not_crashed() {
    let engine = Handle::new();
    assert!(engine.viewport(99, 0, 10).is_none(), "no such document");
    let mut viewport = DriftViewport::default();
    // SAFETY: null arguments are refused, not dereferenced.
    assert!(!unsafe { drift_viewport(std::ptr::null_mut(), 1, 0, 10, &mut viewport) });
    // SAFETY: as above.
    assert!(!unsafe { drift_viewport(engine.0, 1, 0, 10, std::ptr::null_mut()) });
}

#[test]
fn engines_do_not_share_documents() {
    let (one, two) = (Handle::new(), Handle::new());
    let doc = one.result("doc.new", json!({}))["id"]
        .as_u64()
        .expect("an id");
    let response = two.send(&json!({"cmd": "doc.info", "args": {"doc": doc}}));
    assert_eq!(response["error"]["code"], "no_such_document");
}

#[test]
fn each_view_has_its_own_viewport() {
    let engine = Handle::new();
    let opened = engine.result("doc.new", json!({}));
    let (doc, first) = (
        opened["id"].as_u64().expect("an id"),
        opened["view"].as_u64().expect("a view"),
    );
    engine.result("edit.insert", json!({"view": first, "text": "ab"}));
    let second = engine.result("view.open", json!({"view": first}))["view"]
        .as_u64()
        .expect("a view");
    engine.result(
        "cursor.move",
        json!({"view": second, "motion": "document_start"}),
    );

    let (_, texts, carets) = engine.viewport(first, 0, 5).expect("the first view");
    assert_eq!(texts, ["ab"]);
    assert_eq!(carets, [(0, 2, true)]);
    let (_, texts, carets) = engine.viewport(second, 0, 5).expect("the second view");
    assert_eq!(texts, ["ab"]);
    assert_eq!(carets, [(0, 0, true)]);
    // A document's id shows its first view.
    let (_, _, carets) = engine.viewport(doc, 0, 5).expect("the document");
    assert_eq!(carets, [(0, 2, true)]);

    engine.result("view.close", json!({"view": second}));
    assert!(engine.viewport(second, 0, 5).is_none());
}

#[test]
fn the_row_estimate_is_readable_through_pointers() {
    let engine = Handle::new();
    let text = format!("{}\nshort\n{}", "x".repeat(45), "x".repeat(100));
    let view = engine.result("doc.new", json!({"text": text}))["view"]
        .as_u64()
        .expect("a view");

    let mut estimate = DriftRowEstimate::default();
    // SAFETY: a live engine and a place for the answer.
    assert!(unsafe { drift_row_estimate(engine.0, view, 20, 2, &mut estimate) });
    assert_eq!(estimate.lines, 3);
    assert_eq!(estimate.block, 2);
    assert_eq!(estimate.count, 2);
    // SAFETY: `count` entries, borrowed until the next call.
    let rows = unsafe { std::slice::from_raw_parts(estimate.rows, estimate.count as usize) };
    assert_eq!(rows, [4, 5]);

    // Asking again reuses what was lent, with the new answer in it.
    // SAFETY: as above.
    assert!(unsafe { drift_row_estimate(engine.0, view, 20, 1, &mut estimate) });
    // SAFETY: as above.
    let rows = unsafe { std::slice::from_raw_parts(estimate.rows, estimate.count as usize) };
    assert_eq!(rows, [3, 1, 5]);
}

#[test]
fn a_row_estimate_of_nothing_is_refused_not_crashed() {
    let engine = Handle::new();
    let view = engine.result("doc.new", json!({}))["view"]
        .as_u64()
        .expect("a view");
    let mut estimate = DriftRowEstimate::default();
    // SAFETY: a live engine and a place for the answer, or nulls that
    // are refused, not dereferenced.
    unsafe {
        assert!(
            !drift_row_estimate(engine.0, view + 100, 20, 1, &mut estimate),
            "no such view"
        );
        assert!(
            !drift_row_estimate(engine.0, view, 0, 1, &mut estimate),
            "no columns"
        );
        assert!(
            !drift_row_estimate(engine.0, view, 20, 0, &mut estimate),
            "no block"
        );
        assert!(!drift_row_estimate(
            std::ptr::null_mut(),
            view,
            20,
            1,
            &mut estimate
        ));
        assert!(!drift_row_estimate(
            engine.0,
            view,
            20,
            1,
            std::ptr::null_mut()
        ));
        assert!(
            drift_row_estimate(engine.0, view, 20, 1, &mut estimate),
            "and one that is there"
        );
    }
    assert_eq!(estimate.count, 1);
}

/// The text a `DriftLine` lends.
fn lent_text(line: &DriftLine) -> String {
    // SAFETY: `text_len` bytes of UTF-8, borrowed until the next call.
    let bytes = unsafe { std::slice::from_raw_parts(line.text, line.text_len as usize) };
    String::from_utf8(bytes.to_vec()).expect("UTF-8")
}

#[test]
fn a_long_line_comes_in_slices_through_pointers() {
    let engine = Handle::new();
    let long: String = (0..100_000)
        .map(|index| char::from(b'0' + (index % 10) as u8))
        .collect();
    let view = engine.result("doc.new", json!({"text": format!("{long}\nshort")}))["view"]
        .as_u64()
        .expect("a view");
    engine.result(
        "cursor.set",
        json!({"view": view, "line": 0, "column": 50_005}),
    );

    // The viewport says the line is long and how long, and lends none of it.
    let mut viewport = DriftViewport::default();
    // SAFETY: a live engine and a place for the answer.
    assert!(unsafe { drift_viewport(engine.0, view, 0, 2, &mut viewport) });
    // SAFETY: `line_count` lines, borrowed until the next viewport.
    let lines = unsafe { std::slice::from_raw_parts(viewport.lines, viewport.line_count as usize) };
    assert!(lines[0].is_long);
    assert_eq!(
        (lines[0].length, lines[0].text_len, lines[0].caret_count),
        (100_000, 0, 0)
    );
    assert!(!lines[1].is_long);
    assert_eq!(
        (lines[1].length, lent_text(&lines[1]).as_str()),
        (5, "short")
    );

    let mut slice = DriftLine::default();
    // SAFETY: a live engine and a place for the answer.
    assert!(unsafe { drift_line_slice(engine.0, view, 0, 50_000, 10, &mut slice) });
    assert_eq!(lent_text(&slice), "0123456789");
    assert_eq!(
        (slice.start, slice.length, slice.is_long),
        (50_000, 100_000, true)
    );
    // SAFETY: `caret_count` carets, borrowed until the next slice.
    let carets = unsafe { std::slice::from_raw_parts(slice.carets, slice.caret_count as usize) };
    assert_eq!(carets.len(), 1);
    assert_eq!((carets[0].column, carets[0].primary), (5, true));

    // Asking for a slice left the viewport as it was.
    assert_eq!(lent_text(&lines[1]), "short");
    assert_eq!(lines[0].length, 100_000);
}

#[test]
fn a_slice_of_nothing_is_refused_not_crashed() {
    let engine = Handle::new();
    let view = engine.result("doc.new", json!({"text": "one\ntwo"}))["view"]
        .as_u64()
        .expect("a view");
    let mut slice = DriftLine::default();
    // SAFETY: a live engine and a place for the answer, or nulls that
    // are refused, not dereferenced.
    unsafe {
        assert!(
            !drift_line_slice(engine.0, view, 2, 0, 10, &mut slice),
            "no such line"
        );
        assert!(
            !drift_line_slice(engine.0, view + 100, 0, 0, 10, &mut slice),
            "no such view"
        );
        assert!(!drift_line_slice(
            std::ptr::null_mut(),
            view,
            0,
            0,
            10,
            &mut slice
        ));
        assert!(!drift_line_slice(
            engine.0,
            view,
            0,
            0,
            10,
            std::ptr::null_mut()
        ));
        assert!(
            drift_line_slice(engine.0, view, 1, 1, 10, &mut slice),
            "and one that is there"
        );
    }
    assert_eq!(lent_text(&slice), "wo");
    assert_eq!((slice.start, slice.length, slice.is_long), (1, 3, false));
}

#[test]
fn a_viewport_drawn_for_a_scope_marks_what_that_scope_looks_for() {
    let engine = Handle::new();
    let view = engine.result("doc.new", json!({"text": "alpha beta\n"}))["view"]
        .as_u64()
        .expect("a view");
    engine.result(
        "highlight.set",
        json!({"slot": 0, "scope": 5, "pattern": "beta"}),
    );
    let marks = |scope: Option<u64>| {
        let mut viewport = DriftViewport::default();
        // SAFETY: a live engine and a place for the answer.
        let filled = unsafe {
            match scope {
                Some(scope) => drift_viewport_for(engine.0, scope, view, 0, 1, &mut viewport),
                None => drift_viewport(engine.0, view, 0, 1, &mut viewport),
            }
        };
        assert!(filled);
        // SAFETY: `line_count` lines, borrowed until the next viewport.
        let line = unsafe { &*viewport.lines };
        // SAFETY: `marks` holds `mark_count` entries for as long.
        let marks = unsafe { std::slice::from_raw_parts(line.marks, line.mark_count as usize) };
        marks
            .iter()
            .map(|mark| (mark.start, mark.end))
            .collect::<Vec<_>>()
    };
    assert_eq!(marks(Some(5)), vec![(6, 10)]);
    assert_eq!(marks(Some(6)), vec![], "another scope's is not drawn");
    assert_eq!(marks(None), vec![], "nor is it in scope 0's");
}
