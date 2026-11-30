//! Every language pack, held to three things.
//!
//! Each pack that a file can be has, in its `tests` folder:
//!
//! - a sample of the language, named as such a file would be;
//! - `expect.txt`: what a person would say some of its pieces are, one
//!   `role: text` to a line, meaning the first `text` in the sample is
//!   all of that role (`before{{text}}after` picks one by what is
//!   around it). These were written by hand before the pack was first
//!   run, from the language and not from the queries;
//! - `sample.snap`: all of the sample's colors as last accepted, so
//!   that a change to a query or a grammar shows as a difference to
//!   read. `DRIFT_SNAPSHOTS=write cargo test` writes them again.
//!
//! Adding a pack is adding its folder; these find it.
//!
//! They need every pack's grammar built: `make grammars`.

mod common;

use std::fs;
use std::path::{Path, PathBuf};

use common::{languages, role_at, spans_of};
use drift_syntax::{Pack, Role, Span};

/// The packs a file can be in, with a grammar to color it.
fn packs() -> Vec<Pack> {
    languages()
        .packs()
        .offered()
        .into_iter()
        .filter(|pack| pack.grammar.is_some())
        .cloned()
        .collect()
}

/// A pack's sample: the one file in its `tests` folder that is neither
/// the expectations nor a snapshot.
fn sample(pack: &Pack) -> Result<(PathBuf, String), String> {
    let folder = pack.root.join("tests");
    let mut found: Vec<PathBuf> = fs::read_dir(&folder)
        .map_err(|_| format!("{}: it has no tests folder", pack.name))?
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| {
            let name = path
                .file_name()
                .and_then(|name| name.to_str())
                .unwrap_or("");
            name != "expect.txt" && !name.ends_with(".snap") && !name.starts_with('.')
        })
        .collect();
    found.sort();
    match found.as_slice() {
        [one] => {
            let text =
                fs::read_to_string(one).map_err(|error| format!("{}: {error}", pack.name))?;
            Ok((one.clone(), text))
        }
        _ => Err(format!(
            "{}: its tests folder should hold one sample, and holds {}",
            pack.name,
            found.len()
        )),
    }
}

fn role_named(name: &str) -> Option<Role> {
    Role::ALL.iter().copied().find(|role| role.name() == name)
}

/// What the first `needle` in `source` is, if it is all one thing.
///
/// Where the first of something is not the one meant, a needle says
/// which with what is around it: `static int {{greet}}(` is the `greet`
/// in the first `static int greet(`.
fn role_of(spans: &[Span], source: &str, needle: &str) -> Result<Role, String> {
    let (before, target) = match needle.split_once("{{") {
        Some((before, rest)) => match rest.split_once("}}") {
            Some((target, after)) => {
                let around = format!("{before}{target}{after}");
                let at = source
                    .find(&around)
                    .ok_or_else(|| format!("{around:?} is not in the sample"))?;
                (at + before.len(), target)
            }
            None => return Err(format!("{needle:?} opens {{{{ and does not close it")),
        },
        None => (
            source
                .find(needle)
                .ok_or_else(|| format!("{needle:?} is not in the sample"))?,
            needle,
        ),
    };
    let (start, needle) = (before, target);
    let role = role_at(spans, start);
    for offset in start..start + needle.len() {
        let here = role_at(spans, offset);
        if here != role {
            return Err(format!(
                "{needle:?} is not one thing: it starts as {} and {:?} is {}",
                role.name(),
                source[offset..].chars().next().unwrap_or(' '),
                here.name()
            ));
        }
    }
    Ok(role)
}

/// The sample with a line under each colored stretch saying what it is.
fn snapshot(source: &str, spans: &[Span]) -> String {
    let mut out = String::new();
    let mut line_start = 0;
    for line in source.split_inclusive('\n') {
        let text = line.trim_end_matches('\n');
        let line_end = line_start + text.len();
        out.push_str(text);
        out.push('\n');
        for span in spans {
            let (start, end) = (span.start.max(line_start), span.end.min(line_end));
            if start >= end {
                continue;
            }
            // Under the text it marks, counting characters.
            let before = text[..start - line_start].chars().count();
            let width = text[start - line_start..end - line_start].chars().count();
            out.push_str(&" ".repeat(before));
            out.push_str(&"^".repeat(width));
            out.push(' ');
            out.push_str(span.role.name());
            out.push('\n');
        }
        line_start += line.len();
    }
    out
}

#[test]
fn there_is_a_pack_for_every_language_the_plan_names() {
    let names: Vec<String> = packs().into_iter().map(|pack| pack.name).collect();
    for wanted in [
        "python",
        "typescript",
        "tsx",
        "javascript",
        "json",
        "yaml",
        "toml",
        "markdown",
        "bash",
        "swift",
        "rust",
        "go",
        "html",
        "css",
        "dockerfile",
        "c",
        "make",
    ] {
        assert!(
            names.iter().any(|name| name == wanted),
            "there is no {wanted} pack"
        );
    }
}

#[test]
fn every_pack_knows_its_own_sample() {
    let languages = languages();
    let mut wrong = Vec::new();
    for pack in packs() {
        match sample(&pack) {
            Err(why) => wrong.push(why),
            Ok((path, text)) => {
                let found = languages
                    .packs()
                    .detect(Some(Path::new(&path)), &text)
                    .map(|found| found.name.clone());
                if found.as_deref() != Some(pack.name.as_str()) {
                    wrong.push(format!(
                        "{}: its sample {} is taken for {found:?}",
                        pack.name,
                        path.file_name().unwrap().to_string_lossy()
                    ));
                }
            }
        }
    }
    assert!(wrong.is_empty(), "\n{}", wrong.join("\n"));
}

#[test]
fn every_pack_colors_its_sample_as_a_person_would_expect() {
    let mut wrong = Vec::new();
    for pack in packs() {
        let Ok((_, text)) = sample(&pack) else {
            wrong.push(format!("{}: it has no sample", pack.name));
            continue;
        };
        let Ok(expectations) = fs::read_to_string(pack.root.join("tests/expect.txt")) else {
            wrong.push(format!("{}: it has no tests/expect.txt", pack.name));
            continue;
        };
        let spans = spans_of(&pack.name, &text);
        let mut held = 0;
        for line in expectations
            .lines()
            .filter(|line| !line.is_empty() && !line.starts_with("# "))
        {
            let Some((role, needle)) = line.split_once(": ") else {
                wrong.push(format!("{}: {line:?} is not `role: text`", pack.name));
                continue;
            };
            let Some(role) = role_named(role) else {
                wrong.push(format!("{}: there is no role {role:?}", pack.name));
                continue;
            };
            // `\n` in an expectation is those two characters.
            match role_of(&spans, &text, needle) {
                Ok(found) if found == role => held += 1,
                Ok(found) => wrong.push(format!(
                    "{}: {needle:?} should be {} and is {}",
                    pack.name,
                    role.name(),
                    found.name()
                )),
                Err(why) => wrong.push(format!("{}: {why}", pack.name)),
            }
        }
        if held < 5 {
            wrong.push(format!(
                "{}: only {held} expectations hold; a pack needs at least five",
                pack.name
            ));
        }
    }
    assert!(wrong.is_empty(), "\n{}", wrong.join("\n"));
}

#[test]
fn every_pack_colors_its_sample_as_last_accepted() {
    let write = std::env::var("DRIFT_SNAPSHOTS").is_ok_and(|value| value == "write");
    let mut wrong = Vec::new();
    for pack in packs() {
        let Ok((_, text)) = sample(&pack) else {
            wrong.push(format!("{}: it has no sample", pack.name));
            continue;
        };
        let now = snapshot(&text, &spans_of(&pack.name, &text));
        let file = pack.root.join("tests/sample.snap");
        if write {
            fs::write(&file, &now).unwrap();
            continue;
        }
        match fs::read_to_string(&file) {
            Err(_) => wrong.push(format!(
                "{}: it has no tests/sample.snap; read what DRIFT_SNAPSHOTS=write makes before keeping it",
                pack.name
            )),
            Ok(accepted) if accepted != now => {
                let line = accepted
                    .lines()
                    .zip(now.lines())
                    .position(|(a, b)| a != b)
                    .unwrap_or(accepted.lines().count().min(now.lines().count()));
                wrong.push(format!(
                    "{}: its colors differ from tests/sample.snap from line {} on:\n    was: {}\n    now: {}",
                    pack.name,
                    line + 1,
                    accepted.lines().nth(line).unwrap_or("(nothing)"),
                    now.lines().nth(line).unwrap_or("(nothing)")
                ));
            }
            Ok(_) => {}
        }
    }
    assert!(wrong.is_empty(), "\n{}", wrong.join("\n"));
}
