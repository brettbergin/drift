//! Calls between files in Rust: a path (`crate::store::load`,
//! `store::settings`, `Disk::open`, `kit_tools::wipe`) is worked out
//! by the file's `use`s and the modules the folder's crates are made
//! of. The app is `tests/apps/resolve/rust`, read and never run.

mod common;

use common::{app, called, folder, summed};

#[test]
fn a_path_in_rust_is_to_the_function_of_the_module_it_names() {
    let files = app("resolve/rust");
    assert_eq!(
        summed(&files),
        [
            "kit-tools/src/disk.rs::sweep fs.write sure 1 by import",
            "kit-tools/src/lib.rs::wipe fs.write sure 0",
            "shop/src/billing/invoice.rs::total fs.write sure 1 by import",
            "shop/src/billing/invoice.rs::kept fs.read sure 1 by import",
            "shop/src/billing/mod.rs::load fs.write sure 0",
            "shop/src/main.rs::start fs.read sure 1 by import",
            "shop/src/main.rs::other fs.read sure 2 by import",
            // `Disk::open`, and not `Tape::open`.
            "shop/src/main.rs::opened fs.read sure 1 by import",
            "shop/src/main.rs::deep fs.read sure 2 by import",
            "shop/src/main.rs::handed_on fs.write sure 2 by import",
            "shop/src/main.rs::wiped fs.write sure 1 by import",
            "shop/src/main.rs::swept fs.write sure 2 by import",
            // A method of a value is by its name.
            "shop/src/main.rs::method fs.write unsure 1 by name",
            // `outside` calls a crate the folder does not hold.
            // Brought in from two places.
            "shop/src/main.rs::picked fs.read unsure 1 by import, one of 2",
            "shop/src/main.rs::picked fs.write unsure 1 by import, one of 2",
            // What a function is made over: by name, as before.
            "shop/src/main.rs::made_over fs.read unsure 1 by name, one of 2",
            "shop/src/main.rs::made_over fs.write unsure 1 by name, one of 2",
            // Handed in under the name `use` brings in.
            "shop/src/main.rs::shadowed fs.read unsure 1 by import",
            "shop/src/store.rs::Disk.open fs.read sure 0",
            "shop/src/store.rs::Disk.save fs.write sure 0",
            "shop/src/store.rs::Tape.open fs.write sure 0",
            "shop/src/store.rs::load fs.read sure 0",
            "shop/src/store.rs::settings fs.read sure 1 in this file",
            "shop/src/store.rs::deep.keys fs.read sure 1 in this file",
            // Through a glob of the module above, and a type of it.
            "shop/src/store.rs::tests.check fs.read sure 1 in this file",
            "shop/src/store.rs::tests.check fs.write sure 1 in this file",
            "shop/tests/it.rs::wipes fs.write sure 1 by import",
        ]
    );
}

#[test]
fn calls_in_rust_are_counted_for_the_function_they_are_to() {
    let files = app("resolve/rust");
    assert_eq!(
        called(&files),
        [
            "kit-tools/src/disk.rs::sweep 1 unsure 0",
            // sweep, wiped, and the test.
            "kit-tools/src/lib.rs::wipe 3 unsure 0",
            "shop/src/billing/invoice.rs::total 1 unsure 0",
            // total; and picked and made_over, which are not sure.
            "shop/src/billing/mod.rs::load 3 unsure 2",
            "shop/src/store.rs::Disk.open 1 unsure 0",
            "shop/src/store.rs::Disk.save 1 unsure 1",
            "shop/src/store.rs::Tape.open 1 unsure 0",
            // start, kept, settings, deep.keys and tests.check; and
            // picked, made_over and shadowed, which are not sure.
            "shop/src/store.rs::load 8 unsure 3",
            "shop/src/store.rs::settings 1 unsure 0",
            "shop/src/store.rs::deep.keys 1 unsure 0",
        ]
    );
}

const STORE: &str = "use std::fs;\n\npub fn load(path: &str) -> std::io::Result<String> {\n    fs::read_to_string(path)\n}\n";

#[test]
fn with_no_cargo_toml_a_crate_is_where_its_src_is() {
    let files = folder(&[
        ("app/src/store.rs", STORE),
        (
            "app/src/main.rs",
            "mod store;\n\nfn start() -> std::io::Result<String> {\n    store::load(\"start.txt\")\n}\n",
        ),
    ]);
    assert_eq!(
        summed(&files),
        [
            "app/src/main.rs::start fs.read sure 1 by import",
            "app/src/store.rs::load fs.read sure 0",
        ]
    );
}

#[test]
fn a_module_two_crates_have_is_the_calling_crates_own() {
    let files = folder(&[
        ("one/Cargo.toml", "[package]\nname = \"one\"\n"),
        ("one/src/store.rs", STORE),
        (
            "one/src/lib.rs",
            "mod store;\n\npub fn start() -> std::io::Result<String> {\n    store::load(\"start.txt\")\n}\n",
        ),
        ("two/Cargo.toml", "[package]\nname = \"two\"\n"),
        (
            "two/src/store.rs",
            "pub fn load(path: &str) -> std::io::Result<()> {\n    std::fs::remove_file(path)\n}\n",
        ),
        (
            "two/src/lib.rs",
            "mod store;\n\npub fn start() -> std::io::Result<()> {\n    self::store::load(\"start.txt\")\n}\n\npub fn theirs() -> std::io::Result<String> {\n    one::start()\n}\n",
        ),
    ]);
    assert_eq!(
        summed(&files),
        [
            "one/src/lib.rs::start fs.read sure 1 by import",
            "one/src/store.rs::load fs.read sure 0",
            "two/src/lib.rs::start fs.write sure 1 by import",
            "two/src/lib.rs::theirs fs.read sure 2 by import",
            "two/src/store.rs::load fs.write sure 0",
        ]
    );
}

#[test]
fn a_file_outside_what_a_crate_is_made_of_is_told_by_name_as_before() {
    let files = folder(&[
        ("scripts/store.rs", STORE),
        (
            "scripts/run.rs",
            "mod store;\n\nfn start() -> std::io::Result<String> {\n    store::load(\"start.txt\")\n}\n",
        ),
    ]);
    assert_eq!(
        summed(&files),
        [
            "scripts/run.rs::start fs.read unsure 1 by name",
            "scripts/store.rs::load fs.read sure 0",
        ]
    );
}

#[test]
fn configuration_paths_and_use_aliases_do_not_prove_trait_dispatch() {
    let files = folder(&[
        (
            "Cargo.toml",
            "[package]\nname=\"shop\"\nversion=\"1.0.0\"\n",
        ),
        (
            "src/settings.rs",
            "pub fn read(k: &str) -> String { std::env::var(k).unwrap_or_default() }\npub fn default_name(k: &str) -> String { k.to_string() }\n",
        ),
        (
            "src/lib.rs",
            "mod settings;\nuse crate::settings::{read as get, default_name as name};\nfn direct() -> String { crate::settings::read(\"KEY\") }\nfn alias() -> String { get(\"KEY\") }\nfn allowed() -> String { name(\"KEY\") }\ntrait Reader { fn read(&self, key: &str) -> String; }\nfn from_trait(r: &dyn Reader) -> String { r.read(\"KEY\") }\n",
        ),
    ]);
    let effects = summed(&files);
    for name in ["direct", "alias"] {
        assert!(
            effects.contains(&format!("src/lib.rs::{name} env sure 1 by import")),
            "{effects:?}"
        );
    }
    assert!(
        !effects.iter().any(|s| s.contains("::allowed ")),
        "{effects:?}"
    );
    assert!(
        effects
            .iter()
            .any(|s| s.starts_with("src/lib.rs::from_trait env unsure ")),
        "{effects:?}"
    );
    assert!(
        !effects.iter().any(|s| s.contains("::from_trait env sure ")),
        "{effects:?}"
    );
}
