//! Real packages, read where they are installed: nothing here runs
//! unless it is asked to, since no test installs anything. With
//! `DRIFT_PACKAGES_FOLDER` naming a folder whose packages are
//! installed (a virtualenv inside it, or `[dependencies]` in its
//! `.drift/flow.toml`), `cargo test -p drift-flow --test
//! packages_real -- --ignored --nocapture` reads them twice, cold
//! and then from what the first read kept, and prints what each name
//! the folder calls reaches, to be read by eye
//! (docs/flow.md, "Dependencies").

mod common;

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use common::languages;
use drift_flow::{
    Catalogs, Environment, File, Lasting, PackageBounds, Packages, PackagesAsked, Project, Readers,
    read_packages,
};

#[derive(Default)]
struct Store {
    kept: Mutex<HashMap<String, Vec<u8>>>,
}

impl Lasting for Store {
    fn find(&self, keys: &[String]) -> Vec<Option<Vec<u8>>> {
        let kept = self.kept.lock().unwrap();
        keys.iter().map(|key| kept.get(key).cloned()).collect()
    }

    fn keep(&self, entries: Vec<(String, Vec<u8>)>) {
        self.kept.lock().unwrap().extend(entries);
    }
}

fn python_files(top: &Path, folder: &Path, found: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return;
    };
    let mut entries: Vec<PathBuf> = entries.flatten().map(|entry| entry.path()).collect();
    entries.sort();
    for path in entries {
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        if path.is_dir() {
            if !name.starts_with('.') && !path.join("pyvenv.cfg").exists() && name != "tests" {
                python_files(top, &path, found);
            }
        } else if name.ends_with(".py") {
            found.push(path.strip_prefix(top).unwrap().to_path_buf());
        }
    }
}

fn take(folder: &Path, store: Arc<dyn Lasting>) -> (Vec<File>, Packages, f64) {
    let mut languages = languages();
    let (catalogs, _) = Catalogs::load(languages.packs());
    let mut readers = Readers::new(catalogs.clone());
    let mut paths = Vec::new();
    python_files(folder, folder, &mut paths);
    let mut files: Vec<File> = paths
        .iter()
        .filter_map(|path| {
            let text = std::fs::read_to_string(folder.join(path)).ok()?;
            readers.read(&mut languages, &path.to_string_lossy(), &text)
        })
        .collect();
    let listed = std::fs::read_to_string(folder.join(".drift/flow.toml"))
        .ok()
        .and_then(|text| Project::parse(&text).ok())
        .map(|project| project.dependencies().clone())
        .unwrap_or_default();
    let mut readers = Readers::new(catalogs);
    let environment = Environment::default();
    let asked = PackagesAsked {
        folder,
        listed: &listed,
        environment: &environment,
        lock: None,
        live: false,
        bounds: PackageBounds::default(),
        lasting: Some(store),
        left: &drift_flow::Left::default(),
    };
    let started = Instant::now();
    let packages = read_packages(
        &asked,
        &files,
        &mut languages,
        &mut readers,
        &|| true,
        &|_, _, _| {},
    );
    let took = started.elapsed().as_secs_f64();
    packages.apply(&mut files);
    (files, packages, took)
}

#[test]
#[ignore = "reads packages that are installed: say where with DRIFT_PACKAGES_FOLDER"]
fn real_packages_read_by_eye() {
    let Some(folder) = std::env::var_os("DRIFT_PACKAGES_FOLDER") else {
        eprintln!("DRIFT_PACKAGES_FOLDER is not set: nothing is read");
        return;
    };
    let folder = PathBuf::from(folder);
    let store = Arc::new(Store::default());
    let (files, cold, cold_took) = take(&folder, store.clone());
    let cold_bytes: usize = store.kept.lock().unwrap().values().map(Vec::len).sum();
    let summaries: usize = store
        .kept
        .lock()
        .unwrap()
        .iter()
        .filter(|(key, _)| key.starts_with("package-"))
        .map(|(_, kept)| kept.len())
        .sum();
    let (_, warm, warm_took) = take(&folder, store.clone());
    println!(
        "{} files of the folder; packages: cold {cold_took:.2}s ({} files read through), warm \
         {warm_took:.2}s ({} read through); kept {cold_bytes} bytes, of which {summaries} are \
         what packages came to",
        files.len(),
        cold.parsed,
        warm.parsed
    );
    println!("roots: {:?}", cold.roots);
    println!("unknown: {:?}", cold.unknown);
    println!("problems: {:?}", cold.problems);
    println!("\npackage | version | direct | files | cold ms | warm ms | dropped | reaches");
    for package in &cold.packages {
        let again = warm.package(&package.name).map_or(0, |warm| warm.millis);
        println!(
            "{} | {} | {} | {} | {} | {} | {} | {}{}",
            package.name,
            package.version.as_deref().unwrap_or("-"),
            package.direct,
            package.files,
            package.millis,
            again,
            package.dropped,
            package.reaches.join(" "),
            package
                .cut
                .as_deref()
                .map(|cut| format!(" CUT: {cut}"))
                .unwrap_or_default(),
        );
    }
    println!("\nname | calls | effect | certain | via");
    for package in &cold.packages {
        for name in &package.names {
            if name.effects.is_empty() {
                println!(
                    "{} | {} | {} | |",
                    name.name,
                    name.calls,
                    if name.unresolved {
                        "(not found)"
                    } else {
                        "(nothing)"
                    }
                );
            }
            for effect in &name.effects {
                println!(
                    "{} | {} | {} | {} | {}",
                    name.name, name.calls, effect.effect, effect.certain, effect.via
                );
            }
        }
    }
    if std::env::var_os("DRIFT_PACKAGES_CHAINS").is_some() {
        for package in &cold.packages {
            for name in &package.names {
                for effect in &name.effects {
                    println!("\n{}: {}", name.name, effect.effect);
                    for line in &effect.chain {
                        println!("  {line}");
                    }
                }
            }
        }
    }
    let mut by: std::collections::BTreeMap<(String, &str, bool, bool), usize> = Default::default();
    for file in &files {
        for site in &file.facts.effects {
            *by.entry((
                site.effect.clone(),
                site.origin.word(),
                site.sure,
                site.certain,
            ))
            .or_default() += 1;
        }
    }
    println!("\neffect | origin | sure | certain | sites");
    for ((effect, origin, sure, certain), count) in &by {
        println!("{effect} | {origin} | {sure} | {certain} | {count}");
    }
    if std::env::var_os("DRIFT_PACKAGES_SITES").is_some() {
        for file in &files {
            for site in &file.facts.effects {
                if site.origin.word() != "table" {
                    println!(
                        "{}:{} {} {}.{} sure={} certain={} | {}",
                        file.path,
                        site.at.line + 1,
                        site.effect,
                        site.module,
                        site.name,
                        site.sure,
                        site.certain,
                        site.text
                    );
                }
            }
        }
    }
    println!("\nlock: {} bytes", cold.lock(None).written().len());
    assert_eq!(warm.parsed, 0);
}
