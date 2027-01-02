//! Exercise the executable shipped in the ZIP with a loopback-only SSE
//! fixture. The fixture cannot contact any hosted provider or use keys.
use super::*;
use crate::assistant::{Review, Step};
use serde_json::Value;
use std::{
    io::{BufRead, BufReader, Read, Write},
    net::TcpListener,
    path::Path,
    process::{Command, Stdio},
    time::Duration,
};

fn fixture(ui: bool) -> (String, std::thread::JoinHandle<()>) {
    let socket = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let port = socket.local_addr().unwrap().port().to_string();
    let thread = std::thread::spawn(move || {
        if ui {
            let (stream, _) = socket.accept().unwrap();
            stream
                .set_read_timeout(Some(Duration::from_secs(10)))
                .unwrap();
            let mut input = BufReader::new(stream);
            let mut first = String::new();
            input.read_line(&mut first).unwrap();
            assert!(first.starts_with("GET /v1/models "));
            for header in input.by_ref().lines() {
                let header = header.unwrap().to_ascii_lowercase();
                if header.is_empty() {
                    break;
                }
                assert!(!header.starts_with("authorization:"));
            }
            let models = json!({"data":[{"id":"drift-test"}]}).to_string();
            write!(input.into_inner(),"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{models}",models.len()).unwrap();
        }
        for answer in [
            "This is the local answer.".to_owned(),
            json!([{"path":"src/greet.py","old":"Hello","new":"Welcome"}]).to_string(),
            json!({"plan":"Add a note","changes":[{"op":"create","path":"src/note.txt","text":"New note\n"}]}).to_string()
        ].into_iter().take(if ui{1}else{3}){
            let (stream,_)=socket.accept().unwrap();
            stream.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
            let mut input=BufReader::new(stream);
            let mut first=String::new();
            input.read_line(&mut first).unwrap();
            assert!(first.starts_with("POST /v1/chat/completions "));
            let mut length=None;
            for header in input.by_ref().lines(){
                let header=header.unwrap().to_ascii_lowercase();
                if header.is_empty(){break;}
                assert!(!header.starts_with("authorization:"));
                if let Some(size)=header.strip_prefix("content-length:"){
                    length=Some(size.trim().parse::<usize>().unwrap());
                }
            }
            let mut bytes=vec![0;length.unwrap()];
            input.read_exact(&mut bytes).unwrap();
            let payload:Value=serde_json::from_slice(&bytes).unwrap();
            assert_eq!(payload["model"],"drift-test");
            let mut client=input.into_inner();
            write!(client,"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nConnection: close\r\n\r\n").unwrap();
            for chunk in answer.as_bytes().chunks(12){
                let frame=json!({"choices":[{"delta":{"content":std::str::from_utf8(chunk).unwrap()},"finish_reason":null}]});
                write!(client,"data: {frame}\n\n").unwrap();
            }
            write!(client,"data: {{\"choices\":[{{\"delta\":{{}},\"finish_reason\":\"stop\"}}]}}\n\ndata: [DONE]\n\n").unwrap();
        }
    });
    (port, thread)
}

fn isolated(dir: &Path, exe: &Path) -> Command {
    let mut cmd = Command::new(exe);
    for (key, _) in std::env::vars_os() {
        if key
            .to_string_lossy()
            .to_ascii_uppercase()
            .starts_with("GIT_")
        {
            cmd.env_remove(key);
        }
    }
    cmd.current_dir(dir.join("repo"))
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", dir.join("testing.gitconfig"))
        .env("LOCALAPPDATA", dir.join("state"));
    cmd
}

fn request(dir: &Path, e: &mut Editor, chat: &mut Review, draft: Value, expected: &[Step]) {
    let helper =
        PathBuf::from(std::env::var_os("DRIFT_TEST_BUNDLE").unwrap()).join("drift-chat.exe");
    chat.begin(e, &draft).unwrap();
    let mut child = isolated(dir, &helper)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut writer = child.stdin.take().unwrap();
    let mut expected = expected.iter();
    writeln!(writer, "{draft}").unwrap();
    for line in BufReader::new(child.stdout.take().unwrap()).lines() {
        let event = serde_json::from_str::<Value>(&line.unwrap()).unwrap();
        chat.receive(e, event).unwrap();
        match chat.step {
            Step::Idle => break,
            Step::Busy | Step::Applying => continue,
            step => {
                assert_eq!(Some(&step), expected.next(), "{}", chat.title);
                if step == Step::Write {
                    assert!(!dir.join("repo/src/note.txt").exists());
                }
                let line = chat
                    .reply(e, if step == Step::Review { "F1" } else { "" })
                    .unwrap();
                writeln!(writer, "{line}").unwrap();
            }
        }
    }
    drop(writer);
    assert!(child.wait().unwrap().success());
    assert_eq!(chat.step, Step::Idle);
    assert_eq!(expected.next(), None);
}

#[test]
fn packaged_chat_and_both_agent_scopes_observe_approval_and_undo() {
    let d = Scratch::new();
    let repo = d.0.join("repo");
    let file = repo.join("src/greet.py");
    let note = repo.join("src/note.txt");
    fs::create_dir_all(repo.join("src")).unwrap();
    fs::create_dir(d.0.join("state")).unwrap();
    let original = "def greet(name):\n    return 'Hello ' + name\n";
    fs::write(&file, original).unwrap();
    for args in [
        vec!["init", "-q"],
        vec!["add", "."],
        vec![
            "-c",
            "user.name=Test",
            "-c",
            "user.email=test@example.invalid",
            "commit",
            "-qm",
            "Fixture",
        ],
    ] {
        assert!(
            isolated(&d.0, Path::new("git"))
                .args(args)
                .status()
                .unwrap()
                .success()
        );
    }
    let (port, server) = fixture(false);
    let mut e = Editor::new();
    e.folder(&repo).unwrap();
    e.open(&file).unwrap();
    let mut chat = Review::default();
    let ask = json!({"mode":"ask","prompt":"Explain","provider":"local","model":"drift-test","port":port,"path":"","include_source":false,"save_chat":true});
    request(&d.0, &mut e, &mut chat, ask, &[Step::Send]);
    assert_eq!(chat.turns[0]["assistant"], "This is the local answer.");
    assert!(chat.chat_id.is_number());
    let edit = json!({"mode":"agent","prompt":"Replace Hello","provider":"local","model":"drift-test","port":port,"path":"src/greet.py","include_source":true,"live":true});
    request(
        &d.0,
        &mut e,
        &mut chat,
        edit,
        &[Step::Send, Step::Review, Step::Buffer],
    );
    assert!(e.tab().dirty);
    assert_eq!(fs::read_to_string(&file).unwrap(), original);
    e.action("edit.undo", json!({})).unwrap();
    let mut task = json!({"workspace":{"goal":"Add a note","scope":"src","access":"edit","task":"","repair":false,"rollback":false,"provider":"local","model":"drift-test","port":port}});
    request(
        &d.0,
        &mut e,
        &mut chat,
        task.clone(),
        &[Step::Send, Step::Write],
    );
    assert_eq!(fs::read_to_string(&note).unwrap(), "New note\n");
    task["workspace"]["rollback"] = json!(true);
    request(&d.0, &mut e, &mut chat, task, &[Step::Restore]);
    assert!(!note.exists());
    assert_eq!(fs::read_to_string(file).unwrap(), original);
    server.join().unwrap();
}

#[test]
fn assistant_window_loads_local_models_previews_sends_and_switches_to_agent() {
    use crate::native::{Control::*, assistant_command};
    use windows::{
        Win32::{Foundation::*, UI::WindowsAndMessaging::*},
        core::{HSTRING, w},
    };
    let base = PathBuf::from(std::env::var_os("DRIFT_TEST_BUNDLE").unwrap());
    let d = Scratch::new();
    let repo = d.0.join("repo");
    let name = format!("ui-{}.txt", std::process::id());
    let file = repo.join(&name);
    fs::create_dir(&repo).unwrap();
    fs::create_dir(d.0.join("state")).unwrap();
    fs::write(&file, "hello").unwrap();
    for args in [
        vec!["init", "-q"],
        vec!["add", "."],
        vec![
            "-c",
            "user.name=Test",
            "-c",
            "user.email=test@example.invalid",
            "commit",
            "-qm",
            "UI test",
        ],
    ] {
        assert!(
            isolated(&d.0, Path::new("git"))
                .args(args)
                .status()
                .unwrap()
                .success()
        );
    }
    let (port, server) = fixture(true);
    let mut child = isolated(&d.0, &base.join("drift.exe"))
        .arg(&repo)
        .arg(&file)
        .env("DRIFT_SESSION_FILE", d.0.join("session.json"))
        .spawn()
        .unwrap();
    let deadline = std::time::Instant::now() + Duration::from_secs(120);
    let until = |what: &str, condition: &dyn Fn() -> bool| {
        while !condition() {
            assert!(
                std::time::Instant::now() < deadline,
                "Timed out waiting for {what}"
            );
            std::thread::sleep(Duration::from_millis(100));
        }
    };
    // SAFETY: address only HWNDs owned by our process under test. Use
    // standard messages with automatic Windows text marshalling and a
    // timeout, without injecting desktop keyboard or mouse input.
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| unsafe {
        let owned = |hwnd: HWND| {
            let mut pid = 0;
            GetWindowThreadProcessId(hwnd, Some(&mut pid));
            pid == child.id()
        };
        let title = HSTRING::from(format!("{name}  —  repo  —  Drift"));
        let main = || {
            FindWindowW(w!("DriftEditor"), &title)
                .ok()
                .filter(|h| owned(*h))
        };
        until("editor", &|| main().is_some());
        let main = main().unwrap();
        let send = |hwnd: HWND, msg: u32, w: usize, l: isize| {
            assert!(owned(hwnd));
            let mut result = 0usize;
            let sent = SendMessageTimeoutW(
                hwnd,
                msg,
                WPARAM(w),
                LPARAM(l),
                SMTO_ABORTIFHUNG,
                10000,
                Some(&mut result),
            );
            assert_ne!(sent.0, 0, "Message {msg} timed out");
            result
        };
        send(main, WM_COMMAND, assistant_command(false), 0);
        let panel = FindWindowExW(Some(main), None, w!("DriftAssistant"), None)
            .expect("The assistant is docked in this window");
        assert!(owned(panel) && panel != main && IsChild(main, panel).as_bool());
        let mut area = RECT::default();
        GetClientRect(main, &mut area).unwrap();
        let mut dock = RECT::default();
        GetClientRect(panel, &mut dock).unwrap();
        assert!(dock.right > 0 && dock.right <= area.right && dock.bottom == area.bottom);
        let ctrl = |id: crate::native::Control| GetDlgItem(Some(panel), 100 + id as i32).unwrap();
        let text = |id| {
            let mut buf = [0u16; 4096];
            let n = send(ctrl(id), WM_GETTEXT, buf.len(), buf.as_mut_ptr() as isize);
            String::from_utf16_lossy(&buf[..n])
        };
        let set = |id, value: &str| {
            let value = HSTRING::from(value);
            send(ctrl(id), WM_SETTEXT, 0, value.as_ptr() as isize);
        };
        let click = |id| {
            send(ctrl(id), BM_CLICK, 0, 0);
        };
        // Layout changes must preserve the native multiline edit control.
        let draft = "計画\r\n修正を確認する";
        set(Prompt, draft);
        let original = send(ctrl(Prompt), WM_GETFONT, 0, 0);
        let label = send(ctrl(BackEditor), WM_GETFONT, 0, 0);
        let [bigger, smaller, reset] = crate::native::zoom_commands();
        send(main, WM_COMMAND, bigger, 0);
        assert_ne!(send(ctrl(Prompt), WM_GETFONT, 0, 0), original);
        assert_ne!(send(ctrl(BackEditor), WM_GETFONT, 0, 0), label);
        assert_eq!(
            send(ctrl(Output), WM_GETFONT, 0, 0),
            send(ctrl(Prompt), WM_GETFONT, 0, 0)
        );
        assert_eq!(text(Prompt), draft);
        send(main, WM_COMMAND, smaller, 0);
        send(main, WM_COMMAND, reset, 0);
        assert_eq!(text(Prompt), draft);
        click(SizeDock);
        assert_eq!(text(Prompt), draft);
        click(ContextOptions);
        assert_eq!(text(Prompt), draft);
        // Make the live dock shorter than its context, output and draft.
        // Scroll to both ends and back, then restore the same window.
        let bounds = |handle| {
            let mut r = RECT::default();
            GetWindowRect(handle, &mut r).unwrap();
            r
        };
        let original_window = bounds(main);
        let resize = |width, height| {
            SetWindowPos(
                main,
                None,
                0,
                0,
                width,
                height,
                SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE,
            )
            .unwrap();
        };
        resize(540, 310);
        until("compact dock", &|| {
            let r = bounds(panel);
            r.bottom - r.top <= 310 && r.right - r.left <= 540
        });
        send(panel, WM_VSCROLL, SB_TOP.0 as usize, 0);
        let top = bounds(panel);
        assert!(bounds(ctrl(BackEditor)).top >= top.top);
        assert!(IsWindowVisible(ctrl(Output)).as_bool());
        assert!(IsWindowVisible(ctrl(Prompt)).as_bool());
        assert!(bounds(ctrl(Output)).bottom <= bounds(ctrl(Prompt)).top);
        send(panel, WM_VSCROLL, SB_BOTTOM.0 as usize, 0);
        let submit = bounds(ctrl(SendNow));
        assert!(submit.top > top.top && submit.bottom <= top.bottom);
        assert!(bounds(ctrl(Prompt)).bottom <= submit.top);
        assert_eq!(text(Prompt), draft);
        resize(
            original_window.right - original_window.left,
            original_window.bottom - original_window.top,
        );
        until("restored dock", &|| {
            bounds(panel).bottom - bounds(panel).top == dock.bottom
        });
        assert_eq!(text(Prompt), draft);
        set(Prompt, "");
        send(ctrl(Provider), CB_SETCURSEL, 0, 0);
        send(
            panel,
            WM_COMMAND,
            (CBN_SELCHANGE as usize) << 16,
            ctrl(Provider).0 as isize,
        );
        assert_eq!(send(ctrl(Provider), CB_GETCURSEL, 0, 0), 0);
        set(Port, &port);
        click(Load);
        until("model list", &|| text(Model) == "drift-test");
        set(Prompt, "What is here?");
        click(Attach);
        click(Source);
        click(Go);
        until("preview", &|| text(Go) == "Send");
        assert!(!server.is_finished());
        assert!(text(Output).contains("What is here?"));
        assert!(!text(Output).contains("hello"));
        click(Details);
        assert!(text(Output).contains("What is here?"));
        click(Details);
        click(FilePreview);
        assert!(text(Output).contains("hello"));
        click(FilePreview);
        click(Go);
        until("reply", &|| text(Status).contains("Reply received"));
        assert!(
            text(AnswerView).contains("This is the local answer.")
                || text(Output).contains("This is the local answer.")
        );
        set(Prompt, "Keep my Ask draft");
        send(main, WM_COMMAND, assistant_command(true), 0);
        assert_eq!(send(ctrl(Mode), CB_GETCURSEL, 0, 0), 4);
        assert_eq!(send(ctrl(Access), CB_GETCURSEL, 0, 0), 0);
        assert!(
            text(Prompt).is_empty(),
            "Ask and Agent need separate drafts"
        );
        set(Prompt, "Inspect this project");
        click(Go);
        until("project review", &|| text(Go) == "Send");
        assert!(text(Prompt).is_empty());
        assert!(text(Output).contains("Inspect this project"));
        click(Stop);
        assert_eq!(text(Prompt), "Inspect this project");
        send(main, WM_COMMAND, assistant_command(false), 0);
        assert_eq!(text(Prompt), "Keep my Ask draft");
        click(Go);
        until("second preview", &|| text(Go) == "Send");
        click(New);
        until("new chat", &|| text(Status).starts_with("New chat #"));
        assert_eq!(text(Model), "drift-test");
        assert!(text(Prompt).is_empty() && text(Files).is_empty());
        send(main, WM_CLOSE, 0, 0);
    }));
    if result.is_err() {
        let _ = child.kill();
    }
    let status = child.wait().unwrap();
    if let Err(error) = result {
        std::panic::resume_unwind(error);
    }
    assert!(status.success());
    server.join().unwrap();
}
