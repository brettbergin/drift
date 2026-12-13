//! The language matrix's binding controls. Sources are parsed only.
mod common;
use common::Repo;

fn settings(ext: &str, helper: &str, cases: &[(&str, &str)]) {
    let repo = Repo::new();
    repo.write(".drift/flow.toml",&format!("[[require]]\nname='Config'\ncapability='config'\nonly_in=['config.{ext}::read_config']\n"));
    repo.write(&format!("config.{ext}"), helper);
    repo.commit("approved helper");
    for &(source, expected) in cases {
        repo.write(&format!("client.{ext}"), source);
        repo.git(&["add", "-A"]);
        let ran = repo.check(&["check", "--staged", "--base", "HEAD", "--json"]);
        assert_eq!(
            ran.code,
            i32::from(expected == "confirmed"),
            "{source} {ran:?}"
        );
        if !expected.is_empty() {
            let field = if expected == "confirmed" {
                "breaks"
            } else {
                "not_sure"
            };
            let found = &ran.json()[field][0];
            assert_eq!(
                found["evidence"]["confidence"], expected,
                "{source} {ran:?}"
            );
            assert_eq!(found["file"], format!("client.{ext}"));
        }
    }
}

#[test]
fn c_headers_macros_indirect_calls_and_shadowing() {
    settings(
        "c",
        "#include <stdlib.h>\nchar *read_config(char *key) { return getenv(key); }\n",
        &[
            (
                "#include <stdlib.h>\nchar *load(char *key) { return getenv(key); }\n",
                "confirmed",
            ),
            (
                "extern char *getenv(const char *);\nchar *load(char *s) { return getenv(s); }\n",
                "confirmed",
            ),
            (
                "extern char *read_config(char *);\nchar *load(char *s) { return read_config(s); }\n",
                "",
            ),
            (
                "#include <stdlib.h>\n#define LOOKUP(k) getenv(k)\nchar *load(char *s) { return LOOKUP(s); }\n",
                "unknown",
            ),
            (
                "#include <stdlib.h>\nchar *load(char *s) { char *(*read_var)(const char *) = getenv; return read_var(s); }\n",
                "unknown",
            ),
            (
                "char *load(char *(*getenv)(char *), char *s) { return getenv(s); }\n",
                "",
            ),
        ],
    );
}

#[test]
fn cpp_namespaces_and_using_declarations() {
    settings(
        "cpp",
        "#include <cstdlib>\nchar *read_config(char *key) { return std::getenv(key); }\n",
        &[
            (
                "#include <cstdlib>\nchar *load(char *key) { return std::getenv(key); }\n",
                "confirmed",
            ),
            (
                "#include <cstdlib>\nnamespace sys = std;\nchar *load(char *key) { return sys::getenv(key); }\n",
                "confirmed",
            ),
            (
                "#include <cstdlib>\nusing std::getenv;\nchar *load(char *key) { return getenv(key); }\n",
                "confirmed",
            ),
            (
                "namespace mock { char *getenv(char *); }\nchar *load(char *key) { return mock::getenv(key); }\n",
                "",
            ),
            (
                "char *read_config(char *);\nchar *load(char *s) { return read_config(s); }\n",
                "",
            ),
            (
                "#include <cstdlib>\nchar *load(char *key) { auto lookup = std::getenv; return lookup(key); }\n",
                "unknown",
            ),
        ],
    );
}

#[test]
fn php_import_aliases_namespaces_and_dynamic_method_calls() {
    settings(
        "php",
        "<?php\nfunction read_config($key) { return getenv($key); }\n",
        &[
            (
                "<?php\nnamespace App;\nfunction load($key) { return \\getenv($key); }\n",
                "confirmed",
            ),
            (
                "<?php\nnamespace App;\nuse function getenv as lookup;\nfunction load($key) { return lookup($key); }\n",
                "confirmed",
            ),
            (
                "<?php\nnamespace App;\nuse function Test\\getenv;\nfunction load($key) { return getenv($key); }\n",
                "",
            ),
            (
                "<?php\nnamespace App;\nuse function read_config as lookup;\nfunction load($key) { return lookup($key); }\n",
                "",
            ),
            (
                "<?php\nnamespace App;\nfunction getenv($key) { return $key; }\nfunction load($key) { return getenv($key); }\n",
                "",
            ),
            (
                "<?php\nfunction load($source, $key) { $method = 'getenv'; return $source->$method($key); }\n",
                "unknown",
            ),
        ],
    );
}

#[test]
fn dotnet_aliases_extension_methods_and_overloads() {
    settings(
        "cs",
        "using System;\nstring read_config(string key) => Environment.GetEnvironmentVariable(key);\n",
        &[
            (
                "using System;\nstring load(string key) => read_config(key);\n",
                "",
            ),
            (
                "using Env = System.Environment;\nstring load(string key) => Env.GetEnvironmentVariable(key);\n",
                "confirmed",
            ),
            (
                "using Env = Mock.Environment;\nstring load(string key) => Env.GetEnvironmentVariable(key);\n",
                "",
            ),
            (
                "using static System.Environment;\nstring load(string key) => GetEnvironmentVariable(key);\n",
                "confirmed",
            ),
            (
                "static class Config { public static string Load(this string key) => System.Environment.GetEnvironmentVariable(key); }\n",
                "confirmed",
            ),
            (
                "using System;\nstring load(string key) => Environment.GetEnvironmentVariable(key, EnvironmentVariableTarget.User);\n",
                "confirmed",
            ),
            (
                "string load(dynamic runtime, string key) => runtime.GetEnvironmentVariable(key);\n",
                "unknown",
            ),
            (
                "using System;\nstring load(Mock Environment, string key) => Environment.GetEnvironmentVariable(key);\n",
                "",
            ),
        ],
    );
}
#[test]
fn java_static_imports_shadowing_and_overloads() {
    settings(
        "java",
        "class Config { static String read_config(String key) { return System.getenv(key); } }\n",
        &[
            (
                "class App { String load(String key) { return Config.read_config(key); } }\n",
                "",
            ),
            (
                "import static java.lang.System.getenv;\nclass App { String load(String key) { return getenv(key); } }\n",
                "confirmed",
            ),
            (
                "class App { String load(String key) { return java.lang.System.getenv(key); } }\n",
                "confirmed",
            ),
            (
                "class App { Object load() { return System.getenv(); } }\n",
                "confirmed",
            ),
            (
                "class App { String load(Mock System, String key) { return System.getenv(key); } }\n",
                "",
            ),
            (
                "class App { String load(Provider p, String key) { return p.getenv(key); } }\n",
                "unknown",
            ),
            (
                "import static other.Source.getenv;\nclass App { String load(String key) { return getenv(key); } }\n",
                "",
            ),
        ],
    );
}

#[test]
fn kotlin_aliases_overloads_and_extension_functions() {
    settings(
        "kt",
        "fun read_config(key: String) = System.getenv(key)\n",
        &[
            ("fun load(key: String) = read_config(key)\n", ""),
            (
                "import java.lang.System as Runtime\nfun load(key: String) = Runtime.getenv(key)\n",
                "confirmed",
            ),
            (
                "import java.lang.System.getenv as lookup\nfun load(key: String) = lookup(key)\n",
                "confirmed",
            ),
            ("fun String.load() = System.getenv(this)\n", "confirmed"),
            ("fun all() = System.getenv()\n", "confirmed"),
            (
                "fun load(System: Mock, key: String) = System.getenv(key)\n",
                "",
            ),
            (
                "fun load(provider: Provider, key: String) = provider.getenv(key)\n",
                "unknown",
            ),
            (
                "import other.Source as System\nfun load(key: String) = System.getenv(key)\n",
                "",
            ),
        ],
    );
}
