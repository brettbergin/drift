//! Calls between files in Go: a call of a package's function
//! (`store.Load`) is worked out by the file's import of the package
//! and the folder's `go.mod`, and a bare name by the files of its own
//! package. The app is `tests/apps/resolve/go`, read and never run.

mod common;

use common::{app, called, folder, summed};

#[test]
fn a_call_in_go_is_to_the_package_the_import_names_and_a_bare_name_to_its_own_package() {
    let files = app("resolve/go");
    assert_eq!(
        summed(&files),
        [
            // The name the file gives a package, and a package whose
            // path ends as another's does.
            "aliased.go::viaAlias fs.read sure 1 by import",
            "aliased.go::viaOther fs.write sure 1 by import",
            // A package's names taken in bare.
            "dotted.go::viaDot fs.read sure 1 by import",
            "errors/errors.go::New fs.write sure 0",
            "helper.go::helper fs.read sure 0",
            // `fail` calls the standard library's errors.New, and
            // `elsewhere` a package the folder does not hold: neither
            // reaches the folder's own New or Load. `converted` calls
            // a type.
            "main.go::start fs.read sure 1 by import",
            // One of its own package's, in another file: told by its
            // name among the package's, and sure.
            "main.go::again fs.read sure 1 by name",
            // A method of a value is by its name.
            "main.go::save fs.write unsure 1 by name",
            "main.go::vendored fs.write sure 1 by import",
            // What is handed in under the package's name is a value:
            // by name, as a method is.
            "main.go::shadowed fs.read unsure 1 by name, one of 2",
            "main.go::shadowed fs.write unsure 1 by name, one of 2",
            // The package's type in what is handed back hides nothing.
            "main.go::typed fs.read sure 1 by import",
            "other/store/store.go::Load fs.write sure 0",
            "store/keys.go::Keys fs.read sure 1 by name",
            // Written twice, for two systems.
            "store/keys.go::Lock fs.write unsure 1 by name, one of 2",
            "store/lock_linux.go::lock fs.write sure 0",
            "store/lock_windows.go::lock fs.write sure 0",
            "store/read.go::readAll fs.read sure 0",
            "store/store.go::Load fs.read sure 0",
            "store/store.go::Disk.Save fs.write sure 0",
            "store/store.go::Settings fs.read sure 1 in this file",
            "store/store_test.go::fixture fs.write sure 0",
            "store/store_test.go::check fs.read sure 1 by name",
            "store/store_test.go::check fs.write sure 1 in this file",
            // By the second go.mod of the folder, and by the first.
            "tools/cmd/main.go::wipe fs.write sure 1 by import",
            "tools/cmd/main.go::load fs.read sure 1 by import",
            "tools/disk/disk.go::Wipe fs.write sure 0",
            "vendor/github.com/acme/kit/kit.go::Wipe fs.write sure 0",
        ]
    );
}

#[test]
fn calls_in_go_are_counted_for_the_function_they_are_to() {
    let files = app("resolve/go");
    assert_eq!(
        called(&files),
        [
            "helper.go::helper 1 unsure 0",
            // viaOther; and shadowed, by name.
            "other/store/store.go::Load 2 unsure 1",
            "store/lock_linux.go::lock 1 unsure 1",
            "store/lock_windows.go::lock 1 unsure 1",
            "store/read.go::readAll 2 unsure 0",
            // start, viaAlias, viaDot, typed, Settings and the other
            // module's load; and shadowed, which is not sure.
            "store/store.go::Load 7 unsure 1",
            "store/store.go::Disk.Save 1 unsure 1",
            "store/store_test.go::fixture 1 unsure 0",
            "tools/disk/disk.go::Wipe 1 unsure 0",
            "vendor/github.com/acme/kit/kit.go::Wipe 1 unsure 0",
        ]
    );
}

const STORE: &str = "package store\n\nimport \"os\"\n\nfunc Load(path string) ([]byte, error) {\n\treturn os.ReadFile(path)\n}\n";
const MAIN: &str = "package main\n\nimport \"example.com/app/store\"\n\nfunc start() ([]byte, error) {\n\treturn store.Load(\"start.txt\")\n}\n";

#[test]
fn with_no_go_mod_a_package_is_the_one_folder_its_path_ends_in() {
    let files = folder(&[("cmd/main.go", MAIN), ("store/store.go", STORE)]);
    assert_eq!(
        summed(&files),
        [
            "cmd/main.go::start fs.read sure 1 by import",
            "store/store.go::Load fs.read sure 0",
        ]
    );
}

#[test]
fn with_no_go_mod_a_path_two_folders_end_is_not_worked_out() {
    let files = folder(&[
        ("a/store/store.go", STORE),
        ("b/store/store.go", STORE),
        ("cmd/main.go", MAIN),
    ]);
    assert_eq!(
        summed(&files),
        [
            "a/store/store.go::Load fs.read sure 0",
            "b/store/store.go::Load fs.read sure 0",
            "cmd/main.go::start fs.read unsure 1 by name, one of 2",
        ]
    );
}

#[test]
fn a_go_mod_says_which_of_two_folders_a_path_is_and_what_is_outside_the_folder() {
    let files = folder(&[
        ("a/go.mod", "module example.com/app\n"),
        ("a/cmd/main.go", MAIN),
        ("a/store/store.go", STORE),
        ("b/go.mod", "module (\n\texample.com/other\n)\n"),
        ("b/store/store.go", STORE),
        // The other module has no such package: its import is of
        // something outside the folder, and reaches nothing in it.
        (
            "b/cmd/main.go",
            "package main\n\nimport \"example.com/third/store\"\n\nfunc start() ([]byte, error) {\n\treturn store.Load(\"start.txt\")\n}\n",
        ),
    ]);
    assert_eq!(
        summed(&files),
        [
            "a/cmd/main.go::start fs.read sure 1 by import",
            "a/store/store.go::Load fs.read sure 0",
            "b/store/store.go::Load fs.read sure 0",
        ]
    );
}

#[test]
fn a_package_known_by_another_name_than_its_folder_is_called_by_that_name() {
    let files = folder(&[
        ("go.mod", "module example.com/app\n"),
        (
            "store/v2/store.go",
            "package store\n\nimport \"os\"\n\nfunc Load(path string) ([]byte, error) {\n\treturn os.ReadFile(path)\n}\n",
        ),
        (
            "main.go",
            "package main\n\nimport \"example.com/app/store/v2\"\n\nfunc start() ([]byte, error) {\n\treturn store.Load(\"start.txt\")\n}\n",
        ),
    ]);
    assert_eq!(
        summed(&files),
        [
            "main.go::start fs.read sure 1 by import",
            "store/v2/store.go::Load fs.read sure 0",
        ]
    );
}

#[test]
fn a_census_counts_a_call_through_an_import_in_go_as_sure() {
    let mut files = folder(&[
        ("go.mod", "module example.com/app\n"),
        (
            "vault/vault.go",
            "package vault\n\nimport (\n\t\"crypto/aes\"\n\t\"crypto/cipher\"\n)\n\nfunc Seal(key []byte) (cipher.AEAD, error) {\n\tblock, err := aes.NewCipher(key)\n\tif err != nil {\n\t\treturn nil, err\n\t}\n\treturn cipher.NewGCM(block)\n}\n",
        ),
        (
            "main.go",
            "package main\n\nimport \"example.com/app/vault\"\n\nfunc start(key []byte) {\n\tvault.Seal(key)\n}\n\nfunc other(vault sealer, key []byte) {\n\tvault.Seal(key)\n}\n\ntype sealer interface{ Seal(key []byte) }\n",
        ),
    ]);
    common::families(&mut files);
    let taken = drift_flow::census(&files, &drift_flow::Bounds::default(), &[], None);
    let family = taken
        .families
        .iter()
        .find(|family| family.kind == "cipher")
        .expect("a family of ciphers");
    let ways: Vec<String> = family
        .ways
        .iter()
        .map(|way| {
            format!(
                "{} callers={} unsure={}",
                way.place, way.callers, way.unsure
            )
        })
        .collect();
    // start's call is sure; other's is of what it is handed.
    assert_eq!(ways, ["vault/vault.go::Seal callers=2 unsure=1"]);
}

#[test]
fn aliases_and_receivers_in_a_nested_module_do_not_inherit_the_parent_path() {
    let files = folder(&[
        ("go.mod", "module example.org/root\n"),
        (
            "settings/read.go",
            "package settings\nfunc Read(key string) string { return key }\n",
        ),
        ("cmd/go.mod", "module example.org/tool\n"),
        (
            "cmd/settings/read.go",
            "package settings\nimport \"os\"\nfunc Read(key string) string { return os.Getenv(key) }\n",
        ),
        (
            "cmd/main.go",
            "package main\nimport (\n cfg \"example.org/tool/settings\"\n parent \"example.org/root/settings\"\n)\nfunc allowed() string { return parent.Read(\"KEY\") }\nfunc selected() string { return cfg.Read(\"KEY\") }\nfunc supplied(cfg Reader) string { return cfg.Read(\"KEY\") }\n",
        ),
    ]);
    let effects = summed(&files);
    assert!(
        effects
            .iter()
            .any(|s| s == "cmd/main.go::selected env sure 1 by import"),
        "{effects:?}"
    );
    assert!(
        !effects.iter().any(|s| s.contains("::allowed ")),
        "{effects:?}"
    );
    assert!(
        effects
            .iter()
            .any(|s| s.starts_with("cmd/main.go::supplied env unsure ")),
        "{effects:?}"
    );
    assert!(
        !effects.iter().any(|s| s.contains("::supplied env sure ")),
        "{effects:?}"
    );
}
