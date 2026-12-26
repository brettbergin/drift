//! Explicit entry points, separate from the gate's ordinary check modes.
use crate::{EXIT_BAD, EXIT_BLOCKED, EXIT_CLEAN, breaks::Status, capabilities, check, init, seal};
use serde_json::{Value, json};
use std::{env, fs, io, path::Path};

const REPO: &str = "brettbergin/drift";
const ABSENT: &str = "absent";
const MARKER: &str = "flow.toml present";
const AMBIGUOUS: &str = "ambiguous";

const SIDECARS: &str = "settings only";

fn project(root: &Path) -> &'static str {
    let dir = root.join(".drift");
    match fs::symlink_metadata(&dir) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return ABSENT,
        Ok(meta) if meta.is_dir() => (),
        _ => return AMBIGUOUS,
    }
    match fs::symlink_metadata(dir.join("flow.toml")) {
        Ok(meta) if meta.is_file() => return MARKER,
        Err(e) if e.kind() == io::ErrorKind::NotFound => (),
        _ => return AMBIGUOUS,
    }
    // Drift's editors may have written settings before a first rule.
    let Ok(entries) = fs::read_dir(dir) else {
        return AMBIGUOUS;
    };
    let mut state = AMBIGUOUS;
    for entry in entries {
        let Ok(entry) = entry else { return AMBIGUOUS };
        if !entry.file_type().is_ok_and(|m| m.is_file())
            || !matches!(
                entry.file_name().to_str(),
                Some(
                    "accepted.toml"
                        | "effects.lock"
                        | "flow-reviews.toml"
                        | "servers.toml"
                        | "agent.toml"
                        | "owners"
                        | "seal"
                )
            )
        {
            return AMBIGUOUS;
        }
        state = SIDECARS;
    }
    state
}

pub(crate) fn guard_init(root: &Path) -> Result<(), String> {
    if project(root) == AMBIGUOUS {
        return Err("Ambiguous .drift folder. Check ownership and links before setup. Run drift check --identity or try drift check --demo in isolation.".into());
    }
    Ok(())
}

fn trial(checker: &str) -> Result<Value, String> {
    let temp = seal::Private::new()?;
    temp.file(
        "settings.py",
        b"import os\n\ndef read(key):\n    return os.getenv(key)\n",
    )?;
    temp.file("legacy.py", b"import os\nlegacy = os.getenv(\"LEGACY\")\n")?;
    let options = init::Options {
        path: Some(temp.root().to_owned()),
        json: true,
        capabilities: vec![("config".into(), vec!["settings.py::read".into()])],
        ..Default::default()
    };
    if init::run_init(&options, false, &mut io::empty(), &mut Vec::new())? != EXIT_CLEAN {
        return Err("Could not establish the sample rule.".into());
    }
    let verify = || {
        let report = check::run(&check::Options {
            path: options.path.clone(),
            ..Default::default()
        })
        .map_err(|e| e.0)?
        .0;
        if report.truncated || !report.problems.is_empty() {
            return Err(
                "The trial scan was incomplete. Check the installed packs and grammars.".to_owned(),
            );
        }
        Ok(report)
    };
    let original = verify()?;
    temp.file("feature.py", b"import os\nregion = os.getenv(\"REGION\")\n")?;
    let refused = verify()?;
    let violation = refused.breaks.iter().find(|b| {
        b.status == Status::Blocking && b.file == "feature.py" && b.line == 2
            && b.only_here.as_ref().is_some_and(|h| h.calls == "config")
    }).ok_or("The sample configuration rule did not catch the new call. Check the Python pack and grammar.")?;
    temp.file(
        "feature.py",
        b"from settings import read\nregion = read(\"REGION\")\n",
    )?;
    let fixed = verify()?;
    let verdicts = [original.exit, refused.exit, fixed.exit];
    if verdicts != [EXIT_CLEAN, EXIT_BLOCKED, EXIT_CLEAN] {
        return Err(format!(
            "Unexpected trial results {verdicts:?}. Expected pass, refusal, pass."
        ));
    }
    Ok(json!({"verdicts":verdicts,"message":format!(
        "1. Passed. New configuration reads must use settings.read. The existing legacy.py call can stay.\n2. Refused feature.py:2, os.getenv(\"REGION\"). {}\n3. Passed after importing read from settings and using read(\"REGION\").\nTry {checker} check --start in your project for a rule preview.",violation.said)}))
}

// Only print commands with unquoted, shell-safe arguments. A suggestion is
// for inspection, never authority to choose a project's convention.
fn simple(s: &str) -> bool {
    !s.is_empty()
        && !s.starts_with(['-', '/'])
        && !s.split('/').any(|part| part == "..")
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._-/:".contains(&b))
}

fn start(root: &Path, state: &str, checker: &str) -> Result<Value, String> {
    guard_init(root)?;
    if state == MARKER {
        return Ok(
            json!({"message":format!("Found .drift/flow.toml. Confirm its owner and run {checker} check to inspect the existing rules.")}),
        );
    }
    let scan = capabilities::first_scan(root.to_owned())?;
    if scan["cancelled"] == true
        || scan["truncated"] == true
        || scan["problems"].as_array().is_some_and(|p| !p.is_empty())
    {
        return Err("The scan was incomplete. Run drift capabilities to review the warnings before choosing a rule.".into());
    }
    let files = &scan["files"];
    let source = if scan["indexed"] == true {
        " in the Git index"
    } else {
        " in this folder"
    };
    for cap in scan["capabilities"].as_array().into_iter().flatten() {
        let name = cap["name"].as_str().unwrap_or_default();
        let ways = cap["ways_sure"].as_u64().unwrap_or_default();
        if ways < 2 || !simple(name) || cap["quiet"] == true || cap["folder"] == true {
            continue;
        }
        let candidate = cap["groups"]
            .as_array()
            .into_iter()
            .flatten()
            .flat_map(|g| g["ways"].as_array().into_iter().flatten())
            .filter(|w| w["sure"] == true)
            .filter_map(|w| w["place"].as_str())
            .find(|p| p.contains("::") && simple(p));
        if let Some(place) = candidate {
            let choice = format!("{name}={place}");
            let args = ["gate", "init", "--capability", &choice, "--dry-run"];
            let preview = format!("{checker} {}", args.join(" "));
            return Ok(
                json!({"files":files,"capability":name,"ways":ways,"place":place,"preview":preview,"preview_args":args,
                "message":format!("Scanned {files} files{source}. Found {ways} ways to handle {name}.\nPreview requiring new uses to go through {place}:\n  {preview}\nCompare alternatives with {checker} capabilities. Review existing exceptions before adopting a rule.")}),
            );
        }
    }
    Ok(
        json!({"files":files,"preview":null,"message":format!("Scanned {files} files{source}. No clear shared helper to suggest. Explore with {checker} capabilities or try {checker} check --demo.")}),
    )
}

fn run(flag: &str) -> Result<Value, String> {
    // Use the binary that was actually invoked, even on machines where
    // another program owns "drift" on PATH.
    let exe = env::current_exe().map_err(|e| e.to_string())?;
    let path = exe
        .to_str()
        .filter(|p| !p.chars().any(char::is_control))
        .ok_or("Use a checker path that can be displayed safely.")?;
    // What is said is pasted into a shell: on Windows that is PowerShell,
    // which runs a quoted path only after `&`.
    let checker = if cfg!(windows) {
        format!("& '{}'", path.replace('\'', "''"))
    } else {
        crate::install::quoted(path)
    };
    if flag == "--demo" {
        return trial(&checker);
    }
    let root = check::folder_of(&check::Options::default()).map_err(|e| e.0)?;
    let state = project(&root);
    if flag == "--start" {
        return start(&root, state, &checker);
    }
    let warning = if state == AMBIGUOUS {
        " Stop and confirm ownership before setup."
    } else {
        ""
    };
    Ok(
        json!({"repository":REPO,"executable":exe,"folder":root.to_string_lossy(),"project":state,
        "message":format!("https://github.com/{REPO}  v{}\nExecutable: {}\nProject: {}\n.drift: {state} (filename check only, no signature verification).{warning}",drift_kernel::version(),exe.display(),root.display())}),
    )
}

pub(crate) fn dispatch(args: &[String]) -> Option<i32> {
    let mut flags = args.iter().map(String::as_str).filter(|a| *a != "--json");
    let flag = flags.next()?;
    if !matches!(flag, "--start" | "--demo" | "--identity") {
        return None;
    }
    if flags.next().is_some() || args.len() > 2 {
        eprintln!("drift check: use {flag} alone or with --json");
        return Some(EXIT_BAD);
    }
    let (mut result, status) = match run(flag) {
        Ok(value) => (value, EXIT_CLEAN),
        Err(why) => (json!({"error":why}), EXIT_BAD),
    };
    if args.len() == 2 {
        result["schema"] = json!(1);
        result["drift"] = json!(drift_kernel::version());
        println!("{result}");
    } else if status == EXIT_CLEAN {
        println!("{}", result["message"].as_str().unwrap_or_default());
    } else {
        eprintln!(
            "drift check: {}",
            result["error"].as_str().unwrap_or_default()
        );
    }
    Some(status)
}
