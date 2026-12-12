//! An environment read inside a package is configuration only where
//! the package hands what it read out of the name the folder calls
//! (docs/flow.md, "Dependencies", "Handed out"). A debug switch the
//! package reads for itself (go-md2man's `MD2MAN_DEBUG`, semver's
//! `NODE_DEBUG`) is said, not certainly, and never holds; a getter
//! that hands the value back, or a settings object that stores it in
//! what it gives back, is configuration as before. The folder's own
//! read of the environment is untouched. The packages are
//! `tests/apps/env_handed`, read as text and never run.

mod common;

use std::path::PathBuf;

use common::{languages, root, under};
use drift_flow::{
    Bounds, Breaks, Capabilities, Catalogs, EffectSite, Environment, File, Holding, Left, Lock,
    Origin, PackageBounds, Packages, PackagesAsked, Project, Readers, Requirement,
    check_capabilities, read_packages,
};

fn fixture(language: &str) -> PathBuf {
    root()
        .join("engine/crates/drift-flow/tests/apps/env_handed")
        .join(language)
        .join("app")
}

fn take(language: &str, extension: &str) -> (Vec<File>, Packages) {
    take_with(language, extension, None)
}

fn take_with(language: &str, extension: &str, lock: Option<&Lock>) -> (Vec<File>, Packages) {
    let folder = fixture(language);
    let mut languages = languages();
    let (catalogs, problems) = Catalogs::load(languages.packs());
    assert!(problems.is_empty(), "{problems:?}");
    let mut readers = Readers::new(catalogs);
    let mut files: Vec<File> = under(&folder)
        .iter()
        .filter(|(path, _)| {
            path.ends_with(extension)
                && !path.contains("node_modules")
                && !path.starts_with("vendor/")
        })
        .map(|(path, text)| readers.read(&mut languages, path, text).expect("read"))
        .collect();
    let listed = std::fs::read_to_string(folder.join(".drift/flow.toml"))
        .ok()
        .map(|text| Project::parse(&text).expect("rules").dependencies().clone())
        .unwrap_or_default();
    let environment = Environment::default();
    let asked = PackagesAsked {
        folder: &folder,
        listed: &listed,
        environment: &environment,
        lock,
        live: false,
        bounds: PackageBounds::default(),
        lasting: None,
        left: &drift_flow::Left::default(),
    };
    let packages = read_packages(
        &asked,
        &files,
        &mut languages,
        &mut readers,
        &|| true,
        &|_, _, _| {},
    );
    packages.apply(&mut files);
    (files, packages)
}

/// What each name reaches of the environment, a line each.
fn told(packages: &Packages) -> Vec<String> {
    let mut lines = Vec::new();
    for package in &packages.packages {
        for name in &package.names {
            for effect in name.effects.iter().filter(|effect| effect.effect == "env") {
                lines.push(format!(
                    "{}: {}{}",
                    name.name,
                    if effect.certain {
                        "certain"
                    } else {
                        "not certain"
                    },
                    if effect.inside {
                        ", used inside, not handed out"
                    } else {
                        ""
                    }
                ));
            }
        }
    }
    lines
}

/// The environment sites of the app's file `path`, with whether each
/// holds, or would once a person confirmed what drift read of its
/// package (what is read inside never would).
fn sites(files: &[File], path: &str) -> Vec<String> {
    let file = files
        .iter()
        .find(|file| file.path == path)
        .unwrap_or_else(|| panic!("{path}"));
    file.facts
        .effects
        .iter()
        .filter(|site| site.effect == "env")
        .map(|site| {
            format!(
                "{}: {}.{} {}{}{}",
                site.at.line + 1,
                site.module,
                site.name,
                site.origin.word(),
                if site.holds() {
                    " holds"
                } else if site.awaits_confirmation() {
                    " once confirmed"
                } else {
                    ""
                },
                if site.inside { " (inside)" } else { "" },
            )
        })
        .collect()
}

#[test]
fn a_python_package_s_own_debug_switch_is_not_configuration() {
    let (files, packages) = take("python", ".py");
    assert_eq!(packages.problems, Vec::<String>::new());
    assert_eq!(
        told(&packages),
        vec![
            "envpkg.Settings: certain",
            "envpkg.render: not certain, used inside, not handed out",
            "envpkg.run: not certain, used inside, not handed out",
            "envpkg.secret: certain",
            "envpkg.token: certain",
        ]
    );
    assert_eq!(
        sites(&files, "main.py"),
        vec![
            "5: envpkg.render read (inside)",
            "6: envpkg.run read (inside)",
            "7: envpkg.token read once confirmed",
            "8: envpkg.secret read once confirmed",
            "9: envpkg.Settings read once confirmed",
            // The folder's own read is a second reader, as before.
            "10: os.environ table holds",
        ]
    );
}

#[test]
fn a_ruby_gem_s_own_switch_is_not_configuration() {
    // rubyzip's `return unless ENV['RUBYZIP_V3_API_WARN']` and labkit's
    // `return false if ... ENV["FIPS_MODE"]`: what a `return`'s `if` or
    // `unless` tests is not what it hands back. A method hands back
    // what it ends with.
    let (files, packages) = take("ruby", ".rb");
    assert_eq!(packages.problems, Vec::<String>::new());
    assert_eq!(
        told(&packages),
        vec![
            "Envpkg.endpoint: certain",
            "Envpkg.render: not certain, used inside, not handed out",
            "Envpkg.secret: certain",
            "Envpkg.strict?: not certain, used inside, not handed out",
            "Envpkg.token: certain",
            "Envpkg::Settings.new: certain",
        ]
    );
    assert_eq!(
        sites(&files, "main.rb"),
        vec![
            "3: Envpkg.render read (inside)",
            "4: Envpkg.strict? read (inside)",
            "5: Envpkg.secret read once confirmed",
            "6: Envpkg.token read once confirmed",
            "7: Envpkg::Settings.new read once confirmed",
            // The folder's own read is a second reader, as before.
            "8: .ENV table holds",
            "9: Envpkg.endpoint read once confirmed",
        ]
    );
}

#[test]
fn go_md2man_s_debug_switch_is_not_configuration() {
    let (files, packages) = take("go", ".go");
    assert_eq!(packages.problems, Vec::<String>::new());
    assert_eq!(
        told(&packages),
        vec![
            "fake.example/envpkg.Load: certain",
            "fake.example/envpkg.Render: not certain, used inside, not handed out",
            "fake.example/envpkg.Token: certain",
        ]
    );
    assert_eq!(
        sites(&files, "main.go"),
        vec![
            "6: fake.example/envpkg.Render read (inside)",
            "7: fake.example/envpkg.Token read once confirmed",
            "8: fake.example/envpkg.Load read once confirmed",
        ]
    );
}

#[test]
fn semver_s_debug_switch_is_not_configuration() {
    let (files, packages) = take("js", ".js");
    assert_eq!(packages.problems, Vec::<String>::new());
    let told = told(&packages);
    // `satisfies` reaches the switch through a value the module made:
    // not certain either way.
    assert!(
        told.iter()
            .any(|line| line.starts_with("envpkg.satisfies: not certain")),
        "{told:?}"
    );
    assert_eq!(
        told.into_iter()
            .filter(|line| !line.starts_with("envpkg.satisfies"))
            .collect::<Vec<_>>(),
        vec![
            "envpkg.Settings: certain",
            "envpkg.render: not certain, used inside, not handed out",
            "envpkg.token: certain",
        ]
    );
    let sites = sites(&files, "main.js");
    assert!(
        sites
            .iter()
            .filter(|site| site.contains("satisfies") || site.contains("render"))
            .all(|site| !site.contains("holds") && !site.contains("once confirmed")),
        "{sites:?}"
    );
    assert!(
        sites.contains(&"5: envpkg.token read once confirmed".to_string()),
        "{sites:?}"
    );
    assert!(
        sites.contains(&"6: envpkg.Settings read once confirmed".to_string()),
        "{sites:?}"
    );
}

fn site(files: &[File], path: &str, name: &str) -> EffectSite {
    files
        .iter()
        .find(|file| file.path == path)
        .and_then(|file| {
            file.facts
                .effects
                .iter()
                .find(|site| site.name == name && site.effect == "env")
        })
        .unwrap_or_else(|| panic!("{path} {name}"))
        .clone()
}

#[test]
fn a_switch_read_inside_is_weighed_last_and_outweighs_nothing() {
    let (capabilities, problems) = Capabilities::load(languages().packs());
    assert_eq!(problems, Vec::<String>::new());
    let (files, _) = take("go", ".go");
    let render = site(&files, "main.go", "Render");
    assert!(render.inside && !render.certain, "{render:?}");
    let named = |by: &[usize]| -> Vec<String> {
        by.iter()
            .map(|at| capabilities.all()[*at].name.clone())
            .collect()
    };
    // Alone, it is configuration, said and never held.
    let alone = capabilities.carried(std::slice::from_ref(&render));
    assert_eq!(named(&alone[0]), ["config"]);
    assert!(!alone.would_hold(std::slice::from_ref(&render), 0));
    // Beside a certain read of a file, the file is the call's work,
    // and the switch does not make it unsure.
    let read = EffectSite {
        effect: "fs.read".to_string(),
        certain: true,
        inside: false,
        ..render.clone()
    };
    let both = [read, render.clone()];
    let carried = capabilities.carried(&both);
    assert_eq!(named(&carried[0]), ["files-read"]);
    assert!(named(&carried[1]).is_empty());
    assert!(carried.would_hold(&both, 0));
    // Beside a guess of something lighter, the guess is weighed and
    // the switch is not.
    let random = EffectSite {
        effect: "random".to_string(),
        certain: false,
        inside: false,
        ..render.clone()
    };
    let guesses = [random, render];
    let carried = capabilities.carried(&guesses);
    assert_eq!(named(&carried[0]), ["random"]);
    assert!(named(&carried[1]).is_empty());
}

#[test]
fn a_requirement_says_a_switch_and_never_blocks_on_it_read_or_locked() {
    let (capabilities, _) = Capabilities::load(languages().packs());
    let requirement = Requirement {
        name: "one way to config".to_string(),
        capability: Some("config".to_string()),
        only_in: vec!["nowhere.txt".to_string()],
        ..Requirement::default()
    };
    let (_, live) = take("go", ".go");
    let lock = live.lock(None);
    let written = lock.written();
    assert!(
        written
            .contains("{ effect = \"env\", certain = false, via = \"os.Getenv\", inside = true }"),
        "{written}"
    );
    // Read back, it is the same.
    let (back, problems) = Lock::parse(&written);
    assert_eq!(problems, Vec::<String>::new());
    assert_eq!(back, lock);
    // A person confirms what its names certainly reach: the
    // environment, which `Token` and `Load` hand out. `Render`'s
    // switch is read inside, never certain, and never holds.
    let mut confirmed = lock.clone();
    assert_eq!(
        confirmed
            .confirm(None, "fake.example/envpkg", &[])
            .expect("confirmed"),
        ["env"]
    );
    for lock in [None, Some(&lock), Some(&confirmed)] {
        let (files, packages) = take_with("go", ".go", lock);
        let left = Left::default();
        let checked = check_capabilities(
            &files,
            std::slice::from_ref(&requirement),
            &Holding {
                capabilities: &capabilities,
                packages: &packages,
                left: &left,
            },
            &Bounds::default(),
            &[],
        );
        let said: Vec<String> = checked
            .broken
            .iter()
            .filter_map(|broken| match &broken.breaks {
                Breaks::Capability(carrying) => Some(format!(
                    "{}: {} {}{}",
                    carrying.site.at.line + 1,
                    carrying.door,
                    if broken.uncertain {
                        "not sure"
                    } else {
                        "blocks"
                    },
                    if carrying.why.contains("used inside, not handed out") {
                        ", used inside"
                    } else {
                        ""
                    }
                )),
                _ => None,
            })
            .collect();
        // Read now, or recorded and not confirmed, it is said; once
        // confirmed, what is handed out blocks.
        let held = if lock.is_some_and(|lock| !lock.packages[0].confirmed.is_empty()) {
            "blocks"
        } else {
            "not sure"
        };
        assert_eq!(
            said,
            [
                "6: fake.example/envpkg.Render not sure, used inside".to_string(),
                format!("7: fake.example/envpkg.Token {held}"),
                format!("8: fake.example/envpkg.Load {held}"),
            ],
            "{lock:?}"
        );
        let origin = site(&files, "main.go", "Render").origin;
        assert_eq!(
            origin,
            if lock.is_some() {
                Origin::Lock
            } else {
                Origin::Read
            }
        );
    }
}
