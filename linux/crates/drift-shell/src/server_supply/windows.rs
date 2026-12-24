//! Windows installs an interpreter and a script as distinct arguments.
//! Never run a generated command file through a shell. A versioned folder
//! is published only after both the program and its entry point exist.
use super::{Failure, Provide, make};
use sha2::{Digest, Sha256};
fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}
use std::{
    fs,
    path::{Path, PathBuf},
};
const LOCK: &[u8] = include_bytes!("../../../../../servers/npm/package-lock.json");
const PACKAGE: &[u8] = include_bytes!("../../../../../servers/npm/package.json");
const NODE: &str = "node-v26.14.0-win-x64";
const SUM: &str = "3a86e25cddbf8d669289f91130c59ba6b0d4a0f4726a5a1d85f26ea50806920c";

fn fail(reason: impl std::fmt::Display) -> Failure {
    Failure::Failed(reason.to_string())
}
fn text(path: &Path) -> Result<&str, Failure> {
    path.to_str()
        .ok_or_else(|| fail("Invalid installation path"))
}
fn command(files: &[PathBuf]) -> Result<Vec<String>, Failure> {
    files
        .iter()
        .map(|p| {
            if !p.is_file() {
                return Err(fail("The server installation is incomplete"));
            }
            Ok(text(p)?.to_owned())
        })
        .collect()
}

#[cfg(windows)]
/// Install the pack's first missing server in a private data folder.
/// The returned command prefix precedes the arguments from the pack.
///
/// # Errors
/// No matching recipe, unavailable tool or incomplete installation.
pub fn get(home: &Path, provide: &Provide, program: &str) -> Result<Vec<String>, Failure> {
    let search = std::env::var_os("PATH").unwrap_or_default();
    let tools = std::env::split_paths(&search)
        .filter(|p| p.is_absolute())
        .collect::<Vec<_>>();
    Install {
        home,
        tools: &tools,
    }
    .get(provide, program, |exe, args, dir, env| {
        super::run(exe, args, dir, &[], env, "Getting the language server")
    })
}

struct Install<'a> {
    home: &'a Path,
    tools: &'a [PathBuf],
}
struct Part(PathBuf);
impl Drop for Part {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
enum Recipe {
    Npm(PathBuf),
    Go,
    Ruby(PathBuf),
}
impl Install<'_> {
    fn tool(&self, name: &str, what: &str) -> Result<PathBuf, Failure> {
        self.tools
            .iter()
            .map(|p| p.join(name))
            .find(|p| p.is_file())
            .ok_or_else(|| Failure::Needs(what.into()))
    }
    fn get(
        &self,
        p: &Provide,
        program: &str,
        mut run: impl FnMut(&Path, &[&str], &Path, &[(&str, &str)]) -> Result<String, Failure>,
    ) -> Result<Vec<String>, Failure> {
        let version = p.version.as_deref().unwrap_or_default();
        let pinned = !version.is_empty()
            && version.len() < 64
            && version
                .bytes()
                .all(|b| b.is_ascii_digit() || matches!(b, b'v' | b'.' | b'-'));
        let (tag, recipe) = match (p.by.as_str(), p.package.as_str(), program) {
            ("npm", "pyright", "pyright-langserver")
            | ("npm", "typescript-language-server", "typescript-language-server")
            | (
                "npm",
                "vscode-langservers-extracted",
                "vscode-css-language-server"
                | "vscode-html-language-server"
                | "vscode-json-language-server",
            ) => {
                let packages: serde_json::Value = serde_json::from_slice(LOCK).map_err(fail)?;
                let package = format!("node_modules/{}", p.package);
                let script = packages["packages"][&package]["bin"][program]
                    .as_str()
                    .ok_or_else(|| fail("Missing entry point in the server lockfile"))?;
                let digest = hex(&Sha256::digest(LOCK));
                (
                    format!("{NODE}-{}", &digest[..16]),
                    Recipe::Npm(Path::new(&package).join(script)),
                )
            }
            ("go", "golang.org/x/tools/gopls", "gopls") if pinned => {
                (format!("gopls-{version}"), Recipe::Go)
            }
            ("gem", "ruby-lsp", "ruby-lsp") if pinned => (
                format!("ruby-lsp-{version}"),
                Recipe::Ruby(self.tool("ruby.exe", "Ruby 3 or newer")?),
            ),
            _ => return Err(fail("Unsupported language server recipe")),
        };
        let dest = self.home.join(&tag);
        let launch = |folder: &Path| -> Result<Vec<String>, Failure> {
            match &recipe {
                Recipe::Npm(script) => {
                    command(&[folder.join(NODE).join("node.exe"), folder.join(script)])
                }
                Recipe::Go => command(&[folder.join("gopls.exe")]),
                Recipe::Ruby(ruby) => {
                    let bin = folder.join("bin/ruby-lsp");
                    command(&[ruby.clone(), bin.clone()])?;
                    Ok(vec![
                        text(ruby)?.into(),
                        "-e".into(),
                        "require 'rubygems'; Gem.use_paths(ARGV.shift, Gem.path); load ARGV.shift"
                            .into(),
                        "--".into(),
                        text(folder)?.into(),
                        text(&bin)?.into(),
                    ])
                }
            }
        };
        if dest.is_dir() {
            return launch(&dest);
        }
        let token = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_err(fail)?
            .as_nanos();
        let stage = self
            .home
            .join(format!(".part-{}-{token}", std::process::id()));
        fs::create_dir(&stage).map_err(fail)?;
        let _cleanup = Part(stage.clone());
        match &recipe {
            Recipe::Npm(_) => {
                let system = std::env::var_os("SystemRoot")
                    .map(PathBuf::from)
                    .filter(|p| p.is_absolute())
                    .unwrap_or_else(|| PathBuf::from("C:/Windows"))
                    .join("System32");
                let url = format!("https://nodejs.org/dist/v26.14.0/{NODE}.zip");
                run(
                    &system.join("curl.exe"),
                    &[
                        "-q",
                        "--fail",
                        "--silent",
                        "--show-error",
                        "--max-time",
                        "180",
                        "--max-filesize",
                        "134217728",
                        "-o",
                        "node.zip",
                        &url,
                    ],
                    &stage,
                    &[],
                )?;
                let zip = stage.join("node.zip");
                let mut data = fs::File::open(&zip).map_err(fail)?;
                let mut hash = Sha256::new();
                let mut buffer = [0u8; 32768];
                loop {
                    let n = std::io::Read::read(&mut data, &mut buffer).map_err(fail)?;
                    if n == 0 {
                        break;
                    }
                    hash.update(&buffer[..n]);
                }
                drop(data);
                if hex(&hash.finalize()) != SUM {
                    return Err(fail("Node checksum mismatch"));
                }
                run(&system.join("tar.exe"), &["-xf", "node.zip"], &stage, &[])?;
                fs::remove_file(zip).map_err(fail)?;
                fs::write(stage.join("package.json"), PACKAGE).map_err(fail)?;
                fs::write(stage.join("package-lock.json"), LOCK).map_err(fail)?;
                fs::write(stage.join("empty.npmrc"), []).map_err(fail)?;
                let node = stage.join(NODE);
                let script = node.join("node_modules/npm/bin/npm-cli.js");
                run(
                    &node.join("node.exe"),
                    &[
                        text(&script)?,
                        "ci",
                        "--ignore-scripts",
                        "--no-audit",
                        "--no-fund",
                        "--no-bin-links",
                        "--userconfig",
                        "empty.npmrc",
                    ],
                    &stage,
                    &[],
                )?;
            }
            Recipe::Go => {
                let go = self.tool("go.exe", "Go")?;
                run(
                    &go,
                    &["install", &format!("{}@{version}", p.package)],
                    &stage,
                    &[("GOBIN", text(&stage)?), ("GOWORK", "off")],
                )?;
            }
            Recipe::Ruby(ruby) => {
                let major = run(
                    ruby,
                    &["-e", "print RUBY_VERSION.split('.').first"],
                    &stage,
                    &[],
                )?;
                if major.trim().parse::<u32>().unwrap_or(0) < 3 {
                    return Err(Failure::Needs("Ruby 3 or newer".into()));
                }
                let bin = stage.join("bin");
                make(&bin)?;
                run(
                    ruby,
                    &[
                        "-rrubygems/gem_runner",
                        "-e",
                        "Gem::GemRunner.new.run(ARGV)",
                        "--",
                        "install",
                        "ruby-lsp",
                        "--version",
                        version,
                        "--install-dir",
                        text(&stage)?,
                        "--bindir",
                        text(&bin)?,
                        "--no-document",
                    ],
                    &stage,
                    &[],
                )?;
            }
        }
        launch(&stage)?;
        if let Err(error) = fs::rename(&stage, &dest)
            && !dest.is_dir()
        {
            return Err(fail(error));
        }
        launch(&dest)
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::fs;
    fn npm() -> Provide {
        Provide {
            by: "npm".into(),
            package: "pyright".into(),
            version: None,
        }
    }

    #[test]
    fn rejects_a_bad_windows_node_before_unpacking_or_starting_it() {
        let root = super::super::tests::temporary("win-node");
        let setup = Install {
            home: &root,
            tools: &[],
        };
        let mut calls = 0;
        let result = setup.get(&npm(), "pyright-langserver", |exe, args, dir, _| {
            calls += 1;
            assert!(exe.ends_with("curl.exe"));
            assert!(args.contains(&"-q"));
            fs::write(dir.join("node.zip"), b"wrong archive").unwrap();
            Ok(String::new())
        });
        assert!(result.is_err());
        assert_eq!(calls, 1);
        assert!(!root.join("node.zip").exists());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn windows_server_supply_publishes_only_complete_pinned_installs() {
        let root = super::super::tests::temporary("win-go");
        fs::write(root.join("go.exe"), "fake").unwrap();
        let setup = Install {
            home: &root,
            tools: std::slice::from_ref(&root),
        };
        let provide = Provide {
            by: "go".into(),
            package: "golang.org/x/tools/gopls".into(),
            version: Some("v0.24.0".into()),
        };
        let mut calls = 0;
        let command = setup
            .get(&provide, "gopls", |exe, args, _, env| {
                calls += 1;
                assert_eq!(exe, root.join("go.exe"));
                assert_eq!(args, ["install", "golang.org/x/tools/gopls@v0.24.0"]);
                let bin = env.iter().find(|(k, _)| *k == "GOBIN").unwrap().1;
                fs::write(Path::new(bin).join("gopls.exe"), "server").unwrap();
                Ok(String::new())
            })
            .unwrap();
        assert_eq!(calls, 1);
        assert_eq!(fs::read_to_string(&command[0]).unwrap(), "server");
        assert_eq!(
            command,
            setup
                .get(&provide, "gopls", |_, _, _, _| panic!("must reuse"))
                .unwrap()
        );
        assert!(
            setup
                .get(&provide, "../gopls", |_, _, _, _| panic!("unsafe path"))
                .is_err()
        );
        assert!(
            setup
                .get(&npm(), "gopls", |_, _, _, _| panic!("wrong package"))
                .is_err()
        );
        fs::remove_dir_all(root).unwrap();
    }
}
