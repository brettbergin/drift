//! One offline contract across the languages in the enforcement roadmap.
mod common;
use common::{Repo, checkout};
use drift_kernel::Engine;
use serde_json::json;
use std::fs;

#[test]
fn the_published_matrix_matches_the_installed_packs_and_real_checks() {
    let path = checkout().join("docs/language-matrix.md");
    let actual = matrix();
    assert!(
        actual.contains("| Python | yes | yes | yes | yes | yes | yes | yes | yes |"),
        "{actual}"
    );
    assert_eq!(
        actual.lines().filter(|line| line.starts_with("| ")).count(),
        16
    );
    if std::env::var_os("DRIFT_WRITE_MATRIX").is_some() {
        fs::write(&path, &actual).unwrap();
    }
    assert_eq!(
        fs::read_to_string(path).unwrap_or_default(),
        actual,
        "Inspect each changed observation before updating the published matrix"
    );
}

struct Language {
    title: &'static str,
    pack: &'static str,
    ext: &'static str,
    header: &'static str,
    function: &'static str,
    env: &'static str,
    shadow: &'static str,
}

impl Language {
    fn source(&self, functions: &[(&str, &str)]) -> String {
        let mut code = self.header.to_owned();
        for (name, expression) in functions {
            let expression = if self.ext == "php" {
                expression.replace("row", "$row")
            } else {
                (*expression).to_owned()
            };
            code.push_str(
                &self
                    .function
                    .replace("NAME", name)
                    .replace("EXPR", &expression),
            );
        }
        if self.ext == "java" {
            let class = functions.first().map_or("Client", |(name, _)| *name);
            code = code.replacen("class Client", &format!("class Client_{class}"), 1);
            code.push_str("}\n");
        }
        code
    }

    fn parses(&self, engine: &mut Engine, repo: &Repo, file: &str) -> bool {
        let view = engine
            .run("doc.open", json!({"path":repo.root().join(file)}))
            .unwrap()["view"]
            .as_u64()
            .unwrap();
        let info = engine.run("doc.info", json!({"view":view})).unwrap();
        let text = engine.viewport(view, 0, 20).unwrap();
        info["language"] == self.pack
            && !text.pending
            && text.lines.iter().any(|line| !text.styles(line).is_empty())
    }

    fn observe(&self, engine: &mut Engine) -> [&'static str; 8] {
        let repo = Repo::new();
        let file = format!("client.{}", self.ext);
        let new = format!("new.{}", self.ext);
        let original = [
            ("approved", self.env),
            ("legacy", self.env),
            ("existing", "legacy(row)"),
        ];
        repo.write(&file, &self.source(&original));
        let mut cells = ["unsupported"; 8];
        if !self.parses(engine, &repo, &file) {
            return cells;
        }
        cells[0] = "yes";
        let pack = checkout().join("packs").join(self.pack);
        if !pack.join("flow.toml").is_file() || !pack.join("effects.toml").is_file() {
            return cells;
        }
        cells[1..].fill("gap");
        repo.commit("original");
        let chosen = repo.check(&[
            "gate",
            "init",
            "--capability",
            &format!("config={file}::approved"),
            "--freeze",
            &format!("config={file}::legacy"),
        ]);
        if chosen.code == 0 {
            repo.commit("policy");
            let baseline = repo.check(&["check", "--json"]);
            let baseline = baseline.code == 0
                && baseline.json()["analysis"] == "complete"
                && baseline.json()["counts"]["accepted"].as_u64().unwrap_or(0) > 0;
            let mut changed = original.to_vec();
            changed.push(("added", "approved(row)"));
            repo.write(&file, &self.source(&changed));
            if baseline && repo.check(&["check"]).code == 0 {
                cells[1] = "yes";
            }
            changed.pop();
            changed.push(("added", "legacy(row)"));
            repo.write(&file, &self.source(&changed));
            let legacy = repo.check(&["check", "--base", "HEAD", "--json"]);
            if legacy.code == 1
                && legacy.out.contains("new call to")
                && legacy.out.contains("::approved")
            {
                cells[2] = "yes";
            }
            repo.write(&file, &self.source(&original));
            repo.write(&new, &self.source(&[("direct", self.env)]));
            repo.git(&["add", "-A"]);
            let direct = repo.check(&["check", "--staged", "--base", "HEAD", "--json"]);
            if direct.code == 1
                && direct.json()["breaks"].as_array().unwrap().iter().any(|b| {
                    b["file"] == new
                        && b["status"] == "blocking"
                        && b["evidence"]["confidence"] == "confirmed"
                })
            {
                cells[3] = "yes";
            } else if direct.code == 0
                && direct.json()["not_sure"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|row| row["file"] == new)
            {
                cells[3] = "advisory";
            }
            let shadow = format!("shadow.{}", self.ext);
            repo.write(&new, "");
            repo.write(&shadow, self.shadow);
            if baseline
                && !self.shadow.is_empty()
                && repo.check(&["check", "--base", "HEAD"]).code == 0
            {
                cells[4] = "yes";
            }
        }

        let secure = Repo::new();
        let line = self.header.lines().count();
        let policy = format!(
            r#"policy_version = 1
[[sink]]
name = "Storage"
kind = "storage-write"
symbols = ["persist"]
[[mark]]
name = "Validator"
kind = "approved-check"
symbols = ["validated"]
defined = {{file="{file}",line={line}}}
[[require]]
name = "Validate writes"
secure = true
to = "storage-write"
through = "approved-check"
by = "value"
"#
        );
        secure.write(".drift/flow.toml", &policy);
        let guarded = [("validated", "row"), ("update", "persist(validated(row))")];
        secure.write(&file, &self.source(&guarded));
        let approved = secure.check(&["check"]);
        let broken = self.source(&[("validated", "row"), ("update", "persist(row)")]);
        secure.write(&file, &broken);
        secure.commit("untouched debt");
        let old = secure.check(&["check", "--base", "HEAD", "--json"]);
        secure.write(&file, &format!("{broken}\n"));
        secure.git(&["add", "-A"]);
        let staged = secure.check(&["check", "--base", "HEAD", "--staged", "--json"]);
        if approved.code == 0
            && old.code == 0
            && old.json()["counts"]["existing"] == 1
            && staged.code == 1
        {
            let evidence = &staged.json()["breaks"][0]["evidence"];
            if evidence["confidence"] == "confirmed" && evidence["secure"] == true {
                cells[5] = "yes";
                secure.commit("touch file");
                let ci = secure.check(&["check", "--commit", "HEAD", "--json"]);
                let location = evidence["locations"].as_array().unwrap().last().unwrap();
                let write = if self.ext == "php" {
                    "persist($row)"
                } else {
                    "persist(row)"
                };
                let expected = broken.lines().position(|s| s.contains(write)).unwrap() + 1;
                if ci.code == 1
                    && ci.json()["breaks"][0]["evidence"] == *evidence
                    && location["file"] == file
                    && location["line"] == expected
                    && location["column"].as_u64().unwrap_or(0) > 0
                {
                    cells[6] = "yes";
                }
            }
        }
        fs::write(secure.root().join(&file), b"bad \xff\n").unwrap();
        let unread = secure.check(&["check", "--json"]);
        if unread.code == 0 && unread.json()["analysis"] == "incomplete" {
            cells[7] = "yes";
        }
        cells
    }
}

fn matrix() -> String {
    let mut engine = Engine::new();
    let setup = engine
        .run(
            "syntax.configure",
            json!({"packs":checkout().join("packs"),"grammars":checkout().join("build/grammars")}),
        )
        .unwrap();
    assert_eq!(setup["problems"], json!([]));
    let mut table = String::from(
        "# Language conformance\n\nSee [the fixture contract](conformance.md) for limits and reproduction.\n\n| Language | Parse | Config adoption | Frozen caller | New file | Shadow | Validation | Positions | Incomplete |\n| --- | --- | --- | --- | --- | --- | --- | --- | --- |\n",
    );
    for lang in languages() {
        let cells = lang.observe(&mut engine);
        table.push_str(&format!("| {} | {} |\n", lang.title, cells.join(" | ")));
    }
    table
}

fn languages() -> Vec<Language> {
    vec![
        Language {
            title: "TypeScript",
            pack: "typescript",
            ext: "ts",
            header: "",
            function: "export function NAME(row: string) { return EXPR; }\n",
            env: "process.env[row]",
            shadow: "function local(process: any) { return process.env.TEST; }\n",
        },
        Language {
            title: "TSX",
            pack: "tsx",
            ext: "tsx",
            header: "",
            function: "export function NAME(row: string) { return EXPR; }\n",
            env: "process.env[row]",
            shadow: "function local(process: any) { return <i>{process.env.TEST}</i>; }\n",
        },
        Language {
            title: "JavaScript",
            pack: "javascript",
            ext: "js",
            header: "",
            function: "export function NAME(row) { return EXPR; }\n",
            env: "process.env[row]",
            shadow: "function local(process) { return process.env.TEST; }\n",
        },
        Language {
            title: "Python",
            pack: "python",
            ext: "py",
            header: "import os\n",
            function: "def NAME(row):\n    return EXPR\n",
            env: "os.getenv(row)",
            shadow: "def local(os):\n    return os.getenv('TEST')\n",
        },
        Language {
            title: "Go",
            pack: "go",
            ext: "go",
            header: "package client\nimport \"os\"\n",
            function: "func NAME(row string) string { return EXPR }\n",
            env: "os.Getenv(row)",
            shadow: "package client\nfunc local(os Reader) string { return os.Getenv(\"TEST\") }\n",
        },
        Language {
            title: "Rust",
            pack: "rust",
            ext: "rs",
            header: "",
            function: "fn NAME(row: String) -> String { EXPR }\n",
            env: "std::env::var(row).unwrap_or_default()",
            shadow: "use std::env;\nfn local(env: Reader) { env.var(\"TEST\"); }\n",
        },
        Language {
            title: "Java",
            pack: "java",
            ext: "java",
            header: "class Client {\n",
            function: "static String NAME(String row) { return EXPR; }\n",
            env: "System.getenv(row)",
            shadow: "class Local { String get(Mock System, String key) { return System.getenv(key); } }\n",
        },
        Language {
            title: "Kotlin",
            pack: "kotlin",
            ext: "kt",
            header: "",
            function: "fun NAME(row: String) = EXPR\n",
            env: "System.getenv(row)",
            shadow: "fun local(System: Mock, key: String) = System.getenv(key)\n",
        },
        Language {
            title: "C# / .NET",
            pack: "csharp",
            ext: "cs",
            header: "using System;\n",
            function: "string NAME(string row) => EXPR;\n",
            env: "Environment.GetEnvironmentVariable(row)",
            shadow: "using System;\nstring local(Mock Environment, string key) => Environment.GetEnvironmentVariable(key);\n",
        },
        Language {
            title: "Ruby",
            pack: "ruby",
            ext: "rb",
            header: "",
            function: "def NAME(row)\n  EXPR\nend\n",
            env: "ENV[row]",
            shadow: "module Local\n  ENV = {}\n  def self.local\n    ENV['TEST']\n  end\nend\n",
        },
        Language {
            title: "PHP",
            pack: "php",
            ext: "php",
            header: "<?php\n",
            function: "function NAME($row) { return EXPR; }\n",
            env: "getenv($row)",
            shadow: "<?php\nnamespace Mock;\nfunction getenv($key) { return $key; }\nfunction load($key) { return getenv($key); }\n",
        },
        Language {
            title: "Swift",
            pack: "swift",
            ext: "swift",
            header: "import Foundation\n",
            function: "func NAME(_ row: String) -> String { return EXPR }\n",
            env: "ProcessInfo.processInfo.environment[row] ?? \"\"",
            shadow: "struct Local { var environment: [String:String] }\nstruct ProcessInfo { static let processInfo = Local(environment: [:]) }\nfunc local(_ key: String) -> String? { ProcessInfo.processInfo.environment[key] }\n",
        },
        Language {
            title: "C",
            pack: "c",
            ext: "c",
            header: "#include <stdlib.h>\n",
            function: "char *NAME(char *row) { return EXPR; }\n",
            env: "getenv(row)",
            shadow: "char *load(char *(*getenv)(char *), char *key) { return getenv(key); }\n",
        },
        Language {
            title: "C++",
            pack: "cpp",
            ext: "cpp",
            header: "#include <cstdlib>\n",
            function: "char *NAME(char *row) { return EXPR; }\n",
            env: "std::getenv(row)",
            shadow: "namespace local { char *getenv(char *); }\nchar *load(char *key) { return local::getenv(key); }\n",
        },
    ]
}

#[test]
fn exported_aliases_obey_the_staged_freeze_for_all_three_script_packs() {
    for ext in ["js", "ts", "tsx"] {
        let repo = Repo::new();
        let original = format!("src/settings.{ext}");
        repo.write(&original, "export function setting(key) { return process.env[key]; }\nfunction old(key) { return process.env[key]; }\nexport { old as previous };\n");
        repo.commit("settings");
        let chosen = repo.check(&[
            "gate",
            "init",
            "--capability",
            &format!("config={original}::setting"),
            "--freeze",
            &format!("config={original}::old"),
        ]);
        assert_eq!(chosen.code, 0, "{chosen:?}");
        repo.commit("freeze");
        for (name, code) in [("setting", 0), ("previous", 1)] {
            let render = if ext == "tsx" {
                "<b>{lookup('MODE')}</b>"
            } else {
                "lookup('MODE')"
            };
            repo.write(&format!("src/app.{ext}"), &format!("import {{ {name} as lookup }} from './settings';\nexport function show() {{ return {render}; }}\n"));
            repo.git(&["add", "-A"]);
            let report = repo.check(&["check", "--staged", "--base", "HEAD", "--json"]);
            assert_eq!(report.code, code, "{ext} {name} {report:?}");
            if code == 1 {
                assert_eq!(report.json()["counts"]["blocking"], 1);
                assert!(report.out.contains("::setting"));
            }
        }
    }
}

#[test]
fn python_import_choices_are_unknown_and_clear_aliases_are_confirmed() {
    let repo = Repo::new();
    repo.write(
        ".drift/flow.toml",
        "[[require]]\nname='Settings'\ncapability='config'\nonly_in=['settings.py::read']\n",
    );
    repo.write(
        "settings.py",
        "import os\ndef read(key):\n    return os.getenv(key)\n",
    );
    repo.commit("approved");
    for (source, code, confidence) in [
        (
            "import os as runtime\nport = runtime.getenv('PORT')\n",
            1,
            "confirmed",
        ),
        (
            "try:\n    from os import getenv as lookup\nexcept ImportError:\n    from other import get as lookup\nport = lookup('PORT')\n",
            0,
            "unknown",
        ),
        (
            "from settings import read as lookup\nport = lookup('PORT')\n",
            0,
            "",
        ),
        ("def show(os):\n    return os.getenv('PORT')\n", 0, ""),
    ] {
        repo.write("app.py", source);
        repo.git(&["add", "-A"]);
        let result = repo.check(&["check", "--staged", "--base", "HEAD", "--json"]);
        assert_eq!(result.code, code, "{result:?}");
        if !confidence.is_empty() {
            let key = if code == 1 { "breaks" } else { "not_sure" };
            assert_eq!(
                result.json()[key][0]["evidence"]["confidence"],
                confidence,
                "{result:?}"
            );
        }
    }
}

#[test]
fn swift_meets_the_common_contract() {
    let mut engine = Engine::new();
    engine
        .run(
            "syntax.configure",
            json!({"packs":checkout().join("packs"),"grammars":checkout().join("build/grammars")}),
        )
        .unwrap();
    let swift = languages().into_iter().find(|l| l.pack == "swift").unwrap();
    assert_eq!(swift.observe(&mut engine), ["yes"; 8]);
}

#[test]
fn swift_distinguishes_module_aliases_extensions_and_dynamic_dispatch() {
    let repo = Repo::new();
    repo.write(
        ".drift/flow.toml",
        "[[require]]\nname='Settings'\ncapability='config'\nonly_in=['Settings.swift::read']\n",
    );
    repo.write("Settings.swift", "import Foundation\nfunc read(_ key: String) -> String? { ProcessInfo.processInfo.environment[key] }\n");
    repo.commit("approved");
    for (source, code, confidence) in [
        ("func load(_ key: String) -> String? { read(key) }", 0, ""),
        (
            "func load(_ key: String) -> String? { Foundation.ProcessInfo.processInfo.environment[key] }",
            1,
            "confirmed",
        ),
        (
            "typealias Runtime = Foundation.ProcessInfo\nfunc load(_ key: String) -> String? { Runtime.processInfo.environment[key] }",
            1,
            "confirmed",
        ),
        (
            "struct Service {}\nextension Service { func load(_ key: String) -> String? { read(key) } }",
            0,
            "",
        ),
        (
            "struct Service {}\nextension Service { func load(_ key: String) -> String? { ProcessInfo.processInfo.environment[key] } }",
            1,
            "confirmed",
        ),
        (
            "protocol Provider { var processInfo: ProcessInfo { get } }\nfunc load(_ provider: any Provider, _ key: String) -> String? { provider.processInfo.environment[key] }",
            0,
            "unknown",
        ),
        (
            "struct Local { var environment: [String:String] }\nstruct Mock { var processInfo: Local }\nfunc load(_ ProcessInfo: Mock, _ key: String) -> String? { ProcessInfo.processInfo.environment[key] }",
            0,
            "",
        ),
    ] {
        repo.write("App.swift", &format!("import Foundation\n{source}\n"));
        repo.git(&["add", "-A"]);
        let result = repo.check(&["check", "--staged", "--base", "HEAD", "--json"]);
        assert_eq!(result.code, code, "{source} {result:?}");
        if !confidence.is_empty() {
            let key = if code == 1 { "breaks" } else { "not_sure" };
            assert_eq!(
                result.json()[key][0]["evidence"]["confidence"],
                confidence,
                "{source} {result:?}"
            );
        }
    }
}

fn contract(packs: &[&str]) {
    let mut engine = Engine::new();
    let setup = engine
        .run(
            "syntax.configure",
            json!({"packs":checkout().join("packs"),"grammars":checkout().join("build/grammars")}),
        )
        .unwrap();
    assert_eq!(setup["problems"], json!([]));
    for name in packs {
        let lang = languages().into_iter().find(|l| l.pack == *name).unwrap();
        assert_eq!(lang.observe(&mut engine), ["yes"; 8], "{name}");
    }
}

#[test]
fn c_and_cpp_meet_the_common_contract() {
    contract(&["c", "cpp"]);
}

#[test]
fn php_meets_the_common_contract() {
    contract(&["php"]);
}

#[test]
fn dotnet_meets_the_common_contract() {
    contract(&["csharp"]);
}

#[test]
fn jvm_meets_the_common_contract() {
    contract(&["java", "kotlin"]);
}
