//! A single, explicitly requested section of a repository instruction file.
use std::fmt::Write as _;
use std::fs;
use std::io::Write as _;
use std::path::Path;

use serde_json::Value;

use crate::{agent, git::Repo, sha256};

const START: &str = "<!-- drift:begin ";
const END: &str = "<!-- drift:end -->";
const CONFLICT: &str = "review the edited or ambiguous drift section before refreshing";
const READ: &str = "expected a regular, unlinked UTF-8 instruction file";
const USAGE: &str = "drift agent guide --revision COMMIT --path FILE --target AGENTS.md|CLAUDE.md [--check|--write]";

// Repository text stays quoted on one line. In particular, no policy
// field can close a code span or become a new section marker.
fn data(value: &Value) -> String {
    value
        .to_string()
        .replace('<', "\\u003c")
        .replace('>', "\\u003e")
        .replace('`', "\\u0060")
}

fn section(answer: &Value) -> String {
    let mut body = format!(
        "## Drift guidance for `{}`\n\nPolicy revision `{}`\n\n",
        data(&answer["path"]),
        answer["policy"].as_str().unwrap_or_default()
    );
    let rules = answer["rules"].as_array().expect("inspection rules");
    if rules.is_empty() {
        body.push_str("No explicit standard applies to this path.\n");
    }
    for rule in rules {
        let _ = write!(body, "- `{}`", data(&rule["name"]));
        for (key, label) in [
            ("capability", "use"),
            ("calls", "calls"),
            ("only_in", "only in"),
            ("from", "from"),
            ("to", "to"),
            ("through", "through"),
            ("secure", "validator"),
        ] {
            let item = &rule[key];
            if !item.is_null() && item != "" && !item.as_array().is_some_and(Vec::is_empty) {
                let _ = write!(body, " {label} `{}`", data(item));
            }
        }
        if rule["no_unrecorded"] == true {
            body.push_str(" (record packages before use)");
        }
        body.push('\n');
        for example in rule["examples"].as_array().into_iter().flatten() {
            if example["available"] == true {
                let _ = writeln!(body, "  - See `{}`", data(&example["path"]));
            }
        }
    }
    if answer["analysis"] == "incomplete" {
        body.push_str("\nAnalysis is incomplete. Review coverage before changing this file.\n");
    }
    body.push_str("\nRun `drift check` locally and `drift check --staged` before committing.\n");
    format!("{START}{} -->\n{body}{END}\n", sha256::hex(body.as_bytes()))
}

fn merge(old: &str, block: &str) -> Result<String, &'static str> {
    if !old.contains("<!-- drift:") {
        let gap = if old.is_empty() || old.ends_with('\n') {
            ""
        } else {
            "\n"
        };
        return Ok(format!("{old}{gap}{block}"));
    }
    if old.matches("<!-- drift:").count() != 2 {
        return Err(CONFLICT);
    }
    let (prefix, rest) = old.split_once(START).ok_or(CONFLICT)?;
    let (digest, rest) = rest.split_once(" -->\n").ok_or(CONFLICT)?;
    let (body, suffix) = rest.split_once(END).ok_or(CONFLICT)?;
    if digest != sha256::hex(body.as_bytes())
        || (!prefix.is_empty() && !prefix.ends_with('\n'))
        || !(suffix.is_empty() || suffix.starts_with('\n') || suffix.starts_with("\r\n"))
    {
        return Err(CONFLICT);
    }
    Ok(format!("{prefix}{}{suffix}", block.trim_end_matches('\n')))
}

fn read(path: &Path) -> Result<Option<String>, &'static str> {
    let metadata = match fs::symlink_metadata(path) {
        Ok(m) => m,
        Err(why) if why.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(_) => return Err(READ),
    };
    if !metadata.is_file() || metadata.len() > 4 * 1024 * 1024 {
        return Err(READ);
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt as _;
        if metadata.nlink() != 1 {
            return Err(READ);
        }
    }
    fs::read_to_string(path).map(Some).map_err(|_| READ)
}

fn run(args: &[String]) -> Result<i32, &'static str> {
    let [rev, revision, source, path, to, name, options @ ..] = args else {
        return Err(USAGE);
    };
    if rev != "--revision"
        || source != "--path"
        || to != "--target"
        || !matches!(name.as_str(), "AGENTS.md" | "CLAUDE.md")
    {
        return Err(USAGE);
    }
    let mode = match options {
        [] => "preview",
        [one] if matches!(one.as_str(), "--check" | "--write") => one,
        _ => return Err(USAGE),
    };
    let repo = Repo::discover(Path::new(".")).ok_or("no_repository")?;
    let file = repo.root().join(name);
    let before = read(&file)?;
    let evidence = agent::inspect(&repo, revision, path)?;
    let after = merge(before.as_deref().unwrap_or_default(), &section(&evidence))?;
    let same = before.as_ref() == Some(&after);
    if mode == "preview" {
        print!("{after}");
    }
    if mode == "--check" && !same {
        return Ok(crate::EXIT_BLOCKED);
    }
    if mode == "--write" && !same {
        let operation = crate::permissions::Operation {
            action: crate::permissions::Action::Edit,
            path: name,
            revision,
            proposed: after.as_bytes(),
        };
        crate::permissions::execute(
            repo.root(),
            &crate::permissions::personal()?,
            &operation,
            None,
            || {
                if read(&file)? != before || repo.commit_of("HEAD").as_ref() != Ok(revision) {
                    return Err("instructions or revision changed during the preview");
                }
                if before.is_some() {
                    drift_buffer::file::replace_existing(&file, after.as_bytes())
                } else {
                    fs::File::create_new(&file).and_then(|mut f| {
                        f.write_all(after.as_bytes())?;
                        f.sync_all()
                    })
                }
                .map_err(|_| "could not write the instructions")
            },
        )??;
    }
    Ok(crate::EXIT_CLEAN)
}

pub(crate) fn main(args: &[String]) -> i32 {
    match run(args) {
        Ok(code) => code,
        Err(why) => {
            eprintln!("drift agent guide: {why}");
            crate::EXIT_BAD
        }
    }
}
