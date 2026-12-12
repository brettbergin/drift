//! Only lookups block (docs/capabilities.md, "What blocks, exactly"):
//! a call blocks where its door is in the runtime's table, or where a
//! person said what it does. What drift works out by reading a
//! package's code is a suggestion: said, never blocking, until a
//! person confirms the effect of that package in the folder's effects
//! lock (`confirmed`). A lock written before there were confirmations
//! (layout 1) counts every effect it records as certain as confirmed,
//! so nobody loses a block by updating drift.
//!
//! The false blocks found on real gems are fixtures here, sketched as
//! the gems do it: a gem that keeps the environment in a member as it
//! is made (Rake), a constructor that writes a file under an `if`
//! (Prawn, rubyzip), an initializer that hashes while it works out
//! its defaults (js-routes). Each is said and never blocks on a lock
//! drift wrote, and blocks once a person confirms it: the person's
//! word, which drift does not second-guess.

mod common;

use std::path::Path;

use common::{Tree, languages, under};
use drift_flow::{
    Bounds, Breaks, Broken, Capabilities, Carrying, Catalogs, EffectSite, Environment, File,
    Holding, LOCK_LAYOUT, Left, Lock, LockedHow, Origin, PackageBounds, Packages, PackagesAsked,
    Project, Readers, Requirement, ViaFrom, capability_census_of, check_capabilities,
    read_packages, summaries, unconfirmed_packages,
};

/// A folder read as drift reads one: its files, its packages by
/// `lock` or as installed, made sites of its files, and its
/// capabilities with its own over the packs'.
struct Taken {
    files: Vec<File>,
    packages: Packages,
    capabilities: Capabilities,
    left: Left,
}

fn take(folder: &Path, lock: Option<&Lock>) -> Taken {
    let project = std::fs::read_to_string(folder.join(".drift/flow.toml"))
        .ok()
        .map(|text| Project::parse(&text).expect("the folder's rules read"));
    let listed = project
        .as_ref()
        .map(|project| project.dependencies().clone())
        .unwrap_or_default();
    let left = Left::of(project.as_ref());
    let mut languages = languages();
    let (catalogs, problems) = Catalogs::load(languages.packs());
    assert!(problems.is_empty(), "{problems:?}");
    let mut readers = Readers::new(catalogs);
    let mut files: Vec<File> = under(folder)
        .iter()
        .filter(|(path, _)| {
            !path.starts_with("vendor/")
                && !path.starts_with(".drift/")
                && !path.contains("node_modules")
        })
        .filter_map(|(path, text)| readers.read(&mut languages, path, text))
        .collect();
    let environment = Environment::default();
    let asked = PackagesAsked {
        folder,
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
    let mut packages = read_packages(
        &asked,
        &files,
        &mut languages,
        &mut readers,
        &|| true,
        &|_, _, _| {},
    );
    let (capabilities, problems) = Capabilities::load(languages.packs());
    assert!(problems.is_empty(), "{problems:?}");
    let capabilities = match &project {
        Some(project) => capabilities.over(project).0,
        None => capabilities,
    };
    packages.claim(&files, &capabilities);
    packages.apply(&mut files);
    Taken {
        files,
        packages,
        capabilities,
        left,
    }
}

/// What `requirement` is broken by in what was taken.
fn broken(taken: &Taken, requirement: &Requirement) -> Vec<Broken> {
    let checked = check_capabilities(
        &taken.files,
        std::slice::from_ref(requirement),
        &Holding {
            capabilities: &taken.capabilities,
            packages: &taken.packages,
            left: &taken.left,
        },
        &Bounds::default(),
        &[],
    );
    assert_eq!(checked.problems, Vec::<String>::new());
    checked.broken
}

/// A requirement that `capability` be had nowhere the folder's code is.
fn nowhere(capability: &str) -> Requirement {
    Requirement {
        name: format!("one way to {capability}"),
        capability: Some(capability.to_string()),
        only_in: vec!["nowhere.txt".to_string()],
        ..Requirement::default()
    }
}

/// The one break, as the call it is at.
fn call_at(found: &[Broken], door: &str) -> (Carrying, bool) {
    let broken = found
        .iter()
        .find(|broken| matches!(&broken.breaks, Breaks::Capability(carrying) if carrying.door == door))
        .unwrap_or_else(|| {
            panic!(
                "no break at {door}: {:?}",
                found.iter().map(Broken::said).collect::<Vec<_>>()
            )
        });
    let Breaks::Capability(carrying) = &broken.breaks else {
        unreachable!()
    };
    ((**carrying).clone(), !broken.uncertain)
}

/// The site of `name` with `effect` in the file `path`.
fn site(taken: &Taken, path: &str, name: &str, effect: &str) -> EffectSite {
    let file = taken
        .files
        .iter()
        .find(|file| file.path == path)
        .unwrap_or_else(|| panic!("no file {path}"));
    file.facts
        .effects
        .iter()
        .find(|site| site.name == name && site.effect == effect)
        .unwrap_or_else(|| {
            panic!(
                "no site {name} {effect} in {:?}",
                file.facts
                    .effects
                    .iter()
                    .map(|site| format!("{}.{} {}", site.module, site.name, site.effect))
                    .collect::<Vec<_>>()
            )
        })
        .clone()
}

/// A Python folder with `fakehttp` installed, whose `get` reaches the
/// network by imports alone: drift reads it certainly.
fn python() -> Tree {
    let tree = Tree::new("confirmed-python");
    tree.write(
        "app/.drift/flow.toml",
        "[dependencies]\npython = [\"../site-packages\"]\n",
    );
    tree.write(
        "site-packages/fakehttp-1.2.3.dist-info/METADATA",
        "Metadata-Version: 2.1\nName: fakehttp\nVersion: 1.2.3\n",
    );
    tree.write(
        "site-packages/fakehttp/__init__.py",
        "import http.client\n\n\ndef get(host):\n    return http.client.HTTPSConnection(host)\n",
    );
    tree.write(
        "app/main.py",
        "import fakehttp\n\n\ndef sync(host):\n    return fakehttp.get(host)\n",
    );
    tree
}

#[test]
fn a_package_read_where_it_is_installed_is_said_and_never_blocks() {
    let tree = python();
    let live = take(&tree.0.join("app"), None);
    let get = site(&live, "main.py", "get", "net.http");
    assert_eq!(
        (get.origin, get.sure, get.certain, get.holds()),
        (Origin::Read, true, true, false)
    );
    assert!(get.awaits_confirmation());
    let (carrying, blocks) = call_at(&broken(&live, &nowhere("http")), "fakehttp.get");
    assert!(!blocks, "{}", carrying.why);
    let unconfirmed = carrying.unconfirmed.expect("what to confirm");
    assert_eq!(unconfirmed.package, "fakehttp");
    assert_eq!(unconfirmed.effects, ["net.http"]);
    assert!(!unconfirmed.recorded);
    assert_eq!(
        unconfirmed.command,
        "drift capabilities sync, then drift capabilities confirm fakehttp net.http"
    );
    assert!(carrying.why.contains("not confirmed"), "{}", carrying.why);
}

#[test]
fn a_lock_drift_writes_confirms_nothing_and_a_confirmation_blocks() {
    let tree = python();
    let app = tree.0.join("app");
    let live = take(&app, None);
    // Written from a read alone: layout 2, and nothing confirmed.
    let mut lock = live.packages.lock(None);
    let written = lock.written();
    assert!(
        written.contains(&format!("\nversion = {LOCK_LAYOUT}\n")),
        "{written}"
    );
    assert!(!written.contains("confirmed ="), "{written}");
    let fresh = take(&app, Some(&lock));
    let get = site(&fresh, "main.py", "get", "net.http");
    assert_eq!(
        (get.origin, get.certain, get.confirmed, get.holds()),
        (Origin::Lock, true, false, false)
    );
    let (carrying, blocks) = call_at(&broken(&fresh, &nowhere("http")), "fakehttp.get");
    assert!(!blocks);
    let unconfirmed = carrying.unconfirmed.expect("what to confirm");
    assert!(unconfirmed.recorded);
    assert_eq!(
        unconfirmed.command,
        "drift capabilities confirm fakehttp net.http"
    );
    // A person confirms it: it blocks, and is written so.
    let added = lock.confirm(None, "fakehttp", &[]).expect("confirmed");
    assert_eq!(added, ["net.http"]);
    let written = lock.written();
    assert!(
        written.contains("confirmed = [\"net.http\"]\n"),
        "{written}"
    );
    let (back, problems) = Lock::parse(&written);
    assert_eq!(problems, Vec::<String>::new());
    assert_eq!(back, lock);
    let confirmed = take(&app, Some(&back));
    let get = site(&confirmed, "main.py", "get", "net.http");
    assert!(get.confirmed && get.holds());
    let (carrying, blocks) = call_at(&broken(&confirmed, &nowhere("http")), "fakehttp.get");
    assert!(blocks, "{}", carrying.why);
    assert_eq!(carrying.unconfirmed, None);
    // What it is known by is the same, confirmed or not.
    let before = broken(&fresh, &nowhere("http"));
    let after = broken(&confirmed, &nowhere("http"));
    assert_eq!(before[0].fingerprint, after[0].fingerprint);
    // And taken back.
    let mut lock = back;
    assert_eq!(
        lock.unconfirm(None, "fakehttp", &[]).expect("unconfirmed"),
        ["net.http"]
    );
    let taken = take(&app, Some(&lock));
    assert!(!site(&taken, "main.py", "get", "net.http").holds());
}

#[test]
fn a_confirmation_is_of_the_exact_effect() {
    let tree = python();
    let app = tree.0.join("app");
    let mut lock = take(&app, None).packages.lock(None);
    // `net` is not `net.http`: a confirmation names the effect exactly.
    let refused = lock
        .confirm(None, "fakehttp", &["net".to_string()])
        .expect_err("fakehttp is not recorded to reach net");
    assert!(refused.contains("net"), "{refused}");
    let written = lock.written().replace(
        "how = \"read\"\n",
        "how = \"read\"\nconfirmed = [\"net\"]\n",
    );
    let (said, problems) = Lock::parse(&written);
    assert_eq!(problems, Vec::<String>::new());
    let taken = take(&app, Some(&said));
    assert!(!site(&taken, "main.py", "get", "net.http").holds());
    // And what is no effect is refused.
    let wrong = lock.confirm(None, "fakehttp", &["web".to_string()]);
    assert!(wrong.is_err());
    let (_, problems) = Lock::parse(&written.replace("[\"net\"]", "[\"web\"]"));
    assert_eq!(problems.len(), 1, "{problems:?}");
    // A package the lock does not record cannot be confirmed.
    let absent = lock
        .confirm(None, "requests", &[])
        .expect_err("not in the lock");
    assert!(absent.contains("drift capabilities sync"), "{absent}");
}

#[test]
fn a_lock_of_layout_1_counts_what_it_records_as_certain_as_confirmed() {
    let tree = python();
    let app = tree.0.join("app");
    let lock = take(&app, None).packages.lock(None);
    let layout_2 = lock.written();
    // As drift before confirmations wrote it, and an owner sealed it.
    let layout_1 = layout_2.replace(&format!("\nversion = {LOCK_LAYOUT}\n"), "\nversion = 1\n");
    let (old, problems) = Lock::parse(&layout_1);
    assert_eq!(problems, Vec::<String>::new());
    let fakehttp = old.package("python", "fakehttp").expect("fakehttp");
    assert_eq!(fakehttp.confirmed, ["net.http"]);
    let taken = take(&app, Some(&old));
    let get = site(&taken, "main.py", "get", "net.http");
    assert!(get.confirmed && get.holds());
    let (_, blocks) = call_at(&broken(&taken, &nowhere("http")), "fakehttp.get");
    assert!(blocks);
    // One that says no layout at all and no confirmation is as old.
    let (unsaid, _) = Lock::parse(&layout_1.replace("\nversion = 1\n", "\n"));
    assert_eq!(unsaid, old);
    // Layout 2 says what is confirmed, and nothing is.
    let (new, problems) = Lock::parse(&layout_2);
    assert_eq!(problems, Vec::<String>::new());
    let taken = take(&app, Some(&new));
    assert!(!site(&taken, "main.py", "get", "net.http").holds());
    // Written again, the old one says each confirmation, in layout 2:
    // nothing is lost.
    let rewritten = take(&app, None).packages.lock(Some(&old));
    assert_eq!(
        rewritten
            .package("python", "fakehttp")
            .map(|package| package.confirmed.clone()),
        Some(vec!["net.http".to_string()])
    );
    assert!(rewritten.written().contains("confirmed = [\"net.http\"]"));
    assert!(
        rewritten.changes(&old).is_empty(),
        "{:?}",
        rewritten.changes(&old)
    );
    // Layout 1 with confirmed in it is said: layout 1 has none.
    let (_, problems) =
        Lock::parse(&layout_1.replace("how = \"read\"\n", "how = \"read\"\nconfirmed = []\n"));
    assert_eq!(problems.len(), 1, "{problems:?}");
    assert!(problems[0].contains("version = 2"), "{problems:?}");
    // A layout this drift does not know is refused whole.
    let (none, problems) = Lock::parse("version = 3\n");
    assert!(none.packages.is_empty());
    assert_eq!(
        problems,
        ["it is written in layout 3, and this drift reads layouts 1 and 2"]
    );
}

#[test]
fn a_rewrite_keeps_confirmations_and_says_an_effect_nobody_confirmed() {
    let tree = python();
    let app = tree.0.join("app");
    let mut before = take(&app, None).packages.lock(None);
    before.confirm(None, "fakehttp", &[]).expect("confirmed");
    // A new version that writes files too.
    tree.write(
        "site-packages/fakehttp-1.2.3.dist-info/METADATA",
        "Metadata-Version: 2.1\nName: fakehttp\nVersion: 1.3.0\n",
    );
    tree.write(
        "site-packages/fakehttp/__init__.py",
        "import http.client\n\n\ndef get(host):\n    open(\"trace.log\", \"w\")\n    return http.client.HTTPSConnection(host)\n",
    );
    let after = take(&app, None).packages.lock(Some(&before));
    let fakehttp = after.package("python", "fakehttp").expect("fakehttp");
    assert_eq!(fakehttp.version.as_deref(), Some("1.3.0"));
    assert_eq!(fakehttp.confirmed, ["net.http"]);
    let changes = after.changes(&before);
    assert!(
        changes
            .lines
            .contains(&"fakehttp 1.2.3 -> 1.3.0 now reaches fs.write: not confirmed".to_string()),
        "{:?}",
        changes.lines
    );
    assert_eq!(changes.not_confirmed, ["fakehttp: fs.write"]);
    // The call that was held still is; what it newly reaches is not.
    let taken = take(&app, Some(&after));
    assert!(site(&taken, "main.py", "get", "net.http").holds());
    assert!(!site(&taken, "main.py", "get", "fs.write").holds());
    // What a person confirms, and takes back, is said.
    let mut more = after.clone();
    more.confirm(None, "fakehttp", &["fs.write".to_string()])
        .expect("confirmed");
    assert_eq!(
        more.changes(&after).lines,
        ["fakehttp: fs.write is confirmed"]
    );
    assert_eq!(
        after.changes(&more).lines,
        ["fakehttp: fs.write is no longer confirmed"]
    );
    // An effect it no longer reaches is no longer confirmed of it.
    tree.write(
        "site-packages/fakehttp/__init__.py",
        "def get(host):\n    return host\n",
    );
    let quiet = take(&app, None).packages.lock(Some(&more));
    assert!(
        quiet
            .package("python", "fakehttp")
            .expect("fakehttp")
            .confirmed
            .is_empty()
    );
}

#[test]
fn a_declared_entry_and_a_claim_are_a_persons_word_and_hold_as_before() {
    let tree = python();
    let app = tree.0.join("app");
    let mut lock = take(&app, None).packages.lock(None);
    for package in &mut lock.packages {
        package.how = LockedHow::Declared;
    }
    let refused = lock.confirm(None, "fakehttp", &[]).expect_err("declared");
    assert!(refused.contains("declared"), "{refused}");
    let declared = take(&app, Some(&lock));
    let get = site(&declared, "main.py", "get", "net.http");
    assert_eq!((get.origin, get.holds()), (Origin::Declared, true));
    // A package a person claimed for the capability: its calls hold by
    // the claim, read now or recorded, confirmed or not.
    tree.write(
        "app/.drift/flow.toml",
        "[dependencies]\npython = [\"../site-packages\"]\n\n[[capability]]\nname = \"http\"\npackages = [\"fakehttp\"]\n",
    );
    let fresh = take(&app, None).packages.lock(None);
    for lock in [None, Some(&fresh)] {
        let claimed = take(&app, lock);
        let (carrying, blocks) = call_at(&broken(&claimed, &nowhere("http")), "fakehttp.get");
        assert!(blocks, "{lock:?}: {}", carrying.why);
        assert_eq!(carrying.unconfirmed, None);
    }
}

/// A Ruby folder with one gem installed, `gem` at `version` whose
/// `lib/<gem>.rb` is `library`, and the folder's `lib/app.rb`.
fn ruby(name: &str, gem: &str, version: &str, library: &str, app: &str) -> Tree {
    let tree = Tree::new(name);
    tree.write(
        "app/Gemfile.lock",
        &format!(
            "GEM\n  remote: https://rubygems.org/\n  specs:\n    {gem} ({version})\n\nPLATFORMS\n  ruby\n\nDEPENDENCIES\n  {gem}\n\nBUNDLED WITH\n   2.5.0\n"
        ),
    );
    tree.write(
        &format!("app/vendor/bundle/ruby/3.3.0/gems/{gem}-{version}/lib/{gem}.rb"),
        library,
    );
    tree.write("app/lib/app.rb", app);
    tree
}

/// What each of the false blocks comes to: blocking with no lock
/// before this, said and not blocking on a lock drift wrote, and
/// blocking once a person confirms `effect` of `gem`.
fn a_false_block(tree: &Tree, gem: &str, door: &str, capability: &str, effect: &str) {
    let app = tree.0.join("app");
    let requirement = nowhere(capability);
    let live = take(&app, None);
    let (carrying, blocks) = call_at(&broken(&live, &requirement), door);
    // drift reads it as certain: until now, it blocked.
    assert!(carrying.sure && carrying.certain, "{}", carrying.why);
    assert!(!blocks, "{}", carrying.why);
    let mut lock = live.packages.lock(None);
    let fresh = take(&app, Some(&lock));
    let (carrying, blocks) = call_at(&broken(&fresh, &requirement), door);
    assert!(!blocks, "{}", carrying.why);
    assert_eq!(carrying.origin, Origin::Lock);
    let unconfirmed = carrying.unconfirmed.clone().expect("what to confirm");
    assert_eq!(
        (
            unconfirmed.package.as_str(),
            unconfirmed.effects.clone(),
            unconfirmed.recorded
        ),
        (gem, vec![effect.to_string()], true),
        "{}",
        carrying.why
    );
    lock.confirm(None, gem, &[effect.to_string()])
        .expect("confirmed");
    let confirmed = take(&app, Some(&lock));
    let (carrying, blocks) = call_at(&broken(&confirmed, &requirement), door);
    assert!(blocks, "{}", carrying.why);
}

#[test]
fn a_gem_that_keeps_the_environment_in_a_member_as_it_is_made_does_not_block_unconfirmed() {
    // Rake's Application keeps its terminal's width from the
    // environment as it is made: the folder only runs tasks.
    let tree = ruby(
        "confirmed-rakeish",
        "rakeish",
        "13.0.0",
        "module Rakeish\n  class Application\n    def initialize\n      @name = \"rake\"\n      @terminal_columns = ENV[\"RAKE_COLUMNS\"].to_i\n    end\n\n    def run\n      @name\n    end\n  end\nend\n",
        "require \"rakeish\"\n\nclass Tasks\n  def start\n    Rakeish::Application.new.run\n  end\nend\n",
    );
    a_false_block(
        &tree,
        "rakeish",
        "Rakeish::Application.new",
        "config",
        "env",
    );
}

#[test]
fn a_constructor_that_writes_under_an_if_does_not_block_unconfirmed() {
    // rubyzip's and Prawn's constructors write only when asked to
    // create: drift does not weigh the `if`.
    let tree = ruby(
        "confirmed-zipish",
        "zipish",
        "2.3.0",
        "module Zipish\n  class Archive\n    def initialize(path, create = false)\n      @name = path\n      if create\n        ::File.write(path, \"PK\")\n      end\n    end\n  end\nend\n",
        "require \"zipish\"\n\nclass Reader\n  def open(path)\n    Zipish::Archive.new(path)\n  end\nend\n",
    );
    a_false_block(
        &tree,
        "zipish",
        "Zipish::Archive.new",
        "files-write",
        "fs.write",
    );
}

#[test]
fn an_initializer_that_hashes_its_defaults_does_not_block_unconfirmed() {
    // js-routes works out a digest of its defaults as its
    // configuration is made: the folder hashes nothing.
    let tree = ruby(
        "confirmed-routesish",
        "routesish",
        "2.2.0",
        "require \"digest\"\n\nmodule Routesish\n  class Configuration\n    def initialize\n      @prefix = \"/\"\n      @digest = Digest::SHA256.hexdigest(@prefix)\n    end\n  end\nend\n",
        "require \"routesish\"\n\nclass Routes\n  def setup\n    Routesish::Configuration.new\n  end\nend\n",
    );
    a_false_block(
        &tree,
        "routesish",
        "Routesish::Configuration.new",
        "hashing",
        "crypto.digest",
    );
}

/// What `drift capabilities review` lists: the packages the folder
/// calls whose effects that carry a capability that is not quiet no
/// person confirmed, the most spread first, each with what to read
/// before vouching and what to run.
#[test]
fn the_packages_to_confirm_are_those_whose_loud_effects_no_person_confirmed() {
    let tree = python();
    let app = tree.0.join("app");
    // A package that only reads the clock: quiet, and not listed.
    tree.write(
        "site-packages/fakeclock-0.1.dist-info/METADATA",
        "Metadata-Version: 2.1\nName: fakeclock\nVersion: 0.1\n",
    );
    tree.write(
        "site-packages/fakeclock/__init__.py",
        "import time\n\n\ndef now():\n    return time.time()\n",
    );
    tree.write(
        "app/clock.py",
        "import fakeclock\n\n\ndef stamp():\n    return fakeclock.now()\n",
    );
    // A second file that calls fakehttp: it is spread wider.
    tree.write(
        "app/feed.py",
        "import fakehttp\n\n\ndef feed(host):\n    fakehttp.get(host)\n    return fakehttp.get(host)\n",
    );
    let names = |taken: &Taken| -> Vec<(String, String, Vec<String>, usize, usize)> {
        unconfirmed_packages(&taken.files, &taken.packages, &taken.capabilities)
            .into_iter()
            .map(|one| {
                (
                    one.package,
                    one.how,
                    one.effects
                        .iter()
                        .map(|effect| effect.effect.clone())
                        .collect(),
                    one.files,
                    one.calls,
                )
            })
            .collect()
    };
    let live = take(&app, None);
    assert_eq!(
        names(&live),
        [(
            "fakehttp".to_string(),
            "read".to_string(),
            vec!["net.http".to_string()],
            2,
            3
        )]
    );
    let listed = unconfirmed_packages(&live.files, &live.packages, &live.capabilities);
    let fakehttp = &listed[0];
    assert!(!fakehttp.recorded);
    assert_eq!(
        fakehttp.command,
        "drift capabilities sync, then drift capabilities confirm fakehttp net.http"
    );
    let effect = &fakehttp.effects[0];
    assert_eq!(effect.capabilities, ["http"]);
    assert_eq!(effect.via, "http.client.HTTPSConnection");
    assert_eq!(effect.names, ["fakehttp.get"]);
    assert!(!effect.chain.is_empty(), "{effect:?}");
    let first = fakehttp.first.as_ref().expect("where it is first called");
    assert_eq!((first.file.as_str(), first.at.line), ("feed.py", 4));
    // Recorded: the same, with only the confirmation to run.
    let mut lock = live.packages.lock(None);
    let fresh = take(&app, Some(&lock));
    let listed = unconfirmed_packages(&fresh.files, &fresh.packages, &fresh.capabilities);
    assert_eq!(listed.len(), 1);
    assert_eq!(
        (
            listed[0].how.as_str(),
            listed[0].recorded,
            listed[0].command.as_str()
        ),
        ("lock", true, "drift capabilities confirm fakehttp net.http")
    );
    assert_eq!(listed[0].effects[0].via, "http.client.HTTPSConnection");
    // Confirmed: nothing is waiting.
    lock.confirm(None, "fakehttp", &[]).expect("confirmed");
    let confirmed = take(&app, Some(&lock));
    assert!(names(&confirmed).is_empty(), "{:?}", names(&confirmed));
}

/// A gem may reopen another gem's constant (actionmailbox reopens
/// mail's `Mail`). What a call reaches is of the gem that records its
/// name: the package said, the version, and the package to confirm are
/// that gem's, so the command the check gives is the one that makes it
/// hold. Found on mastodon, where `Mail.random_tag` was said to be of
/// actionmailbox and `drift capabilities confirm actionmailbox random`
/// changed nothing.
#[test]
fn a_call_of_a_constant_another_gem_reopens_is_of_the_gem_that_records_its_name() {
    let tree = Tree::new("confirmed-reopened");
    tree.write(
        "app/Gemfile.lock",
        "GEM\n  remote: https://rubygems.org/\n  specs:\n    actionmailish (8.1.0)\n      mail (>= 2.8.0)\n    mail (2.9.1)\n\nPLATFORMS\n  ruby\n\nDEPENDENCIES\n  actionmailish\n  mail\n\nBUNDLED WITH\n   2.5.0\n",
    );
    tree.write(
        "app/vendor/bundle/ruby/3.3.0/gems/mail-2.9.1/lib/mail.rb",
        "module Mail\n  def self.random_tag\n    rand(255).to_s\n  end\n\n  class Address\n    def initialize(value)\n      @value = value\n    end\n  end\nend\n",
    );
    tree.write(
        "app/vendor/bundle/ruby/3.3.0/gems/actionmailish-8.1.0/lib/actionmailish.rb",
        "require \"mail\"\n\nclass Mail::Address\n  def self.wrap(address)\n    address.is_a?(Mail::Address) ? address : Mail::Address.new(address)\n  end\nend\n",
    );
    tree.write(
        "app/lib/app.rb",
        "require \"mail\"\nrequire \"actionmailish\"\n\nclass Mailer\n  def tag\n    Mail.random_tag\n  end\n\n  def to(address)\n    Mail::Address.wrap(address)\n  end\nend\n",
    );
    let app = tree.0.join("app");
    let requirement = nowhere("random");
    let live = take(&app, None);
    // The folder calls a name of each gem under `Mail`.
    let (wrap, _) = live
        .packages
        .name("Mail::Address.wrap")
        .expect("Mail::Address.wrap is called");
    assert_eq!(wrap.name, "actionmailish");
    let (tag, _) = live
        .packages
        .name("Mail.random_tag")
        .expect("Mail.random_tag is called");
    assert_eq!(tag.name, "mail");
    let said = |taken: &Taken| {
        let (carrying, blocks) = call_at(&broken(taken, &requirement), "Mail.random_tag");
        let package = carrying
            .package
            .as_ref()
            .map(|package| (package.name.clone(), package.version.clone()));
        (carrying, blocks, package)
    };
    let (carrying, blocks, package) = said(&live);
    assert!(!blocks, "{}", carrying.why);
    assert_eq!(
        package,
        Some(("mail".to_string(), Some("2.9.1".to_string()))),
        "{}",
        carrying.why
    );
    assert!(carrying.why.contains("(mail 2.9.1, "), "{}", carrying.why);
    assert!(!carrying.why.contains("actionmailish"), "{}", carrying.why);
    let unconfirmed = carrying.unconfirmed.expect("what to confirm");
    assert_eq!(unconfirmed.package, "mail");
    // And the census says its way goes through mail.
    let census = capability_census_of(
        &live.files,
        &summaries(&live.files, &[], &Bounds::default()),
        &live.capabilities,
        &live.packages,
        &live.left,
    );
    let random = census
        .capabilities
        .iter()
        .find(|found| found.name == "random")
        .expect("random is had");
    // Each way through a package: its place, what it goes through and
    // its version, and the package of each site it shows.
    type Way = (String, String, Option<String>, Vec<Option<String>>);
    let ways: Vec<Way> = random
        .ways
        .iter()
        .filter(|way| way.from == ViaFrom::Package)
        .map(|way| {
            (
                way.place.clone(),
                way.via.clone(),
                way.version.clone(),
                way.shown
                    .iter()
                    .map(|site| site.package.as_ref().map(|package| package.name.clone()))
                    .collect(),
            )
        })
        .collect();
    assert_eq!(
        ways,
        [(
            "lib/app.rb::Mailer.tag".to_string(),
            "mail".to_string(),
            Some("2.9.1".to_string()),
            vec![Some("mail".to_string())]
        )]
    );
    // Recorded: the command it gives is the one that makes it hold.
    let mut lock = live.packages.lock(None);
    let fresh = take(&app, Some(&lock));
    let (carrying, blocks, package) = said(&fresh);
    assert!(!blocks, "{}", carrying.why);
    assert_eq!(package.map(|(name, _)| name).as_deref(), Some("mail"));
    let unconfirmed = carrying.unconfirmed.expect("what to confirm");
    assert_eq!(
        unconfirmed.command,
        "drift capabilities confirm mail random"
    );
    lock.confirm(None, &unconfirmed.package, &unconfirmed.effects)
        .expect("confirmed");
    let confirmed = take(&app, Some(&lock));
    let (carrying, blocks, package) = said(&confirmed);
    assert!(blocks, "{}", carrying.why);
    assert_eq!(package.map(|(name, _)| name).as_deref(), Some("mail"));
    assert!(
        carrying.why.contains("(mail 2.9.1, lock"),
        "{}",
        carrying.why
    );
}
