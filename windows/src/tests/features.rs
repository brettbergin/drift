use super::*;
use serde_json::Value;
fn request(c: &mut LocalControl, e: &mut Editor, id: u64, cmd: &str, args: Value) -> Value {
    c.message(
        e,
        id,
        json!({"id":17,"cmd":cmd,"args":args})
            .to_string()
            .as_bytes(),
    );
    let lines = c.server.take_outbox();
    assert!(lines.iter().all(|(to, _)| *to == id));
    lines
        .into_iter()
        .find_map(|(_, line)| {
            let v: Value = serde_json::from_str(&line).unwrap();
            (v["id"] == 17).then_some(v)
        })
        .unwrap()
}
#[test]
fn discovery_grants_each_connection_its_own_permissions_and_live_settings() {
    let d = Scratch::new();
    for name in ["sample", "wrong"] {
        fs::create_dir(d.0.join(name)).unwrap();
    }
    fs::write(d.0.join("sample/feature.toml"),"id = \"tasks\"\nrun = [\"runner.exe\"]\npermissions = [\"read\"]\n[settings]\nlabel = \"Default\"\n").unwrap();
    fs::write(
        d.0.join("wrong/feature.toml"),
        "run = [\"ignored.exe\"]\npermissions = [\"other\"]\n",
    )
    .unwrap();
    let file = d.0.join("settings.toml");
    fs::write(&file, "[features.tasks]\nlabel = \"Now\"\n").unwrap();
    let mut e = Editor::new();
    e.blank().unwrap();
    let mut control = LocalControl::new(&mut e).unwrap();
    let (programs, errors) = control.discover(&mut e, &d.0, &file);
    assert_eq!(programs.len(), 1);
    assert_eq!(errors.len(), 1);
    let token = control.allow(&programs[0]);
    assert!(!token.is_empty());
    let mut send = |id, cmd, args| request(&mut control, &mut e, id, cmd, args);
    assert_eq!(
        send(7, "app.windows", json!({}))["error"]["code"],
        "token_needed"
    );
    assert_eq!(
        send(7, "connection.identify", json!({"token":token}))["ok"],
        true
    );
    assert_eq!(send(7, "app.windows", json!({}))["ok"], true);
    assert_eq!(
        send(7, "edit.insert", json!({"doc":1,"text":"no"}))["error"]["code"],
        "not_allowed"
    );
    assert_eq!(
        send(8, "app.windows", json!({}))["error"]["code"],
        "token_needed"
    );
    let register = send(
        7,
        "feature.register",
        json!({"id":"tasks","commands":[{"id":"tasks.list","title":"List"}]}),
    );
    assert_eq!(register["result"]["settings"]["label"], "Now");
    fs::write(&file, "[features.tasks]\nlabel = \"Later\"\n").unwrap();
    control.discover(&mut e, &d.0, &file);
    let updates = control.server.take_outbox();
    assert!(
        updates
            .iter()
            .any(|(to, line)| *to == 7 && line.contains("Later"))
    );
    control.drop_peer(&mut e, 7);
    assert!(control.server.features.is_empty());
    control.server.forget(&token);
    assert_eq!(
        request(
            &mut control,
            &mut e,
            9,
            "connection.identify",
            json!({"token":token})
        )["error"]["code"],
        "bad_token"
    );
}

#[cfg(windows)]
#[test]
fn installed_feature_fixture() {
    use std::io::{BufRead, BufReader, Write};
    if std::env::var("DRIFT_FIXTURE_ID").as_deref() != Ok("windows-installed-feature") {
        return;
    }
    let pipe = std::env::var("DRIFT_SOCKET").unwrap();
    let token = std::env::var("DRIFT_TOKEN").unwrap();
    let f = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(&pipe)
        .unwrap();
    let mut reader = BufReader::new(f);
    for (i, cmd, args) in [
        (1, "connection.identify", json!({"token":token})),
        (
            2,
            "feature.register",
            json!({"id":"demo","commands":[{"id":"demo.hello","title":"Hello"}]}),
        ),
        (3, "edit.insert", json!({"doc":1,"text":"no"})),
    ] {
        writeln!(
            reader.get_mut(),
            "{}",
            json!({"id":i,"cmd":cmd,"args":args})
        )
        .unwrap();
        let mut text = String::new();
        reader.read_line(&mut text).unwrap();
        let value: Value = serde_json::from_str(&text).unwrap();
        if i == 3 {
            assert_eq!(value["error"]["code"], "not_allowed")
        } else {
            assert_eq!(value["ok"], true);
        }
    }
    fs::write("started.txt", "ready").unwrap();
    let mut text = String::new();
    while reader.read_line(&mut text).unwrap_or(0) > 0 {
        if text.contains("demo.hello") {
            fs::write("invoked.txt", "ok").unwrap();
        }
        if text.contains("FromSettings") {
            fs::write("edited.txt", "ok").unwrap();
        }
        if text.contains("Later") {
            fs::write("changed.txt", "ok").unwrap();
        }
        text.clear();
    }
}

#[cfg(windows)]
#[test]
fn two_packaged_windows_publish_separate_endpoints_and_restart_installed_features() {
    use std::{
        process::{Child, Command, Stdio},
        time::Duration,
    };
    struct Children(Vec<Child>);
    impl Drop for Children {
        fn drop(&mut self) {
            for c in &mut self.0 {
                let _ = c.kill();
                let _ = c.wait();
            }
        }
    }
    let d = Scratch::new();
    let root = d.0.join("features/demo");
    fs::create_dir_all(&root).unwrap();
    let test = std::env::current_exe()
        .unwrap()
        .to_string_lossy()
        .replace('\\', "/");
    let manifest = format!(
        "id = \"demo\"\nrun = [\"{test}\", \"--exact\", \"tests::features::installed_feature_fixture\"]\npermissions = [\"read\"]\n[settings]\nlabel = \"First\"\n"
    );
    fs::write(root.join("feature.toml"), &manifest).unwrap();
    let app = PathBuf::from(std::env::var_os("DRIFT_TEST_BUNDLE").unwrap()).join("drift.exe");
    let base = || {
        let mut c = Command::new(&app);
        c.env("LOCALAPPDATA", &d.0)
            .env("DRIFT_FEATURES_DIR", d.0.join("features"))
            .env("DRIFT_SESSION_FILE", d.0.join("session.json"))
            .env("DRIFT_FIXTURE_ID", "windows-installed-feature");
        c
    };
    let mut children = Children(vec![]);
    for name in ["one.txt", "two.txt"] {
        fs::write(d.0.join(name), name).unwrap();
        let mut cmd = base();
        if name == "two.txt" {
            cmd.env("DRIFT_FEATURES_DIR", d.0.join("empty"));
        }
        children.0.push(
            cmd.arg(if name == "two.txt" {
                "--wait"
            } else {
                "--new-window"
            })
            .arg(d.0.join(name))
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .spawn()
            .unwrap(),
        );
    }
    let wait = |path: PathBuf| {
        for _ in 0..120 {
            if path.is_file() {
                return true;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        false
    };
    assert!(wait(root.join("started.txt")), "Feature never connected");
    let ctl = |args: &[&str]| -> Value {
        let out = base().arg("ctl").args(args).output().unwrap();
        serde_json::from_slice(&out.stdout)
            .unwrap_or_else(|_| panic!("Control failed: {}", String::from_utf8_lossy(&out.stderr)))
    };
    let windows = ctl(&["app.windows"]);
    let details = windows["windows"].as_array().unwrap();
    assert_eq!(details.len(), 2);
    for (index, name) in ["one.txt", "two.txt"].iter().enumerate() {
        let id = children.0[index].id().to_string();
        let window = ctl(&["--window", &id, "app.windows"]);
        assert!(window.to_string().contains(name));
        assert_eq!(window["windows"].as_array().unwrap().len(), 1);
    }
    fs::write(
        root.join("feature.toml"),
        manifest.replace("First", "Later"),
    )
    .unwrap();
    assert!(
        wait(root.join("changed.txt")),
        "Settings did not update live"
    );
    fs::remove_file(root.join("started.txt")).unwrap();
    fs::write(
        root.join("feature.toml"),
        manifest.replace(" \"--exact\"", " \"--nocapture\", \"--exact\""),
    )
    .unwrap();
    assert!(wait(root.join("started.txt")), "Feature failed to restart");
    // Use the installed editor's real command palette and typed preference
    // editor, without touching desktop focus or posting input to other apps.
    use windows::{
        Win32::{Foundation::*, UI::WindowsAndMessaging::*},
        core::w,
    };
    // SAFETY: the target is owned by this test and messages contain no pointers.
    unsafe {
        let hwnd = FindWindowW(w!("DriftEditor"), w!("one.txt  —  Drift")).unwrap();
        let mut pid = 0;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        assert_eq!(pid, children.0[0].id());
        let [palette, settings] = crate::native::feature_menus();
        let menu = |id| PostMessageW(Some(hwnd), WM_COMMAND, WPARAM(id), LPARAM(0)).unwrap();
        let enter = |text: &str| {
            for unit in text.encode_utf16() {
                PostMessageW(Some(hwnd), WM_CHAR, WPARAM(usize::from(unit)), LPARAM(1)).unwrap();
            }
            PostMessageW(Some(hwnd), WM_KEYDOWN, WPARAM(13), LPARAM(1)).unwrap();
        };
        menu(palette);
        enter("Hello");
        assert!(
            wait(root.join("invoked.txt")),
            "Palette did not run the feature command"
        );
        menu(settings);
        enter("demo.label");
        enter("FromSettings");
        assert!(
            wait(root.join("edited.txt")),
            "Feature did not see the Settings edit"
        );
    }
}

#[test]
fn feature_commands_report_the_windows_shortcut_and_tables_keep_their_headings() {
    let mut e = Editor::new();
    e.blank().unwrap();
    e.options
        .keys
        .insert("feature.todo.add".into(), "Ctrl+Alt+U".into());
    let mut c = LocalControl::new(&mut e).unwrap();
    for (cmd, args) in [
        (
            "feature.register",
            json!({"id":"todo","commands":[{"id":"todo.add","title":"Add"}],"panels":[{"id":"todo.table","kind":"table","title":"Items"}]}),
        ),
        (
            "panel.set",
            json!({"panel":"todo.table","columns":["Item","State"],"rows":[{"id":"one","cells":["Test","Ready"]}]}),
        ),
        ("panel.show", json!({"panel":"todo.table"})),
    ] {
        let reply = request(&mut c, &mut e, 1, cmd, args);
        assert_eq!(reply["ok"], true, "{reply}");
    }
    assert_eq!(e.rows[0].label, "Item · State");
    assert!(e.rows[0].effect.is_none());
    assert_eq!(e.rows[1].label, "Test · Ready");
    let reply = request(&mut c, &mut e, 1, "app.commands", json!({}));
    let cmd = reply["result"]["commands"]
        .as_array()
        .unwrap()
        .iter()
        .find(|v| v["id"] == "todo.add")
        .unwrap();
    assert_eq!(cmd["key"], "Ctrl+Alt+U");
}

#[test]
fn disconnected_feature_releases_its_status_without_removing_other_items() {
    let mut e = Editor::new();
    e.blank().unwrap();
    let mut c = LocalControl::new(&mut e).unwrap();
    for (id, name) in [(1, "alpha"), (2, "beta")] {
        assert_eq!(
            request(&mut c, &mut e, id, "feature.register", json!({"id":name}))["ok"],
            true
        );
        assert_eq!(
            request(
                &mut c,
                &mut e,
                id,
                "status.set",
                json!({"feature":name,"text":name})
            )["ok"],
            true
        );
    }
    assert_eq!(e.feature_status, "alpha · beta");
    c.drop_peer(&mut e, 1);
    assert_eq!(e.feature_status, "beta");
    c.close(&mut e);
    assert!(e.feature_status.is_empty());
}

#[test]
fn shared_feature_preferences_follow_the_manifest_and_reset_to_the_file() {
    let d = Scratch::new();
    fs::create_dir(d.0.join("timer")).unwrap();
    fs::write(
        d.0.join("timer/feature.toml"),
        "run = [\"timer.exe\"]\n[settings]\nminutes = 15\nactive = true\n",
    )
    .unwrap();
    let file = d.0.join("features.toml");
    fs::write(&file, "[features.timer]\nminutes = 25\n").unwrap();
    let mut e = Editor::new();
    let mut b = Editor::new();
    for editor in [&mut e, &mut b] {
        editor
            .run("config.open", json!({"path":d.0.join("prefs.sqlite")}))
            .unwrap();
        editor.config = true;
        editor.blank().unwrap();
    }
    let mut c = LocalControl::new(&mut b).unwrap();
    let (programs, errors) = c.discover(&mut b, &d.0, &file);
    assert!(errors.is_empty());
    let token = c.allow(&programs[0]);
    request(
        &mut c,
        &mut b,
        2,
        "connection.identify",
        json!({"token":token}),
    );
    let v = request(&mut c, &mut b, 2, "feature.register", json!({"id":"timer"}));
    assert_eq!(v["result"]["settings"]["minutes"], 25);
    e.run(
        "config.set",
        json!({"kind":"windows_feature","name":"timer.minutes","value":35}),
    )
    .unwrap();
    c.discover(&mut b, &d.0, &file);
    assert!(c.outbox().iter().any(|l| l.contains("\"minutes\":35")));
    assert!(!e.preferences().unwrap().contains("timer.minutes"));
    e.run(
        "config.reset",
        json!({"kind":"windows_feature","name":"timer.minutes"}),
    )
    .unwrap();
    c.discover(&mut b, &d.0, &file);
    assert!(c.outbox().iter().any(|l| l.contains("\"minutes\":25")));
    e.run(
        "config.set",
        json!({"kind":"windows_feature","name":"timer.active","value":25}),
    )
    .unwrap();
    assert!(!c.discover(&mut b, &d.0, &file).1.is_empty());
    assert!(c.outbox().is_empty());
}
