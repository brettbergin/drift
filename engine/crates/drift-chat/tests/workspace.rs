//! The actual helper, a disposable checkout and a loopback provider.
//! Never use a real model or the developer's workspace in these tests.
use serde_json::{Value, json};
use std::{
    fs,
    io::{BufRead, BufReader, Read, Write},
    net::TcpListener,
    path::PathBuf,
    process::{Child, ChildStdout, Command, Stdio},
    time::Duration,
};

struct Demo {
    _tmp: drift_gate::seal::Private,
    home: PathBuf,
    root: PathBuf,
    listener: TcpListener,
}
struct Session {
    process: Child,
    out: BufReader<ChildStdout>,
    progress: Vec<String>,
    frames: Vec<Value>,
    activity: Vec<Value>,
    details: Vec<(Value, String)>,
    locations: Vec<Value>,
}
impl Drop for Session {
    fn drop(&mut self) {
        self.process.stdin.take();
        let _ = self.process.wait();
    }
}
impl Session {
    fn send(&mut self, s: &str) {
        writeln!(self.process.stdin.as_mut().unwrap(), "{s}").unwrap();
    }
    fn next(&mut self) -> Value {
        loop {
            let mut s = String::new();
            self.out.read_line(&mut s).unwrap();
            let v: Value = serde_json::from_str(&s).unwrap();
            if let Some(event) = v.get("activity") {
                if let Some(detail) = v["activity_detail"].as_str() {
                    self.details.push((event.clone(), detail.to_owned()));
                }
                if v["activity_locations"].is_array() {
                    self.locations.push(v["activity_locations"].clone());
                }
                self.activity.push(event.clone());
                continue;
            }
            if v["action"] == "working" {
                self.progress.push(v["title"].as_str().unwrap().to_string());
            }
            if !v["live"].is_null() {
                self.frames.push(v["live"].clone());
            }
            if v["live"].is_null() && v["action"] != "working" {
                return v;
            }
        }
    }
    fn expect(&mut self, a: &str) -> String {
        let v = self.next();
        assert_eq!(v["action"], a, "{v}");
        v["workspace"].as_str().unwrap().to_owned()
    }
}
impl Demo {
    fn new() -> Self {
        let tmp = drift_gate::seal::Private::new().unwrap();
        let home = tmp
            .file("marker", b"")
            .unwrap()
            .parent()
            .unwrap()
            .to_owned();
        let root = home.join("repo");
        fs::create_dir(&root).unwrap();
        let d = Self {
            _tmp: tmp,
            home,
            root,
            listener: TcpListener::bind(("127.0.0.1", 0)).unwrap(),
        };
        d.git(&["init", "-q"]);
        for (name, text) in [
            ("a.py", "count = 1\n"),
            ("old.py", "old\n"),
            ("obsolete.py", "obsolete\n"),
            (
                "Makefile",
                "test:\n\t@grep -q correct added/test.py || (echo missing_value; exit 1)\n",
            ),
            (".gitignore", "generated.py\n"),
            ("generated.py", "NO_SHARE"),
            (".env", "NO_SHARE"),
            ("aws.pem", "NO_SHARE"),
            ("credentials.json", "NO_SHARE"),
            ("untracked.txt", "NO_SHARE"),
        ] {
            d.write(name, text);
        }
        d.git(&[
            "add",
            "-f",
            ".gitignore",
            "generated.py",
            "a.py",
            "old.py",
            "obsolete.py",
            "Makefile",
            ".env",
            "aws.pem",
            "credentials.json",
        ]);
        d.commit();
        d
    }
    fn write(&self, name: &str, text: &str) {
        fs::write(self.root.join(name), text).unwrap();
    }
    fn cmd(&self, program: &str) -> Command {
        let mut c = Command::new(program);
        let checkout = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
        c.current_dir(&self.root)
            .env_clear()
            .env("HOME", &self.home)
            .env("LOCALAPPDATA", self.home.join(".config"))
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("PATH", std::env::var_os("PATH").unwrap())
            .env("TMPDIR", std::env::temp_dir())
            // The same of Windows, and what its programs do not start without.
            .env("TEMP", std::env::temp_dir())
            .envs(std::env::var_os("SystemRoot").map(|root| ("SystemRoot", root)))
            .env("DRIFT_PACKS", checkout.join("packs"))
            .env("DRIFT_GRAMMARS", checkout.join("build/grammars"));
        c
    }
    fn git(&self, args: &[&str]) {
        assert!(self.cmd("git").args(args).status().unwrap().success());
    }
    fn commit(&self) {
        self.git(&[
            "-c",
            "user.name=Test",
            "-c",
            "user.email=test@example.invalid",
            "commit",
            "-qm",
            "test",
        ]);
    }
    fn start(&self, overrides: Value) -> Session {
        self.start_in("", overrides)
    }
    fn start_in(&self, folder: &str, overrides: Value) -> Session {
        let mut q = json!({"goal":"Fix counter","scope":"","access":"manage","task":"","repair":true,"rollback":false,"provider":"local","model":"fixture","port":self.listener.local_addr().unwrap().port().to_string()});
        for (k, v) in overrides.as_object().unwrap() {
            q[k] = v.clone();
        }
        self.request(folder, json!({"workspace":q}))
    }
    fn request(&self, folder: &str, draft: Value) -> Session {
        let mut p = self
            .cmd(env!("CARGO_BIN_EXE_drift-chat"))
            .current_dir(self.root.join(folder))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let out = BufReader::new(p.stdout.take().unwrap());
        let mut s = Session {
            process: p,
            out,
            progress: Vec::new(),
            frames: Vec::new(),
            activity: Vec::new(),
            details: Vec::new(),
            locations: Vec::new(),
        };
        s.send(&draft.to_string());
        s
    }
    fn model(&self, s: &mut Session, data: &Value) {
        self.respond(s, data);
    }
    fn respond(&self, s: &mut Session, data: &Value) -> String {
        s.send("send");
        self.listener.set_nonblocking(true).unwrap();
        let until = std::time::Instant::now() + Duration::from_secs(10);
        let mut client = loop {
            if let Ok((conn, _)) = self.listener.accept() {
                break conn;
            }
            assert!(std::time::Instant::now() < until);
            std::thread::sleep(Duration::from_millis(10));
        };
        client.set_nonblocking(false).unwrap();
        client
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        let mut r = BufReader::new(&client);
        let mut head = String::new();
        while !head.ends_with("\r\n\r\n") {
            assert!(r.read_line(&mut head).unwrap() > 0);
        }
        let n = head
            .to_lowercase()
            .lines()
            .find_map(|l| l.strip_prefix("content-length: "))
            .unwrap()
            .parse()
            .unwrap();
        let mut body = vec![0; n];
        r.read_exact(&mut body).unwrap();
        let body = String::from_utf8(body).unwrap();
        assert!(!body.contains("NO_SHARE"));
        let delta =
            json!({"choices":[{"delta":{"content":data.to_string()},"finish_reason":"stop"}]});
        write!(client,"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nConnection: close\r\n\r\ndata: {delta}\n\ndata: [DONE]\n\n").unwrap();
        body
    }
}
fn edit(value: &str) -> Value {
    json!({"plan":"Change files","changes":[
{"op":"edit","path":"a.py","old":"count = 1","new":"count = 2"},
{"op":"move","path":"old.py","to":"added/moved.py"},
{"op":"delete","path":"obsolete.py"},
{"op":"create","path":"added/test.py","text":value}]})
}
fn read() -> Value {
    json!({"plan":"Inspect callers","read":["a.py","old.py","obsolete.py"]})
}
#[test]
fn discover_check_repair_apply_and_restore() {
    let d = Demo::new();
    let config = d.home.join(".config/drift");
    fs::create_dir_all(&config).unwrap();
    fs::write(config.join("agent.toml"), "check='ask'").unwrap();
    let mut s = d.start(json!({"task":"test"}));
    let list = s.expect("send");
    assert!(
        list.contains("a.py")
            && !list.contains(".env")
            && !list.contains("generated.py")
            && !list.contains("aws.pem")
            && !list.contains("credentials.json")
            && !list.contains("untracked.txt")
            && !list.contains("count = 1")
    );
    d.model(&mut s, &read());
    assert!(s.expect("send").contains("count = 1"));
    assert!(s.progress.iter().any(|s| s.contains("Waiting for")));
    assert!(s.progress.iter().any(|s| s.contains("Receiving")));
    assert!(
        s.progress
            .iter()
            .any(|s| s.contains("Reading the proposal"))
    );
    assert!(s.activity.is_empty());
    for val in ["wrong", "correct"] {
        d.model(&mut s, &edit(val));
        let check = s.expect("check");
        assert!(check.contains("added/moved.py"));
        assert!(check.contains("Move  old.py -> added/moved.py"), "{check}");
        s.send("check");
        let run = s.next();
        assert_eq!(run["action"], "run");
        assert_eq!(run["target"], "test");
        let warning = run["workspace"].as_str().unwrap();
        assert!(warning.starts_with("make -f Makefile test"));
        assert!(warning.contains("your user permissions") && warning.contains("network"));
        assert!(warning.contains("Drift check passed"));
        s.send("run");
        if val == "wrong" {
            let retry = s.next();
            assert_eq!(retry["action"], "send");
            assert_eq!(retry["repair_attempt"], 1);
            let review = retry["workspace"].as_str().unwrap();
            assert!(review.contains("missing_value"));
            assert!(review.contains("No changes applied"));
            assert!(review.contains("previous proposal, findings and any command output"));
            assert!(!review.contains("return a complete proposal"));
            assert!(
                retry["details"]
                    .as_str()
                    .unwrap()
                    .contains("Previous proposal")
            );
            assert!(!d.root.join("added").exists());
        }
    }
    let preview = s.expect("apply");
    assert!(preview.contains("Move  old.py -> added/moved.py"));
    assert!(preview.contains("Delete  obsolete.py  (+0 -1)"));
    assert!(preview.contains("Edit  a.py  (+1 -1)"));
    assert!(preview.contains("Create  added/test.py  (+1 -0)"));
    assert!(preview.contains("Read 3 committed files"));
    for kind in ["1 · Editing", "2 · Moving", "3 · Removing", "4 · Creating"] {
        assert!(
            s.frames
                .iter()
                .any(|v| v["kind"].as_str().unwrap().starts_with(kind)),
            "{kind}: {:?}",
            s.frames
        );
    }
    // A preview says it is one, and when the tree will show it.
    for (kind, says) in [
        ("1 · Editing", "not applied yet"),
        ("2 · Moving", "not moved yet"),
        ("3 · Removing", "not removed yet"),
        ("4 · Creating", "not saved yet"),
    ] {
        let of_kind = |v: &&Value| v["kind"].as_str().unwrap().starts_with(kind);
        for frame in s.frames.iter().filter(of_kind) {
            let note = frame["note"].as_str().unwrap_or_default();
            assert!(note.contains(says), "{kind}: {note}");
            if !kind.ends_with("Editing") {
                assert!(note.contains("tree updates after Apply to Disk"), "{note}");
            }
        }
    }
    assert!(
        s.frames
            .iter()
            .filter(|v| v["kind"] == "Reading")
            .all(|v| v["note"].is_null())
    );
    assert!(preview.contains("obsolete.py") && preview.contains("correct"));
    assert!(!d.root.join("added").exists());
    s.send("apply");
    let saved = s.expect("done");
    assert!(
        saved.contains("Edit  a.py  (+1 -1)") && saved.contains("Move  old.py -> added/moved.py")
    );
    assert!(!saved.contains("count ="));
    let get = |name: &str| fs::read_to_string(d.root.join(name)).unwrap();
    assert_eq!(get("a.py"), "count = 2\n");
    assert_eq!(get("added/moved.py"), "old\n");
    assert_eq!(get("added/test.py"), "correct");
    assert!(!d.root.join("obsolete.py").exists());
    let mut undo = d.start(json!({"rollback":true}));
    undo.expect("restore");
    d.write("a.py", "mine");
    undo.send("restore");
    assert!(undo.next()["error"].is_string());
    assert_eq!(get("a.py"), "mine");
    d.write("a.py", "count = 2\n");
    let mut undo = d.start(json!({"rollback":true}));
    undo.expect("restore");
    undo.send("restore");
    undo.expect("done");
    assert_eq!(get("a.py"), "count = 1\n");
    assert_eq!(get("obsolete.py"), "obsolete\n");
    assert_eq!(get("old.py"), "old\n");
    assert!(!d.root.join("added").exists());
    assert_eq!(get("untracked.txt"), "NO_SHARE");
}
#[test]
fn revisions_need_fresh_approval_and_stop_after_two() {
    let d = Demo::new();
    let mut s = d.start(json!({"access":"edit","task":"test"}));
    s.expect("send");
    for attempt in 1..=3 {
        d.model(
            &mut s,
            &json!({"plan":"Add file","changes":[
                {"op":"create","path":"added/test.py","text":format!("wrong {attempt}")}
            ]}),
        );
        assert!(s.expect("run").contains("make -f Makefile test"));
        s.send("run");
        if attempt < 3 {
            let retry = s.next();
            assert_eq!(retry["action"], "send");
            assert_eq!(retry["repair_attempt"], attempt);
            assert!(
                retry["title"]
                    .as_str()
                    .unwrap()
                    .contains(&format!("Revision {attempt} of 2"))
            );
        }
    }
    assert!(s.expect("done").contains("failed"));
    assert!(!d.root.join("added").exists());
}

#[test]
fn refuse_unsafe_or_unapproved_work() {
    let d = Demo::new();
    for changes in [
        json!([{"op":"delete","path":"a.py"}]),
        json!([{"op":"create","path":"../escape","text":"x"}]),
        json!([{"op":"create","path":".git/config","text":"x"}]),
        json!([{"op":"create","path":".drift/flow.toml","text":"x"}]),
        json!([{"op":"create","path":"untracked.txt","text":"x"}]),
        json!([{"op":"run","path":"make"}]),
    ] {
        let mut s = d.start(json!({"access":"edit","repair":false}));
        s.expect("send");
        d.model(&mut s, &json!({"plan":"bad","changes":changes}));
        assert!(s.next()["error"].is_string());
    }
    assert!(d.start(json!({"task":"make custom"})).next()["error"].is_string());
    let mut s = d.start(json!({"access":"read"}));
    s.expect("send");
    d.model(&mut s, &json!({"plan":"bad","read":["credentials.json"]}));
    assert!(s.next()["error"].is_string());
    let mut s = d.start(json!({}));
    s.expect("send");
    s.send("stop");
    assert!(s.next()["error"].is_string());
    let mut s = d.start(json!({}));
    s.expect("send");
    d.model(&mut s, &read());
    s.expect("send");
    d.model(&mut s, &edit("correct"));
    s.expect("apply");
    d.write("old.py", "mine");
    s.send("apply");
    assert!(s.next()["error"].is_string());
    assert!(!d.root.join("added").exists());
}

#[cfg(unix)]
#[test]
fn rules_privacy_and_scope_hold_before_any_write() {
    let d = Demo::new();
    fs::create_dir(d.root.join(".drift")).unwrap();
    d.write(
        ".drift/flow.toml",
        "[[require]]\nname='log'\ncapability='logging'\nonly_in=['lib.py']\n",
    );
    d.write("lib.py", "def log(data):\n    print(data)\n");
    d.write(".gitignore", "generated/\n");
    d.git(&["add", ".drift/flow.toml", "lib.py", ".gitignore"]);
    d.commit();
    let create = |path: &str| json!({"plan":"Write","changes":[{"op":"create","path":path,"text":"print(1)\n"}]});
    let mut s = d.start(json!({"repair":false,"activity":{"details":true}}));
    s.expect("send");
    d.model(&mut s, &create("bad.py"));
    let result = s.expect("done");
    assert!(
        result.contains("failed") && result.contains("bad.py") && result.contains("lib.py"),
        "{result}"
    );
    assert!(s.details.iter().any(|(e, text)| e["kind"] == "rules"
        && e["state"] == "failed"
        && text.contains("bad.py")
        && text.contains("lib.py")
        && text.contains("log")));
    assert!(!d.root.join("bad.py").exists());
    std::os::unix::fs::symlink(&d.home, d.root.join("link")).unwrap();
    for (scope, path) in [
        ("a.py", "b.py"),
        ("", "link/out.py"),
        ("", "generated/new.py"),
    ] {
        let mut s = d.start(json!({"scope":scope}));
        let list = s.expect("send");
        if !scope.is_empty() {
            assert!(!list.contains("old.py"));
        }
        d.model(&mut s, &create(path));
        assert!(s.next()["error"].is_string());
        assert!(!d.root.join(path).exists());
    }
    let config = d.home.join(".config/drift");
    fs::create_dir_all(&config).unwrap();
    fs::write(config.join("agent.toml"), "external='deny'").unwrap();
    assert!(d.start(json!({})).next()["error"].is_string());
}

#[test]
fn interrupted_install_unwinds_only_task_files() {
    let d = Demo::new();
    fs::create_dir(d.root.join("zz")).unwrap();
    let mut s = d.start(json!({}));
    s.expect("send");
    d.model(&mut s,&json!({"plan":"Write","changes":[{"op":"create","path":"a/new.py","text":"a=1\n"},{"op":"create","path":"zz/new.py","text":"b=2\n"}]}));
    s.expect("apply");
    let own = format!("zz/.drift-write-{}", s.process.id());
    d.write(&own, "mine");
    s.send("apply");
    assert!(s.next()["error"].is_string());
    assert!(!d.root.join("a").exists());
    assert_eq!(fs::read_to_string(d.root.join(own)).unwrap(), "mine");
}

#[test]
fn workspace_integrity_folder_scope_needs_explicit_checkout_choice() {
    let d = Demo::new();
    fs::create_dir(d.root.join("pkg")).unwrap();
    d.write("pkg/a.py", "inside\n");
    d.git(&["add", "pkg/a.py"]);
    d.commit();
    let mut nested = d.start_in("pkg", json!({}));
    let list = nested.expect("send");
    assert!(
        list.contains("pkg/a.py") && !list.contains("obsolete.py"),
        "{list}"
    );
    d.model(
        &mut nested,
        &json!({"plan":"Write","changes":[{"op":"create","path":"other.py","text":"pass\n"}]}),
    );
    assert!(nested.next()["error"].is_string());
    assert!(!d.root.join("other.py").exists());
    let mut wider = d.start_in("pkg", json!({"scope":"/"}));
    assert!(wider.expect("send").contains("obsolete.py"));
}

#[test]
fn repository_status_is_fresh_and_read_only() {
    let demo = Demo::new();
    let folder = demo.home.join("fresh");
    fs::create_dir(&folder).unwrap();
    let status = || {
        let mut p = demo
            .cmd(env!("CARGO_BIN_EXE_drift-chat"))
            .current_dir(&folder)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        writeln!(
            p.stdin.take().unwrap(),
            "{}",
            json!({"repository_status":true})
        )
        .unwrap();
        let v: Value = serde_json::from_slice(&p.wait_with_output().unwrap().stdout).unwrap();
        v["repository"].clone()
    };
    assert_eq!(status(), "missing");
    assert!(!folder.join(".git").exists());
    assert!(
        demo.cmd("git")
            .current_dir(&folder)
            .args(["init", "-q"])
            .status()
            .unwrap()
            .success()
    );
    assert_eq!(status(), "empty");
    assert!(
        demo.cmd("git")
            .current_dir(&folder)
            .args([
                "-c",
                "user.email=test@example.invalid",
                "-c",
                "user.name=Test",
                "commit",
                "--allow-empty",
                "-qm",
                "Start"
            ])
            .status()
            .unwrap()
            .success()
    );
    assert_eq!(status(), "ready");
}

#[test]
fn repeated_images_stop_before_another_check() {
    let d = Demo::new();
    let mut s = d.start(json!({"task":"test"}));
    s.expect("send");
    for plan in ["Add file", "Different explanation"] {
        d.model(
            &mut s,
            &json!({"plan":plan,"changes":[{"op":"create","path":"added/test.py","text":"wrong"}]}),
        );
        if plan == "Add file" {
            s.expect("run");
            s.send("run");
            assert!(s.expect("send").contains("missing_value"));
        }
    }
    let end = s.expect("done");
    assert!(
        end.contains("same changes")
            && end.contains("missing_value")
            && end.contains("No changes applied")
    );
    assert!(!d.root.join("added").exists());
}

#[test]
fn scoped_search_is_local_literal_and_reviewed() {
    let d = Demo::new();
    fs::create_dir(d.root.join("src")).unwrap();
    d.write("src/helper.py", "# NO_SHARE\nvalue = 'find.me'\n");
    d.write("src/other.py", "findXme");
    d.write("src/secret.py", "find.me");
    d.write("src/skip.py", "find.me");
    d.write(".gitignore", "generated.py\nsrc/skip.py\n");
    d.write("outside.py", "find.me");
    d.git(&["add", "-f", "src", "outside.py", ".gitignore"]);
    d.commit();
    d.write("src/helper.py", "local edits");
    let mut s = d.start(json!({"scope":"src","access":"read"}));
    s.expect("send");
    d.model(&mut s, &json!({"plan":"Locate helper","search":"find.me"}));
    let preview = s.next();
    assert_eq!(preview["action"], "send", "{preview}");
    for field in ["workspace", "details"] {
        let text = preview[field].as_str().unwrap();
        assert!(
            text.contains("src/helper.py:2") && text.contains("2 of 2"),
            "{text}"
        );
        for forbidden in [
            "NO_SHARE",
            "local edits",
            "src/other.py:1",
            "skip.py",
            "outside.py",
            "secret.py",
        ] {
            assert!(!text.contains(forbidden), "{text}");
        }
    }
    d.model(
        &mut s,
        &json!({"plan":"Read the match","read":["src/helper.py"]}),
    );
    assert!(s.expect("send").contains("NO_SHARE"));
    s.send("stop");
    assert_eq!(
        fs::read_to_string(d.root.join("src/helper.py")).unwrap(),
        "local edits"
    );
}

#[test]
fn large_catalog_shows_limits_and_stopping_a_preview_preserves_disk() {
    let d = Demo::new();
    for i in 0..1100 {
        d.write(&format!("doc{i:04}.txt"), "marker\n");
    }
    d.git(&["add", "--", "*.txt"]);
    d.commit();
    let mut s = d.start(json!({}));
    assert!(s.expect("send").contains("Partial list: showing 1000"));
    d.model(&mut s, &json!({"plan":"Search","search":"marker"}));
    let hits = s.expect("send");
    assert!(
        hits.contains("64 of 1000") && hits.contains("first 8"),
        "{hits}"
    );
    d.model(
        &mut s,
        &json!({"plan":"Write","changes":[{"op":"create","path":"proposal.py","text":"a\nb\n"}]}),
    );
    assert!(s.expect("apply").contains("Create  proposal.py  (+2 -0)"));
    s.send("stop");
    drop(s);
    assert!(!d.root.join("proposal.py").exists());
}

#[test]
fn activity_tracks_reads_drafts_rules_and_approved_checks_without_source_or_output() {
    let d = Demo::new();
    d.write("README.md", "Example project");
    d.git(&["add", "README.md"]);
    d.commit();
    let mut s = d.start(
        json!({"activity":true, "project_context":true, "visual_review":true, "task":"test"}),
    );
    s.expect("send");
    assert!(
        s.activity
            .iter()
            .any(|a| a["kind"] == "context" && a["path"] == "README.md")
    );
    d.model(&mut s, &json!({"plan":"Find","search":"count = 1"}));
    s.expect("send");
    assert!(
        s.activity
            .iter()
            .any(|a| a["kind"] == "search" && a["state"] == "done" && a["matches"] == 1)
    );
    d.model(&mut s, &read());
    s.expect("send");
    let read = s
        .activity
        .iter()
        .filter(|a| a["kind"] == "read" && a["state"] == "done")
        .map(|a| a["path"].as_str().unwrap())
        .collect::<Vec<_>>();
    assert_eq!(read, ["a.py", "old.py", "obsolete.py"]);
    for (value, result) in [("wrong", "failed"), ("correct", "passed")] {
        d.model(&mut s, &edit(value));
        let proposal = s.next();
        assert_eq!(proposal["action"], "select", "{proposal}");
        assert!(
            s.frames
                .iter()
                .any(|f| f["operation"] == "create" && f["path"] == "added/test.py")
        );
        let id = proposal["patches"]
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p["path"] == "added/test.py")
            .unwrap()["id"]
            .clone();
        assert!(!s.activity.iter().any(|a| a["kind"] == "rules"));
        s.send(&json!({"approve":id.to_string()}).to_string());
        s.expect("run");
        let checks = |events: &[Value]| {
            events
                .iter()
                .filter(|a| a["kind"] == "rules" || a["kind"] == "command")
                .map(|a| {
                    format!(
                        "{} {}",
                        a["kind"].as_str().unwrap(),
                        a["state"].as_str().unwrap()
                    )
                })
                .collect::<Vec<_>>()
        };
        assert_eq!(
            checks(&s.activity),
            [
                "rules running",
                "rules passed",
                "command preparing",
                "command waiting"
            ]
        );
        let rules = s.activity.iter().find(|a| a["kind"] == "rules").unwrap();
        assert_eq!(rules["target"], "test");
        assert_eq!(rules["files"], json!(["added/test.py"]));
        s.send("run");
        s.expect(if result == "failed" { "send" } else { "apply" });
        assert_eq!(
            &checks(&s.activity)[4..],
            ["command running".to_string(), format!("command {result}")]
        );
        assert!(
            s.details.is_empty(),
            "summary-only hosts must never receive raw details"
        );
        let trace = json!(s.activity).to_string();
        for private in [
            "count = 1",
            "Example project",
            "missing_value",
            "NO_SHARE",
            "wrong",
        ] {
            assert!(!trace.contains(private), "{trace}");
        }
        s.activity.clear();
    }
    s.send("stop");
    assert!(!d.root.join("added").exists());
}

#[test]
fn activity_details_capture_exact_context_and_check_output_without_an_extra_action() {
    let d = Demo::new();
    d.write("README.md", "Tiny example\n");
    d.write(
        "Makefile",
        ".PHONY: test\ntest:\n\t@echo started; echo 'bad value on line 8' >&2; exit 1\n",
    );
    d.git(&["add", "README.md", "Makefile"]);
    d.commit();
    d.write("a.py", "NO_SHARE from disk\n");
    let mut s = d.start(
        json!({"activity":{"details":true},"project_context":true,"task":"test","repair":false}),
    );
    s.expect("send");
    assert!(s.details.iter().any(|(e, t)| e["kind"] == "context"
        && e["path"] == "README.md"
        && t.contains("Tiny example")));
    d.model(&mut s, &read());
    s.expect("send");
    assert!(
        s.details
            .iter()
            .any(|(e, t)| e["kind"] == "read" && e["path"] == "a.py" && t == "count = 1\n")
    );
    d.model(
        &mut s,
        &json!({"plan":"Create","changes":[{"op":"create","path":"added.py","text":"x = 1\n"}]}),
    );
    s.expect("run");
    assert!(
        s.details
            .iter()
            .any(|(e, _)| e["kind"] == "rules" && e["state"] == "passed")
    );
    assert!(!s.details.iter().any(|(e, _)| e["kind"] == "command"));
    s.send("run");
    s.expect("done");
    let (result, output) = s.details.last().unwrap();
    assert_eq!(result["kind"], "command");
    assert_eq!(result["state"], "failed");
    assert!(output.contains("started") && output.contains("bad value on line 8"));
    assert!(!json!(s.details).to_string().contains("NO_SHARE"));
    assert!(!json!(s.activity).to_string().contains("bad value"));
    assert!(!d.root.join("added.py").exists());
}

#[test]
fn activity_reports_unresolved_when_a_revision_returns_no_changes() {
    let d = Demo::new();
    let mut s = d.start(json!({"activity":true,"task":"test"}));
    s.expect("send");
    d.model(
        &mut s,
        &json!({"plan":"Add","changes":[{"op":"create","path":"added/test.py","text":"wrong"}]}),
    );
    s.expect("run");
    s.send("run");
    s.expect("send");
    d.model(&mut s, &json!({"plan":"Cannot repair","changes":[]}));
    let end = s.next();
    assert_eq!(end["action"], "done");
    assert_eq!(end["unresolved"], true);
    assert!(!d.root.join("added").exists());
}

#[test]
fn visual_review_checks_writes_and_undoes_only_selected_hunks_and_files() {
    let d = Demo::new();
    d.write("a.py", "a\nb\nc\nd\n");
    d.git(&["add", "a.py"]);
    d.commit();
    let mut s = d.start(json!({"visual_review":true,"task":"test"}));
    s.expect("send");
    d.model(&mut s, &read());
    s.expect("send");
    let mut proposal = edit("correct\n");
    proposal["changes"][0] =
        json!({"op":"edit","path":"a.py","old":"a\nb\nc\nd\n","new":"A\nb\nc\nd"});
    d.model(&mut s, &proposal);
    let review = s.next();
    assert_eq!(review["action"], "select", "{review}");
    let patches = review["patches"].as_array().unwrap();
    assert_eq!(patches.len(), 5);
    assert_eq!(patches[0]["path"], "a.py");
    assert_eq!(patches[0]["old"], "a\n");
    assert_eq!(patches[1]["line"], 4);
    assert_eq!(patches[1]["new"], "d");
    let id = |path| {
        patches.iter().find(|h| h["path"] == path).unwrap()["id"]
            .as_u64()
            .unwrap()
    };
    assert!(
        patches
            .iter()
            .any(|h| h["kind"] == "move" && h["to"] == "added/moved.py")
    );
    s.send(&json!({"approve":format!("2 {} {}", id("added/test.py"), id("old.py"))}).to_string());
    let run = s.expect("run");
    assert!(!run.contains("Delete  obsolete.py"));
    s.send("run");
    let apply = s.next();
    assert_eq!(apply["action"], "apply", "{apply}");
    assert_eq!(apply["paths"].as_array().unwrap().len(), 4);
    let summary = apply["workspace"].as_str().unwrap();
    assert!(summary.contains("Edit  a.py  (+1 -1)") && !summary.contains("obsolete.py"));
    // The checked diff stays in the editor. Keep the sidebar focused on
    // the approval and avoid repeating the model's unfiltered plan.
    assert!(summary.contains("Accepted changes") && !summary.contains("@@ -"));
    assert!(!summary.contains("Change files"));
    assert_eq!(
        fs::read_to_string(d.root.join("a.py")).unwrap(),
        "a\nb\nc\nd\n"
    );
    s.send("apply");
    s.expect("done");
    assert_eq!(
        fs::read_to_string(d.root.join("a.py")).unwrap(),
        "a\nb\nc\nd"
    );
    assert!(d.root.join("obsolete.py").exists() && !d.root.join("old.py").exists());
    assert_eq!(
        fs::read_to_string(d.root.join("added/moved.py")).unwrap(),
        "old\n"
    );
    d.write("obsolete.py", "user edit\n");
    let mut undo = d.start(json!({"visual_review":true,"rollback":true}));
    undo.expect("restore");
    undo.send("restore");
    undo.expect("done");
    assert_eq!(
        fs::read_to_string(d.root.join("a.py")).unwrap(),
        "a\nb\nc\nd\n"
    );
    assert_eq!(
        fs::read_to_string(d.root.join("obsolete.py")).unwrap(),
        "user edit\n"
    );
    assert!(d.root.join("old.py").exists() && !d.root.join("added").exists());
}

#[test]
fn visual_review_repair_does_not_copy_a_rejected_edit_into_feedback() {
    let d = Demo::new();
    let mut s = d.start(json!({"visual_review":true, "task":"test"}));
    s.expect("send");
    d.model(
        &mut s,
        &json!({"plan":"Try", "changes":[
            {"op":"create","path":"added/test.py","text":"wrong\n"},
            {"op":"create","path":"rejected.py","text":"discarded_change\n"}
        ]}),
    );
    s.expect("select");
    s.send(r#"{"approve":"1"}"#);
    s.expect("run");
    s.send("run");
    let retry = s.next();
    assert_eq!(retry["action"], "send", "{retry}");
    let details = retry["details"].as_str().unwrap();
    assert!(details.contains("wrong"));
    assert!(!details.contains("discarded_change"));
    d.model(&mut s, &json!({"plan":"Fix","changes":[{"op":"create","path":"added/test.py","text":"correct\n"}]}));
    s.expect("select");
    s.send("stop");
    assert!(!d.root.join("added").exists());
}

#[test]
fn visual_review_never_treats_empty_or_unknown_choices_as_approval() {
    let d = Demo::new();
    for choice in ["", "1 999", "apply", "0"] {
        let mut s = d.start(json!({"visual_review":true}));
        s.expect("send");
        d.model(&mut s, &read());
        s.expect("send");
        d.model(&mut s, &edit("yes"));
        s.expect("select");
        s.send(&json!({"approve":choice}).to_string());
        assert!(s.next()["error"].is_string());
        assert!(d.root.join("old.py").exists() && !d.root.join("added").exists());
    }
}

#[test]
fn separated_hunks_count_changes_and_preserve_final_newlines() {
    let d = Demo::new();
    d.write("a.py", "a\nb\nc\nd\n");
    d.git(&["add", "a.py"]);
    d.commit();
    let mut s = d.start(json!({}));
    s.expect("send");
    d.model(&mut s, &json!({"plan":"Inspect","read":["a.py"]}));
    s.expect("send");
    d.model(&mut s,&json!({"plan":"Fix","changes":[{"op":"edit","path":"a.py","old":"a\nb\nc\nd\n","new":"A\nb\nc\nd"}]}));
    let text = s.expect("apply");
    assert!(
        text.contains("(+2 -2)")
            && text.matches("@@ -").count() == 2
            && text.contains("No newline"),
        "{text}"
    );
    s.send("stop");
}

fn project() -> Demo {
    let d = Demo::new();
    fs::create_dir_all(d.root.join("src/inbox_triage")).unwrap();
    fs::create_dir(d.root.join("vendor")).unwrap();
    d.write(
        "README.md",
        "# Inbox triage\nSorts incoming mail by urgency.\n",
    );
    d.write("pyproject.toml", "[project]\nname='inbox-triage'\n");
    d.write("src/inbox_triage/__main__.py", "start_triage()\n");
    d.write(
        "src/inbox_triage/sender.py",
        "def recognize_sender(): pass\n",
    );
    d.write("vendor/README.md", "NO_SHARE");
    d.write("private_key.py", "NO_SHARE");
    d.write("binary.py", "NO_SHARE\0");
    d.write("untracked.txt", "NO_SHARE");
    d.git(&[
        "add",
        "README.md",
        "pyproject.toml",
        "src",
        "vendor",
        "private_key.py",
        "binary.py",
    ]);
    d.commit();
    d.write("README.md", "NO_SHARE");
    d
}

fn project_draft(d: &Demo, mode: &str, path: &str) -> Value {
    json!({"provider":"local","model":"fixture","port":d.listener.local_addr().unwrap().port().to_string(),
        "mode":mode,"path":path,"include_source":!path.is_empty(),"project_context":true,
        "prompt":"what does this repo do?"})
}

#[test]
fn sharing_summary_is_separate_from_prompt_files_and_repair_output() {
    let d = project();
    for mode in ["ask", "edit", "agent"] {
        let mut draft = project_draft(&d, mode, "a.py");
        let page = d.request("", draft.clone()).next();
        let summary = page["sharing"].as_str().expect("short approval summary");
        assert!(
            summary.contains("1 file") && summary.contains("project excerpt"),
            "{summary}"
        );
        assert!(
            !summary.contains("a.py") && !summary.contains("count") && !summary.contains("README")
        );
        assert!(page["preview"].as_str().unwrap().contains("count = 1"));
        if mode == "ask" {
            draft["include_source"] = json!(false);
            let page = d.request("", draft).next();
            assert!(
                page["sharing"]
                    .as_str()
                    .unwrap()
                    .contains("without file contents")
            );
        }
    }
    let mut selected = project_draft(&d, "ask", "");
    selected["selections"] = json!([{"path":"a.py","first":1,"last":1,"text":"unsaved line"}]);
    let selection = d.request("", selected).next();
    assert_eq!(selection["sharing"], "1 editor selection (may be unsaved)");
    assert!(
        selection["preview"]
            .as_str()
            .unwrap()
            .contains("unsaved line")
    );
    let mut session = d.start(json!({"project_context":true, "visual_review":true}));
    let page = session.next();
    let summary = page["sharing"].as_str().unwrap();
    assert!(
        summary.contains("file names")
            && summary.contains("rules")
            && summary.contains("project excerpt")
    );
    assert!(!summary.contains("README") && !summary.contains("Sorts incoming mail"));
    assert!(
        page["details"]
            .as_str()
            .unwrap()
            .contains("Sorts incoming mail")
    );
    d.model(
        &mut session,
        &json!({"plan":"Read the counter","read":["a.py"]}),
    );
    let second = session.next();
    let summary = second["sharing"].as_str().unwrap();
    assert!(
        summary.contains("1 file")
            && !summary.contains("count = 1")
            && !summary.contains("Read the counter")
    );
    assert!(second["details"].as_str().unwrap().contains("count = 1"));
}

#[test]
fn project_context_reaches_the_provider_and_respects_folder_and_opt_out() {
    let d = project();
    let mut draft = project_draft(&d, "ask", "");
    let mut s = d.request("", draft.clone());
    let review = s.next();
    let preview = review["preview"]
        .as_str()
        .expect("review for an unadorned question");
    for text in [
        "Sorts incoming mail",
        "inbox-triage",
        "start_triage()",
        "README.md",
    ] {
        assert!(preview.contains(text), "{preview}");
    }
    assert!(!preview.contains("NO_SHARE") && !preview.contains("private_key"));
    assert!(
        review["project_reference"]
            .as_str()
            .unwrap()
            .contains("README.md")
    );
    assert_eq!(review["path"], "");
    assert_eq!(review["reference"], "");
    let body = d.respond(&mut s, &json!({"ok":true}));
    assert!(body.contains("Sorts incoming mail") && body.contains("what does this repo do?"));
    assert!(s.next()["event"]["text"].is_string());

    draft["prompt"] = json!("Explain sender.py");
    let nested = d.request("src", draft.clone()).next();
    let inner = nested["preview"].as_str().unwrap();
    assert!(inner.contains("recognize_sender") && !inner.contains("Sorts incoming mail"));
    draft["project_context"] = json!(false);
    let off = d.request("", draft.clone()).next();
    assert!(
        !off["preview"]
            .as_str()
            .unwrap()
            .contains("recognize_sender")
    );
    assert!(off["project_reference"].is_null());
    draft["project_context"] = json!(true);
    draft["selections"] =
        json!([{"path":"src/inbox_triage/sender.py","first":1,"last":1,"text":"explicit excerpt"}]);
    let selection = d.request("", draft).next();
    assert!(
        selection["preview"]
            .as_str()
            .unwrap()
            .contains("explicit excerpt")
    );
    assert!(!selection.to_string().contains("recognize_sender"));
}

#[test]
fn project_context_is_background_never_an_edit_target() {
    let d = project();
    for mode in ["edit", "agent"] {
        let draft = project_draft(&d, mode, "a.py");
        let mut s = d.request("", draft);
        let frame = s.next();
        assert_eq!(frame["path"], "a.py", "{frame}");
        assert!(
            frame["preview"]
                .as_str()
                .unwrap()
                .contains("Sorts incoming mail")
        );
        assert_eq!(frame["reference"], "count = 1\n");
        let body = d.respond(
            &mut s,
            &json!([{"path":"README.md","old":"urgency","new":"priority"}]),
        );
        assert!(body.contains("Sorts incoming mail"));
        assert!(s.next()["error"].is_string());
    }
    let mut s =
        d.start(json!({"project_context":true,"scope":"src","goal":"Explain the entry point"}));
    let frame = s.next();
    let details = frame["details"].as_str().unwrap();
    assert!(details.contains("start_triage()") && !details.contains("Sorts incoming mail"));
    assert!(
        frame["workspace"]
            .as_str()
            .unwrap()
            .contains("start_triage()")
    );
    d.model(&mut s,&json!({"plan":"change", "changes":[{"op":"edit","path":"src/inbox_triage/__main__.py","old":"start_triage","new":"changed"}]}));
    assert!(s.next()["error"].is_string());
}

#[test]
fn project_context_supports_local_plans_and_scoped_hosted_review() {
    let d = project();
    let plan = d.request("", project_draft(&d, "plan", "")).next();
    assert!(
        plan["plan"]
            .as_str()
            .is_some_and(|s| s.contains("README.md")),
        "{plan}"
    );
    let mut ask = project_draft(&d, "ask", "");
    ask["provider"] = json!("copilot");
    ask.as_object_mut().unwrap().remove("port");
    let frame = d.request("", ask.clone()).next();
    assert!(frame["project_reference"].is_string());
    assert!(frame["project_id"].is_string());
    ask["path"] = json!("a.py");
    let rules = d.request("", ask).next();
    assert!(rules["project_reference"].is_null());
    assert!(!rules.to_string().contains("Sorts incoming mail"));
}

#[test]
fn project_context_finds_a_named_symbol_beyond_the_header_and_limits_bytes() {
    let d = project();
    let padding = "# utf8 text 🦀\n".repeat(650);
    d.write("README.md", &format!("Project overview\n{padding}"));
    d.write(
        "src/inbox_triage/sender.py",
        &format!("{padding}def normalize_mailbox(): pass\n{padding}"),
    );
    for n in 0..15 {
        d.write(&format!("extra{n}.py"), &padding);
    }
    d.git(&["add", "README.md", "src", "extra*.py"]);
    d.commit();
    let mut draft = project_draft(&d, "ask", "");
    draft["prompt"] = json!("What does normalize_mailbox do in sender.py?");
    let frame = d.request("", draft.clone()).next();
    let text = frame["preview"].as_str().unwrap();
    assert!(text.contains("def normalize_mailbox") && text.contains("Project overview"));
    let context = text
        .split_once("Project context JSON\n")
        .unwrap()
        .1
        .lines()
        .next()
        .unwrap();
    let files: Vec<Value> = serde_json::from_str(context).unwrap();
    assert!(files.len() <= 6);
    assert!(
        files
            .iter()
            .map(|f| f["text"].as_str().unwrap().len())
            .sum::<usize>()
            <= 24 * 1024
    );
    assert!(
        files
            .iter()
            .all(|f| !f["path"].as_str().unwrap().contains("untracked"))
    );
    draft["prompt"] = json!("Q".repeat(249_000));
    let large = d.request("", draft).next();
    assert!(large["preview"].as_str().unwrap().contains("QQQQQQ"));
}

#[test]
fn failed_activity_can_recheck_without_another_model_call_or_more_approval() {
    let d = Demo::new();
    d.write("Makefile", ".PHONY: test\ntest:\n\t@echo '✗ first.py:2:3: unexpected value'; echo 'a.py:1: assertion failed'; echo '../a.py:1: unsafe'; echo 'credentials.json:1: private'; exit 1\n");
    d.git(&["add", "Makefile"]);
    d.commit();
    d.write("a.py", "NO_SHARE changed on disk\n");
    let mut s = d.start(
        json!({"activity":{"details":true,"actions":true},"task":"test","visual_review":true}),
    );
    s.expect("send");
    d.model(
        &mut s,
        &json!({"plan":"Add files","changes":[
        {"op":"create","path":"first.py","text":"# header\ninvalid\n"},
        {"op":"create","path":"second.py","text":"rejected_token\n"}]}),
    );
    s.expect("select");
    s.send(r#"{"approve":"1"}"#);
    for _ in 0..2 {
        let run = s.expect("run");
        assert!(run.contains("first.py") && !run.contains("second.py"));
        s.send("run");
        let repair = s.next();
        assert_eq!(repair["action"], "send", "{repair}");
        assert_eq!(repair["repair_attempt"], 1);
        assert_eq!(repair["rerun"], true);
        let sharing = repair["sharing"].as_str().unwrap();
        assert!(
            sharing.contains("edits")
                && sharing.contains("output")
                && !sharing.contains("unexpected value")
        );
        assert!(
            !repair["details"]
                .as_str()
                .unwrap()
                .contains("rejected_token")
        );
        let targets = s.locations.last().unwrap().as_array().unwrap();
        assert_eq!(targets.len(), 2, "{targets:?}");
        assert_eq!(targets[0]["path"], "first.py");
        assert_eq!(targets[0]["line"], 2);
        assert!(targets[0]["text"].as_str().unwrap().contains("invalid"));
        assert_eq!(targets[1]["path"], "a.py");
        assert!(targets[1]["text"].as_str().unwrap().contains("count = 1"));
        assert!(!d.root.join("first.py").exists());
        s.send("rerun");
    }
    s.expect("run");
    s.send("apply");
    assert!(s.next()["error"].is_string());
    assert_eq!(
        s.activity
            .iter()
            .filter(|v| v["kind"] == "command" && v["state"] == "running")
            .count(),
        2
    );
    assert!(!d.root.join("first.py").exists());
}

#[test]
fn manual_rerun_without_revisions_revalidates_files_and_never_sends() {
    let d = Demo::new();
    let mut s = d.start(json!({"activity":{"details":true,"actions":true},"task":"test","visual_review":true,"repair":false}));
    s.expect("send");
    d.model(
        &mut s,
        &json!({"plan":"Add","changes":[
        {"op":"create","path":"first.py","text":"new\n"}]}),
    );
    s.expect("select");
    s.send(r#"{"approve":"1"}"#);
    s.expect("run");
    s.send("run");
    s.expect("rerun");
    d.write("first.py", "my edit\n");
    s.send("rerun");
    assert!(s.next()["error"].is_string());
    assert_eq!(
        fs::read_to_string(d.root.join("first.py")).unwrap(),
        "my edit\n"
    );
    assert_eq!(
        s.activity
            .iter()
            .filter(|v| v["kind"] == "model" && v["state"] == "running")
            .count(),
        1
    );
    assert_eq!(
        s.activity
            .iter()
            .filter(|v| v["kind"] == "command" && v["state"] == "running")
            .count(),
        1
    );
}
