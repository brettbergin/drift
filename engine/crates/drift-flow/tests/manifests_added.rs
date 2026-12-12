//! What a folder's manifests name that is not counted as what the
//! program runs on (docs/flow.md, "New packages", "What a commit
//! adds"): a development requirements file, optional dependencies and
//! groups, `setup.py`, `setup.cfg`, a `Pipfile`, a Python manifest
//! below the top, `devDependencies`, `[dev-dependencies]`, a
//! development group of a `Gemfile`. None of it is listed (what stands
//! in a folder that was adopted is not held against it), and each is a
//! new package where a commit adds its name: no manifest named it at
//! the commit before, and the lock does not record it. A lookup of the
//! manifests' text, twice, against the lock's.

use std::collections::BTreeMap;

use drift_flow::{
    Breaks, Dependency, Left, Lock, NEW_PACKAGES, Named, added_packages, dependencies, is_manifest,
    named,
};

fn texts(files: &[(&str, &str)]) -> BTreeMap<String, String> {
    files
        .iter()
        .map(|(path, text)| ((*path).to_string(), (*text).to_string()))
        .collect()
}

fn named_in(files: &[(&str, &str)]) -> Named {
    let texts = texts(files);
    let paths: Vec<String> = texts.keys().cloned().collect();
    named(&paths, &Left::of(None), &|path| texts.get(path).cloned())
}

fn said(found: &[Dependency]) -> Vec<String> {
    found
        .iter()
        .map(|one| {
            format!(
                "{} {} {}:{}",
                one.language,
                one.name,
                one.file,
                one.at.line + 1
            )
        })
        .collect()
}

/// What the folder of `files` names beside what it lists.
fn also(files: &[(&str, &str)]) -> Vec<String> {
    said(&named_in(files).also)
}

/// What it lists, which is what [`dependencies`] gives.
fn listed(files: &[(&str, &str)]) -> Vec<String> {
    let texts = texts(files);
    let paths: Vec<String> = texts.keys().cloned().collect();
    let found = dependencies(&paths, &Left::of(None), &|path| texts.get(path).cloned());
    assert_eq!(said(&found), said(&named_in(files).listed));
    said(&found)
}

#[test]
fn a_development_requirements_file_is_named_and_not_listed() {
    let files = [
        ("requirements.txt", "flask==3.0\n"),
        (
            "requirements-dev.txt",
            "# tools\npytest==8.0\nhttpx==0.27.0\n",
        ),
        ("requirements/test.txt", "-r base.txt\ncoverage\n"),
    ];
    assert_eq!(listed(&files), ["python flask requirements.txt:1"]);
    assert_eq!(
        also(&files),
        [
            "python pytest requirements-dev.txt:2",
            "python httpx requirements-dev.txt:3",
            "python coverage requirements/test.txt:2",
        ]
    );
}

const PYPROJECT: &str = r#"[build-system]
requires = ["hatchling>=1.0"]

[project]
name = "shop"
version = "1.0"
dependencies = ["flask>=3"]

[project.optional-dependencies]
http = ["httpx==0.27.0", "h2"]
all = ["shop[http]"]

[dependency-groups]
dev = ["pytest", {include-group = "lint"}]
lint = ["ruff"]

[tool.poetry.dependencies]
python = "^3.12"
click = "^8"

[tool.poetry.group.docs.dependencies]
sphinx = "^7"

[tool.poetry.dev-dependencies]
black = "*"

[tool.uv]
dev-dependencies = ["mypy"]
"#;

#[test]
fn optional_dependencies_groups_and_what_builds_are_named_and_not_listed() {
    let files = [("pyproject.toml", PYPROJECT)];
    assert_eq!(
        listed(&files),
        [
            "python flask pyproject.toml:7",
            "python click pyproject.toml:19",
        ]
    );
    // Not the project itself, named for its own extras (`shop[http]`),
    // nor a group that takes in another.
    assert_eq!(
        also(&files),
        [
            "python hatchling pyproject.toml:2",
            "python httpx pyproject.toml:10",
            "python h2 pyproject.toml:10",
            "python pytest pyproject.toml:14",
            "python ruff pyproject.toml:15",
            "python sphinx pyproject.toml:22",
            "python black pyproject.toml:25",
            "python mypy pyproject.toml:28",
        ]
    );
}

const SETUP_PY: &str = r#"from setuptools import setup

setup(
    name="shop",
    version="1.0",
    # what it runs on
    install_requires=[
        "fakehttp==1.2.3",
        'requests>=2; python_version >= "3.8"',
        "httpx==0.27.0",  # new
    ],
    extras_require={
        "dev": ["pytest"],
        "docs": "sphinx",
    },
    setup_requires=("wheel",),
    tests_require=["nose"],
    packages=["shop", "shop.net"],
)
"#;

#[test]
fn what_a_setup_py_requires_is_named_where_it_is_written_out() {
    let files = [("setup.py", SETUP_PY)];
    assert_eq!(listed(&files), Vec::<String>::new());
    // The strings of the lists, not a table's keys, not the packages
    // the folder holds, not a comment.
    assert_eq!(
        also(&files),
        [
            "python fakehttp setup.py:8",
            "python requests setup.py:9",
            "python httpx setup.py:10",
            "python pytest setup.py:13",
            "python sphinx setup.py:14",
            "python wheel setup.py:16",
            "python nose setup.py:17",
        ]
    );
    let found = named_in(&files).also;
    let httpx = found.iter().find(|one| one.name == "httpx").unwrap();
    assert_eq!((httpx.at.column, httpx.at.end_column), (9, 14));
}

#[test]
fn a_setup_py_that_works_its_requirements_out_names_nothing() {
    let files = [(
        "setup.py",
        "from setuptools import setup\n\nwanted = open(\"requirements.txt\").read().split()\n\
         setup(name=\"shop\", install_requires=wanted)\n",
    )];
    assert_eq!(also(&files), Vec::<String>::new());
}

const SETUP_CFG: &str = "[metadata]
name = shop

[options]
packages = find:
install_requires =
    fakehttp==1.2.3
    # a comment
    httpx>=0.27; python_version >= \"3.8\"
setup_requires = wheel
python_requires = >=3.8

[options.extras_require]
dev =
    pytest
docs = sphinx

[options.packages.find]
exclude = tests
";

#[test]
fn what_a_setup_cfg_requires_is_named() {
    let files = [("setup.cfg", SETUP_CFG)];
    assert_eq!(listed(&files), Vec::<String>::new());
    assert_eq!(
        also(&files),
        [
            "python fakehttp setup.cfg:7",
            "python httpx setup.cfg:9",
            "python wheel setup.cfg:10",
            "python pytest setup.cfg:15",
            "python sphinx setup.cfg:16",
        ]
    );
}

const PIPFILE: &str = r#"[[source]]
url = "https://pypi.org/simple"
name = "pypi"

[packages]
flask = "*"
httpx = {version = "==0.27.0", extras = ["http2"]}
ours = {path = "./ours", editable = true}

[dev-packages]
pytest = "*"

[requires]
python_version = "3.12"
"#;

#[test]
fn what_a_pipfile_asks_for_is_named_but_a_folder() {
    let files = [("Pipfile", PIPFILE)];
    assert_eq!(listed(&files), Vec::<String>::new());
    assert_eq!(
        also(&files),
        [
            "python flask Pipfile:6",
            "python httpx Pipfile:7",
            "python pytest Pipfile:11",
        ]
    );
}

#[test]
fn a_python_manifest_below_the_top_is_named_and_not_under_tests() {
    let files = [
        ("services/api/requirements.txt", "httpx\n"),
        (
            "services/api/pyproject.toml",
            "[project]\nname = \"api\"\ndependencies = [\"orjson\"]\n",
        ),
        (
            "services/worker/setup.cfg",
            "[options]\ninstall_requires = celery\n",
        ),
        ("tests/requirements.txt", "pytest\n"),
        ("a/b/c/d/requirements.txt", "toodeep\n"),
        ("node_modules/x/requirements.txt", "theirs\n"),
    ];
    assert_eq!(listed(&files), Vec::<String>::new());
    assert_eq!(
        also(&files),
        [
            "python orjson services/api/pyproject.toml:3",
            "python httpx services/api/requirements.txt:1",
            "python celery services/worker/setup.cfg:2",
        ]
    );
}

#[test]
fn development_dependencies_of_the_other_languages_are_named_and_not_listed() {
    let files = [
        (
            "package.json",
            "{\n  \"dependencies\": {\n    \"express\": \"^4\"\n  },\n  \"devDependencies\": {\n    \
             \"jest\": \"^29\",\n    \"ours\": \"file:../ours\"\n  },\n  \"peerDependencies\": {\n    \
             \"react\": \"^18\"\n  }\n}\n",
        ),
        (
            "Cargo.toml",
            "[package]\nname = \"app\"\n\n[dependencies]\nserde = \"1\"\n\n[dev-dependencies]\n\
             temp-dir = \"0.1\"\nmine = { path = \"mine\" }\n\n\
             [target.'cfg(unix)'.dev-dependencies]\nnix = \"0.29\"\n",
        ),
        (
            "Gemfile",
            "source 'https://rubygems.org'\ngem 'rails'\ngroup :development, :test do\n  gem \
             'rspec'\nend\ngem 'pry', group: :development\ngem 'ours', path: 'ours', group: :test\n",
        ),
    ];
    assert_eq!(
        listed(&files),
        [
            "rust serde Cargo.toml:5",
            "ruby rails Gemfile:2",
            "javascript express package.json:3",
        ]
    );
    assert_eq!(
        also(&files),
        [
            "rust temp_dir Cargo.toml:8",
            "rust nix Cargo.toml:12",
            "ruby rspec Gemfile:4",
            "ruby pry Gemfile:6",
            "javascript jest package.json:6",
            "javascript react package.json:10",
        ]
    );
}

#[test]
fn the_new_manifests_are_known_for_whoever_writes_out_a_tree() {
    for name in [
        "setup.py",
        "setup.cfg",
        "Pipfile",
        "services/api/setup.py",
        "requirements-dev.txt",
    ] {
        assert!(is_manifest(name), "{name}");
    }
    for name in ["Pipfile.lock", "setup.sh", "app/setup_tools.py"] {
        assert!(!is_manifest(name), "{name}");
    }
}

const LOCK: &str = r#"version = 2

[[package]]
language = "python"
name = "pytest"
how = "declared"
"#;

fn added(before: &[(&str, &str)], now: &[(&str, &str)], lock: Option<&Lock>) -> Vec<String> {
    added_packages(&named_in(now), &named_in(before), lock)
        .iter()
        .map(|broken| {
            assert_eq!(broken.requirement, NEW_PACKAGES);
            assert!(!broken.uncertain);
            let Breaks::Package(package) = &broken.breaks else {
                panic!("{broken:?}");
            };
            format!(
                "{} {}:{}",
                package.name,
                package.site.file,
                package.site.at.line + 1
            )
        })
        .collect()
}

#[test]
fn only_a_name_a_commit_adds_that_the_lock_does_not_record_is_a_new_package() {
    let (lock, problems) = Lock::parse(LOCK);
    assert!(problems.is_empty(), "{problems:?}");
    let before = [
        ("requirements.txt", "flask\n"),
        ("requirements-dev.txt", "mypy\nblack\n"),
    ];
    // What stood is not new, though nothing records it; what the lock
    // records is not; what is added is, with a lock and without.
    let now = [
        ("requirements.txt", "flask\n"),
        (
            "requirements-dev.txt",
            "mypy\nblack\npytest\nhttpx==0.27.0\n",
        ),
    ];
    assert_eq!(
        added(&before, &now, Some(&lock)),
        ["httpx requirements-dev.txt:4"]
    );
    assert_eq!(
        added(&before, &now, None),
        [
            "pytest requirements-dev.txt:3",
            "httpx requirements-dev.txt:4"
        ]
    );
    assert_eq!(added(&before, &before, None), Vec::<String>::new());
    // Nothing stood: every name is added.
    assert_eq!(
        added(&[], &before, None),
        [
            "mypy requirements-dev.txt:1",
            "black requirements-dev.txt:2"
        ]
    );
}

#[test]
fn a_name_moved_from_one_manifest_to_another_is_not_added() {
    // By its name as Python matches one, wherever it stood: listed
    // before, or only named.
    let before = [
        ("requirements.txt", "Flask\nPyYAML\n"),
        ("requirements-dev.txt", "pytest\n"),
    ];
    let now = [
        ("requirements.txt", "Flask\n"),
        ("requirements/dev.txt", "pytest\npyyaml\n"),
        ("setup.py", "setup(install_requires=[\"flask>=2\"])\n"),
    ];
    assert_eq!(added(&before, &now, None), Vec::<String>::new());
}

#[test]
fn what_is_listed_is_left_to_the_listing_and_a_name_is_said_once() {
    // httpx is listed too (requirements.txt): the check of what is
    // listed says it, at its line there. h2 is named twice, said once.
    let now = [
        ("requirements.txt", "httpx\n"),
        ("requirements-dev.txt", "httpx\nh2\n"),
        ("setup.cfg", "[options]\ninstall_requires = h2\n"),
    ];
    assert_eq!(added(&[], &now, None), ["h2 requirements-dev.txt:2"]);
}

#[test]
fn an_added_package_is_known_by_its_manifest_and_name_and_says_how_it_is_recorded() {
    let now = [("requirements-dev.txt", "\nhttpx\n")];
    let broken = added_packages(&named_in(&now), &named_in(&[]), None);
    let again = added_packages(
        &named_in(&[("requirements-dev.txt", "httpx\n")]),
        &named_in(&[]),
        None,
    );
    assert_eq!(broken.len(), 1);
    assert_eq!(broken[0].fingerprint, again[0].fingerprint);
    assert_eq!(
        broken[0].said(),
        "new package not recorded: requirements-dev.txt:2 adds httpx: run drift capabilities \
         sync, or drift capabilities record httpx --none"
    );
}
