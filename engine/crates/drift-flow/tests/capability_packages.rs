//! Capabilities through the packages of every language drift reads
//! packages for: a call of a package's name in a folder's file is a
//! site of the capability its package reaches, it holds once the
//! folder's lock records it and a person confirms its effect there,
//! the census counts it as a way through
//! the package, and a `capability =` requirement breaks there
//! (docs/capabilities.md, "What blocks, exactly"). Python's is
//! `capability_requirements.rs` and `ways_packages.rs`; these read the
//! other languages' fixtures as they are, and write nothing.

mod common;

use std::path::PathBuf;

use common::{languages, root, under};
use drift_flow::{
    Bounds, Breaks, Capabilities, Catalogs, EffectSite, Environment, File, Holding, Left, Lock,
    Origin, PackageBounds, Packages, PackagesAsked, Project, Readers, Requirement, ViaFrom,
    capability_census_of, check_capabilities, read_packages, summaries,
};

/// One language's fixture: where its folder is, which of its files
/// are the folder's own, and the call of a package's name that is
/// looked at.
struct Fixture {
    /// The folder, under `tests/apps`.
    folder: &'static str,
    /// The endings of the folder's own files.
    endings: &'static [&'static str],
    /// The file the call is in.
    file: &'static str,
    /// The site's module and name, as a site writes them.
    module: &'static str,
    name: &'static str,
    /// The package it is of.
    package: &'static str,
    /// The capability it carries, and the effect.
    capability: &'static str,
    effect: &'static str,
}

struct Taken {
    files: Vec<File>,
    packages: Packages,
    left: Left,
}

impl Fixture {
    fn folder(&self) -> PathBuf {
        root()
            .join("engine/crates/drift-flow/tests/apps")
            .join(self.folder)
    }

    /// The folder read as drift reads one: its files, its packages by
    /// `lock` or as installed, made sites of its files.
    fn take(&self, lock: Option<&Lock>) -> Taken {
        let folder = self.folder();
        let project = std::fs::read_to_string(folder.join(".drift/flow.toml"))
            .ok()
            .map(|text| Project::parse(&text).expect("rules"));
        let listed = project
            .as_ref()
            .map(|project| project.dependencies().clone())
            .unwrap_or_default();
        let left = Left::of(project.as_ref());
        let mut languages = languages();
        let (catalogs, problems) = Catalogs::load(languages.packs());
        assert!(problems.is_empty(), "{problems:?}");
        let mut readers = Readers::new(catalogs);
        let mut files: Vec<File> = under(&folder)
            .iter()
            .filter(|(path, _)| {
                self.endings.iter().any(|ending| path.ends_with(ending))
                    && !path.starts_with("vendor/")
                    && !path.contains("node_modules")
            })
            .map(|(path, text)| readers.read(&mut languages, path, text).expect("read"))
            .collect();
        let environment = Environment::default();
        let asked = PackagesAsked {
            folder: &folder,
            listed: &listed,
            environment: &environment,
            lock,
            live: false,
            bounds: PackageBounds::default(),
            lasting: None,
            left: &left,
        };
        let (catalogs, _) = Catalogs::load(languages.packs());
        let mut readers = Readers::new(catalogs);
        let packages = read_packages(
            &asked,
            &files,
            &mut languages,
            &mut readers,
            &|| true,
            &|_, _, _| {},
        );
        packages.apply(&mut files);
        Taken {
            files,
            packages,
            left,
        }
    }

    /// The site of the call looked at.
    fn site(&self, taken: &Taken) -> EffectSite {
        let file = taken
            .files
            .iter()
            .find(|file| file.path == self.file)
            .unwrap_or_else(|| panic!("no file {}", self.file));
        file.facts
            .effects
            .iter()
            .find(|site| {
                site.module == self.module && site.name == self.name && site.effect == self.effect
            })
            .unwrap_or_else(|| {
                let all: Vec<String> = file
                    .facts
                    .effects
                    .iter()
                    .map(|site| format!("{} {} {}", site.module, site.name, site.effect))
                    .collect();
                panic!("no site {}.{} in {all:?}", self.module, self.name)
            })
            .clone()
    }

    /// A requirement that the capability be had only somewhere the
    /// call is not.
    fn requirement(&self) -> Requirement {
        Requirement {
            name: format!("one way to {}", self.capability),
            capability: Some(self.capability.to_string()),
            only_in: vec!["nowhere.txt".to_string()],
            ..Requirement::default()
        }
    }

    fn check(&self) {
        let (capabilities, problems) = Capabilities::load(languages().packs());
        assert_eq!(problems, Vec::<String>::new());
        // Read now.
        let live = self.take(None);
        let site = self.site(&live);
        assert_eq!(site.origin, Origin::Read, "{site:?}");
        assert!(!site.holds() && site.awaits_confirmation(), "{site:?}");
        // The lock written: it is the record, and what drift read of the
        // package holds nothing until a person confirms it.
        let mut lock = live.packages.lock(None);
        assert!(
            lock.package(self.language(), self.package).is_some(),
            "{} is not in the lock",
            self.package
        );
        let taken = self.take(Some(&lock));
        let site = self.site(&taken);
        assert_eq!(
            (site.origin, site.holds()),
            (Origin::Lock, false),
            "{site:?}"
        );
        // Confirmed by a person: it holds.
        lock.confirm(
            Some(self.language()),
            self.package,
            &[self.effect.to_string()],
        )
        .expect("confirmed");
        let taken = self.take(Some(&lock));
        let site = self.site(&taken);
        assert_eq!(
            (site.origin, site.holds()),
            (Origin::Lock, true),
            "{site:?}"
        );
        // The census: a way through the package, its site sure.
        let all = summaries(&taken.files, &[], &Bounds::default());
        let census = capability_census_of(
            &taken.files,
            &all,
            &capabilities,
            &taken.packages,
            &taken.left,
        );
        let ways = census
            .capabilities
            .iter()
            .find(|found| found.name == self.capability)
            .unwrap_or_else(|| panic!("no capability {}", self.capability));
        let way = ways
            .ways
            .iter()
            .find(|way| way.file == self.file && way.via == self.package)
            .unwrap_or_else(|| {
                let all: Vec<String> = ways
                    .ways
                    .iter()
                    .map(|way| format!("{} via {}", way.place, way.via))
                    .collect();
                panic!("no way via {} in {all:?}", self.package)
            });
        assert_eq!(way.from, ViaFrom::Package);
        assert!(way.sure_sites >= 1, "{way:?}");
        // The requirement breaks at the call, and blocks.
        let checked = check_capabilities(
            &taken.files,
            std::slice::from_ref(&self.requirement()),
            &Holding {
                capabilities: &capabilities,
                packages: &taken.packages,
                left: &taken.left,
            },
            &Bounds::default(),
            &[],
        );
        assert_eq!(checked.problems, Vec::<String>::new());
        let broken = checked
            .broken
            .iter()
            .find(|broken| {
                matches!(&broken.breaks, Breaks::Capability(carrying)
                    if carrying.site.file == self.file
                        && carrying.site.at.line == site.at.line
                        && carrying.door == format!("{}.{}", self.module, self.name))
            })
            .unwrap_or_else(|| panic!("no break at the call: {:?}", checked.broken));
        let Breaks::Capability(carrying) = &broken.breaks else {
            unreachable!()
        };
        assert!(!broken.uncertain, "{}", broken.said());
        assert_eq!(
            (carrying.origin, carrying.holds),
            (Origin::Lock, true),
            "{}",
            carrying.why
        );
        assert_eq!(
            carrying
                .package
                .as_ref()
                .map(|package| package.name.as_str()),
            Some(self.package)
        );
    }

    fn language(&self) -> &'static str {
        match self.endings[0] {
            ".js" | ".ts" => "javascript",
            ".go" => "go",
            ".rs" => "rust",
            ".rb" => "ruby",
            other => panic!("no language for {other}"),
        }
    }
}

#[test]
fn a_call_of_a_javascript_package_is_http_holds_by_the_lock_and_breaks_a_requirement() {
    Fixture {
        folder: "packages_js/app",
        endings: &[".js", ".ts"],
        file: "src/main.js",
        module: "fetchy",
        name: "get",
        package: "fetchy",
        capability: "http",
        effect: "net.http",
    }
    .check();
}

#[test]
fn a_call_of_a_go_module_is_http_holds_by_the_lock_and_breaks_a_requirement() {
    Fixture {
        folder: "packages_go/app",
        endings: &[".go"],
        file: "main.go",
        module: "fake.example/fakehttp",
        name: "Get",
        package: "fake.example/fakehttp",
        capability: "http",
        effect: "net.http",
    }
    .check();
}

/// Rust's runtime has no door that says HTTP (every HTTP client is a
/// crate over `std::net`), so a crate's HTTP client is `network`.
#[test]
fn a_call_of_a_rust_crate_is_network_holds_by_the_lock_and_breaks_a_requirement() {
    Fixture {
        folder: "packages_rust/app",
        endings: &[".rs"],
        file: "src/main.rs",
        module: "fakehttp",
        name: "get",
        package: "fakehttp",
        capability: "network",
        effect: "net.raw",
    }
    .check();
}

#[test]
fn a_call_of_a_gem_is_http_holds_by_the_lock_and_breaks_a_requirement() {
    Fixture {
        folder: "packages_ruby/app",
        endings: &[".rb"],
        file: "app/client.rb",
        module: "Webby",
        name: "get",
        package: "webby",
        capability: "http",
        effect: "net.http",
    }
    .check();
}

/// A folder names a package by the name it is imported by, which in
/// Go is a path: its calls are then what the folder says they are.
#[test]
fn a_folder_names_a_go_module_by_its_path_among_a_capabilitys_packages() {
    let go = Fixture {
        folder: "packages_go/app",
        endings: &[".go"],
        file: "main.go",
        module: "fake.example/fakehttp",
        name: "Get",
        package: "fake.example/fakehttp",
        capability: "http",
        effect: "net.http",
    };
    let taken = go.take(None);
    let (shipped, _) = Capabilities::load(languages().packs());
    let carried = |capabilities: &Capabilities| -> Vec<String> {
        let all = summaries(&taken.files, &[], &Bounds::default());
        let census = capability_census_of(
            &taken.files,
            &all,
            capabilities,
            &taken.packages,
            &taken.left,
        );
        let mut found: Vec<String> = census
            .capabilities
            .iter()
            .filter(|ways| {
                ways.ways
                    .iter()
                    .any(|way| way.file == go.file && way.via == go.package)
            })
            .map(|ways| ways.name.clone())
            .collect();
        found.sort();
        found
    };
    // `Get` is HTTP; `Notify` sends mail. `New` reads the environment
    // in its own body, and reaches HTTP only through the methods of
    // the client it gives back, which is not certain: it reads the
    // configuration, outweighed by that guess, and is said.
    assert_eq!(carried(&shipped), ["config", "http", "network"]);
    // `fakehttp` reads the environment on its way: a folder may say
    // that is what its calls are for.
    let project = Project::parse(
        "[[capability]]\nname = \"config\"\npackages = [\"fake.example/fakehttp\"]\n",
    )
    .expect("rules");
    let (capabilities, problems) = shipped.over(&project);
    assert_eq!(problems, Vec::<String>::new());
    // What reads the environment is now that; `Notify` does not.
    assert_eq!(carried(&capabilities), ["config", "network"]);
}
