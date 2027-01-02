use crate::editor::*;
use serde_json::json;
use std::{fs, path::PathBuf};

#[test]
fn chat_text_zoom_and_display_scale_are_independent() {
    use crate::assistant::chat_font_height;
    assert_eq!(chat_font_height(14., 96), 15);
    assert_eq!(chat_font_height(21., 192), 45);
    assert!(chat_font_height(13., 96) < chat_font_height(14., 96));
    assert!(chat_font_height(15., 144) > chat_font_height(14., 144));
    assert_eq!(chat_font_height(7., 192), chat_font_height(14., 96));
}

#[test]
fn ui_zoom_uses_one_coordinate_system_for_text_and_clicks() {
    use crate::editor::ui_scale;
    for (size, dpi, expected) in [
        (14., 96., 1.),
        (21., 96., 1.5),
        (7., 192., 1.),
        (21., 144., 2.25),
        (14., 144., 1.5),
    ] {
        let scale = ui_scale(size, dpi);
        assert_eq!(scale, expected);
        let mouse_y = (40. + 26. * 3.5) * expected;
        assert_eq!(((mouse_y / scale - 40.) / 26.) as usize, 3);
        assert_eq!(size * dpi / 96., 14. * scale);
    }
}

#[test]
fn compact_dock_keeps_output_input_and_actions_separate() {
    for height in [180, 240, 390, 540, 1024] {
        for top in [108, 244, 346, 418] {
            for input in [0, 34, 80, 102] {
                let y = crate::assistant::prompt_top(height, top, input);
                assert!(y >= top + 80, "output={top}, input={y}, height={height}");
                assert_eq!(y + input + 74, height.max(top + 80 + input + 74));
            }
        }
    }
}

#[test]
fn narrow_chrome_keeps_actions_and_the_selected_pane_reachable() {
    use crate::editor::{panel_width, status_start, tab_width};
    for width in [260., 320., 400., 520., 710., 1024.] {
        assert!(status_start(width) >= 151. && status_start(width) <= width - 90.);
        let tab = tab_width(width, 5);
        assert!((90.0..=176.0).contains(&tab));
        assert!(tab * 2. + 32. <= width);
        if width >= 400. {
            for results in [true, false] {
                let side = panel_width(width, results);
                assert!(side >= 160. && width - side >= 210.);
            }
        }
    }
}

struct Scratch(PathBuf);
impl Scratch {
    fn new() -> Self {
        let root = std::env::temp_dir().join(format!(
            "drift-win-{}-{:?}-{}",
            std::process::id(),
            std::thread::current().id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir(&root).unwrap();
        Self(root)
    }
}
impl Drop for Scratch {
    fn drop(&mut self) {
        // A Windows subprocess may still have a handle to its working
        // directory just after the parent has received the last result.
        for _ in 0..20 {
            if fs::remove_dir_all(&self.0).is_ok() || !self.0.exists() {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(25));
        }
        eprintln!("Could not remove test folder {}", self.0.display());
    }
}

#[test]
fn save_refuses_external_edits_even_if_size_and_modified_time_are_restored() {
    let d = Scratch::new();
    let file = d.0.join("external.txt");
    fs::write(&file, "before\r\n").unwrap();
    let modified = fs::metadata(&file).unwrap().modified().unwrap();
    let mut editor = Editor::new();
    editor.open(&file).unwrap();
    editor.insert("mine").unwrap();
    fs::write(&file, "theirs\r\n").unwrap();
    fs::File::options()
        .write(true)
        .open(&file)
        .unwrap()
        .set_modified(modified)
        .unwrap();
    assert!(editor.save(None).is_err());
    assert!(editor.tab().dirty);
    assert_eq!(fs::read_to_string(&file).unwrap(), "theirs\r\n");
}

#[test]
fn two_tabs_unicode_undo_and_save_preserve_line_endings() {
    let dir = Scratch::new();
    let file = dir.0.join("ice ❄.txt");
    fs::write(&file, "first\r\nsecond").unwrap();
    let mut e = Editor::new();
    e.open(&file).unwrap();
    e.action("cursor.set", json!({"line":1,"column":0}))
        .unwrap();
    e.insert("⛄🧊").unwrap();
    assert!(e.tab().dirty);
    assert_eq!(e.viewport(10).primary_column, 3);
    e.blank().unwrap();
    assert_eq!(e.tabs.len(), 2);
    e.activate(0);
    e.action("edit.undo", json!({})).unwrap();
    assert!(!e.tab().dirty);
    e.action("edit.redo", json!({})).unwrap();
    e.save(None).unwrap();
    assert_eq!(fs::read_to_string(&file).unwrap(), "first\r\n⛄🧊second");
    e.open(&file).unwrap();
    assert_eq!(e.tabs.len(), 2);
    e.insert("!").unwrap();
    fs::write(&file, "someone else wrote this").unwrap();
    assert!(e.save(None).is_err());
    assert_eq!(
        fs::read_to_string(&file).unwrap(),
        "someone else wrote this"
    );
    assert!(e.tab().dirty);
}

#[test]
fn workspace_search_finder_and_selection() {
    let dir = Scratch::new();
    fs::create_dir(dir.0.join("src")).unwrap();
    fs::write(dir.0.join("src/test.txt"), "hello\nneedle\n").unwrap();
    let mut e = Editor::new();
    e.folder(&dir.0).unwrap();
    e.run("workspace.wait", json!({"workspace":e.workspace}))
        .unwrap();
    e.expand(0).unwrap();
    assert_eq!(e.tree[1].entry.name, "test.txt");
    e.find_files("test", false).unwrap();
    assert_eq!(e.rows.len(), 1);
    e.search("needle").unwrap();
    for _ in 0..300 {
        e.poll().unwrap();
        if e.job.is_none() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert_eq!(e.rows.len(), 1);
    e.visit(0).unwrap();
    assert_eq!(e.viewport(12).primary_line, 1);
    e.action("cursor.select_all", json!({})).unwrap();
    assert_eq!(e.selected().unwrap(), "hello\nneedle\n");
}

#[test]
fn matching_commands_uses_shared_ranking() {
    assert_eq!(ranked("sa", ["Select All", "Save", "Open"])[0], 1);
}

#[test]
fn hard_links_are_never_silently_split() {
    let dir = Scratch::new();
    let original = dir.0.join("original");
    let other = dir.0.join("linked");
    fs::write(&original, "keep").unwrap();
    fs::hard_link(&original, &other).unwrap();
    let mut e = Editor::new();
    e.open(&original).unwrap();
    e.insert("change").unwrap();
    assert!(e.save(None).unwrap_err().contains("hard links"));
    assert_eq!(fs::read_to_string(&original).unwrap(), "keep");
    assert_eq!(fs::read_to_string(&other).unwrap(), "keep");
}

#[test]
fn selected_text_find_replace_and_multiple_carets() {
    let mut e = Editor::new();
    e.blank().unwrap();
    e.insert("ice ice").unwrap();
    e.goto(0, 0).unwrap();
    e.find = "ice".into();
    e.find_next(false).unwrap();
    assert_eq!(e.selected().unwrap(), "ice");
    e.action("cursor.select_next_occurrence", json!({}))
        .unwrap();
    e.insert("snow").unwrap();
    assert!(e.selected().unwrap().is_empty());
    e.action("cursor.select_all", json!({})).unwrap();
    assert_eq!(e.selected().unwrap(), "snow snow");
    e.action(
        "find.replace",
        json!({"pattern":"snow","replacement":"rain","all":true}),
    )
    .unwrap();
    e.action("cursor.select_all", json!({})).unwrap();
    assert_eq!(e.selected().unwrap(), "rain rain");
}

#[test]
fn syntax_and_analysis_use_the_shipped_runtime() {
    let Some(base) = std::env::var_os("DRIFT_TEST_BUNDLE") else {
        return;
    };
    let dir = Scratch::new();
    let file = dir.0.join("greet.py");
    fs::write(&file, "def greet(name):\n    return 'hello ' + name\n").unwrap();
    let mut e = Editor::new();
    e.resources(&PathBuf::from(base)).unwrap();
    e.folder(&dir.0).unwrap();
    e.run("workspace.wait", json!({"workspace":e.workspace}))
        .unwrap();
    e.open(&file).unwrap();
    e.action("syntax.wait", json!({})).unwrap();
    e.outline().unwrap();
    assert!(
        e.rows.iter().any(|r| r.label.contains("greet")),
        "{}",
        e.run("syntax.problems", json!({})).unwrap()
    );
    for kind in ["flow", "rules", "capabilities"] {
        if kind == "capabilities" {
            e.capabilities().unwrap();
        } else {
            e.analyze(kind == "rules").unwrap();
        }
        for _ in 0..500 {
            e.poll().unwrap();
            if e.job.is_none() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert!(e.job.is_none(), "{}", e.heading);
        if kind == "capabilities" {
            assert!(e.heading.starts_with("Capabilities"), "{}", e.heading);
        }
    }
}

#[test]
fn restart_recovers_the_active_file_and_position_without_copying_its_contents() {
    let dir = Scratch::new();
    let a = dir.0.join("one.rs");
    let b = dir.0.join("two.rs");
    fs::write(&a, "first\nprivate text").unwrap();
    fs::write(&b, "second").unwrap();
    let mut editor = Editor::new();
    editor.folder(&dir.0).unwrap();
    editor.open(&a).unwrap();
    editor.goto(1, 2).unwrap();
    editor.open(&b).unwrap();
    editor.activate(0);
    let saved = editor.session();
    assert!(!saved.contains("private text"));
    let mut fresh = Editor::new();
    fresh.restore(&saved).unwrap();
    assert_eq!(fresh.tabs.len(), 2);
    assert_eq!(fresh.tab().name, "one.rs");
    assert_eq!(fresh.viewport(10).primary_line, 1);
    assert_eq!(fresh.viewport(10).primary_column, 2);
}

#[test]
fn git_paths_start_at_the_repository_even_in_a_subfolder() {
    let dir = Scratch::new();
    fs::create_dir(dir.0.join(".git")).unwrap();
    let src = dir.0.join("src");
    fs::create_dir(&src).unwrap();
    let path = src.join("mod.rs");
    fs::write(&path, "fn greet() {}").unwrap();
    let mut editor = Editor::new();
    editor.folder(&src).unwrap();
    editor.open(&path).unwrap();
    assert_eq!(editor.repo_path().unwrap(), "src/mod.rs");
    fs::write(dir.0.join("mod.rs"), "unrelated").unwrap();
    editor.open(&dir.0.join("mod.rs")).unwrap();
    assert!(editor.repo_path().is_err());
}

#[test]
fn split_carets_share_edits_and_close_with_the_document() {
    let mut e = Editor::new();
    e.blank().unwrap();
    e.insert("first\nsecond").unwrap();
    let original = e.tab().view;
    e.divide(drift_shell::panes::Direction::Right).unwrap();
    assert_ne!(original, e.tab().view);
    e.goto(0, 0).unwrap();
    e.insert("one ").unwrap();
    e.focus_group(e.pane_ids()[0]).unwrap();
    assert_eq!(e.viewport(10).primary_line, 1);
    e.action("cursor.select_all", json!({})).unwrap();
    assert_eq!(e.selected().unwrap(), "one first\nsecond");
    e.merge_panes().unwrap();
    assert_eq!(e.tab().view, original);
    e.close().unwrap();
    assert!(e.run("view.state", json!({"view":original})).is_err());
}

#[test]
fn markdown_preview_renders_unsaved_text_without_changing_the_cursor() {
    let mut e = Editor::new();
    e.blank().unwrap();
    e.insert("# Ice\n\nA **cold** day 🧊").unwrap();
    let before = e.viewport(10).primary_column;
    let rendered = e.markdown().unwrap();
    assert!(rendered.text.contains("A cold day 🧊"));
    assert_eq!(before, e.viewport(10).primary_column);
    e.insert("!").unwrap();
    assert!(e.markdown().unwrap().text.contains("🧊!"));
}

#[test]
fn each_shipped_language_can_parse_a_document() {
    let root = PathBuf::from(std::env::var_os("DRIFT_TEST_BUNDLE").expect("Use make windows-test"));
    let mut e = Editor::new();
    e.resources(&root).unwrap();
    e.blank().unwrap();
    e.insert("hello").unwrap();
    let mut count = 0;
    for entry in fs::read_dir(root.join("packs")).unwrap() {
        let path = entry.unwrap().path();
        if !path.join("language.toml").is_file() {
            continue;
        }
        let name = path.file_name().unwrap().to_str().unwrap();
        e.change_language(Some(name)).unwrap();
        e.action("syntax.wait", json!({})).unwrap();
        let v = e.run("syntax.problems", json!({})).unwrap();
        assert_eq!(v["problems"], json!([]), "{name}");
        assert_ne!(e.tab().language, "Plain text", "{name}");
        count += 1;
    }
    assert!(count > 0);
    e.change_language(None).unwrap();
    assert_eq!(e.tab().language, "Plain text");
}

#[cfg(windows)]
#[test]
fn portable_app_opens_a_real_window_edits_and_saves() {
    use std::{
        process::Command,
        thread::sleep,
        time::{Duration, Instant},
    };
    use windows::{
        Win32::{Foundation::*, UI::WindowsAndMessaging::*},
        core::{HSTRING, w},
    };
    let bundle = PathBuf::from(std::env::var_os("DRIFT_TEST_BUNDLE").unwrap());
    let version = Command::new(bundle.join("drift-check.exe"))
        .arg("--version")
        .output()
        .unwrap();
    assert!(version.status.success());
    assert!(String::from_utf8_lossy(&version.stdout).contains(drift_kernel::version()));
    let dir = Scratch::new();
    let name = format!("drift-{}-smoke.txt", std::process::id());
    let path = dir.0.join(&name);
    fs::write(&path, "one\r\ntwo").unwrap();
    let mut child = Command::new(bundle.join("drift.exe"))
        .arg(&path)
        .env("LOCALAPPDATA", &dir.0)
        .env("DRIFT_SESSION_FILE", dir.0.join("session.json"))
        .spawn()
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(30);
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let title = HSTRING::from(format!("{name}  —  Drift"));
        // SAFETY: only send scalar messages to the test's own top-level window.
        // Never focus it or inject keystrokes into the desktop.
        unsafe {
            let hwnd = loop {
                assert!(Instant::now() < deadline, "Editor window timed out");
                assert!(child.try_wait().unwrap().is_none(), "Editor exited early");
                if let Ok(hwnd) = FindWindowW(w!("DriftEditor"), &title) {
                    let mut pid = 0;
                    GetWindowThreadProcessId(hwnd, Some(&mut pid));
                    if pid == child.id() {
                        break hwnd;
                    }
                }
                sleep(Duration::from_millis(80));
            };
            // The menus belong to a different process. Resolve the ID from
            // the same command table the packaged app uses to build them.
            let save = crate::native::save_command_id();
            for id in crate::native::split_commands() {
                PostMessageW(Some(hwnd), WM_COMMAND, WPARAM(id), LPARAM(0)).unwrap();
            }
            for c in "Ice 🧊 ".encode_utf16() {
                PostMessageW(Some(hwnd), WM_CHAR, WPARAM(c as usize), LPARAM(1)).unwrap();
            }
            PostMessageW(Some(hwnd), WM_COMMAND, WPARAM(save), LPARAM(0)).unwrap();
            while fs::read_to_string(&path).unwrap_or_default() != "Ice 🧊 one\r\ntwo" {
                assert!(Instant::now() < deadline, "Window did not save text");
                sleep(Duration::from_millis(80));
            }
            PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0)).unwrap();
            loop {
                if let Some(exit) = child.try_wait().unwrap() {
                    assert!(exit.success());
                    break;
                }
                assert!(Instant::now() < deadline, "Window did not close");
                sleep(Duration::from_millis(80));
            }
            assert!(dir.0.join("session.json").is_file());
            let saved = fs::read_to_string(dir.0.join("session.json")).unwrap();
            let session = drift_shell::session::Session::read(&saved).unwrap();
            let w = &session.windows[0];
            assert_eq!(w.pane_layout().panes().len(), 3);
            assert_eq!(w.panes.len(), 3);
            assert_eq!(
                w.panes.iter().find(|g| g.pane == w.focus).unwrap().places[0]
                    .caret
                    .column,
                7
            );
        }
    }));
    if let Err(error) = result {
        let _ = child.kill();
        let _ = child.wait();
        std::panic::resume_unwind(error);
    }
}

#[test]
fn language_server_reports_an_unsupported_buffer() {
    let mut e = Editor::new();
    e.blank().unwrap();
    e.language_servers = true;
    let message = e.language("lsp.open").unwrap_err();
    assert!(message.contains("No language server"), "{message}");
}

#[test]
#[cfg_attr(windows, ignore = "Needs Git for Windows on PATH")]
fn staging_in_a_subfolder_only_touches_the_selected_file() {
    use std::process::Command;
    let dir = Scratch::new();
    let isolated = std::collections::BTreeMap::from([
        ("GIT_CONFIG_NOSYSTEM", "1".to_string()),
        (
            "GIT_CONFIG_GLOBAL",
            dir.0.join("empty.gitconfig").display().to_string(),
        ),
        ("GIT_DIR", dir.0.join(".git").display().to_string()),
        ("GIT_WORK_TREE", dir.0.display().to_string()),
        (
            "GIT_INDEX_FILE",
            dir.0.join(".git/index").display().to_string(),
        ),
    ]);
    let git = |args: &[&str]| {
        let output = Command::new("git")
            .envs(&isolated)
            .current_dir(&dir.0)
            .args(args)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        String::from_utf8(output.stdout)
            .unwrap()
            .replace("\r\n", "\n")
    };
    git(&["init", "-q"]);
    let src = dir.0.join("src");
    fs::create_dir(&src).unwrap();
    fs::write(dir.0.join("same.txt"), "root").unwrap();
    fs::write(src.join("same.txt"), "nested\n").unwrap();
    let mut e = Editor::new();
    e.run("git.configure", json!({"env":isolated})).unwrap();
    e.folder(&src).unwrap();
    e.open(&src.join("same.txt")).unwrap();
    let mut perform = |cmd| {
        e.git(cmd, json!({})).unwrap();
        for _ in 0..1000 {
            e.poll().unwrap();
            if e.job.is_none() {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        panic!("{cmd} timed out");
    };
    perform("git.stage");
    assert_eq!(git(&["ls-files"]), "src/same.txt\n");
    perform("git.unstage");
    assert!(git(&["ls-files"]).is_empty());
    perform("git.stage");
    // Keep the first line's newline intact so only the second line
    // changes according to git, and start away from the change.
    e.goto(1, 0).unwrap();
    e.insert("more").unwrap();
    e.goto(0, 0).unwrap();
    e.change(false).unwrap();
    for _ in 0..1000 {
        e.poll().unwrap();
        if e.job.is_none() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert_eq!(e.tab().line, 1);
    assert_ne!(e.viewport(3).lines[1].change, drift_kernel::CHANGE_NONE);
    e.save(None).unwrap();
    e.git("git.diff", json!({})).unwrap();
    for _ in 0..1000 {
        e.poll().unwrap();
        if e.job.is_none() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert_eq!(e.rows[0].patch, Some((0, None)));
    assert_eq!(e.rows.last().unwrap().patch, Some((0, Some(1))));
}

#[test]
fn selection_attachment_is_explicit_and_uses_the_real_line_range() {
    let mut e = Editor::new();
    e.blank().unwrap();
    e.insert("one\ntwo\nthree").unwrap();
    e.goto(1, 0).unwrap();
    e.action("cursor.set", json!({"line":2,"column":5,"extend":true}))
        .unwrap();
    assert_eq!(
        crate::assistant::selections(&mut e).unwrap(),
        json!([{"path":"Untitled","first":2,"last":3,"text":"two\nthree"}])
    );
}

#[test]
fn review_requires_a_decision_at_each_step_and_protects_later_edits() {
    use crate::assistant::{Review, Step};
    let dir = Scratch::new();
    let path = dir.0.join("review.txt");
    fs::write(&path, "old").unwrap();
    let mut e = Editor::new();
    e.folder(&dir.0).unwrap();
    e.open(&path).unwrap();
    let mut review = Review::default();
    review
        .begin(
            &mut e,
            &json!({"mode":"edit","path":"review.txt","include_source":true}),
        )
        .unwrap();
    assert!(review.reply(&mut e, "").is_err());
    review.receive(&mut e, json!({"preview":"send?"})).unwrap();
    assert_eq!(review.step, Step::Send);
    assert_eq!(review.reply(&mut e, "").unwrap(), "send");
    assert!(review.reply(&mut e, "").is_err());
    review.receive(&mut e, json!({"review":"Hunk 1"})).unwrap();
    assert!(review.reply(&mut e, "").is_err());
    assert_eq!(review.reply(&mut e, "1").unwrap(), r#"{"approve":"1"}"#);
    review.receive(&mut e, json!({"checked":"OK"})).unwrap();
    assert_eq!(review.reply(&mut e, "").unwrap(), "apply");
    e.insert("mine").unwrap();
    assert!(review.receive(&mut e,json!({"edits":[{"path":drift_kernel::real_path(&path).unwrap(),"before":"old","after":"new"}]})).is_err());
    assert!(e.tab().dirty);
    assert_eq!(fs::read_to_string(path).unwrap(), "old");
}

#[test]
fn workspace_writes_require_clean_documents_and_explicit_approval() {
    use crate::assistant::{Review, Step};
    let dir = Scratch::new();
    let path = dir.0.join("task.txt");
    fs::write(&path, "old").unwrap();
    let mut e = Editor::new();
    e.folder(&dir.0).unwrap();
    e.open(&path).unwrap();
    let mut review = Review::default();
    review
        .begin(&mut e, &json!({"workspace":{"goal":"update"}}))
        .unwrap();
    review
        .receive(
            &mut e,
            json!({"action":"apply","workspace":"diff","paths":[path]}),
        )
        .unwrap();
    assert_eq!(review.step, Step::Write);
    e.insert("mine").unwrap();
    assert!(review.reply(&mut e, "").is_err());
    assert_eq!(fs::read_to_string(path).unwrap(), "old");
}

#[test]
fn a_proposed_file_says_it_is_not_saved_yet() {
    let dir = Scratch::new();
    let mut e = Editor::new();
    e.folder(&dir.0).unwrap();
    let mut review = crate::assistant::Review::default();
    review
        .begin(&mut e, &json!({"workspace":{"goal":"add a package"}}))
        .unwrap();
    let mut live = json!({"path":"pkg/new.py","kind":"1 · Creating","note":"Preview, not saved yet.","rows":[[1,"+","x = 1"]],"focus":0});
    review.receive(&mut e, json!({"live":live})).unwrap();
    assert_eq!(review.title, "1 · Creating  ·  pkg/new.py");
    assert!(review.page.starts_with("Preview, not saved yet.\n\n"));
    assert!(review.page.contains("+  x = 1"));
    live["note"] = json!(null);
    review.receive(&mut e, json!({"live":live})).unwrap();
    assert!(!review.page.contains("Preview"));
}

#[test]
fn unknown_actions_never_authorize_a_reply() {
    let mut e = Editor::new();
    let mut review = crate::assistant::Review::default();
    assert!(
        review
            .receive(&mut e, json!({"action":"execute","title":"Send"}))
            .is_err()
    );
    assert!(review.reply(&mut e, "send").is_err());
}

#[test]
fn usage_and_prior_plain_messages_survive_streaming() {
    use crate::assistant::{Review, context};
    let dir = Scratch::new();
    let mut e = Editor::new();
    e.folder(&dir.0).unwrap();
    let mut chat = Review::default();
    chat.begin(
        &mut e,
        &json!({"mode":"ask","prompt":"hello","model":"test"}),
    )
    .unwrap();
    chat.receive(&mut e, json!({"preview":"question"})).unwrap();
    chat.reply(&mut e, "").unwrap();
    chat.receive(&mut e, json!({"event":{"text":"yes"}}))
        .unwrap();
    assert!(
        chat.receive(&mut e, json!({"event":{"usage":{"input":13,"output":2}}}))
            .is_ok()
    );
    chat.receive(&mut e, json!({"event":"done","chat_id":4}))
        .unwrap();
    assert_eq!(chat.chat_id, 4);
    assert_eq!(
        context(&chat.turns),
        vec![json!({"user":"hello","assistant":"yes"})]
    );
    chat.turns
        .push(json!({"plain":false,"assistant":"selection reply"}));
    assert!(context(&chat.turns).is_empty());
}

#[cfg(windows)]
#[test]
fn reviewed_changes_preserve_git_crlf_checkouts_and_are_undoable() {
    let dir = Scratch::new();
    let path = dir.0.join("review.txt");
    fs::write(&path, "one\r\ntwo\r\n").unwrap();
    let path = drift_kernel::real_path(&path).unwrap();
    let mut e = Editor::new();
    e.open(&path).unwrap();
    let snapshot = e.run("edit.snapshot", json!({"paths":[path]})).unwrap();
    let edits = json!([{"path":path,"before":"one\ntwo\n","after":"one\nthree\n"}]);
    assert!(
        e.run("edit.reviewed", json!({"snapshot":snapshot,"edits":edits}))
            .is_ok()
    );
    assert_eq!(fs::read_to_string(&path).unwrap(), "one\r\ntwo\r\n");
    e.action("edit.undo", json!({})).unwrap();
    e.action("cursor.select_all", json!({})).unwrap();
    assert_eq!(e.selected().unwrap(), "one\ntwo\n");
    e.action("edit.redo", json!({})).unwrap();
    e.save(None).unwrap();
    assert_eq!(fs::read_to_string(path).unwrap(), "one\r\nthree\r\n");
}

#[test]
fn folder_replace_is_reviewed_and_undo_restores_the_original() {
    let dir = Scratch::new();
    fs::write(dir.0.join("test.txt"), "red blue red").unwrap();
    let mut e = Editor::new();
    e.folder(&dir.0).unwrap();
    e.open(&dir.0.join("test.txt")).unwrap();
    e.preview_replace("red", "green").unwrap();
    for _ in 0..500 {
        e.poll().unwrap();
        if e.job.is_none() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert!(e.replace_question().is_ok());
    assert_eq!(
        fs::read_to_string(dir.0.join("test.txt")).unwrap(),
        "red blue red"
    );
    e.apply_replace().unwrap();
    assert_eq!(
        fs::read_to_string(dir.0.join("test.txt")).unwrap(),
        "green blue green"
    );
    e.undo_replace().unwrap();
    assert_eq!(
        fs::read_to_string(dir.0.join("test.txt")).unwrap(),
        "red blue red"
    );
}

#[test]
fn navigation_returns_to_the_right_document_and_caret() {
    let dir = Scratch::new();
    let a = dir.0.join("a.txt");
    let b = dir.0.join("b.txt");
    fs::write(&a, "one\ntwo").unwrap();
    fs::write(&b, "three").unwrap();
    let mut e = Editor::new();
    e.open(&a).unwrap();
    e.goto(1, 2).unwrap();
    e.jump(&b, 0, 4).unwrap();
    assert!(e.navigate(false).is_ok());
    assert_eq!(
        (&*e.tab().name, e.tab().line, e.tab().column),
        ("a.txt", 1, 2)
    );
    e.navigate(true).unwrap();
    assert_eq!((&*e.tab().name, e.tab().column), ("b.txt", 4));
}

#[test]
fn a_reviewed_diff_is_required_for_staging_individual_lines() {
    let mut e = Editor::new();
    assert!(e.diff_args("1 2").is_err());
    e.review_diff("src/main.rs", "identifier", false);
    assert_eq!(
        e.diff_args("1 2 3").unwrap(),
        json!({"path":"src/main.rs","review":"identifier","hunk":0,"lines":[1,2]})
    );
    assert!(e.diff_args("0 1").is_err());
}

#[test]
fn a_completion_is_bound_to_the_requested_revision() {
    let mut e = Editor::new();
    e.blank().unwrap();
    e.insert("pri").unwrap();
    let result = json!({"items":[{"label":"print","insert":"print","replace":{"line":0,"column":0,"end_line":0,"end_column":3}}]});
    e.language_answer("lsp.completion", &result).unwrap();
    assert_eq!(e.rows.len(), 1);
    e.insert("v").unwrap();
    assert!(e.visit(0).is_err());
    e.action("cursor.select_all", json!({})).unwrap();
    assert_eq!(e.selected().unwrap(), "priv");
}

#[test]
fn automatic_context_never_crosses_a_provider_port_or_model_boundary() {
    let history = vec![
        json!({"plain":true,"user":"p","assistant":"a","provider":"local","model":"test","port":"1234"}),
    ];
    for (service, port, model) in [
        ("openai", "1234", "test"),
        ("local", "4321", "test"),
        ("local", "1234", "other"),
    ] {
        assert!(crate::assistant::same_model(&history, service, Some(port), model).is_empty());
    }
    assert_eq!(
        crate::assistant::same_model(&history, "local", Some("1234"), "test").len(),
        1
    );
}

#[test]
fn snapshots_stay_fixed_when_changing_documents() {
    let mut e = Editor::new();
    e.blank().unwrap();
    e.insert("first").unwrap();
    e.action("cursor.select_all", json!({})).unwrap();
    let mut saved = vec![];
    crate::assistant::attach(&mut saved, &mut e).unwrap();
    e.insert("changed").unwrap();
    e.blank().unwrap();
    e.insert("second").unwrap();
    e.action("cursor.select_all", json!({})).unwrap();
    crate::assistant::attach(&mut saved, &mut e).unwrap();
    assert_eq!(saved.len(), 2);
    assert_eq!(saved[0]["text"], "first");
    assert_eq!(saved[1]["text"], "second");
}

#[test]
fn wrap_respects_graphemes_and_keeps_the_caret_visible() {
    let mut e = Editor::new();
    e.blank().unwrap();
    e.insert("abcd🌊éfg and another wrapped line").unwrap();
    e.width = 5;
    e.height = 2;
    e.options.wrap = true;
    e.reveal();
    let rows = e.wrapped(e.tab().view, 0, 0, 5, 8);
    assert!(rows.len() >= 3);
    assert_eq!(
        rows.iter().map(|v| v.text(&v.lines[0])).collect::<String>(),
        "abcd🌊éfg and another wrapped line"
    );
    assert_eq!(e.tab().left, 0);
}
#[test]
fn explorer_creation_and_rename_never_replace_another_file() {
    let dir = Scratch::new();
    let mut e = Editor::new();
    e.folder(&dir.0).unwrap();
    assert!(e.create_item("src", true).is_ok());
    e.create_item("src/name.txt", false).unwrap();
    e.insert("my edit").unwrap();
    fs::write(dir.0.join("other.txt"), "old content").unwrap();
    assert!(e.rename_item("other.txt").is_err());
    assert!(e.rename_item("../bad").is_err());
    e.rename_item("src/renamed.txt").unwrap();
    assert_eq!(e.tab().name, "renamed.txt");
    e.save(None).unwrap();
    assert_eq!(
        fs::read_to_string(dir.0.join("src/renamed.txt")).unwrap(),
        "my edit"
    );
    assert_eq!(
        fs::read_to_string(dir.0.join("other.txt")).unwrap(),
        "old content"
    );
}

#[cfg(windows)]
#[test]
fn private_state_reopens_for_the_user_and_rejects_duplicate_files_and_links() {
    use drift_kernel::win_file::private;
    use std::io::ErrorKind;
    let d = Scratch::new();
    let dir = d.0.join("private state");
    private::directory(&dir, false).expect("create user-owned directory");
    private::directory(&dir, true).expect("verify existing directory");
    let path = dir.join("draft");
    drop(private::create_file(&path).expect("create user-owned file"));
    private::file(&path).expect("verify existing file");
    assert_eq!(
        private::create_file(&path).unwrap_err().kind(),
        ErrorKind::AlreadyExists
    );
    let alias = dir.join("alias");
    fs::hard_link(&path, &alias).unwrap();
    assert_eq!(
        private::file(&path).unwrap_err().kind(),
        ErrorKind::PermissionDenied
    );
    fs::remove_file(alias).unwrap();
    private::file(&path).unwrap();
}

#[cfg(windows)]
#[test]
fn bundled_copilot_opens_github_without_node_or_cli() {
    use std::{
        io::{BufRead, BufReader, Write},
        process::{Command, Stdio},
    };
    let scratch = Scratch::new();
    let bundle = PathBuf::from(std::env::var_os("DRIFT_TEST_BUNDLE").unwrap());
    let mut process = Command::new(bundle.join("drift-chat.exe"))
        .current_dir(&scratch.0)
        .env("PATH", &scratch.0)
        .env("USERPROFILE", &scratch.0)
        .env("LOCALAPPDATA", &scratch.0)
        .env("APPDATA", &scratch.0)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let input = process.stdin.as_mut().unwrap();
    writeln!(input, "{}", json!({"copilot_login":true})).unwrap();
    let mut replies = BufReader::new(process.stdout.take().unwrap()).lines();
    let reply: serde_json::Value = serde_json::from_str(&replies.next().unwrap().unwrap()).unwrap();
    // Do not print the URL, even when a test fails.
    let ok = reply["copilot_url"]
        .as_str()
        .is_some_and(|s| s.starts_with("https://github.com/login/oauth/authorize?"));
    assert!(ok, "Copilot sign-in failed: {}", reply["error"]);
    writeln!(input, "stop").unwrap();
    assert!(replies.next().unwrap().unwrap().contains("error"));
    process.wait().unwrap();
}

#[cfg(windows)]
#[test]
fn assistant_is_packaged_and_plans_without_a_provider() {
    use std::{
        io::Write,
        process::{Command, Stdio},
    };
    let scratch = Scratch::new();
    let repo = scratch.0.join("sample repo");
    std::fs::create_dir(&repo).unwrap();
    let bundle = PathBuf::from(std::env::var_os("DRIFT_TEST_BUNDLE").unwrap());
    let cmd = |file: &std::path::Path| {
        let mut c = Command::new(file);
        c.current_dir(&repo)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CONFIG_GLOBAL", scratch.0.join("empty.gitconfig"))
            .env("LOCALAPPDATA", &scratch.0);
        c
    };
    let git = |args: &[&str]| {
        assert!(
            cmd(std::path::Path::new("git"))
                .args(args)
                .status()
                .unwrap()
                .success()
        );
    };
    git(&["init", "-q"]);
    fs::write(repo.join("sample.py"), "answer = 42\n").unwrap();
    git(&["add", "sample.py"]);
    git(&[
        "-c",
        "user.name=Example",
        "-c",
        "user.email=test@example.invalid",
        "commit",
        "-qm",
        "test",
    ]);
    let run = |lines: &[serde_json::Value]| {
        let mut proc = cmd(&bundle.join("drift-chat.exe"))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        for line in lines {
            writeln!(proc.stdin.as_mut().unwrap(), "{line}").unwrap();
        }
        let output = proc.wait_with_output().unwrap();
        assert!(
            output.status.success(),
            "drift-chat exited with {} for {:?}",
            output.status,
            lines[0].as_object().unwrap().keys().collect::<Vec<_>>()
        );
        String::from_utf8(output.stdout)
            .unwrap()
            .lines()
            .map(|l| serde_json::from_str::<serde_json::Value>(l).unwrap())
            .collect::<Vec<_>>()
    };
    let plan = run(&[
        json!({"mode":"plan","provider":"local","model":"","path":"sample.py","prompt":"Explain answer","include_source":false}),
        json!({"approve":"My plan"}),
    ]);
    assert!(
        plan[0]["plan"]
            .as_str()
            .is_some_and(|s| s.contains("sample.py")),
        "{plan:?}"
    );
    assert_eq!(plan[1]["handoff"], "My plan");
    let history = run(&[json!({"log":{"action":"new"}})]);
    assert!(history[0]["log"]["id"].is_number(), "{history:?}");
    assert_eq!(
        fs::read_to_string(repo.join("sample.py")).unwrap(),
        "answer = 42\n"
    );
}

#[test]
fn completed_flows_keep_their_identity_for_export_and_review() {
    let bundle = PathBuf::from(std::env::var_os("DRIFT_TEST_BUNDLE").unwrap());
    let d = Scratch::new();
    fs::write(d.0.join("app.py"), "print('Hello')\n").unwrap();
    let mut e = Editor::new();
    e.resources(&bundle).unwrap();
    e.folder(&d.0).unwrap();
    e.run("workspace.wait", json!({"workspace":e.workspace}))
        .unwrap();
    e.analyze(false).unwrap();
    for _ in 0..1000 {
        e.poll().unwrap();
        if e.job.is_none() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert!(e.flow_export("markdown").is_ok());
    e.catalog().unwrap();
    assert!(!e.rows.is_empty());
    let other = Scratch::new();
    e.folder(&other.0).unwrap();
    assert!(e.flow_export("markdown").is_err());
}

#[cfg(windows)]
#[test]
fn explicit_project_task_streams_output_and_reports_the_exit_status() {
    let d = Scratch::new();
    let mut e = Editor::new();
    e.folder(&d.0).unwrap();
    let task = drift_shell::tasks::Task {
        command: "echo drift-windows-task".into(),
        folder: String::new(),
        name: "test".into(),
    };
    assert!(e.start_task(&task).is_ok());
    for _ in 0..500 {
        e.poll().unwrap();
        if !e.task_running() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert!(e.rows.iter().any(|row| row.label == "drift-windows-task"));
    assert!(!e.task_running());
}

#[test]
fn separate_projects_share_search_but_keep_file_identity_and_undo() {
    let a = Scratch::new();
    let b = Scratch::new();
    let mut e = Editor::new();
    for folder in [&a.0, &b.0] {
        fs::write(folder.join("same.txt"), "identical\n").unwrap();
        e.add_folder(folder).unwrap();
        e.run("workspace.wait", json!({"workspace":e.workspace}))
            .unwrap();
    }
    e.add_folder(&a.0).unwrap();
    assert_eq!(e.folders.len(), 2);
    e.find_files("same", false).unwrap();
    assert_eq!(e.rows.len(), 2);
    assert_ne!(e.rows[0].target, e.rows[1].target);
    e.preview_replace("identical", "revised").unwrap();
    for _ in 0..500 {
        e.poll().unwrap();
        if e.job.is_none() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert_eq!(e.rows.len(), 2);
    assert_ne!(e.rows[0].target, e.rows[1].target);
    e.apply_replace().unwrap();
    for folder in [&a.0, &b.0] {
        assert_eq!(
            fs::read_to_string(folder.join("same.txt")).unwrap(),
            "revised\n"
        );
    }
    e.undo_replace().unwrap();
    for folder in [&a.0, &b.0] {
        assert_eq!(
            fs::read_to_string(folder.join("same.txt")).unwrap(),
            "identical\n"
        );
    }
    let mut again = Editor::new();
    again.restore(&e.session()).unwrap();
    assert_eq!(again.folders.len(), 2);
    again.remove_folder().unwrap();
    assert_eq!(again.folders.len(), 1);
    again.remove_folder().unwrap();
    assert!(again.workspace.is_none());
}

#[test]
fn duplicate_skips_existing_names_and_leaves_the_buffer_alone() {
    let d = Scratch::new();
    let source = d.0.join("file.txt");
    fs::write(&source, "original").unwrap();
    fs::write(d.0.join("file copy.txt"), "existing").unwrap();
    let mut e = Editor::new();
    e.folder(&d.0).unwrap();
    e.open(&source).unwrap();
    e.duplicate().unwrap();
    assert_eq!(
        fs::read_to_string(d.0.join("file copy 2.txt")).unwrap(),
        "original"
    );
    assert_eq!(
        fs::read_to_string(d.0.join("file copy.txt")).unwrap(),
        "existing"
    );
}

#[test]
fn scoped_find_keeps_multiple_selections_and_skips_part_words() {
    let mut e = Editor::new();
    e.blank().unwrap();
    e.insert("ice mice ice ice").unwrap();
    e.goto(0, 0).unwrap();
    e.action("cursor.set", json!({"line":0,"column":12,"extend":true}))
        .unwrap();
    e.scope_find().unwrap();
    e.work.whole = true;
    e.find = "ice".into();
    e.goto(0, 4).unwrap();
    e.find_next(false).unwrap();
    assert_eq!(e.tab().column, 12);
    e.find_next(false).unwrap();
    assert_eq!(e.tab().column, 3);
    e.replace_in_doc("ice", "snow", true).unwrap();
    e.action("cursor.select_all", json!({})).unwrap();
    assert_eq!(e.selected().unwrap(), "snow mice snow ice");
}

#[test]
fn pane_size_is_bounded_and_zoom_keeps_both_views() {
    let mut e = Editor::new();
    e.blank().unwrap();
    let view = e.tab().view;
    e.divide(drift_shell::panes::Direction::Right).unwrap();
    e.focus_group(e.pane_ids()[0]).unwrap();
    e.adjust(10);
    assert_eq!(e.pane_rects(0., 1000., 800.).0[0].x1 / 1000., 0.6);
    e.adjust(-120);
    assert!(e.pane_rects(0., 1000., 800.).0[0].x1 / 1000. >= 0.2);
    e.focus_group(e.pane_ids()[1]).unwrap();
    e.zoom_pane().unwrap();
    assert_eq!(e.pane_ids().len(), 2);
    assert_eq!(e.pane_rects(0., 1000., 800.).0.len(), 1);
    assert_eq!(e.visible(e.pane_ids()[0]).unwrap().1.view, view);
    e.merge_panes().unwrap();
    assert_eq!(e.pane_ids().len(), 1);
    assert!(e.zoom_pane().is_err());
}

#[test]
fn an_archived_chat_cannot_supply_context_for_the_previous_thread() {
    use crate::assistant::Review;
    let d = Scratch::new();
    let mut e = Editor::new();
    e.folder(&d.0).unwrap();
    let mut review = Review::default();
    review
        .begin(&mut e, &json!({"log":{"action":"open"}}))
        .unwrap();
    review
        .receive(
            &mut e,
            json!({"log":{"id":7,"turns":[{"plain":true,"user":"x","assistant":"y"}]}}),
        )
        .unwrap();
    assert_eq!(review.chat_id, 7);
    review
        .begin(&mut e, &json!({"log":{"action":"open"}}))
        .unwrap();
    review
        .receive(
            &mut e,
            json!({"log":{"id":3,"archived":true,"turns":[{"user":"a","assistant":"b"}]}}),
        )
        .unwrap();
    assert!(review.chat_id.is_null());
    assert!(review.turns.is_empty());
    assert!(review.page.contains("b"));
}

#[test]
fn server_inventory_and_capability_tools_use_the_project_packs() {
    let bundle = PathBuf::from(std::env::var_os("DRIFT_TEST_BUNDLE").unwrap());
    let d = Scratch::new();
    let file = d.0.join("read.py");
    fs::write(
        &file,
        "def read_text(name):\n    return open(name).read()\n",
    )
    .unwrap();
    let mut e = Editor::new();
    e.resources(&bundle).unwrap();
    e.folder(&d.0).unwrap();
    e.open(&file).unwrap();
    e.run("workspace.wait", json!({"workspace":e.workspace}))
        .unwrap();
    e.servers().unwrap();
    assert!(!e.rows.is_empty());
    e.goto(0, 5).unwrap();
    for why in [true, false] {
        e.inspect_capability(why).unwrap();
        for _ in 0..500 {
            e.poll().unwrap();
            if e.job.is_none() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert!(e.job.is_none());
        assert!(!e.rows.is_empty(), "{}", e.heading);
    }
}

#[cfg(windows)]
mod local_chat;

#[test]
fn recent_documents_and_folders_are_recorded_outside_the_checkout() {
    let d = Scratch::new();
    let project = d.0.join("project");
    fs::create_dir(&project).unwrap();
    let file = project.join("test.py");
    fs::write(&file, "value = 1\n").unwrap();
    let mut e = Editor::new();
    e.recents = Some(drift_shell::recent::RecentStore {
        file: d.0.join("state/recent.json"),
    });
    e.folder(&project).unwrap();
    e.open(&file).unwrap();
    let list = e.recent();
    assert_eq!(list.len(), 2);
    assert!(list.iter().any(|i| i.folder));
    assert!(list.iter().any(|i| i.title == "test.py"));
    assert!(!project.join("recent.json").exists());
}

#[test]
fn rules_can_be_marked_and_removed_only_from_the_reviewed_version() {
    let bundle = PathBuf::from(std::env::var_os("DRIFT_TEST_BUNDLE").unwrap());
    let d = Scratch::new();
    let mut e = Editor::new();
    e.resources(&bundle).unwrap();
    e.folder(&d.0).unwrap();
    e.mark_flow("example_input", "source").unwrap();
    let (version, choices) = e.user_marks().unwrap();
    assert!(choices.iter().any(|r| r.name == "example_input"));
    e.mark_flow("example_output", "sink").unwrap();
    assert!(e.remove_mark(&choices[0], &version).is_err());
    let (version, choices) = e.user_marks().unwrap();
    let mark = choices.iter().find(|r| r.name == "example_input").unwrap();
    e.remove_mark(mark, &version).unwrap();
    let (_, remaining) = e.user_marks().unwrap();
    assert!(!remaining.iter().any(|r| r.name == "example_input"));
    assert!(remaining.iter().any(|r| r.name == "example_output"));
}

#[test]
fn status_without_a_repository_finishes_as_a_read_only_check() {
    let d = Scratch::new();
    let mut e = Editor::new();
    e.folder(&d.0).unwrap();
    e.gate_status().unwrap();
    for _ in 0..500 {
        e.poll().unwrap();
        if e.job.is_none() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert!(e.job.is_none());
    assert!(e.heading.contains("Commit check"));
    assert!(!e.rows.is_empty());
    assert!(!d.0.join(".drift").exists());
    assert!(!d.0.join(".git").exists());
}

#[test]
fn split_tabs_keep_separate_buffers_and_restore_layout_and_focus() {
    let d = Scratch::new();
    let mut e = Editor::new();
    for file in ["one.txt", "two.txt"] {
        let path = d.0.join(file);
        fs::write(&path, file).unwrap();
        e.open(&path).unwrap();
    }
    e.pair(0, true).unwrap();
    assert_eq!(e.pane_rects(0., 800., 1000.).0[0].y1, 500.);
    e.adjust(10);
    e.focus_group(e.pane_ids()[1]).unwrap();
    assert_eq!(e.tab().name, "one.txt");
    e.goto(0, 3).unwrap();
    e.insert("!").unwrap();
    e.focus_group(e.pane_ids()[0]).unwrap();
    assert_eq!(e.tab().name, "two.txt");
    assert!(!e.tab().dirty);
    e.focus_group(e.pane_ids()[1]).unwrap();
    assert!(e.tab().dirty);
    e.save(None).unwrap();
    let mut restored = Editor::new();
    restored.restore(&e.session()).unwrap();
    assert_eq!(restored.focused(), restored.pane_ids()[1]);
    assert_eq!(restored.tab().name, "one.txt");
    assert_eq!(restored.tab().column, 4);
    assert_eq!(restored.pane_rects(0., 800., 1000.).0[0].y1, 600.);
    assert_eq!(restored.pane_rects(0., 800., 1000.).0[1].y0, 600.);
    restored.focus_group(restored.pane_ids()[0]).unwrap();
    assert_eq!(restored.tab().name, "two.txt");
    restored.close().unwrap();
    assert_eq!(restored.tab().name, "one.txt");
    assert_eq!(restored.pane_ids().len(), 1);
}

#[test]
fn same_document_split_restores_independent_carets() {
    let d = Scratch::new();
    let file = d.0.join("saved.txt");
    fs::write(&file, "first\nsecond\n").unwrap();
    let mut e = Editor::new();
    e.open(&file).unwrap();
    e.goto(0, 3).unwrap();
    e.divide(drift_shell::panes::Direction::Right).unwrap();
    e.goto(1, 2).unwrap();
    let mut restored = Editor::new();
    restored.restore(&e.session()).unwrap();
    assert_eq!(restored.focused(), restored.pane_ids()[1]);
    assert_eq!((restored.tab().line, restored.tab().column), (1, 2));
    restored.focus_group(restored.pane_ids()[0]).unwrap();
    assert_eq!((restored.tab().line, restored.tab().column), (0, 3));
}

#[test]
fn exit_restores_untitled_text_only_from_private_drafts_and_cleans_up_after_save() {
    let d = Scratch::new();
    let session = d.0.join("state/session.json");
    let file = d.0.join("saved.txt");
    let mut e = Editor::new();
    e.blank().unwrap();
    e.insert("private text\n雪").unwrap();
    e.keep_session(&session, true).unwrap();
    let summary = fs::read_to_string(&session).unwrap();
    assert!(!summary.contains("private text"));
    assert!(summary.contains("draft"));
    let mut fresh = Editor::new();
    fresh.restore_at(&session, &summary).unwrap();
    assert!(fresh.tab().dirty);
    assert!(fresh.tab().path.is_none());
    assert_eq!(fresh.tab().line, 1);
    fresh.save(Some(&file)).unwrap();
    assert_eq!(fs::read_to_string(file).unwrap(), "private text\n雪");
    fresh.keep_session(&session, false).unwrap();
    assert_eq!(fs::read_dir(d.0.join("state/drafts")).unwrap().count(), 0);
}

#[test]
fn recycle_only_offers_a_clean_regular_file_in_the_active_project() {
    let d = Scratch::new();
    let dir = d.0.join("folder");
    fs::create_dir(&dir).unwrap();
    let file = dir.join("example.txt");
    let outside = d.0.join("other.txt");
    fs::write(&file, "ok").unwrap();
    fs::write(&outside, "stay").unwrap();
    let mut e = Editor::new();
    e.folder(&dir).unwrap();
    assert!(e.recyclable().is_err());
    e.open(&outside).unwrap();
    assert!(e.recyclable().is_err());
    e.open(&file).unwrap();
    assert!(e.recyclable().is_ok());
    e.insert("dirty").unwrap();
    assert!(e.recyclable().is_err());
    assert_eq!(fs::read_to_string(&file).unwrap(), "ok");
}

#[test]
fn preferences_and_shortcuts_roundtrip_without_history_or_service_credentials() {
    let d = Scratch::new();
    let mut e = Editor::new();
    e.run("config.open", json!({"path":d.0.join("first.sqlite")}))
        .unwrap();
    e.config = true;
    e.setting("editor.soft_wrap", json!(true)).unwrap();
    e.setting("appearance.padding_x", json!(24)).unwrap();
    e.run(
        "config.set",
        json!({"kind":"windows_key","name":"Ask","value":"Ctrl+Alt+Q"}),
    )
    .unwrap();
    let saved = e.preferences().unwrap();
    assert!(saved.contains("editor.soft_wrap"));
    assert!(saved.contains("windows_key"));
    assert!(!saved.contains("history"));
    let mut fresh = Editor::new();
    fresh
        .run("config.open", json!({"path":d.0.join("next.sqlite")}))
        .unwrap();
    fresh.config = true;
    fresh.restore_preferences(&saved).unwrap();
    assert!(fresh.options.wrap);
    assert_eq!(fresh.options.padding_x, 24);
    assert_eq!(fresh.options.keys["Ask"], "Ctrl+Alt+Q");
    assert!(
        fresh
            .restore_preferences(r#"{"kinds":{"server":{"test":{"command":"unreviewed"}}}}"#)
            .is_err()
    );
    assert!(
        fresh
            .restore_preferences(r#"{"kinds":{"windows_key":{"Ask":"A"}}}"#)
            .is_err()
    );
}

#[cfg(windows)]
#[test]
fn concurrent_task_consoles_keep_separate_output_and_stop_independently() {
    let d = Scratch::new();
    let mut e = Editor::new();
    e.folder(&d.0).unwrap();
    let mut task = drift_shell::tasks::Task {
        name: "first".into(),
        folder: String::new(),
        command: "echo first-console".into(),
    };
    e.start_task(&task).unwrap();
    task.name = "second".into();
    task.command = "echo second-console".into();
    assert!(
        e.start_task(&task).is_ok(),
        "a second console can run while the first is active"
    );
    e.stop_task();
    assert!(e.task_running());
    assert!(e.rows.iter().any(|r| r.label.contains("[stopped]")));
    for _ in 0..500 {
        e.poll().unwrap();
        if !e.task_running() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert!(!e.task_running());
    assert!(e.rows.iter().all(|r| !r.label.contains("first-console")));
    assert!(e.task_choices(true).is_empty());
    let list = e.task_choices(false);
    assert_eq!(list.len(), 2);
    e.choose_task(list[1].2).unwrap();
    assert!(e.rows.iter().any(|r| r.label == "first-console"));
    assert!(e.rows.iter().all(|r| !r.label.contains("second-console")));
}

#[test]
fn recovery_checkpoint_never_rewrites_a_source_file_or_reads_a_live_window() {
    let d = Scratch::new();
    let base = d.0.join("state/session.json");
    let source = d.0.join("source.txt");
    fs::write(&source, "original").unwrap();
    let mut e = Editor::new();
    e.open(&source).unwrap();
    e.insert("first").unwrap();
    let mut recovery = crate::session::Recovery::default();
    recovery.checkpoint(&base, &mut e).unwrap();
    e.insert(" edit").unwrap();
    recovery.checkpoint(&base, &mut e).unwrap();
    let mut other = crate::session::Recovery::default();
    let mut fresh = Editor::new();
    assert_eq!(other.restore(&base, &mut fresh).unwrap(), 0);
    drop(recovery);
    fs::write(&source, "newer").unwrap();
    assert_eq!(other.restore(&base, &mut fresh).unwrap(), 1);
    assert!(fresh.tab().path.is_none() && fresh.tab().dirty);
    assert_eq!(fs::read_to_string(&source).unwrap(), "newer");
    let saved = d.0.join("copy.txt");
    fresh.save(Some(&saved)).unwrap();
    assert_eq!(fs::read_to_string(&saved).unwrap(), "first editoriginal");
    other.clear().unwrap();
    assert_eq!(other.restore(&base, &mut fresh).unwrap(), 0);
}

#[test]
fn pending_chat_includes_previous_turns_but_only_the_new_text_enters_history() {
    use crate::assistant::Review;
    let d = Scratch::new();
    let mut e = Editor::new();
    e.folder(&d.0).unwrap();
    let mut r = Review::default();
    r.turns
        .push(json!({"user":"earlier","assistant":"before","model":"fixture","plain":true}));
    r.begin(
        &mut e,
        &json!({"mode":"ask","prompt":"follow-up","path":"a.rs","model":"fixture"}),
    )
    .unwrap();
    assert!(r.page.contains("earlier") && r.page.contains("follow-up"));
    let waiting = r.page.clone();
    r.receive(
        &mut e,
        json!({"activity":{"kind":"project","state":"running"}}),
    )
    .unwrap();
    assert!(r.title.contains("Scanning project") && r.page == waiting);
    r.receive(
        &mut e,
        json!({"preview":"exact request","sharing":"file rules without file contents","reference":"private local file"}),
    )
    .unwrap();
    assert!(r.page.contains("follow-up") && r.page.contains("without file contents"));
    assert!(!r.page.contains("exact request") && !r.page.contains("private local file"));
    assert!(r.details.contains("exact request"));
    assert!(
        !r.details.contains("private local file") && r.reference.contains("private local file")
    );
    assert_eq!(r.reply(&mut e, "").unwrap(), "send");
    r.receive(&mut e, json!({"event":{"text":"streamed"}}))
        .unwrap();
    assert!(
        r.page.contains("before") && r.page.contains("follow-up") && r.page.ends_with("streamed")
    );
    assert_eq!(r.turns.len(), 1);
    r.receive(&mut e, json!({"event":"done"})).unwrap();
    assert_eq!(r.turns[1]["assistant"], "streamed");
    assert!(!r.page.contains("private local file"));
}

#[test]
fn project_excerpts_are_credited_in_chat_history() {
    let d = Scratch::new();
    let mut e = Editor::new();
    e.folder(&d.0).unwrap();
    let mut r = crate::assistant::Review::default();
    r.begin(&mut e, &json!({"mode":"ask","prompt":"Overview","path":"","model":"fixture","project_context":true})).unwrap();
    r.receive(&mut e, json!({"preview":"exact request","path":"","project_reference":"Project · README.md","project_id":"a"})).unwrap();
    assert!(r.title.contains("project"));
    let frame = json!({"project_id":"a"});
    assert!(r.needs_project_review(&frame));
    assert_eq!(r.reply(&mut e, "").unwrap(), "send");
    assert!(!r.needs_project_review(&frame));
    assert!(r.needs_project_review(&json!({"project_id":"b"})));
    r.receive(&mut e, json!({"event":{"text":"Answer"}}))
        .unwrap();
    r.receive(&mut e, json!({"event":"done"})).unwrap();
    assert_eq!(r.turns[0]["references"], "Project · README.md");
    r.forget_project();
    assert!(r.needs_project_review(&frame));
    assert_eq!(r.turns[0]["plain"], false);
}

#[test]
fn approved_plan_stays_bound_to_its_original_scope_in_tab_workflows() {
    let mut chat = crate::assistant::Review::default();
    chat.handoff = json!({"scope":"src/main.rs","handoff":"reviewed plan"});
    chat.switch_workflow("agent");
    assert_eq!(chat.handoff["scope"], "src/main.rs");
    chat.switch_workflow("ask");
    assert_eq!(chat.handoff["handoff"], "reviewed plan");
    chat.switch_workflow("workspace");
    assert!(chat.handoff.is_null());
}

#[test]
fn reply_code_uses_the_same_syntax_engine_without_opening_or_editing_tabs() {
    let Some(base) = std::env::var_os("DRIFT_TEST_BUNDLE") else {
        return;
    };
    let mut e = Editor::new();
    e.resources(&PathBuf::from(base)).unwrap();
    e.blank().unwrap();
    e.insert("mine").unwrap();
    let before = e.tab().revision;
    let code = "\u{60}\u{60}\u{60}py\ndef greet(x):\n    return '❄' + x\n\u{60}\u{60}\u{60}\n";
    let runs = crate::assistant::code_roles(&mut e, code, None);
    assert!(!runs.is_empty());
    assert!(
        runs.iter()
            .all(|(start, end, _)| start < end && *end <= code.encode_utf16().count())
    );
    assert_eq!(e.tabs.len(), 1);
    assert_eq!(e.tab().revision, before);
    assert!(
        crate::assistant::code_roles(&mut e, &code.replace("py", "unknown_language"), None)
            .is_empty()
    );
}

#[cfg(windows)]
#[test]
fn approved_project_task_accepts_a_line_and_closes_its_input() {
    let d = Scratch::new();
    let mut e = Editor::new();
    e.folder(&d.0).unwrap();
    fs::write(
        d.0.join("ask.cmd"),
        "@echo off\r\nset /p word=\r\necho heard-%word%\r\n",
    )
    .unwrap();
    let task = drift_shell::tasks::Task {
        name: "prompt".into(),
        folder: String::new(),
        command: "ask.cmd".into(),
    };
    e.start_task(&task).unwrap();
    assert!(e.task_input(Some("hello")).is_ok());
    e.task_input(None).unwrap();
    assert!(e.task_input(Some("too late")).is_err());
    for _ in 0..500 {
        e.poll().unwrap();
        if !e.task_running() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert!(e.rows.iter().any(|r| r.label.trim() == "heard-hello"));
    assert!(!e.task_running());
}

#[test]
fn tab_reorder_preserves_split_partners_and_unsaved_edits() {
    let mut e = Editor::new();
    e.blank().unwrap();
    e.insert("first").unwrap();
    e.blank().unwrap();
    e.insert("second").unwrap();
    e.blank().unwrap();
    e.pair(0, false).unwrap();
    let active = e.tab().view;
    let left = e.tabs[0].view;
    e.reorder(0).unwrap();
    assert_eq!(e.tabs[0].view, active);
    assert_eq!(e.visible(e.pane_ids()[1]).map(|(i, _)| i), Some(1));
    assert_eq!(e.tabs[1].view, left);
    e.focus_group(e.pane_ids()[1]).unwrap();
    assert!(e.tab().dirty);
    e.action("cursor.select_all", json!({})).unwrap();
    assert_eq!(e.selected().unwrap(), "first");
    assert!(e.reorder(3).is_err());
}

#[test]
fn explorer_folder_moves_keep_unsaved_descendants_and_reject_unsafe_selection() {
    let d = Scratch::new();
    fs::create_dir(d.0.join("src")).unwrap();
    fs::create_dir(d.0.join("lib")).unwrap();
    fs::write(d.0.join("src/a.txt"), "old").unwrap();
    fs::write(d.0.join("b.txt"), "other").unwrap();
    let mut e = Editor::new();
    e.folder(&d.0).unwrap();
    e.open(&d.0.join("src/a.txt")).unwrap();
    e.insert("new ").unwrap();
    let src = e.tree.iter().position(|n| n.entry.name == "src").unwrap();
    let other = e.tree.iter().position(|n| n.entry.name == "b.txt").unwrap();
    e.select_tree(src, false, false).unwrap();
    e.select_tree(other, true, false).unwrap();
    assert_eq!(e.marked.len(), 2);
    assert!(e.selected_for_recycle().is_err());
    assert!(e.move_selected("all").is_err());
    e.select_tree(other, true, false).unwrap();
    assert!(e.move_selected("src/inside").is_err());
    assert!(e.move_selected("../escape").is_err());
    assert!(e.move_selected("lib").is_err());
    e.move_selected("lib/nested").unwrap();
    assert!(e.tab().dirty);
    assert!(e.tab().path.as_ref().unwrap().ends_with("lib/nested/a.txt"));
    e.save(None).unwrap();
    assert_eq!(
        fs::read_to_string(d.0.join("lib/nested/a.txt")).unwrap(),
        "new old"
    );
    assert!(e.marked.is_empty());
    let lib = e.tree.iter().position(|n| n.entry.name == "lib").unwrap();
    let other = e.tree.iter().position(|n| n.entry.name == "b.txt").unwrap();
    e.select_tree(lib, false, false).unwrap();
    e.select_tree(other, false, true).unwrap();
    assert_eq!(e.selected_for_recycle().unwrap().len(), 2);
}

#[test]
fn graph_hit_testing_opens_the_definition_and_callsite() {
    let mut e = Editor::new();
    let dir = Scratch::new();
    fs::write(dir.0.join("sample.txt"), "one\ntwo\nthree").unwrap();
    e.folder(&dir.0).unwrap();
    let position = |n| json!({"line":n,"column":0});
    let file = "sample.txt";
    let path = json!({
        "source":{"rule":"entry","kind":"source","file":file,"function":"a","at":position(0)},
        "hops":[{"kind":"calls","file":file,"to_file":file,"to":"b","at":position(1),"to_at":position(2)}],
        "sink":{"rule":"end","kind":"sink","file":file,"function":"b","at":position(2)}
    });
    e.work.flow = Some((
        1,
        serde_json::from_value(json!({"done":true,"paths":[path]})).unwrap(),
    ));
    e.flow_graph().unwrap();
    assert!(e.graph_click(48., 130.).unwrap());
    assert_eq!(e.tab().line, 2);
    e.flow_graph().unwrap();
    assert!(e.graph_click(116., 92.).unwrap());
    assert_eq!(e.tab().line, 1);
    e.flow_graph().unwrap();
    assert!(!e.graph_click(2., 2.).unwrap());
}

#[test]
fn gate_setup_and_removal_restore_the_previous_hook_in_a_disposable_repo() {
    use std::process::Command;
    let scratch = Scratch::new();
    let dir = drift_kernel::real_path(&scratch.0).unwrap();
    let setup = Command::new("git")
        .current_dir(&dir)
        .env_remove("GIT_DIR")
        .env_remove("GIT_WORK_TREE")
        .args(["init", "-q"])
        .output()
        .unwrap();
    assert!(setup.status.success());
    let hooks = dir.join(".git/hooks");
    fs::create_dir_all(&hooks).unwrap();
    let hook = hooks.join("pre-commit");
    let before = "#!/bin/sh\nexit 0\n";
    fs::write(&hook, before).unwrap();
    let mut e = Editor::new();
    e.folder(&dir).unwrap();
    let program = std::env::current_exe().unwrap();
    e.change_gate(&program, true).unwrap();
    let installed = fs::read_to_string(&hook).unwrap();
    assert!(drift_gate::install::is_ours(&installed));
    assert!(!installed.contains(r"\\?\"));
    e.change_gate(&program, false).unwrap();
    assert_eq!(fs::read_to_string(hook).unwrap(), before);
}

#[test]
fn rule_choices_and_scan_limits_apply_only_to_the_reviewed_revision() {
    let d = Scratch::new();
    let mut e = Editor::new();
    e.resources(&PathBuf::from(
        std::env::var_os("DRIFT_TEST_BUNDLE").unwrap(),
    ))
    .unwrap();
    e.folder(&d.0).unwrap();
    e.mark_flow("top_level_input", "source").unwrap();
    let (v, changes) = e.flow_choices().unwrap();
    let rule = changes
        .iter()
        .find(|(title, _)| title.contains("top_level_input"))
        .unwrap();
    e.flow_change(&v, &rule.1).unwrap();
    let (v, entries) = e.user_marks().unwrap();
    assert!(
        !entries
            .iter()
            .find(|m| m.name == "top_level_input")
            .unwrap()
            .rule
            .on
    );
    let edit = drift_shell::flow_console::look("depth", Some(3));
    e.mark_flow("other_sink", "sink").unwrap();
    assert!(e.flow_change(&v, &edit).is_err());
    let (v, _) = e.flow_choices().unwrap();
    e.flow_change(&v, &edit).unwrap();
    assert_eq!(
        e.run("flow.config", json!({"workspace":e.workspace}))
            .unwrap()["look"]["depth"],
        3
    );
}

#[test]
fn approval_is_invalid_when_an_assertion_changed_during_review() {
    let d = Scratch::new();
    let mut e = Editor::new();
    e.folder(&d.0).unwrap();
    let reviewed = drift_gate::seal::Files::in_folder(&e.root).unwrap();
    fs::create_dir_all(d.0.join(".drift")).unwrap();
    fs::write(d.0.join(".drift/flow.toml"), "# someone changed this").unwrap();
    assert!(e.check_seal(&reviewed).is_err());
}

#[test]
fn inherited_control_connection_keeps_tabs_in_sync_and_displays_feature_panels() {
    let dir = Scratch::new();
    let file = dir.0.join("item.txt");
    fs::write(&file, "text").unwrap();
    let mut e = Editor::new();
    e.blank().unwrap();
    let mut ctl = LocalControl::new(&mut e).unwrap();
    fn send(
        e: &mut Editor,
        c: &mut LocalControl,
        cmd: &str,
        args: serde_json::Value,
    ) -> serde_json::Value {
        c.receive(
            e,
            json!({"id":42,"cmd":cmd,"args":args})
                .to_string()
                .as_bytes(),
        );
        let result = c
            .outbox()
            .into_iter()
            .map(|line| serde_json::from_str::<serde_json::Value>(&line).unwrap())
            .find(|v| v["id"] == 42);
        assert!(result.is_some(), "reply missing for {cmd}");
        result.unwrap()
    }
    assert_eq!(
        send(&mut e, &mut ctl, "app.open", json!({"path":file}))["ok"],
        true
    );
    let doc = e.tab().document;
    assert_eq!(
        send(
            &mut e,
            &mut ctl,
            "edit.insert",
            json!({"doc":doc,"text":"hello "})
        )["ok"],
        true
    );
    assert!(e.tab().dirty);
    assert_eq!(fs::read_to_string(file).unwrap(), "text");
    let status = send(&mut e, &mut ctl, "app.windows", json!({}));
    assert_eq!(status["result"]["windows"][0]["tabs"][0]["edited"], true);
    assert_eq!(
        send(
            &mut e,
            &mut ctl,
            "feature.register",
            json!({"id":"todo","commands":[{"id":"todo.add","title":"Add"}],"panels":[{"id":"todo.list","title":"Todo","kind":"list"}]})
        )["ok"],
        true
    );
    assert_eq!(
        send(
            &mut e,
            &mut ctl,
            "panel.set",
            json!({"panel":"todo.list","items":[{"id":"row","title":"one"}]})
        )["ok"],
        true
    );
    assert_eq!(
        send(&mut e, &mut ctl, "panel.show", json!({"panel":"todo.list"}))["ok"],
        true
    );
    assert_eq!(e.rows[0].label, "one");
    assert_eq!(
        send(&mut e, &mut ctl, "doc.save", json!({"doc":doc}))["ok"],
        false
    );
}

#[cfg(windows)]
#[test]
fn control_is_available_only_on_an_explicitly_piped_launch() {
    use std::{
        io::{BufRead, BufReader, Write},
        process::{Command, Stdio},
        sync::mpsc,
        time::Duration,
    };
    let d = Scratch::new();
    let bundle = PathBuf::from(std::env::var_os("DRIFT_TEST_BUNDLE").unwrap());
    let mut child = Command::new(bundle.join("drift.exe"))
        .arg("--control-stdio")
        .env("LOCALAPPDATA", &d.0)
        .env("DRIFT_SESSION_FILE", d.0.join("session.json"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let reader = child.stdout.take().unwrap();
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let mut line = String::new();
        if BufReader::new(reader).read_line(&mut line).is_ok() {
            let _ = tx.send(line);
        }
    });
    let request = json!({"id":9,"cmd":"app.windows"});
    let _ = writeln!(child.stdin.as_mut().unwrap(), "{request}");
    let result = rx.recv_timeout(Duration::from_secs(12));
    let _ = child.kill();
    let _ = child.wait();
    let value =
        serde_json::from_str::<serde_json::Value>(&result.unwrap_or_default()).unwrap_or_default();
    assert_eq!(value["id"], 9);
    assert_eq!(value["result"]["windows"][0]["tabs"][0]["current"], true);
}

#[test]
fn a_control_save_event_requires_a_real_write_and_feature_marks_clear_on_disconnect() {
    let dir = Scratch::new();
    let path = dir.0.join("file.txt");
    fs::write(&path, "initial").unwrap();
    let mut e = Editor::new();
    e.open(&path).unwrap();
    let doc = e.tab().document;
    let mut controller = LocalControl::new(&mut e).unwrap();
    for (cmd, args) in [
        ("events.subscribe", json!({"events":["doc.saved"]})),
        ("feature.register", json!({"id":"lint"})),
        (
            "marks.set",
            json!({"feature":"lint","doc":doc,"marks":[{"line":0,"color":"green","note":"checked"}]}),
        ),
    ] {
        controller.receive(
            &mut e,
            json!({"id":7,"cmd":cmd,"args":args}).to_string().as_bytes(),
        );
        assert!(
            controller
                .outbox()
                .iter()
                .any(|v| v.contains("\"ok\":true")),
            "{cmd}"
        );
    }
    e.insert("new ").unwrap();
    controller.observe(&mut e);
    assert_eq!(e.tab().annotations.get(&0).unwrap().note, "checked");
    e.action("edit.undo", json!({})).unwrap();
    controller.observe(&mut e);
    assert!(controller.outbox().is_empty(), "undo is not a save");
    e.insert("again ").unwrap();
    e.save(None).unwrap();
    controller.observe(&mut e);
    assert!(controller.outbox().iter().any(|v| v.contains("doc.saved")));
    controller.close(&mut e);
    assert_eq!(
        e.run("marks.list", json!({"doc":doc})).unwrap()["marks"],
        json!([])
    );
}

#[test]
fn explorer_drop_preflights_the_whole_selection_before_moving_anything() {
    let dir = Scratch::new();
    for folder in ["dest", "src"] {
        fs::create_dir(dir.0.join(folder)).unwrap();
    }
    for file in ["a.txt", "b.txt", "dest/b.txt"] {
        fs::write(dir.0.join(file), file).unwrap();
    }
    let mut e = Editor::new();
    e.folder(&dir.0).unwrap();
    let row = |e: &Editor, name: &str| e.tree.iter().position(|n| n.entry.name == name).unwrap();
    e.select_tree(row(&e, "a.txt"), false, false).unwrap();
    e.select_tree(row(&e, "b.txt"), true, false).unwrap();
    let dest = row(&e, "dest");
    assert!(e.drop_plan(dest).is_err());
    assert!(e.drop_plan(row(&e, "a.txt")).is_err());
    fs::remove_file(dir.0.join("dest/b.txt")).unwrap();
    let plan = e.drop_plan(dest).unwrap();
    assert_eq!(plan.len(), 2);
    fs::write(dir.0.join("dest/b.txt"), "newer").unwrap();
    assert!(e.move_drop(&plan).is_err());
    assert!(dir.0.join("a.txt").exists());
    assert_eq!(
        fs::read_to_string(dir.0.join("dest/b.txt")).unwrap(),
        "newer"
    );
    fs::remove_file(dir.0.join("dest/b.txt")).unwrap();
    e.move_drop(&plan).unwrap();
    assert_eq!(
        fs::read_to_string(dir.0.join("dest/a.txt")).unwrap(),
        "a.txt"
    );
    assert_eq!(
        fs::read_to_string(dir.0.join("dest/b.txt")).unwrap(),
        "b.txt"
    );
    assert!(!dir.0.join("a.txt").exists());
}

#[test]
fn feature_forms_hold_typed_values_until_submission_and_reject_stale_edits() {
    let mut e = Editor::new();
    e.blank().unwrap();
    let mut c = LocalControl::new(&mut e).unwrap();
    for (cmd, args) in [
        (
            "feature.register",
            json!({"id":"todo","panels":[{"id":"todo.new","kind":"form","title":"New"}]}),
        ),
        (
            "panel.set",
            json!({"panel":"todo.new","fields":[{"id":"name","label":"What"},{"id":"flag","kind":"check"},{"id":"size","kind":"choice","options":["S","L"]}],"submit":"Add"}),
        ),
        ("panel.show", json!({"panel":"todo.new"})),
    ] {
        c.receive(
            &mut e,
            json!({"id":1,"cmd":cmd,"args":args}).to_string().as_bytes(),
        );
        let reply = c.outbox();
        assert!(reply.iter().any(|l| l.contains("\"ok\":true")), "{reply:?}");
    }
    assert_eq!(e.rows.len(), 4);
    let edit = c.form_field(&e, 0).unwrap();
    c.fill(&mut e, &edit, json!("Test")).unwrap();
    let check = c.form_field(&e, 1).unwrap();
    c.fill(&mut e, &check, json!(true)).unwrap();
    let choice = c.form_field(&e, 2).unwrap();
    assert!(c.fill(&mut e, &choice, json!("X")).is_err());
    c.fill(&mut e, &choice, json!("L")).unwrap();
    assert!(c.outbox().is_empty());
    assert_eq!(e.rows[3].label, "Add");
    c.send_form(&mut e).unwrap();
    let line = c.outbox().pop().unwrap();
    let event: serde_json::Value = serde_json::from_str(&line).unwrap();
    assert_eq!(event["event"], "panel.submitted");
    assert_eq!(
        event["values"],
        json!({"name":"Test","flag":true,"size":"L"})
    );
    c.receive(
        &mut e,
        br#"{"id":2,"cmd":"panel.set","args":{"panel":"todo.new","fields":[{"id":"other"}]}}"#,
    );
    assert!(c.fill(&mut e, &edit, json!("wrong")).is_err());
}

#[test]
fn project_agent_keeps_the_goal_visible_through_review_and_completion() {
    let d = Scratch::new();
    let mut e = Editor::new();
    e.folder(&d.0).unwrap();
    let mut review = crate::assistant::Review::default();
    let request = json!({"workspace":{"goal":"Find all call sites","scope":"src","access":"read"}});
    review.begin(&mut e, &request).unwrap();
    assert!(review.page.contains("Find all call sites"));
    review.receive(&mut e,json!({"action":"send","title":"Review","workspace":"file contents","sharing":"1 file","details":"Exact request"})).unwrap();
    assert_eq!(review.details, "Exact request");
    assert!(review.page.contains("1 file") && !review.page.contains("file contents"));
    assert_eq!(review.reply(&mut e, "").unwrap(), "send");
    assert!(review.page.contains("Find all call sites"));
    review
        .receive(
            &mut e,
            json!({"action":"done","workspace":"Found two callers"}),
        )
        .unwrap();
    assert!(review.page.contains("Find all call sites"));
    assert!(review.page.contains("Found two callers"));
    assert!(review.turns.is_empty());
    review
        .begin(
            &mut e,
            &json!({"workspace":{"rollback":true,"goal":"unrelated draft"}}),
        )
        .unwrap();
    assert!(!review.page.contains("unrelated draft"));
}

#[test]
fn provider_changes_in_a_second_window_invalidate_only_affected_chat_sessions() {
    let d = Scratch::new();
    let mut a = Editor::new();
    let mut b = Editor::new();
    for e in [&mut a, &mut b] {
        e.run("config.open", json!({"path":d.0.join("shared.sqlite")}))
            .unwrap();
        e.config = true;
    }
    let initial = crate::assistant::Service::read(&mut a).unwrap();
    b.setting("ai.local_port", json!(11434)).unwrap();
    let hosted = crate::assistant::Service::read(&mut a).unwrap();
    assert!(!initial.changed(&hosted));
    b.setting("ai.provider", json!("local")).unwrap();
    let local = crate::assistant::Service::read(&mut a).unwrap();
    assert!(hosted.changed(&local));
    b.setting("ai.local_port", json!(1234)).unwrap();
    assert!(local.changed(&crate::assistant::Service::read(&mut a).unwrap()));
}

#[test]
fn supplied_language_servers_are_fallbacks_and_do_not_override_existing_tools() {
    let d = Scratch::new();
    let mut e = Editor::new();
    e.resources(&PathBuf::from(
        std::env::var_os("DRIFT_TEST_BUNDLE").unwrap(),
    ))
    .unwrap();
    let managed = d.0.join("pinned-node.exe");
    fs::write(&managed, "test only").unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&managed, fs::Permissions::from_mode(0o700)).unwrap();
    }
    e.run("lsp.configure", json!({"path":[]})).unwrap();
    let python = |e: &mut Editor| {
        e.run("lsp.servers", json!({})).unwrap()["servers"]
            .as_array()
            .unwrap()
            .iter()
            .find(|v| v["name"] == "pyright")
            .unwrap()
            .clone()
    };
    assert!(python(&mut e)["found"].is_null());
    e.engine.supply_language_server(
        "pyright",
        vec![managed.to_string_lossy().into(), "server.js".into()],
    );
    let server = python(&mut e);
    assert_eq!(server["found"], json!(managed));
    assert_eq!(server["command"], json!([managed, "server.js", "--stdio"]));
    let installed = d.0.join(if cfg!(windows) {
        "pyright-langserver.exe"
    } else {
        "pyright-langserver"
    });
    fs::copy(&managed, &installed).unwrap();
    e.run("lsp.configure", json!({"path":[d.0]})).unwrap();
    assert_eq!(python(&mut e)["found"], json!(installed));
}

#[test]
fn flow_console_can_preview_and_edit_a_project_rule_without_overwriting_external_changes() {
    use drift_shell::flow_console::Section;
    let d = Scratch::new();
    fs::write(
        d.0.join("service.py"),
        "def read():\n    return fetch_input()\n",
    )
    .unwrap();
    let mut e = Editor::new();
    e.resources(&PathBuf::from(
        std::env::var_os("DRIFT_TEST_BUNDLE").unwrap(),
    ))
    .unwrap();
    e.folder(&d.0).unwrap();
    e.run("workspace.wait", json!({"workspace":e.workspace}))
        .unwrap();
    let mut console = RulesConsole::open(&mut e).unwrap();
    assert!(console.list(Section::Overview).len() >= 5);
    console.edit_rule("source", None).unwrap();
    console.field("name", "incoming").unwrap();
    console.field("kind", "request").unwrap();
    console.field("language", "python").unwrap();
    console.field("symbols", "fetch_input").unwrap();
    assert_eq!(console.preview(&mut e).unwrap(), 1);
    assert!(!d.0.join(".drift/flow.toml").exists());
    console.apply(&mut e).unwrap();
    let mut second = RulesConsole::open(&mut e).unwrap();
    assert!(
        second
            .list(Section::Rules)
            .iter()
            .any(|(title, _)| title.contains("incoming"))
    );
    second.edit_rule("sink", None).unwrap();
    second.field("name", "outgoing").unwrap();
    second.field("kind", "query").unwrap();
    second.field("language", "python").unwrap();
    second.field("symbols", "execute").unwrap();
    assert!(second.field("argument", "-1").is_err());
    second.field("argument", "1").unwrap();
    second.field("builds", "true").unwrap();
    let path = d.0.join(".drift/flow.toml");
    let newer = format!(
        "{}\n# A manual change\n",
        fs::read_to_string(&path).unwrap()
    );
    fs::write(&path, &newer).unwrap();
    assert!(second.apply(&mut e).is_err());
    assert_eq!(fs::read_to_string(&path).unwrap(), newer);
    let other = Scratch::new();
    e.folder(&other.0).unwrap();
    assert!(second.apply(&mut e).is_err());
    assert!(!other.0.join(".drift/flow.toml").exists());
}

#[test]
fn declining_a_console_action_preserves_the_form_being_edited() {
    let d = Scratch::new();
    let mut e = Editor::new();
    e.folder(&d.0).unwrap();
    let mut console = RulesConsole::open(&mut e).unwrap();
    console.edit_rule("mark", None).unwrap();
    console.field("name", "validate_account").unwrap();
    let planned = console.proposal().unwrap();
    let previous = console.select_change(drift_shell::flow_console::switch("sample", false));
    assert_ne!(planned, console.proposal().unwrap());
    console.select_change(previous);
    assert_eq!(planned, console.proposal().unwrap());
}

#[test]
fn nested_groups_keep_their_tabs_scrolling_and_independent_carets_after_restore() {
    use drift_shell::panes::Direction::*;
    let d = Scratch::new();
    let mut e = Editor::new();
    for f in ["one", "two", "three"] {
        fs::write(d.0.join(f), "first\nsecond\nthird").unwrap();
    }
    e.open(&d.0.join("one")).unwrap();
    e.goto(0, 3).unwrap();
    e.divide(Right).unwrap();
    e.goto(1, 1).unwrap();
    e.open(&d.0.join("two")).unwrap();
    e.divide(Down).unwrap();
    e.goto(2, 4).unwrap();
    e.active().top = 1;
    e.open(&d.0.join("three")).unwrap();
    assert_eq!(e.group_tabs().len(), 2);
    e.divide(Left).unwrap();
    assert_eq!(e.pane_ids().len(), 4);
    assert_eq!(e.group_tabs().len(), 1);
    e.neighbor(Right).unwrap();
    e.cycle_tab(false);
    assert_eq!(e.tab().name, "two");
    assert_eq!((e.tab().line, e.tab().column, e.tab().top), (2, 4, 1));
    let mut again = Editor::new();
    again.restore(&e.session()).unwrap();
    assert_eq!(again.pane_ids().len(), 4);
    assert_eq!(again.tab().name, "two");
    assert_eq!(
        (again.tab().line, again.tab().column, again.tab().top),
        (2, 4, 1)
    );
    again.neighbor(Up).unwrap();
    again.cycle_tab(false);
    assert_eq!(again.tab().name, "one");
    assert_eq!((again.tab().line, again.tab().column), (1, 1));
    again.neighbor(Left).unwrap();
    assert_eq!((again.tab().line, again.tab().column), (0, 3));
    again.merge_panes().unwrap();
    assert_eq!(again.pane_ids().len(), 1);
    assert_eq!(again.group_tabs().len(), 3);
}

#[test]
fn moving_tabs_and_closing_an_inner_pane_never_discards_dirty_buffers() {
    use drift_shell::panes::Direction::*;
    let mut e = Editor::new();
    e.blank().unwrap();
    e.insert("important").unwrap();
    e.divide(Right).unwrap();
    e.divide(Down).unwrap();
    assert_eq!(e.pane_ids().len(), 3);
    e.blank().unwrap();
    e.insert("other").unwrap();
    let view = e.tab().view;
    e.transfer(Up).unwrap();
    assert_eq!(e.tab().view, view);
    assert!(e.tab().dirty);
    e.join_group().unwrap();
    assert_eq!(e.pane_ids().len(), 2);
    assert_eq!(e.tabs.len(), 2);
    e.merge_panes().unwrap();
    assert_eq!(e.group_tabs().len(), 2);
    for (i, expected) in ["important", "other"].iter().enumerate() {
        e.activate(i);
        e.action("cursor.select_all", json!({})).unwrap();
        assert_eq!(&e.selected().unwrap(), expected);
    }
}

#[test]
fn pane_tree_saturates_without_allocating_extra_views() {
    use drift_shell::panes::{Direction, PaneLayout};
    let mut e = Editor::new();
    e.blank().unwrap();
    for _ in 1..PaneLayout::MAXIMUM_PANES {
        e.divide(Direction::Right).unwrap();
    }
    assert!(e.divide(Direction::Down).is_err());
    assert_eq!(e.pane_ids().len(), PaneLayout::MAXIMUM_PANES);
    e.merge_panes().unwrap();
    assert_eq!(e.pane_ids().len(), 1);
}

#[test]
fn pane_geometry_hits_and_resizes_only_the_targeted_divider() {
    use drift_shell::panes::Direction::*;
    let mut e = Editor::new();
    e.blank().unwrap();
    e.divide(Right).unwrap();
    e.divide(Down).unwrap();
    let (frames, bars) = e.pane_rects(100., 1100., 800.);
    assert_eq!(frames.len(), 3);
    assert_eq!(frames[0].x1, 600.);
    assert_eq!(frames[2].y0, 400.);
    assert_eq!(frames[2].id, e.focused());
    let bar = bars.iter().find(|b| b.hit(750., 400.)).unwrap();
    e.drag_split(bar, 750., 500.);
    let (frames, _) = e.pane_rects(100., 1100., 800.);
    assert_eq!(frames[0].x1, 600.);
    assert_eq!(frames[2].y0, 500.);
    e.zoom_pane().unwrap();
    assert_eq!(e.pane_rects(100., 1100., 800.).0.len(), 1);
    e.cycle_pane().unwrap();
    assert_eq!(e.pane_rects(100., 1100., 800.).0[0].id, e.focused());
    e.close().unwrap();
    assert_eq!(e.pane_ids().len(), 2);
}

fn flow_project(d: &Scratch) -> Editor {
    let mut e = Editor::new();
    e.resources(&PathBuf::from(
        std::env::var_os("DRIFT_TEST_BUNDLE").unwrap(),
    ))
    .unwrap();
    e.folder(&d.0).unwrap();
    e.run("workspace.wait", json!({"workspace":e.workspace}))
        .unwrap();
    e
}
#[test]
fn capability_assertion_form_preserves_exceptions_and_refuses_invalid_or_duplicate_entries() {
    use drift_shell::flow_console::Section;
    let d = Scratch::new();
    let path = d.0.join(".drift/flow.toml");
    fs::create_dir(d.0.join(".drift")).unwrap();
    fs::write(&path,"# retained\n[[require]]\nname = \"Requests\"\ncapability = \"http\"\nonly_in = [\"a.py::send\"]\nno_unrecorded = true\n").unwrap();
    let mut e = flow_project(&d);
    let mut c = RulesConsole::open(&mut e).unwrap();
    c.list(Section::Requirements);
    c.assertion(Some(0), false);
    assert!(c.proposal().unwrap().contains("http"));
    assert!(c.field("only_in", "a.py::").is_err());
    c.field("only_in", "a.py::send, b.py").unwrap();
    c.field("message", "Use send").unwrap();
    c.apply(&mut e).unwrap();
    let saved = fs::read_to_string(&path).unwrap();
    for word in [
        "# retained",
        "no_unrecorded = true",
        "b.py",
        "Use send",
        "http",
    ] {
        assert!(saved.contains(word), "{saved}");
    }
    let mut c = RulesConsole::open(&mut e).unwrap();
    c.new_hold("network");
    c.field("name", "Requests").unwrap();
    c.field("only_in", "a.py").unwrap();
    assert!(c.apply(&mut e).is_err());
    assert_eq!(fs::read_to_string(&path).unwrap(), saved);
    c.field("name", "Sockets").unwrap();
    c.field("no_unrecorded", "true").unwrap();
    c.apply(&mut e).unwrap();
    assert!(fs::read_to_string(&path).unwrap().contains("Sockets"));
}
#[test]
fn user_capability_editor_and_policy_edits_keep_other_project_data() {
    use drift_shell::flow_console::Section;
    let d = Scratch::new();
    let mut e = flow_project(&d);
    let mut c = RulesConsole::open(&mut e).unwrap();
    assert!(
        c.list(Section::Capabilities)
            .iter()
            .any(|(title, _)| title == "Define capability")
    );
    c.definition(None).unwrap();
    c.field("name", "app-cache").unwrap();
    c.field("title", "Application cache").unwrap();
    c.field("functions", "app.py::cache").unwrap();
    c.apply(&mut e).unwrap();
    let mut c = RulesConsole::open(&mut e).unwrap();
    c.policy("imports");
    assert!(c.field("hold", "random").is_err());
    c.field("hold", "recorded").unwrap();
    c.apply(&mut e).unwrap();
    let saved = fs::read_to_string(d.0.join(".drift/flow.toml")).unwrap();
    assert!(
        saved.contains("app-cache")
            && saved.contains("recorded")
            && saved.contains("app.py::cache")
    );
}
#[test]
fn adopting_a_way_previews_real_changes_and_checks_the_reviewed_version() {
    let d = Scratch::new();
    fs::write(d.0.join("client.py"),"from cryptography.fernet import Fernet\n\ndef wrap(key):\n    return Fernet(key)\n\ndef start():\n    wrap(b'key')\n").unwrap();
    let mut e = flow_project(&d);
    e.find_ways().unwrap();
    for _ in 0..500 {
        e.poll().unwrap();
        if e.job.is_none() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    let mut c = RulesConsole::open(&mut e).unwrap();
    assert!(c.ways(&e).is_ok());
    assert!(c.actions.iter().any(|(_, v, _)| v.contains("client.py")));
    c.adopt(&mut e, "cipher", &["client.py::wrap".to_owned()])
        .unwrap();
    assert!(c.proposal().unwrap().contains("client.py::wrap"));
    let path = d.0.join(".drift/flow.toml");
    assert!(!path.exists());
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(&path, "# newer").unwrap();
    assert!(c.apply(&mut e).is_err());
    assert_eq!(fs::read_to_string(&path).unwrap(), "# newer");
    fs::remove_file(&path).unwrap();
    c.apply(&mut e).unwrap();
    assert!(
        fs::read_to_string(&path)
            .unwrap()
            .contains("client.py::wrap")
    );
    assert!(!d.0.join(".drift/accepted.toml").exists());
}

#[test]
fn editing_a_capability_override_uses_only_explicit_project_fields() {
    let d = Scratch::new();
    fs::create_dir(d.0.join(".drift")).unwrap();
    fs::write(
        d.0.join(".drift/flow.toml"),
        "[[capability]]\nname = \"http\"\nsanctioned = [\"app.py::get\"]\n",
    )
    .unwrap();
    let mut e = flow_project(&d);
    let v = e
        .run("flow.config", json!({"workspace":e.workspace}))
        .unwrap();
    assert_eq!(v["capability_entries"][0]["name"], "http");
    let mut c = RulesConsole::open(&mut e).unwrap();
    let i = v["capabilities"]
        .as_array()
        .unwrap()
        .iter()
        .position(|c| c["name"] == "http")
        .unwrap();
    c.definition(Some(i)).unwrap();
    c.field("title", "Web calls").unwrap();
    c.apply(&mut e).unwrap();
    let saved = fs::read_to_string(d.0.join(".drift/flow.toml")).unwrap();
    assert!(
        saved.contains("Web calls")
            && saved.contains("app.py::get")
            && !saved.contains("effects =")
    );
}

#[test]
fn preferences_are_typed_resettable_and_follow_shared_database_changes() {
    let d = Scratch::new();
    let path = d.0.join("prefs.sqlite");
    let mut a = Editor::new();
    let mut b = Editor::new();
    for e in [&mut a, &mut b] {
        e.run("config.open", json!({"path":path})).unwrap();
        e.config = true;
        e.blank().unwrap();
        e.read_settings().unwrap();
    }
    assert!(
        a.set_preference("appearance.divider_color", Some("red"))
            .is_err()
    );
    assert!(
        a.set_preference("appearance.unfocused_pane_opacity", Some("0.1"))
            .is_err()
    );
    assert!(a.set_preference("flow.group_by", Some("unknown")).is_err());
    assert!(a.set_preference("ai.local_port", Some("65536")).is_err());
    for (name, value) in [
        ("appearance.divider_color", "#123456"),
        ("appearance.unfocused_pane_opacity", "0.45"),
        ("appearance.background_opacity", "0.85"),
        ("appearance.theme_light", "Drift Light"),
        ("appearance.line_height", "-12"),
        ("appearance.font_size", "18.5"),
        ("flow.group_by", "file"),
        ("flow.auto_look", "false"),
        ("ai.local_port", "8765"),
    ] {
        a.set_preference(name, Some(value)).unwrap();
    }
    assert!(b.poll_preferences().unwrap());
    assert!(!b.poll_preferences().unwrap());
    assert_eq!(b.options.line_height, -12);
    assert_eq!(b.size, 18.5);
    assert_eq!(b.active_theme(true), "Drift Light");
    assert_eq!(b.options.grouping.key_name(), "file");
    assert!(!b.options.auto_look);
    assert_eq!(
        b.options.divider.unwrap(),
        drift_shell::theme::Rgb::hex(0x123456)
    );
    let portable = b.preferences().unwrap();
    assert!(portable.contains("appearance.theme_light") && portable.contains("flow.group_by"));
    assert!(!portable.contains("ai.local_port") && !portable.contains("control."));
    b.set_preference("appearance.line_height", None).unwrap();
    assert_eq!(b.options.line_height, 10);
    assert!(a.poll_preferences().unwrap());
    assert_eq!(a.options.line_height, 10);
}
#[test]
fn imported_settings_validate_the_entire_batch_before_writing() {
    let d = Scratch::new();
    let mut e = Editor::new();
    e.run("config.open", json!({"path":d.0.join("prefs.sqlite")}))
        .unwrap();
    e.config = true;
    for (bad, value) in [
        ("appearance.cursor", json!("blink")),
        ("appearance.divider_color", json!("bad")),
        ("control.socket", json!(true)),
        ("flow.group_by", json!("bad")),
    ] {
        let input = json!({"kinds":{"setting":{"appearance.font_size":30,bad:value}}});
        assert!(e.restore_preferences(&input.to_string()).is_err(), "{bad}");
        assert_ne!(
            e.run(
                "config.get",
                json!({"kind":"setting","name":"appearance.font_size"})
            )
            .unwrap()["value"],
            30
        );
    }
}
mod features;

#[test]
fn pane_session_restores_folds_without_hiding_sibling_text() {
    use drift_shell::panes::Direction::*;
    let d = Scratch::new();
    let path = d.0.join("folded.txt");
    fs::write(&path, "start\n    first\n    last\nfinish\n").unwrap();
    let mut e = Editor::new();
    e.open(&path).unwrap();
    e.divide(Right).unwrap();
    e.action("fold.toggle", json!({"line":0})).unwrap();
    let before = e.action("view.state", json!({})).unwrap()["hidden"].clone();
    assert!(!before.as_array().unwrap().is_empty());
    let mut restored = Editor::new();
    restored.restore(&e.session()).unwrap();
    assert_eq!(
        restored.action("view.state", json!({})).unwrap()["hidden"],
        before
    );
    restored.neighbor(Left).unwrap();
    assert_eq!(
        restored.action("view.state", json!({})).unwrap()["hidden"],
        json!([])
    );
}

#[test]
fn closing_a_repeated_dirty_view_keeps_the_buffer_and_other_groups() {
    use drift_shell::panes::Direction::*;
    let mut e = Editor::new();
    e.blank().unwrap();
    e.insert("keep changes").unwrap();
    let doc = e.tab().document;
    e.divide(Right).unwrap();
    let duplicate = e.tab().view;
    e.blank().unwrap();
    e.cycle_tab(false);
    assert_eq!(e.tab().view, duplicate);
    e.close().unwrap();
    assert_eq!(e.pane_ids().len(), 2);
    assert_ne!(e.tab().document, doc);
    assert!(e.run("view.state", json!({"view":duplicate})).is_err());
    e.neighbor(Left).unwrap();
    assert!(e.tab().dirty);
    assert_eq!(e.tab().document, doc);
    e.action("cursor.select_all", json!({})).unwrap();
    assert_eq!(e.selected().unwrap(), "keep changes");
}

#[test]
fn scoped_capability_changes_preserve_seals_and_use_engine_authority_checks() {
    let d = Scratch::new();
    fs::create_dir(d.0.join(".drift")).unwrap();
    let path = d.0.join(".drift/flow.toml");
    let original = "policy_version = 1\n# project\n[[require]]\nname = \"Requests\"\ncapability = \"http\"\nscope = \"module\"\nroot = \"src\"\nonly_in = [\"src/net.py::get\"]\nsealed = [\"src/net.py::get\"]\nauthority = { mode = \"mandatory\", approvals = 2, separate = true }\n";
    fs::write(&path, original).unwrap();
    let mut e = flow_project(&d);
    let mut c = RulesConsole::open(&mut e).unwrap();
    c.assertion(Some(0), false);
    assert!(c.field("scope", "directory").is_ok());
    assert!(c.field("approvals", "0").is_err());
    c.field("approvals", "3").unwrap();
    c.field("root", "../outside").unwrap();
    assert!(c.apply(&mut e).is_err());
    assert_eq!(fs::read_to_string(&path).unwrap(), original);
    c.field("root", "src").unwrap();
    c.apply(&mut e).unwrap();
    let text = fs::read_to_string(&path).unwrap();
    for word in [
        "# project",
        "directory",
        "sealed = [\"src/net.py::get\"]",
        "approvals = 3",
        "separate = true",
        "mandatory",
    ] {
        assert!(text.contains(word), "{text}");
    }
}
#[test]
fn versioned_rule_editor_can_enable_policy_and_bind_definition_sites() {
    use drift_shell::flow_console::Section;
    let d = Scratch::new();
    let mut e = flow_project(&d);
    let mut c = RulesConsole::open(&mut e).unwrap();
    assert!(
        c.list(Section::Look)
            .iter()
            .any(|(row, _)| row.contains("Enable policy version 1"))
    );
    c.select_change(json!({"op":"version_policy"}));
    c.apply(&mut e).unwrap();
    let mut c = RulesConsole::open(&mut e).unwrap();
    c.edit_rule("mark", None).unwrap();
    c.field("name", "safe").unwrap();
    c.field("kind", "checked").unwrap();
    c.field("symbols", "validate").unwrap();
    c.field("defined_file", "src/lib.py").unwrap();
    c.field("defined_line", "11").unwrap();
    c.apply(&mut e).unwrap();
    let mut c = RulesConsole::open(&mut e).unwrap();
    c.assertion(None, false);
    c.field("to", "storage").unwrap();
    c.field("through", "safe").unwrap();
    c.field("by", "value").unwrap();
    c.field("secure", "true").unwrap();
    c.apply(&mut e).unwrap();
    let text = fs::read_to_string(d.0.join(".drift/flow.toml")).unwrap();
    for word in [
        "policy_version = 1",
        "secure = true",
        "src/lib.py",
        "line = 11",
    ] {
        assert!(text.contains(word), "{text}");
    }
}

#[test]
fn tab_order_is_per_group_even_for_documents_shared_between_panes() {
    use drift_shell::panes::Direction::*;
    let d = Scratch::new();
    let mut e = Editor::new();
    for filename in ["a.txt", "b.txt"] {
        let path = d.0.join(filename);
        fs::write(&path, filename).unwrap();
        e.open(&path).unwrap();
    }
    e.activate(0);
    e.divide(Right).unwrap();
    let right = e.focused();
    e.neighbor(Left).unwrap();
    e.activate(1);
    e.divide(Down).unwrap();
    e.move_to_group(right).unwrap();
    e.reorder(0).unwrap();
    let names = |e: &Editor, id| {
        e.tabs_in(id)
            .into_iter()
            .map(|i| e.tabs[i].name.clone())
            .collect::<Vec<_>>()
    };
    assert_eq!(names(&e, right), ["b.txt", "a.txt"]);
    assert_eq!(names(&e, e.pane_ids()[0]), ["a.txt", "b.txt"]);
    let mut restored = Editor::new();
    restored.restore(&e.session()).unwrap();
    assert_eq!(names(&restored, restored.pane_ids()[0]), ["a.txt", "b.txt"]);
    assert_eq!(names(&restored, restored.pane_ids()[1]), ["b.txt", "a.txt"]);
}

#[test]
fn tab_movement_skips_other_groups_and_batch_saves_preserve_each_selection() {
    let mut e = Editor::new();
    for _ in 0..3 {
        e.blank().unwrap();
    }
    e.pair(1, false).unwrap();
    let ids = e.pane_ids();
    let doc = e.tab().document;
    e.shift_tab(true).unwrap();
    assert_eq!(e.tabs[e.group_tabs()[0]].document, doc);
    e.focus_group(ids[1]).unwrap();
    let selected = e.tab().document;
    e.with_selections(|e| {
        for i in 0..e.tabs.len() {
            e.activate(i);
        }
        Err::<(), String>("cancel".into())
    })
    .unwrap_err();
    assert_eq!(e.tab().document, selected);
    e.focus_group(ids[0]).unwrap();
    assert_eq!(e.tab().document, doc);
}

#[test]
fn recycling_the_open_file_closes_all_its_views() {
    let mut e = Editor::new();
    e.blank().unwrap();
    let doc = e.tab().document;
    e.divide(drift_shell::panes::Direction::Right).unwrap();
    e.close_document().unwrap();
    assert!(e.tabs.iter().all(|t| t.document != doc));
    assert_eq!(e.pane_ids().len(), 1);
}

#[test]
fn desktop_menus_reach_native_windows_commands() {
    let dispatch = include_str!("../native/mod.rs");
    assert!(dispatch.contains("WM_CONTEXTMENU"));
    let commands = include_str!("../native/commands.rs");
    for title in [
        "Pin Tab",
        "Close Saved Tabs",
        "Open to Side",
        "Show Context Menu",
        "Ask About Selection",
    ] {
        assert!(commands.contains(title), "{title}");
    }
}

#[test]
fn reviewed_rows_offer_direct_hunk_actions() {
    let src = include_str!("../native/context.rs");
    assert!(src.contains("Stage Hunk"));
    assert!(src.contains("Unstage Hunk"));
    assert!(src.contains("Copy Commit Hash"));
}

#[test]
fn sidebar_focus_stays_on_screen_and_leaves_empty_lists() {
    let mut e = Editor::new();
    e.panel(
        "Results",
        (0..20).map(|i| Row::new(i.to_string(), "")).collect(),
    );
    let mut first = 0;
    e.move_sidebar(&mut first, 4, 0);
    assert_eq!(e.work.side_focus, Some(0));
    e.move_sidebar(&mut first, 4, 7);
    assert_eq!((first, e.work.side_focus), (4, Some(7)));
    e.move_sidebar(&mut first, 4, -10);
    assert_eq!((first, e.work.side_focus), (0, Some(0)));
    e.panel("New results", vec![]);
    assert_eq!(e.work.side_focus, None);
}

#[test]
fn back_to_git_restores_the_same_commit_and_selection() {
    let mut e = Editor::new();
    e.panel("History", vec![Row::new("a", ""), Row::new("b", "")]);
    e.remember_review(1);
    e.panel("Commit b", vec![Row::new("a.txt", "")]);
    e.remember_review(0);
    e.panel("Patch", vec![]);
    assert!(e.back_review());
    assert_eq!(e.heading, "Commit b");
    assert!(e.back_review());
    assert_eq!(e.rows[1].label, "b");
    assert_eq!(e.work.side_focus, Some(1));
    assert!(!e.back_review());
}

#[test]
fn assistant_dock_preserves_editor_space_at_display_scales() {
    for dpi in [96, 120, 144, 192] {
        let px = |logical| logical * dpi / 96;
        assert_eq!(crate::assistant::dock_width(px(1280), dpi, 500), px(500));
        assert_eq!(crate::assistant::dock_width(px(900), dpi, 720), px(540));
        assert_eq!(crate::assistant::dock_width(px(650), dpi, 500), px(650));
    }
}
