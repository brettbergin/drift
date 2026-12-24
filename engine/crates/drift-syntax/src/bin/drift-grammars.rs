//! Builds the tree-sitter grammar of every language pack.
//!
//!     drift-grammars <packs folder> <output folder>
//!
//! For each pack whose `language.toml` has a `[grammar]`, fetches exactly
//! the commit it pins, compiles `src/parser.c` (and `src/scanner.c` when
//! there is one) into `<output>/<pack>.dylib` (`.so` on Linux), and notes
//! beside it what it was built from. A grammar already built from the
//! same commit, for the same macOS, is left alone, so a second run does
//! nothing. On the Mac each is built for `MACOSX_DEPLOYMENT_TARGET`, which
//! `make grammars` sets to the macOS the app is for.
//!
//! The sources stay under `<output>/src`, one checkout per commit.
//! Needs `git` and a C compiler (`cc`, or `$CC`).

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

use drift_syntax::{Grammar, Pack, Packs};

fn main() -> ExitCode {
    let arguments: Vec<String> = env::args().skip(1).collect();
    let [packs, out] = arguments.as_slice() else {
        eprintln!("usage: drift-grammars <packs folder> <output folder>");
        return ExitCode::from(64);
    };
    let out = PathBuf::from(out);
    let (packs, problems) = Packs::load(Path::new(packs), &out);
    for problem in &problems {
        eprintln!("drift-grammars: {problem}");
    }
    let mut failed = !problems.is_empty();
    for pack in packs.all() {
        let Some(grammar) = &pack.grammar else {
            continue;
        };
        match build(&packs, pack, grammar, &out) {
            Ok(true) => println!("built the {} grammar", pack.name),
            Ok(false) => {}
            Err(why) => {
                eprintln!("drift-grammars: {}: {why}", pack.name);
                failed = true;
            }
        }
    }
    if failed {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    }
}

/// Runs a program and says why if it fails.
fn run(command: &mut Command) -> Result<String, String> {
    let program = command.get_program().to_string_lossy().into_owned();
    let output = command
        .output()
        .map_err(|error| format!("cannot run {program}: {error}"))?;
    if output.status.success() {
        Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
    } else {
        let said = String::from_utf8_lossy(&output.stderr);
        Err(format!(
            "{program} failed: {}",
            said.lines().last().unwrap_or("no reason given")
        ))
    }
}

/// The source of `grammar` at its pinned commit, fetched if it is not
/// here yet.
fn checkout(grammar: &Grammar, out: &Path) -> Result<PathBuf, String> {
    if grammar.rev.len() != 40 || !grammar.rev.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err(format!(
            "rev must be a whole commit id (40 hex digits), not \"{}\"",
            grammar.rev
        ));
    }
    let repository = grammar
        .source
        .trim_end_matches('/')
        .rsplit('/')
        .next()
        .unwrap_or("grammar");
    let folder = out
        .join("src")
        .join(format!("{repository}-{}", &grammar.rev[..12]));
    let fetched = folder.join(".fetched");
    if fetched.exists() {
        return Ok(folder);
    }
    let _ = fs::remove_dir_all(&folder);
    fs::create_dir_all(&folder)
        .map_err(|error| format!("cannot make {}: {error}", folder.display()))?;
    let git = |arguments: &[&str]| run(Command::new("git").arg("-C").arg(&folder).args(arguments));
    git(&["init", "--quiet"])?;
    git(&[
        "fetch",
        "--quiet",
        "--depth",
        "1",
        &grammar.source,
        &grammar.rev,
    ])?;
    git(&["checkout", "--quiet", "FETCH_HEAD"])?;
    // What was asked for is what is here, or nothing is built from it.
    let head = git(&["rev-parse", "HEAD"])?;
    if head != grammar.rev {
        return Err(format!("asked for {} and got {head}", grammar.rev));
    }
    fs::write(&fetched, "").map_err(|error| error.to_string())?;
    Ok(folder)
}

/// The oldest macOS a grammar is built for: `MACOSX_DEPLOYMENT_TARGET`,
/// which the Makefile sets from Package.swift (Scripts/macos-target.sh),
/// so the grammars run wherever the app does. None elsewhere, and when
/// it is not set, which leaves it to the compiler.
fn deployment_target() -> Option<String> {
    if !cfg!(target_os = "macos") {
        return None;
    }
    env::var("MACOSX_DEPLOYMENT_TARGET")
        .ok()
        .filter(|target| !target.trim().is_empty())
}

/// What a grammar is built from, written beside it: one that says
/// anything else is built again.
fn stamp(grammar: &Grammar, target: Option<&str>) -> String {
    format!(
        "{} {} {} {} macos={} v2\n",
        grammar.source,
        grammar.rev,
        grammar.path,
        grammar.symbol,
        target.unwrap_or("default")
    )
}

/// Builds `pack`'s grammar unless it is built already. Ok(true) if it
/// built something.
fn build(packs: &Packs, pack: &Pack, grammar: &Grammar, out: &Path) -> Result<bool, String> {
    let windows = env::var_os("DRIFT_WINDOWS_CC").is_some();
    let mut library = packs.grammar_file(pack);
    if windows {
        library.set_extension("dll");
    }
    let stamp_file = out.join(format!("{}.built", pack.name));
    let target = if windows { None } else { deployment_target() };
    let stamp = stamp(grammar, target.as_deref());
    if library.exists() && fs::read_to_string(&stamp_file).is_ok_and(|built| built == stamp) {
        return Ok(false);
    }

    let cache = if windows {
        out.parent().unwrap_or(out).join("grammars")
    } else {
        out.to_owned()
    };
    let source = checkout(grammar, &cache)?.join(&grammar.path).join("src");
    let parser = source.join("parser.c");
    if !parser.exists() {
        return Err(format!("there is no {}", parser.display()));
    }
    if source.join("scanner.cc").exists() {
        return Err("its scanner is C++, which this does not build".to_string());
    }
    let scanner = source.join("scanner.c");

    let compiler = env::var("DRIFT_WINDOWS_CC")
        .or_else(|_| env::var("CC"))
        .unwrap_or_else(|_| "cc".to_string());
    let unfinished = out.join(format!(
        "{}.building{}",
        pack.name,
        if windows { ".dll" } else { "" }
    ));
    let mut compile = Command::new(compiler);
    compile.args(["-shared", "-O2", "-std=c11", "-w"]);
    if windows {
        compile.arg("-Wl,--export-all-symbols");
    } else {
        compile.arg("-fPIC");
    }
    if let Some(target) = &target {
        compile.arg(format!("-mmacosx-version-min={target}"));
    }
    compile.arg("-I").arg(&source).arg(&parser);
    if scanner.exists() {
        compile.arg(&scanner);
    }
    compile.arg("-o").arg(&unfinished);
    run(&mut compile)?;
    fs::rename(&unfinished, &library).map_err(|error| error.to_string())?;
    fs::write(&stamp_file, stamp).map_err(|error| error.to_string())?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn grammar() -> Grammar {
        Grammar {
            source: "https://github.com/tree-sitter/tree-sitter-json".to_string(),
            rev: "0123456789abcdef0123456789abcdef01234567".to_string(),
            path: String::new(),
            symbol: "tree_sitter_json".to_string(),
        }
    }

    #[test]
    fn a_grammar_built_for_another_macos_is_built_again() {
        let grammar = grammar();
        assert_eq!(stamp(&grammar, Some("14.0")), stamp(&grammar, Some("14.0")));
        assert_ne!(stamp(&grammar, Some("14.0")), stamp(&grammar, Some("15.0")));
        assert_ne!(stamp(&grammar, Some("14.0")), stamp(&grammar, None));
    }
}
