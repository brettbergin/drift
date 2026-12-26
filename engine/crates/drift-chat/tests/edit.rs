//! A disposable SDK exercises the actual helper without provider access.
use serde_json::{Value, json};
use std::{
    fs,
    io::{BufRead as _, BufReader, Write as _},
    process::{Command, Stdio},
};

#[test]
fn review_selected_hunks_and_check_the_combined_result() {
    if ![
        "/opt/homebrew/bin/node",
        "/usr/local/bin/node",
        "/usr/bin/node",
        "/bin/node",
    ]
    .iter()
    .any(|p| std::path::Path::new(p).is_file())
    {
        return;
    }
    let temp = drift_gate::seal::Private::new().unwrap();
    let marker = temp.file("local", b"").unwrap();
    let root = marker.parent().unwrap();
    let command = |binary: &str| {
        let mut cmd = Command::new(binary);
        cmd.current_dir(root)
            .env_clear()
            .env("HOME", root)
            .env("LOCALAPPDATA", root.join(".config"))
            .env("PATH", std::env::var_os("PATH").unwrap())
            .env("GIT_CONFIG_NOSYSTEM", "1");
        cmd
    };
    let git = |args: &[&str]| assert!(command("git").args(args).status().unwrap().success());
    git(&["init", "-q"]);
    fs::create_dir(root.join(".drift")).unwrap();
    fs::write(
        root.join(".drift/flow.toml"),
        "[[require]]\nname='logging'\ncapability='logging'\nonly_in=['lib.py']\n",
    )
    .unwrap();
    for path in ["one.py", "two.py", "lib.py"] {
        fs::write(root.join(path), "pass\nz=0\n").unwrap();
    }
    git(&["add", "."]);
    let commit = || {
        git(&[
            "-c",
            "user.name=Test",
            "-c",
            "user.email=test@example.invalid",
            "commit",
            "-qam",
            "change",
        ])
    };
    commit();
    let checkout = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let sdk = root.join(".local/share/drift/copilot/node_modules/@github/copilot-sdk");
    fs::create_dir_all(sdk.join("dist")).unwrap();
    fs::write(
        sdk.join("package.json"),
        r#"{"version":"1.0.34","type":"module"}"#,
    )
    .unwrap();
    fs::write(
        sdk.join("dist/index.js"),
        r#"
    export class CopilotClient {
       async start(){} async stop(){}
       async getAuthStatus(){return {isAuthenticated:true,authType:"user"}}
       async listModels(){return [{id:"fixture"}]}
       async createSession(){
          const events={};
          const content=JSON.stringify([
             {path:"one.py",old:"pass",new:"x=1"},
             {path:"one.py",old:"z=0",new:"print(2)"},
             {path:"two.py",old:"pass",new:"y=3"}
          ]);
          return {on(n,f){events[n]=f},async sendAndWait({prompt}){
            const text=prompt.includes("agent-repair") && prompt.includes("Repair request") ? content.replace("print(2)","z=2") : content;
            events["assistant.message_delta"]({data:{deltaContent:text}});
            if (prompt.includes("agent-interrupt")) return undefined; return {data:{content:text}};
          }};
       }
    }"#,
    )
    .unwrap();
    for action in [
        "agent-reject",
        "agent-stop",
        "agent-interrupt",
        "agent-check-fail",
        "agent-repair",
        "agent-repeat",
        "agent-stale",
        "reject",
        "partial",
        "block",
        "stale",
    ] {
        fs::write(root.join("two.py"), "pass\nz=0\n").unwrap();
        let profile = root.join(".config/drift/agent.toml");
        fs::create_dir_all(profile.parent().unwrap()).unwrap();
        fs::write(&profile, "").unwrap();
        let agent = action.starts_with("agent-");
        let mut process = command(env!("CARGO_BIN_EXE_drift-chat"))
            .env("TMPDIR", std::env::temp_dir())
            // The same of Windows, and what its programs do not start without.
            .env("TEMP", std::env::temp_dir())
            .envs(std::env::var_os("SystemRoot").map(|root| ("SystemRoot", root)))
            .env("DRIFT_PACKS", checkout.join("packs"))
            .env("DRIFT_GRAMMARS", checkout.join("build/grammars"))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut input = process.stdin.take().unwrap();
        let mut read = BufReader::new(process.stdout.take().unwrap());
        let next = |reader: &mut BufReader<_>| {
            let mut line = String::new();
            reader.read_line(&mut line).unwrap();
            serde_json::from_str::<Value>(&line).unwrap()
        };
        writeln!(input,"{}",json!({"mode":if agent{"agent"}else{"edit"},"provider":"copilot","model":"fixture","path":"one.py, two.py","include_source":true,"prompt":action})).unwrap();
        let preview = next(&mut read);
        assert!(preview["preview"].is_string(), "{preview}");
        if agent {
            assert!(preview["preview"].as_str().unwrap().contains("1. one.py"));
            assert!(preview["preview"].as_str().unwrap().contains("drift check"));
            assert!(preview["preview"].as_str().unwrap().contains("permission"));
        }
        writeln!(input, "send").unwrap();
        let reply = next(&mut read);
        if action == "agent-interrupt" {
            assert!(reply["error"].is_string() && reply["review"].is_null());
            assert!(!process.wait().unwrap().success());
            continue;
        }
        assert!(
            reply["review"]
                .as_str()
                .is_some_and(|v| v.contains("one.py")
                    && v.contains("two.py")
                    && v.contains("+ x=1")),
            "{reply}"
        );
        if action == "agent-check-fail" {
            fs::write(&profile, "check='deny'\n").unwrap();
            writeln!(input, "{}", json!({"approve":"1"})).unwrap();
            let answer = next(&mut read);
            assert!(answer["error"].is_string() && answer["edits"].is_null());
        } else if ["agent-repair", "agent-repeat", "agent-stop"].contains(&action) {
            writeln!(input, "{}", json!({"approve":"F1 F2"})).unwrap();
            let repair = next(&mut read);
            assert!(
                repair["preview"]
                    .as_str()
                    .is_some_and(|s| s.contains("Repair request") && s.contains("logging")),
                "{repair}"
            );
            assert!(
                repair["preview"]
                    .as_str()
                    .unwrap()
                    .contains("Approved alternatives"),
                "{repair}"
            );
            if action == "agent-stop" {
                writeln!(input, "stop").unwrap();
            } else {
                writeln!(input, "send").unwrap();
                let reply = next(&mut read);
                if action == "agent-repeat" {
                    assert!(reply["error"].is_string() && reply["review"].is_null());
                } else {
                    assert!(reply["review"].as_str().unwrap().contains("z=2"));
                    writeln!(input, "{}", json!({"approve":"F1 F2"})).unwrap();
                    assert!(next(&mut read)["checked"].is_string());
                    writeln!(input, "apply").unwrap();
                    let result = next(&mut read);
                    assert_eq!(result["edits"][0]["after"], "x=1\nz=2\n", "{result}");
                }
            }
        } else if action.ends_with("reject") {
            writeln!(input, "stop").unwrap();
        } else {
            writeln!(
                input,
                "{}",
                json!({"approve": if action=="block" {"F1 F2"} else {"1 F2"}})
            )
            .unwrap();
            let report = next(&mut read);
            if action == "block" {
                assert!(
                    report["error"].is_string() && report.to_string().contains("logging"),
                    "{report}"
                );
            } else {
                assert!(report["checked"].is_string(), "{report}");
                if action.ends_with("stale") {
                    fs::write(root.join("two.py"), "local\n").unwrap();
                }
                writeln!(input, "apply").unwrap();
                let result = next(&mut read);
                if action == "partial" {
                    assert_eq!(result["edits"][0]["after"], "x=1\nz=0\n", "{result}");
                    assert_eq!(result["edits"][1]["after"], "y=3\nz=0\n");
                } else {
                    assert!(result["error"].is_string() && result["edits"].is_null());
                }
            }
        }
        drop(input);
        assert_eq!(
            process.wait().unwrap().success(),
            action == "partial" || action == "agent-repair"
        );
        assert_eq!(
            fs::read_to_string(root.join("one.py")).unwrap(),
            "pass\nz=0\n"
        );
    }
}
