//! The language servers drift gets itself: the Mac's `ServerSupply`
//! (Sources/DriftCore/ServerSupply.swift), for Linux.
//!
//! A pack can say how drift gets the first server it names (`provide`,
//! docs/packs.md): by npm, from drift's own lockfile (`servers/npm` in
//! drift's resources), run with a Node that drift gets from nodejs.org at
//! the version and checksum it pins; by `go install`, with the Go that is
//! installed; or by `gem install`, with the Ruby 3 that is installed. Each
//! is got once, when a file of its language is opened and its program is
//! found nowhere, into drift's data folder (`$XDG_DATA_HOME/drift/servers`,
//! `~/.local/share/drift/servers`). Its program is then a script in that
//! folder's `bin`, which the engine looks in after the search path, so a
//! server you installed yourself is used before it.
//!
//! Getting one waits for programs (`curl`, `tar`, `sha256sum`, Node's
//! npm, `go`, `gem`): the shell calls [`ServerSupply::get_now`] away from
//! its main thread.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use serde_json::Value;

/// The Node the npm servers run with.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Node {
    /// Its version, as nodejs.org names it: `v26.14.0`.
    pub version: String,
    /// The SHA-256 of its Linux tarball (`.tar.gz`), by the machine it is
    /// for, as nodejs.org names it (`x64`, `arm64`).
    pub sums: Vec<(String, String)>,
    /// Where its releases are.
    pub feed: String,
}

impl Node {
    /// The Node drift pins: the Mac's, the newest long-term release, with
    /// nodejs.org's own SHASUMS256.txt for its Linux tarballs.
    #[must_use]
    pub fn pinned() -> Self {
        Self {
            version: "v26.14.0".to_owned(),
            sums: vec![
                (
                    "arm64".to_owned(),
                    "206121672327663b8b41d73a3a72bd412f4e5d336aad55cbdb3abe4af06787c7".to_owned(),
                ),
                (
                    "x64".to_owned(),
                    "a7fa9204c3f21869de0e3e6658ad8fbd119ade99de373d5791c3b72a7f34341c".to_owned(),
                ),
            ],
            feed: "https://nodejs.org/dist".to_owned(),
        }
    }
}

/// How drift gets a server itself, at a version it pins, as its pack
/// says: the engine's `provide`.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Provide {
    /// `npm`, `go`, or `gem`.
    pub by: String,
    /// What that tool calls it.
    pub package: String,
    /// The version got, for `go` and `gem`.
    pub version: Option<String>,
}

impl Provide {
    /// The engine's `provide`, if `value` is one.
    #[must_use]
    pub fn read(value: &Value) -> Option<Self> {
        Some(Self {
            by: value.get("by")?.as_str()?.to_owned(),
            package: value.get("package")?.as_str()?.to_owned(),
            version: value
                .get("version")
                .and_then(Value::as_str)
                .map(str::to_owned),
        })
    }
}

/// Why a server could not be got.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Failure {
    /// It is got with a tool that is not installed, which drift does not
    /// get: Go, or Ruby 3.
    Needs(String),
    /// Something went wrong on the way, in these words.
    Failed(String),
}

/// This machine, as nodejs.org names it.
#[must_use]
pub fn machine() -> Option<&'static str> {
    match std::env::consts::ARCH {
        "x86_64" => Some("x64"),
        "aarch64" => Some("arm64"),
        _ => None,
    }
}

/// What to tell a person when the server `name` could not be got;
/// `install` is how its pack says to get it.
#[must_use]
pub fn notice(name: &str, install: Option<&str>, failure: &Failure) -> String {
    let why = match failure {
        Failure::Needs(tool) => format!("it needs {tool}, which is not installed"),
        Failure::Failed(words) => words.clone(),
    };
    let instead = install
        .filter(|install| !install.is_empty())
        .map_or(String::new(), |install| {
            format!(". To get {name} yourself: {install}")
        });
    format!("drift could not get {name}: {why}{instead}")
}

/// What the Settings window says of how a server stands: found where,
/// or got when, or how to get it. The Mac's `Known.standing`.
#[must_use]
pub fn standing(
    found: Option<&Path>,
    bin: &Path,
    provided: bool,
    gets: bool,
    yours: bool,
    title: &str,
    install: Option<&str>,
) -> String {
    if let Some(found) = found {
        return if found.parent() == Some(bin) {
            "Got by drift".to_owned()
        } else {
            format!("Installed: {}", found.display())
        };
    }
    if provided && gets && !yours {
        return format!("drift gets it when the first {title} file is opened");
    }
    install.filter(|install| !install.is_empty()).map_or_else(
        || "Not installed".to_owned(),
        |install| format!("Not installed. To get it: {install}"),
    )
}

/// The language servers drift gets itself, and where.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ServerSupply {
    /// Where the servers go.
    pub folder: PathBuf,
    /// drift's own npm lockfile: a folder with a package.json and a
    /// package-lock.json.
    pub npm: PathBuf,
    /// The Node the npm servers run with.
    pub node: Node,
}

#[cfg(unix)]
impl ServerSupply {
    /// The servers of this user, in `data` (drift's data folder), with the
    /// lockfile in drift's `servers` resources.
    #[must_use]
    pub fn standard(data: &Path, servers: &Path) -> Self {
        Self {
            folder: data.join("servers"),
            npm: servers.join("npm"),
            node: Node::pinned(),
        }
    }

    /// Where each server's program is.
    #[must_use]
    pub fn bin(&self) -> PathBuf {
        self.folder.join("bin")
    }

    /// Whether `program` has been got.
    #[must_use]
    pub fn has(&self, program: &str) -> bool {
        is_program(&self.bin().join(program))
    }

    /// Gets `provide`'s server, whose program is `program`, with the tools
    /// on `path`, waiting for it; and says where its program is.
    ///
    /// # Errors
    /// When it cannot be got: a tool it needs is not installed, or a step
    /// failed, in words to show.
    pub fn get_now(
        &self,
        provide: &Provide,
        program: &str,
        path: &[PathBuf],
    ) -> Result<PathBuf, Failure> {
        make(&self.bin())?;
        match provide.by.as_str() {
            "npm" => self.get_by_npm(program)?,
            "go" => self.get_by_go(provide, path)?,
            "gem" => self.get_by_gem(provide, program, path)?,
            other => {
                return Err(Failure::Failed(format!(
                    "drift does not know how to get a server by {other}"
                )));
            }
        }
        if !self.has(program) {
            return Err(Failure::Failed(format!(
                "{} was installed and has no program called {program}",
                provide.package
            )));
        }
        Ok(self.bin().join(program))
    }

    // MARK: npm

    fn get_by_npm(&self, program: &str) -> Result<(), Failure> {
        let node = self.node_program()?;
        let lockfile = self.npm.join("package-lock.json");
        if !lockfile.is_file() {
            return Err(Failure::Failed(
                "drift's own lockfile is not where drift is installed".to_owned(),
            ));
        }
        let sum = sha256(&lockfile)?;
        let installed = self.folder.join("npm");
        let stamp = installed.join(".drift-lock-sum");
        if std::fs::read_to_string(&stamp).ok().as_deref() != Some(sum.as_str()) {
            let part = self.folder.join("npm.part");
            let _ = std::fs::remove_dir_all(&part);
            make(&part)?;
            for file in ["package.json", "package-lock.json"] {
                std::fs::copy(self.npm.join(file), part.join(file)).map_err(|error| {
                    Failure::Failed(format!("could not copy drift's {file}: {error}"))
                })?;
            }
            let node_bin = node.parent().map(Path::to_path_buf).unwrap_or_default();
            let npm_script = node_bin
                .parent()
                .map(|home| home.join("lib/node_modules/npm/bin/npm-cli.js"))
                .unwrap_or_default();
            // As the lockfile says, and running nothing a package holds:
            // none of these servers needs a script to install.
            run(
                &node,
                &[
                    npm_script.to_string_lossy().as_ref(),
                    "ci",
                    "--ignore-scripts",
                    "--no-audit",
                    "--no-fund",
                    "--omit=dev",
                ],
                &part,
                &[node_bin],
                &[],
                "npm ci",
            )?;
            let _ = std::fs::write(part.join(".drift-lock-sum"), &sum);
            replace(&installed, &part)?;
        }
        let script = installed.join("node_modules/.bin").join(program);
        if !script.exists() {
            return Err(Failure::Failed(format!(
                "drift's npm servers have no program called {program}"
            )));
        }
        self.write_program(
            program,
            &format!(
                "exec {} {} \"$@\"",
                quoted(&node.to_string_lossy()),
                quoted(&script.to_string_lossy())
            ),
        )
    }

    /// drift's Node, got first if need be.
    fn node_program(&self) -> Result<PathBuf, Failure> {
        let home = self.folder.join("node");
        let program = home.join("bin/node");
        let stamp = home.join(".drift-version");
        if is_program(&program)
            && std::fs::read_to_string(&stamp).ok().as_deref() == Some(self.node.version.as_str())
        {
            return Ok(program);
        }
        let Some(machine) = machine() else {
            return Err(Failure::Failed(
                "drift has no Node for this machine".to_owned(),
            ));
        };
        let Some((_, sum)) = self.node.sums.iter().find(|(each, _)| each == machine) else {
            return Err(Failure::Failed(
                "drift has no Node for this machine".to_owned(),
            ));
        };
        make(&self.folder)?;
        let name = format!("node-{}-linux-{machine}", self.node.version);
        let tarball = self.folder.join(format!("{name}.tar.gz"));
        let source = format!(
            "{}/{}/{name}.tar.gz",
            self.node.feed.trim_end_matches('/'),
            self.node.version
        );
        let got = (|| {
            run(
                Path::new("curl"),
                &[
                    "-fsSL",
                    "--retry",
                    "3",
                    "--proto",
                    "=https,file",
                    "-o",
                    tarball.to_string_lossy().as_ref(),
                    &source,
                ],
                &self.folder,
                &[],
                &[],
                "downloading Node",
            )?;
            if sha256(&tarball)? != *sum {
                return Err(Failure::Failed(
                    "the Node that was downloaded is not the one drift pins (its checksum differs)"
                        .to_owned(),
                ));
            }
            let part = self.folder.join("node.part");
            let _ = std::fs::remove_dir_all(&part);
            make(&part)?;
            run(
                Path::new("tar"),
                &[
                    "-xzf",
                    tarball.to_string_lossy().as_ref(),
                    "-C",
                    part.to_string_lossy().as_ref(),
                    "--strip-components",
                    "1",
                ],
                &self.folder,
                &[],
                &[],
                "unpacking Node",
            )?;
            let _ = std::fs::write(part.join(".drift-version"), &self.node.version);
            replace(&home, &part)
        })();
        let _ = std::fs::remove_file(&tarball);
        got.map(|()| program)
    }

    // MARK: go and gem

    fn get_by_go(&self, provide: &Provide, path: &[PathBuf]) -> Result<(), Failure> {
        let (Some(go), Some(version)) = (find("go", path), &provide.version) else {
            return Err(Failure::Needs("Go".to_owned()));
        };
        // Built where its program is looked for. A Go older than the
        // server wants gets the one it wants, as Go does by itself.
        let bin = self.bin();
        run(
            &go,
            &["install", &format!("{}@{version}", provide.package)],
            &self.folder,
            path,
            &[("GOBIN", bin.to_string_lossy().as_ref())],
            "go install",
        )
        .map(|_| ())
    }

    fn get_by_gem(
        &self,
        provide: &Provide,
        program: &str,
        path: &[PathBuf],
    ) -> Result<(), Failure> {
        let too_old = || Failure::Needs("Ruby 3 or later".to_owned());
        let (Some(ruby), Some(gem), Some(version)) =
            (find("ruby", path), find("gem", path), &provide.version)
        else {
            return Err(too_old());
        };
        let said = run(
            &ruby,
            &["-e", "print RUBY_VERSION"],
            &self.folder,
            path,
            &[],
            "asking Ruby its version",
        )?;
        let major: String = said.chars().take_while(char::is_ascii_digit).collect();
        if major.parse::<u32>().map_or(true, |major| major < 3) {
            return Err(too_old());
        }
        let gems = self.folder.join("gems");
        let gems_bin = gems.join("bin");
        run(
            &gem,
            &[
                "install",
                &provide.package,
                "--version",
                version,
                "--install-dir",
                gems.to_string_lossy().as_ref(),
                "--bindir",
                gems_bin.to_string_lossy().as_ref(),
                "--no-document",
            ],
            &self.folder,
            path,
            &[],
            "gem install",
        )?;
        // Run with the Ruby it was installed with, which finds it in
        // drift's folder and the rest where that Ruby keeps them. Its own
        // folder of programs is on the path too, and that Ruby's: ruby-lsp
        // starts itself again under Bundler, which looks for it there.
        let script = gems_bin.join(program);
        let ruby_folder = ruby.parent().map(Path::to_path_buf).unwrap_or_default();
        self.write_program(
            program,
            &format!(
                "GEM_PATH={}\"${{GEM_PATH:+:$GEM_PATH}}\" PATH={}:{}:\"$PATH\" exec {} {} \"$@\"",
                quoted(&gems.to_string_lossy()),
                quoted(&gems_bin.to_string_lossy()),
                quoted(&ruby_folder.to_string_lossy()),
                quoted(&ruby.to_string_lossy()),
                quoted(&script.to_string_lossy())
            ),
        )
    }

    /// A program called `name` in `bin` that runs `line`.
    fn write_program(&self, name: &str, line: &str) -> Result<(), Failure> {
        use std::os::unix::fs::PermissionsExt;
        let file = self.bin().join(name);
        let text = format!(
            "#!/bin/sh\n# Got by drift (ServerSupply), and got again by it when need be.\n{line}\n"
        );
        let beside = self.bin().join(format!(".{name}.new"));
        std::fs::write(&beside, text)
            .and_then(|()| {
                std::fs::set_permissions(&beside, std::fs::Permissions::from_mode(0o755))
            })
            .and_then(|()| std::fs::rename(&beside, &file))
            .map_err(|error| Failure::Failed(format!("could not write {name}: {error}")))
    }
}

/// Whether `path` is a program.
#[cfg(unix)]
fn is_program(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    std::fs::metadata(path)
        .is_ok_and(|found| found.is_file() && found.permissions().mode() & 0o111 != 0)
}

/// The first program called `name` in `path`.
#[cfg(unix)]
fn find(name: &str, path: &[PathBuf]) -> Option<PathBuf> {
    path.iter()
        .map(|folder| folder.join(name))
        .find(|program| is_program(program))
}

/// `text` in single quotes, for a shell.
#[must_use]
pub fn quoted(text: &str) -> String {
    format!("'{}'", text.replace('\'', "'\\''"))
}

fn make(folder: &Path) -> Result<(), Failure> {
    std::fs::create_dir_all(folder).map_err(|error| {
        Failure::Failed(format!(
            "could not make {}: {error}",
            folder
                .file_name()
                .map_or_else(String::new, |name| name.to_string_lossy().into_owned())
        ))
    })
}

/// Puts `part` where `place` is, and what was there out of the way.
#[cfg(unix)]
fn replace(place: &Path, part: &Path) -> Result<(), Failure> {
    let _ = std::fs::remove_dir_all(place);
    std::fs::rename(part, place).map_err(|error| {
        Failure::Failed(format!(
            "could not put {} in place: {error}",
            place
                .file_name()
                .map_or_else(String::new, |name| name.to_string_lossy().into_owned())
        ))
    })
}

/// The SHA-256 of a file, in hex, by `sha256sum`.
#[cfg(unix)]
fn sha256(file: &Path) -> Result<String, Failure> {
    let said = run(
        Path::new("sha256sum"),
        &[file.to_string_lossy().as_ref()],
        file.parent().unwrap_or(Path::new("/")),
        &[],
        &[],
        "checking a checksum",
    )?;
    said.split_whitespace()
        .next()
        .map(str::to_owned)
        .ok_or_else(|| Failure::Failed("sha256sum said nothing".to_owned()))
}

/// Runs `program` in `folder`, with `path` ahead of the search path and
/// `environment` set, and says what it printed; fails, in a line, if it
/// fails.
fn run(
    program: &Path,
    arguments: &[&str],
    folder: &Path,
    path: &[PathBuf],
    environment: &[(&str, &str)],
    doing: &str,
) -> Result<String, Failure> {
    let searched = std::env::var_os("PATH").unwrap_or_else(|| "/usr/bin:/bin".into());
    let joined = std::env::join_paths(path.iter().cloned().chain(std::env::split_paths(&searched)))
        .unwrap_or(searched);
    let mut command = Command::new(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt as _;
        command.creation_flags(0x0800_0000);
        // Neither the project nor a user's npm configuration supplies a
        // script or interpreter option for a managed installation.
        for (key, _) in std::env::vars_os() {
            let name = key.to_string_lossy().to_ascii_uppercase();
            if name.starts_with("NPM_CONFIG_")
                || matches!(
                    name.as_str(),
                    "NODE_OPTIONS" | "NODE_PATH" | "RUBYOPT" | "RUBYLIB" | "GOFLAGS" | "GOWORK"
                )
            {
                command.env_remove(key);
            }
        }
    }
    command
        .args(arguments)
        .current_dir(folder)
        .env("PATH", joined)
        .stdin(Stdio::null());
    for (name, value) in environment {
        command.env(name, value);
    }
    let output = command
        .output()
        .map_err(|error| Failure::Failed(format!("{doing} could not be started: {error}")))?;
    let mut said = String::from_utf8_lossy(&output.stdout).into_owned();
    said.push_str(&String::from_utf8_lossy(&output.stderr));
    if !output.status.success() {
        let last = said
            .lines()
            .rev()
            .find(|line| !line.trim().is_empty())
            .unwrap_or("");
        return Err(Failure::Failed(if last.is_empty() {
            format!("{doing} failed")
        } else {
            format!("{doing} failed: {}", last.trim())
        }));
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use serde_json::json;

    pub(super) fn temporary(name: &str) -> PathBuf {
        let folder = std::env::temp_dir().join(format!(
            "drift-supply-{name}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |time| time.as_nanos())
        ));
        std::fs::create_dir_all(&folder).expect("a folder");
        folder
    }

    fn write(path: &Path, text: &str, executable: bool) {
        use std::os::unix::fs::PermissionsExt;
        std::fs::create_dir_all(path.parent().expect("a parent")).expect("folders");
        std::fs::write(path, text).expect("written");
        if executable {
            std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755))
                .expect("made a program");
        }
    }

    /// A Node of nodejs.org's layout whose `node` is a shell script: `ci`
    /// makes the server's program, as npm would; anything else is run.
    fn fake_node_feed(root: &Path) -> Node {
        let version = "v0.0.1";
        let machine = machine().expect("x64 or arm64");
        let name = format!("node-{version}-linux-{machine}");
        let tree = root.join("tree").join(&name);
        write(
            &tree.join("bin/node"),
            "#!/bin/sh\ncase \"$2\" in\nci) mkdir -p node_modules/.bin && printf '#!/bin/sh\\necho served \"$@\"\\n' > node_modules/.bin/fake-server && chmod +x node_modules/.bin/fake-server ;;\n*) exec sh \"$@\" ;;\nesac\n",
            true,
        );
        write(&tree.join("lib/node_modules/npm/bin/npm-cli.js"), "", false);
        let dist = root.join("feed").join(version);
        std::fs::create_dir_all(&dist).expect("the feed");
        let tarball = dist.join(format!("{name}.tar.gz"));
        let made = Command::new("tar")
            .arg("-czf")
            .arg(&tarball)
            .arg("-C")
            .arg(root.join("tree"))
            .arg(&name)
            .status()
            .expect("tar");
        assert!(made.success());
        Node {
            version: version.to_owned(),
            sums: vec![(machine.to_owned(), sha256(&tarball).expect("a sum"))],
            feed: format!("file://{}", root.join("feed").display()),
        }
    }

    #[test]
    fn an_npm_server_is_got_once_with_drift_s_node() {
        let root = temporary("npm");
        let npm = root.join("lock");
        write(&npm.join("package.json"), "{}", false);
        write(&npm.join("package-lock.json"), "{\"v\": 1}", false);
        let supply = ServerSupply {
            folder: root.join("data/servers"),
            npm,
            node: fake_node_feed(&root),
        };
        let provide = Provide::read(&json!({"by": "npm", "package": "fake"})).expect("read");
        assert!(!supply.has("fake-server"));
        let got = supply
            .get_now(&provide, "fake-server", &[])
            .expect("got it");
        assert_eq!(got, root.join("data/servers/bin/fake-server"));
        assert!(supply.has("fake-server"));
        let ran = Command::new(&got).arg("--stdio").output().expect("runs");
        assert_eq!(String::from_utf8_lossy(&ran.stdout), "served --stdio\n");

        // Got once: with the feed gone, it is still there, and got again
        // from what drift has.
        std::fs::remove_dir_all(root.join("feed")).expect("gone");
        supply.get_now(&provide, "fake-server", &[]).expect("again");
        let missing = supply.get_now(&provide, "other-server", &[]);
        assert_eq!(
            missing,
            Err(Failure::Failed(
                "drift's npm servers have no program called other-server".to_owned()
            ))
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_node_that_is_not_the_one_pinned_is_refused() {
        let root = temporary("sum");
        let npm = root.join("lock");
        write(&npm.join("package-lock.json"), "{}", false);
        let mut node = fake_node_feed(&root);
        node.sums[0].1 = "0".repeat(64);
        let supply = ServerSupply {
            folder: root.join("servers"),
            npm,
            node,
        };
        let provide = Provide::read(&json!({"by": "npm", "package": "fake"})).expect("read");
        assert_eq!(
            supply.get_now(&provide, "fake-server", &[]),
            Err(Failure::Failed(
                "the Node that was downloaded is not the one drift pins (its checksum differs)"
                    .to_owned()
            ))
        );
        assert!(!root.join("servers/node").exists(), "nothing is kept");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn go_and_gem_need_their_tools() {
        let root = temporary("tools");
        let supply = ServerSupply::standard(&root, &root.join("resources/servers"));
        assert_eq!(supply.folder, root.join("servers"));
        assert_eq!(supply.npm, root.join("resources/servers/npm"));
        let go = Provide::read(
            &json!({"by": "go", "package": "golang.org/x/tools/gopls", "version": "v0.24.0"}),
        )
        .expect("read");
        assert_eq!(go.version.as_deref(), Some("v0.24.0"));
        assert_eq!(
            supply.get_now(&go, "gopls", &[]),
            Err(Failure::Needs("Go".to_owned()))
        );
        let gem = Provide::read(&json!({"by": "gem", "package": "ruby-lsp", "version": "0.26.1"}))
            .expect("read");
        assert_eq!(
            supply.get_now(&gem, "ruby-lsp", &[]),
            Err(Failure::Needs("Ruby 3 or later".to_owned()))
        );
        let other = Provide::read(&json!({"by": "pip", "package": "x"})).expect("read");
        assert_eq!(
            supply.get_now(&other, "x", &[]),
            Err(Failure::Failed(
                "drift does not know how to get a server by pip".to_owned()
            ))
        );
        assert_eq!(Provide::read(&json!({"by": "npm"})), None);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn what_is_said() {
        assert_eq!(
            notice(
                "gopls",
                Some("go install golang.org/x/tools/gopls@latest"),
                &Failure::Needs("Go".to_owned())
            ),
            "drift could not get gopls: it needs Go, which is not installed. To get gopls yourself: go install golang.org/x/tools/gopls@latest"
        );
        assert_eq!(
            notice(
                "pyright",
                None,
                &Failure::Failed("npm ci failed".to_owned())
            ),
            "drift could not get pyright: npm ci failed"
        );
        let bin = Path::new("/d/servers/bin");
        assert_eq!(
            standing(
                Some(Path::new("/d/servers/bin/pyright-langserver")),
                bin,
                true,
                true,
                false,
                "Python",
                None
            ),
            "Got by drift"
        );
        assert_eq!(
            standing(
                Some(Path::new("/usr/bin/clangd")),
                bin,
                false,
                true,
                false,
                "C",
                None
            ),
            "Installed: /usr/bin/clangd"
        );
        assert_eq!(
            standing(
                None,
                bin,
                true,
                true,
                false,
                "Python",
                Some("npm i -g pyright")
            ),
            "drift gets it when the first Python file is opened"
        );
        assert_eq!(
            standing(
                None,
                bin,
                true,
                false,
                false,
                "Python",
                Some("npm i -g pyright")
            ),
            "Not installed. To get it: npm i -g pyright"
        );
        assert_eq!(
            standing(None, bin, false, true, false, "C", None),
            "Not installed"
        );
        assert_eq!(quoted("it's"), "'it'\\''s'");
        assert!(
            Node::pinned()
                .sums
                .iter()
                .any(|(machine, _)| machine == "x64")
        );
    }
}

/// Language servers installed in the Windows user's data folder.
#[cfg(any(windows, test))]
pub mod windows;
