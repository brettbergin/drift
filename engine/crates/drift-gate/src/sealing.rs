//! `drift gate seal` and `drift gate accept`: the two commands that
//! change what the gate holds (docs/gate.md, The seal).
//!
//! `seal` shows what changed since the last seal by an owner, in
//! words, and signs the files as they are with a person's SSH key.
//! `accept` writes a break into `.drift/accepted.toml`, where it waits
//! for a seal like any change.
//!
//! What makes sealing a person's act is the key, and only the key: one
//! in an agent that confirms each use, on a security key, or under a
//! passphrase asks the person. Asking on a terminal first is a
//! courtesy and is not a control: any program can give `--yes`. A key
//! in a file with no passphrase is read by whatever runs as the
//! person, and a seal by it says only that; `seal` warns when it is
//! handed one.

use std::fs;
use std::io::{BufRead as _, IsTerminal as _, Write as _};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use crate::accepted::{ACCEPTED, AcceptedFile};
use crate::breaks::Status;
use crate::check;
use crate::describe_change::Effect;
use crate::owners::{self, NAMESPACE, OWNERS, Owner};
use crate::resources::Asked;
use crate::seal::{
    self, Files, Ground, HOW, History, Private, SEAL, Said, Seal, State, Trust, ssh_keygen,
};
use crate::{EXIT_BAD, EXIT_BLOCKED, EXIT_CLEAN};

/// What `drift gate seal --help` says.
pub const SEAL_USAGE: &str = "\
drift gate seal: sign this folder's assertions as they are, as an owner.

Usage: drift-check gate seal [PATH] [options]

Shows what changed in .drift/flow.toml, .drift/accepted.toml, and
.drift/owners since the last seal by an owner, in words, asks, and
writes .drift/seal: an SSH signature over the three files. Commit it
with the change.

  --init               start sealing here: write .drift/owners with your
                       key, and the first seal
  --key FILE           the key to sign with: a private key, or a .pub
                       whose private key an ssh-agent holds. Otherwise
                       git config drift.sealkey; user.signingkey when
                       gpg.format is ssh; the first key the agent offers
  --identity NAME      with --init, who you are in .drift/owners (else
                       git's user.email); with --add-owner, who they are
  --add-owner FILE     add the public key in FILE as an owner, and seal
  --remove-owner NAME  take an owner out, and seal
  --owners FILE        the owners that count, pinned from outside the
                       repository (or DRIFT_OWNERS), as for drift check
  --yes                do not ask before signing
  --status             say how the seal stands and what changed; sign
                       nothing (--json for a program)
  --commit REV         with --status: the seal of the commit REV, held
                       to the owners of its first parent (--before REV
                       for another commit's), as a hook asks
  -h, --help           this

The signature is the control, not the question: use a key that asks you
(an ssh-agent that confirms, a security key, a passphrase). A key in a
file with no passphrase can be used by any program running as you.

Exit status: 0 sealed (or with --status, sealed or not sealing here);
1 not sealed (declined, or --status found it unsealed); 2 it could not
be done.
";

/// What `drift gate accept --help` says.
pub const ACCEPT_USAGE: &str = "\
drift gate accept: write a break into .drift/accepted.toml.

Usage: drift-check gate accept FINGERPRINT... --why REASON [options]
       drift-check gate accept --all-current --why REASON [options]

A fingerprint is in every report of drift check. The entry says who,
when, and why, and waits for a seal: drift gate seal.

  --why REASON     why it is accepted (needed)
  --by NAME        who accepts it (else who git says you are)
  --all-current    accept every break that blocks now: for adopting the
                   gate on a codebase that exists
  --force          accept a fingerprint that is not a break now
  --folder DIR     the folder (by default as drift check finds it)
  --packs DIR, --grammars DIR   as for drift check
  -h, --help       this

Exit status: 0 written (or already accepted); 2 it could not be done.
";

/// `drift gate seal ...` and `drift gate accept ...`: `args` from the
/// word after `gate`.
#[must_use]
pub fn main(args: &[String]) -> i32 {
    let (name, done) = match args.first().map(String::as_str) {
        Some("seal") => ("seal", seal_main(&args[1..])),
        Some("accept") => ("accept", accept_main(&args[1..])),
        _ => {
            eprintln!("drift gate: seal or accept\n\n{SEAL_USAGE}\n{ACCEPT_USAGE}");
            return EXIT_BAD;
        }
    };
    match done {
        Ok(code) => code,
        Err(why) => {
            eprintln!("drift gate {name}: {why}");
            EXIT_BAD
        }
    }
}

/// The folder asked for, where its repository is, and the folder from
/// the repository's top: as `drift check` finds them.
fn place(path: Option<&Path>) -> Result<(PathBuf, Option<History>, PathBuf), String> {
    let here = std::env::current_dir()
        .map_err(|why| format!("the current folder cannot be read: {why}"))?;
    let folder = match path {
        Some(path) => {
            let whole = fs::canonicalize(here.join(path))
                .map_err(|why| format!("{}: {why}", path.display()))?;
            if !whole.is_dir() {
                return Err(format!("{} is not a folder", path.display()));
            }
            whole
        }
        None => History::discover(&here)
            .and_then(|history| fs::canonicalize(history.top()).ok())
            .unwrap_or(here),
    };
    let history = History::discover(&folder);
    let sub = history
        .as_ref()
        .and_then(|history| fs::canonicalize(history.top()).ok())
        .and_then(|top| folder.strip_prefix(top).ok().map(Path::to_path_buf))
        .unwrap_or_default();
    Ok((folder, history, sub))
}

/// A key to seal with.
pub struct Key {
    /// The file `ssh-keygen` is given.
    file: PathBuf,
    /// Whether the private key is an ssh-agent's (the file is public).
    agent: bool,
    /// The public key's type.
    pub keytype: String,
    /// The public key, in base64.
    pub key: String,
    /// Whether it is a private key in a file with no passphrase.
    pub plain: bool,
    /// How it was chosen, in words.
    pub from: String,
    _scratch: Option<Private>,
}

const NO_KEY: &str = "no key to seal with. Give one with --key, or name one once: \
git config drift.sealkey ~/.ssh/id_ed25519 (a key git signs with, user.signingkey with \
gpg.format ssh, or the first key an ssh-agent offers, is used too). To make one: \
ssh-keygen -t ed25519 -f ~/.ssh/drift_seal, with a passphrase, or better a security key \
(ssh-keygen -t ed25519-sk): the key is what makes a seal a person's";

impl Key {
    /// A public key written out, whose private key an agent holds.
    fn public(text: &str, from: &str) -> Result<Self, String> {
        let (keytype, key) = owners::public_key(text)
            .ok_or_else(|| format!("{from} is not a public key (a type and a key)"))?;
        let scratch = Private::new()?;
        let file = scratch.file("seal.pub", format!("{keytype} {key}\n").as_bytes())?;
        Ok(Self {
            file,
            agent: true,
            keytype,
            key,
            plain: false,
            from: from.to_string(),
            _scratch: Some(scratch),
        })
    }

    /// The key in the file at `path`: a private key, or a public one
    /// whose private key an agent holds.
    fn at(path: &Path, from: &str) -> Result<Self, String> {
        let text = fs::read(path).map_err(|why| format!("the key {}: {why}", path.display()))?;
        let text = String::from_utf8_lossy(&text);
        let said = path.to_string_lossy();
        if let Some((keytype, key)) = owners::public_key(&text) {
            // A public key: its private key is an agent's, or, with no
            // agent to ask, the file beside it.
            let beside = path.with_extension("");
            let agent = std::env::var_os("SSH_AUTH_SOCK").is_some_and(|sock| !sock.is_empty());
            if !agent && path.extension().is_some_and(|pub_| pub_ == "pub") && beside.is_file() {
                return Self::at(&beside, from);
            }
            return Ok(Self {
                file: path.to_path_buf(),
                agent: true,
                keytype,
                key,
                plain: false,
                from: format!("{from} ({said}, by the ssh-agent)"),
                _scratch: None,
            });
        }
        // A private key. One with no passphrase gives its public key
        // to an empty one, which is how it is known.
        let open = ssh_keygen(&["-y", "-P", "", "-f", &said], b"")?;
        let (public, plain) = if open.status.success() {
            (String::from_utf8_lossy(&open.stdout).into_owned(), true)
        } else {
            let beside = PathBuf::from(format!("{said}.pub"));
            let public = fs::read_to_string(&beside).map_err(|_| {
                format!(
                    "the key {said} cannot be read without its passphrase, and there is no \
                     {said}.pub beside it to say which key it is: write one with \
                     ssh-keygen -y -f {said} > {said}.pub"
                )
            })?;
            (public, false)
        };
        let (keytype, key) = owners::public_key(&public)
            .ok_or_else(|| format!("{said} is not an SSH key ssh-keygen can sign with"))?;
        Ok(Self {
            file: path.to_path_buf(),
            agent: false,
            // A security key's file is a handle to it, not the key:
            // the key itself asks.
            plain: plain && !keytype.starts_with("sk-"),
            keytype,
            key,
            from: format!("{from} ({said})"),
            _scratch: None,
        })
    }

    /// The key to seal with: `given`; else what git's settings name as
    /// `drift.sealkey`; else the key git signs with, when it signs
    /// with SSH; else the first key an ssh-agent offers.
    ///
    /// # Errors
    ///
    /// When there is none, or the one named cannot be used.
    pub fn choose(given: Option<&Path>, history: Option<&History>) -> Result<Self, String> {
        if let Some(path) = given {
            return Self::at(path, "the key given with --key");
        }
        if let Some(path) = history.and_then(|history| history.config_path("drift.sealkey")) {
            return Self::at(Path::new(&path), "the key git config drift.sealkey names");
        }
        let ssh = history
            .and_then(|history| history.config("gpg.format"))
            .is_some_and(|format| format == "ssh");
        if let Some(named) = history
            .filter(|_| ssh)
            .and_then(|history| history.config_path("user.signingkey"))
        {
            let from = "the key git signs with (user.signingkey)";
            let literal = named.strip_prefix("key::").unwrap_or(&named);
            if owners::public_key(literal).is_some() {
                return Self::public(literal, from);
            }
            return Self::at(Path::new(&named), from);
        }
        let offered = Command::new("ssh-add")
            .arg("-L")
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .output()
            .ok()
            .filter(|output| output.status.success())
            .map(|output| String::from_utf8_lossy(&output.stdout).into_owned());
        if let Some(first) = offered.as_deref().and_then(|offered| {
            offered
                .lines()
                .find(|line| owners::public_key(line).is_some())
        }) {
            return Self::public(first, "the first key the ssh-agent offers");
        }
        Err(NO_KEY.to_string())
    }

    /// Signs `message` as a seal: the signature, armored.
    ///
    /// # Errors
    ///
    /// When `ssh-keygen` will not: the passphrase was not given, the
    /// agent does not hold the key, the person said no.
    pub fn sign(&self, message: &str) -> Result<String, String> {
        let file = self.file.to_string_lossy();
        let mut args = vec!["-Y", "sign", "-n", NAMESPACE, "-f", &file];
        if self.agent {
            args.push("-U");
        }
        let signed = ssh_keygen(&args, message.as_bytes())?;
        let signature = String::from_utf8_lossy(&signed.stdout).trim().to_string();
        if !signed.status.success() || !signature.starts_with("-----BEGIN SSH SIGNATURE-----") {
            let why = String::from_utf8_lossy(&signed.stderr);
            let why = why
                .lines()
                .filter(|line| !line.starts_with("Signing data"))
                .collect::<Vec<_>>()
                .join("; ");
            return Err(format!(
                "ssh-keygen did not sign with {}: {}",
                self.from,
                if why.is_empty() {
                    "it gave no reason"
                } else {
                    &why
                }
            ));
        }
        Ok(signature)
    }

    /// The key's type and its end: enough to tell which it is.
    fn said(&self) -> String {
        let from = self.key.len().saturating_sub(12);
        format!("{} ...{}", self.keytype, &self.key[from..])
    }
}

/// What was asked of `gate seal`.
#[derive(Debug, Default)]
struct SealOptions {
    path: Option<PathBuf>,
    key: Option<PathBuf>,
    identity: Option<String>,
    init: bool,
    yes: bool,
    add_owner: Option<PathBuf>,
    remove_owner: Option<String>,
    owners: Option<PathBuf>,
    status: bool,
    json: bool,
    commit: Option<String>,
    before: Option<String>,
    help: bool,
}

impl SealOptions {
    fn parse(args: &[String]) -> Result<Self, String> {
        let mut options = Self::default();
        let mut args = args.iter();
        while let Some(arg) = args.next() {
            let mut value = |name: &str| {
                args.next()
                    .cloned()
                    .ok_or_else(|| format!("{name} needs a value"))
            };
            match arg.as_str() {
                "-h" | "--help" => options.help = true,
                "--init" => options.init = true,
                "--yes" | "-y" => options.yes = true,
                "--status" => options.status = true,
                "--json" => options.json = true,
                "--key" => options.key = Some(value("--key")?.into()),
                "--identity" => options.identity = Some(value("--identity")?),
                "--add-owner" => options.add_owner = Some(value("--add-owner")?.into()),
                "--remove-owner" => options.remove_owner = Some(value("--remove-owner")?),
                "--owners" => options.owners = Some(value("--owners")?.into()),
                "--commit" => options.commit = Some(value("--commit")?),
                "--before" => options.before = Some(value("--before")?),
                other if other.starts_with('-') => {
                    return Err(format!("{other} is not an option of drift gate seal"));
                }
                path => {
                    if options.path.is_some() {
                        return Err("drift gate seal takes one folder".into());
                    }
                    options.path = Some(path.into());
                }
            }
        }
        if options.init && (options.add_owner.is_some() || options.remove_owner.is_some()) {
            return Err("--init starts the owners; add or take out an owner after it".into());
        }
        if options.add_owner.is_some() && options.identity.is_none() {
            return Err("--add-owner needs --identity: who the key's owner is".into());
        }
        if (options.json || options.commit.is_some()) && !options.status {
            return Err("--json and --commit go with --status".into());
        }
        if options.before.is_some() && options.commit.is_none() {
            return Err("--before goes with --commit".into());
        }
        Ok(options)
    }
}

/// How the working tree's seal stands, with what changed.
fn standing(folder: &Path, sub: &Path, pin: Option<&Path>, hold: bool) -> Result<Said, String> {
    seal::held(&seal::Ask {
        folder,
        sub,
        tree: seal::Tree::Folder(folder),
        anchor: None,
        tip: None,
        pin,
        hold,
    })
}

/// The owners file as the options would leave it: None when they do
/// not change it.
fn owners_edited(
    options: &SealOptions,
    now: Option<&str>,
    key: &Key,
    history: Option<&History>,
) -> Result<Option<String>, String> {
    if options.init {
        if now.is_some() {
            return Err(format!(
                "{OWNERS} is already here: this folder's assertions are sealed. To seal a change: \
                 {HOW}; to add an owner: {HOW} --add-owner KEY.pub --identity NAME"
            ));
        }
        let identity = options
            .identity
            .clone()
            .or_else(|| history.and_then(|history| history.config("user.email")))
            .ok_or("--init needs --identity (or git's user.email): who you are in .drift/owners")?;
        if !owners::identity_is_right(&identity) {
            return Err(format!(
                "{identity:?} cannot be an owner's name: one word, no , * ? or quotes"
            ));
        }
        return Ok(Some(owners::with(
            owners::HEAD,
            &identity,
            &key.keytype,
            &key.key,
        )));
    }
    if options.add_owner.is_none() && options.remove_owner.is_none() {
        return Ok(None);
    }
    let Some(now) = now else {
        return Err(format!(
            "there is no {OWNERS} to change: start with {HOW} --init"
        ));
    };
    let mut text = now.to_string();
    if let Some(identity) = &options.remove_owner {
        if !owners::parse(&text)
            .iter()
            .any(|owner| owner.identity == *identity)
        {
            return Err(format!("{identity} is not an owner in {OWNERS}"));
        }
        text = owners::without(&text, identity);
    }
    if let (Some(file), Some(identity)) = (&options.add_owner, &options.identity) {
        if !owners::identity_is_right(identity) {
            return Err(format!(
                "{identity:?} cannot be an owner's name: one word, no , * ? or quotes"
            ));
        }
        let public = fs::read_to_string(file)
            .map_err(|why| format!("the public key {}: {why}", file.display()))?;
        let (keytype, public) = owners::public_key(&public).ok_or_else(|| {
            format!(
                "{} is not a public key (a .pub file: a type and a key)",
                file.display()
            )
        })?;
        if owners::holder(&owners::parse(&text), &keytype, &public).is_some() {
            return Err(format!(
                "the key in {} is an owner's already",
                file.display()
            ));
        }
        text = owners::with(&text, identity, &keytype, &public);
    }
    if owners::parse(&text).is_empty() {
        return Err(format!(
            "that would leave no owner, and nobody could seal again. To stop sealing here, \
             delete {OWNERS} and run {HOW}: taking the seal off is sealed too"
        ));
    }
    Ok(Some(text))
}

/// Asks the person on the terminal; true for yes.
fn asked(question: &str) -> bool {
    print!("{question} [y/N] ");
    let _ = std::io::stdout().flush();
    let mut answer = String::new();
    let _ = std::io::stdin().lock().read_line(&mut answer);
    matches!(answer.trim(), "y" | "Y" | "yes" | "Yes" | "YES")
}

fn seal_main(args: &[String]) -> Result<i32, String> {
    let options = match SealOptions::parse(args) {
        Ok(options) => options,
        Err(why) => return Err(format!("{why}\n\n{SEAL_USAGE}")),
    };
    if options.help {
        print!("{SEAL_USAGE}");
        return Ok(EXIT_CLEAN);
    }
    let (folder, history, sub) = place(options.path.as_deref())?;
    let pin = options.owners.as_deref();
    if options.status {
        let said = match &options.commit {
            None => standing(&folder, &sub, pin, false)?,
            // A commit as it is, by the owners of the one before it.
            Some(commit) => {
                let before = options
                    .before
                    .clone()
                    .unwrap_or_else(|| format!("{commit}^"));
                seal::held(&seal::Ask {
                    folder: &folder,
                    sub: &sub,
                    tree: seal::Tree::Commit(commit),
                    anchor: Some(&before),
                    tip: Some(commit),
                    pin,
                    hold: true,
                })?
            }
        };
        if options.json {
            let mut text = serde_json::to_string_pretty(&said.json()).unwrap_or_default();
            text.push('\n');
            print!("{text}");
        } else if said.adopted() {
            print!("{}", said.text());
        } else {
            println!("drift gate seal: {}", Said::NOT_ADOPTED);
        }
        return Ok(match said.state {
            State::Sealed | State::None => EXIT_CLEAN,
            _ => EXIT_BLOCKED,
        });
    }

    let mut files = Files::in_folder(&folder)?;
    let edits = options.init || options.add_owner.is_some() || options.remove_owner.is_some();
    if files.owners.is_none() && !edits {
        // Sealing was on, and its owners file is gone: taking the seal
        // off is an owner's to do, and is done by sealing that.
        let was_on = !matches!(
            seal::ground(history.as_ref(), &sub, None, None, pin)?.trust,
            Trust::FirstUse
        );
        if !was_on {
            return Err(format!(
                "this folder's assertions are not sealed yet (there is no {OWNERS}). To start, \
                 with your key as the first owner's: {HOW} --init"
            ));
        }
    }
    let key = Key::choose(options.key.as_deref(), history.as_ref())?;
    let owners_now = files
        .owners
        .as_ref()
        .map(|owners| String::from_utf8_lossy(owners).into_owned());
    let owners_new = owners_edited(&options, owners_now.as_deref(), &key, history.as_ref())?;
    if let Some(new) = &owners_new {
        files.owners = Some(new.clone().into_bytes());
    }

    // Whose keys count: the signer is to be one of them.
    let ground: Ground = seal::ground(history.as_ref(), &sub, None, None, pin)?;
    let counted: Vec<Owner> = ground
        .trust
        .owners(&files)
        .map(|owners| owners::parse(&String::from_utf8_lossy(owners)))
        .unwrap_or_default();
    let Some(signer) = owners::holder(&counted, &key.keytype, &key.key) else {
        return Err(format!(
            "the key chosen ({}, {}) is not an owner's: it is not in {}. A seal by it would not \
             count. An owner adds a key with: {HOW} --add-owner KEY.pub --identity NAME",
            key.said(),
            key.from,
            ground.trust.said()
        ));
    };
    let signer = signer.identity.clone();

    if owners_new.is_none() {
        let verdict = seal::judge(&files, &ground.trust, ground.before.as_deref())?;
        if verdict.state == State::Sealed {
            println!(
                "drift gate seal: already sealed by {} ({}); nothing changed since.",
                verdict.signer.as_deref().unwrap_or("an owner"),
                verdict.at.as_deref().unwrap_or("no time said")
            );
            return Ok(EXIT_CLEAN);
        }
    }

    // What this seals, in words.
    let last = seal::last_sealed(history.as_ref(), &sub, &ground)?;
    let changes = seal::changes_since(last.as_ref().map(|(files, _, _)| files), &files);
    match &last {
        Some((_, who, at)) => println!(
            "drift gate seal: what this seals, changed since the last seal by an owner ({who}, \
             {at}):"
        ),
        None => println!(
            "drift gate seal: nothing here was sealed by an owner before, so this seals all of it:"
        ),
    }
    if changes.is_empty() {
        println!("  - nothing in the three files: only the seal itself");
    }
    for change in &changes {
        println!("  - {}", change.line());
    }
    let weaker = changes
        .iter()
        .filter(|change| change.effect == Effect::Weaker)
        .count();
    if weaker > 0 {
        println!("{weaker} of these make the gate hold less (weaker).");
    }
    if matches!(ground.trust, Trust::FirstUse) {
        println!(
            "The owners are first set here: no commit before lists any, so {OWNERS} as it is now \
             is the one that counts."
        );
    }
    if key.plain {
        eprintln!(
            "drift gate seal: warning: {} is a file with no passphrase. Any program \
             running as you can read it and seal, so a seal by it says only that something \
             running as you sealed. Give it a passphrase (ssh-keygen -p -f FILE), keep it in an \
             ssh-agent that confirms each use (ssh-add -c), or use a security key.",
            key.from
        );
    }
    if !options.yes {
        if !std::io::stdin().is_terminal() {
            return Err(format!(
                "not sealed: there is no terminal to ask at. Sealing is a person's to do: run it \
                 where you can read the above, or give --yes to sign without being asked (the key \
                 is then all that asks: {})",
                key.from
            ));
        }
        if !asked(&format!("Seal this as {signer}, with {}?", key.said())) {
            println!("drift gate seal: not sealed.");
            return Ok(EXIT_BLOCKED);
        }
    }

    let number = |seal: Option<&[u8]>| {
        seal.and_then(|seal| Seal::parse(&String::from_utf8_lossy(seal)).ok())
            .map_or(0, |seal| seal.serial)
    };
    let serial = number(files.seal.as_deref()).max(number(ground.before.as_deref())) + 1;
    let mut made = Seal::over(&files, serial, &signer, &seal::now());
    made.signature = key.sign(&made.message())?;
    files.seal = Some(made.written().into_bytes());
    // Not written unless it would count: a seal that does not verify
    // is worse than none, for it looks like one.
    let verdict = seal::judge(&files, &ground.trust, ground.before.as_deref())?;
    if verdict.state != State::Sealed {
        return Err(format!(
            "the seal just made does not verify, and was not written: {}",
            verdict.why
        ));
    }
    let write = |name: &str, bytes: &[u8]| -> Result<(), String> {
        let path = folder.join(name);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|why| format!("{name}: {why}"))?;
        }
        fs::write(&path, bytes).map_err(|why| format!("{name}: {why}"))
    };
    if let Some(new) = &owners_new {
        write(OWNERS, new.as_bytes())?;
    }
    write(SEAL, files.seal.as_deref().unwrap_or_default())?;
    println!(
        "drift gate seal: sealed by {signer} at {} (number {serial}).",
        made.at
    );
    println!(
        "Commit {SEAL}{} with the change it seals: the gate holds a commit to the seal it carries.",
        if owners_new.is_some() {
            format!(" and {OWNERS}")
        } else {
            String::new()
        }
    );
    Ok(EXIT_CLEAN)
}

/// What was asked of `gate accept`.
#[derive(Debug, Default)]
struct AcceptOptions {
    fingerprints: Vec<String>,
    why: Option<String>,
    by: Option<String>,
    all_current: bool,
    force: bool,
    folder: Option<PathBuf>,
    resources: Asked,
    help: bool,
}

impl AcceptOptions {
    fn parse(args: &[String]) -> Result<Self, String> {
        let mut options = Self::default();
        let mut args = args.iter();
        while let Some(arg) = args.next() {
            let mut value = |name: &str| {
                args.next()
                    .cloned()
                    .ok_or_else(|| format!("{name} needs a value"))
            };
            match arg.as_str() {
                "-h" | "--help" => options.help = true,
                "--all-current" => options.all_current = true,
                "--force" => options.force = true,
                "--why" => options.why = Some(value("--why")?),
                "--by" => options.by = Some(value("--by")?),
                "--folder" => options.folder = Some(value("--folder")?.into()),
                "--packs" => options.resources.packs = Some(value("--packs")?.into()),
                "--grammars" => options.resources.grammars = Some(value("--grammars")?.into()),
                other if other.starts_with('-') => {
                    return Err(format!("{other} is not an option of drift gate accept"));
                }
                fingerprint => options.fingerprints.push(fingerprint.to_string()),
            }
        }
        Ok(options)
    }
}

/// One entry to write.
struct Entry {
    fingerprint: String,
    requirement: Option<String>,
    place: Option<String>,
}

/// `text`, a `.drift/accepted.toml`, with `entries` added at its end,
/// each accepted by `by` at `at` for `why`. Everything already in it,
/// comments too, stays as it was written.
///
/// # Errors
///
/// When `text` is not TOML, or its `accepted` is not a list of tables.
fn with_entries(
    text: &str,
    entries: &[Entry],
    by: &str,
    at: &str,
    why: &str,
) -> Result<String, String> {
    use toml_edit::{ArrayOfTables, DocumentMut, Item, Table, value};
    // What is there is read, to know new tables can follow it, and is
    // not written again: it stays byte for byte, a comment at its end
    // too, and the new entries are written after it.
    let read: DocumentMut = text
        .parse()
        .map_err(|why: toml_edit::TomlError| format!("{ACCEPTED}: {}", why.message()))?;
    if read
        .get("accepted")
        .is_some_and(|accepted| !accepted.is_array_of_tables())
    {
        return Err(format!(
            "{ACCEPTED}: `accepted` is to be a list of [[accepted]] tables"
        ));
    }
    let mut list = ArrayOfTables::new();
    for entry in entries {
        let mut table = Table::new();
        table["fingerprint"] = value(&entry.fingerprint);
        if let Some(requirement) = &entry.requirement {
            table["requirement"] = value(requirement);
        }
        table["by"] = value(by);
        table["at"] = match at.parse::<toml_edit::Datetime>() {
            Ok(when) => value(when),
            Err(_) => value(at),
        };
        table["why"] = value(why);
        if let Some(place) = &entry.place {
            table["where"] = value(place);
        }
        list.push(table);
    }
    let mut added = DocumentMut::new();
    added.insert("accepted", Item::ArrayOfTables(list));
    let mut new = text.to_string();
    if !new.is_empty() {
        if !new.ends_with('\n') {
            new.push('\n');
        }
        new.push('\n');
    }
    new.push_str(added.to_string().trim_start());
    Ok(new)
}

fn accept_main(args: &[String]) -> Result<i32, String> {
    let options = match AcceptOptions::parse(args) {
        Ok(options) => options,
        Err(why) => return Err(format!("{why}\n\n{ACCEPT_USAGE}")),
    };
    if options.help {
        print!("{ACCEPT_USAGE}");
        return Ok(EXIT_CLEAN);
    }
    let why = options
        .why
        .as_deref()
        .map(str::trim)
        .filter(|why| !why.is_empty())
        .ok_or("--why is needed: an accepted break says why it was accepted")?;
    if options.fingerprints.is_empty() == !options.all_current {
        return Err(
            "give the fingerprints to accept (they are in every report of drift check), or \
             --all-current for every break that blocks now"
                .into(),
        );
    }
    let (folder, history, _) = place(options.folder.as_deref())?;
    let by = options
        .by
        .clone()
        .or_else(|| history.as_ref().and_then(History::author))
        .ok_or("--by is needed (git has no name for you here): who accepts it")?;

    // What is broken now, as a check of the working tree finds it.
    let (report, _) = check::run(&check::Options {
        path: Some(folder.clone()),
        resources: options.resources.clone(),
        ..check::Options::default()
    })
    .map_err(|check::Unreadable(why)| why)?;
    let mut entries = Vec::new();
    let mut already = 0;
    if options.all_current {
        for broken in &report.breaks {
            if broken.status == Status::Blocking {
                entries.push(Entry {
                    fingerprint: broken.fingerprint.clone(),
                    requirement: Some(broken.requirement.clone()),
                    place: Some(format!("{}:{}", broken.file, broken.line)),
                });
            }
        }
    }
    for fingerprint in &options.fingerprints {
        if entries
            .iter()
            .any(|entry: &Entry| entry.fingerprint == *fingerprint)
        {
            continue;
        }
        match report
            .breaks
            .iter()
            .find(|broken| broken.fingerprint == *fingerprint)
        {
            Some(broken) if broken.status == Status::Accepted => {
                println!("drift gate accept: {fingerprint} is accepted already.");
                already += 1;
            }
            Some(broken) => entries.push(Entry {
                fingerprint: fingerprint.clone(),
                requirement: Some(broken.requirement.clone()),
                place: Some(format!("{}:{}", broken.file, broken.line)),
            }),
            None if options.force => entries.push(Entry {
                fingerprint: fingerprint.clone(),
                requirement: None,
                place: None,
            }),
            None => {
                return Err(format!(
                    "{fingerprint} is not the fingerprint of anything broken here now (a check \
                     found {} broken), so nothing was written. Fingerprints are in every report \
                     of drift check; --force writes one that is not a break now",
                    report.breaks.len()
                ));
            }
        }
    }
    if entries.is_empty() {
        println!(
            "drift gate accept: nothing to accept{}.",
            if already > 0 {
                ""
            } else {
                ": nothing blocks here now"
            }
        );
        return Ok(EXIT_CLEAN);
    }
    let path = folder.join(ACCEPTED);
    let text = match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(why) if why.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(why) => return Err(format!("{ACCEPTED}: {why}")),
    };
    // --force may name one already written, which a check does not
    // show when it is no break now.
    let written = AcceptedFile::parse(&text).map_err(|why| format!("{ACCEPTED}: {why}"))?;
    entries.retain(|entry| {
        let there = written.get(&entry.fingerprint).is_some();
        if there {
            println!(
                "drift gate accept: {} is accepted already.",
                entry.fingerprint
            );
        }
        !there
    });
    if entries.is_empty() {
        return Ok(EXIT_CLEAN);
    }
    let new = with_entries(&text, &entries, &by, &seal::now(), why)?;
    AcceptedFile::parse(&new).map_err(|why| format!("{ACCEPTED} as it would be written: {why}"))?;
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|why| format!("{ACCEPTED}: {why}"))?;
    }
    fs::write(&path, new).map_err(|why| format!("{ACCEPTED}: {why}"))?;
    for entry in &entries {
        println!(
            "drift gate accept: {} accepted{}{}.",
            entry.fingerprint,
            entry
                .requirement
                .as_ref()
                .map(|requirement| format!(" (\"{requirement}\""))
                .unwrap_or_default(),
            entry
                .place
                .as_ref()
                .map(|place| format!(" at {place})"))
                .unwrap_or_default(),
        );
    }
    println!(
        "{} written to {ACCEPTED} by {by}: {why}",
        match entries.len() {
            1 => "1 entry".to_string(),
            n => format!("{n} entries"),
        }
    );
    if Files::in_folder(&folder)?.owners.is_some() {
        println!("This waits for a seal: it counts once an owner has read it and run: {HOW}");
    } else {
        println!("Note: {}", Said::NOT_ADOPTED);
    }
    Ok(EXIT_CLEAN)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_entry_is_added_and_what_was_written_stays_as_it_was() {
        let text = "# What we let through, and why.\n\n[[accepted]]\nfingerprint = \"abc\"  # the search\nwhy = \"public\"\n";
        let new = with_entries(
            text,
            &[Entry {
                fingerprint: "def".into(),
                requirement: Some("Logins are checked".into()),
                place: Some("db.py:2".into()),
            }],
            "Ada",
            "2026-12-09T10:00:00Z",
            "the report is \"public\"",
        )
        .unwrap();
        assert!(new.starts_with(text), "{new}");
        let added = &new[text.len()..];
        assert_eq!(
            added,
            "\n[[accepted]]\nfingerprint = \"def\"\nrequirement = \"Logins are checked\"\n\
             by = \"Ada\"\nat = 2026-12-09T10:00:00Z\nwhy = 'the report is \"public\"'\n\
             where = \"db.py:2\"\n"
        );
        let read = AcceptedFile::parse(&new).unwrap();
        assert_eq!(read.len(), 2);
        assert_eq!(
            read.get("def").unwrap().at.as_deref(),
            Some("2026-12-09T10:00:00Z")
        );
    }

    #[test]
    fn a_file_is_started_from_nothing_and_one_that_is_not_a_list_is_refused() {
        let new = with_entries(
            "",
            &[Entry {
                fingerprint: "abc".into(),
                requirement: None,
                place: None,
            }],
            "Ada",
            "2026-12-09T10:00:00Z",
            "later",
        )
        .unwrap();
        assert!(
            new.starts_with("[[accepted]]\nfingerprint = \"abc\"\nby = \"Ada\"\n"),
            "{new}"
        );
        assert!(with_entries("accepted = 3\n", &[], "a", "b", "c").is_err());
        assert!(with_entries("[[accepted]\n", &[], "a", "b", "c").is_err());
    }

    #[test]
    fn options_that_do_not_go_together_are_refused() {
        let args = |words: &[&str]| words.iter().map(|w| (*w).to_string()).collect::<Vec<_>>();
        assert!(SealOptions::parse(&args(&["--init", "--remove-owner", "a"])).is_err());
        assert!(SealOptions::parse(&args(&["--add-owner", "k.pub"])).is_err());
        assert!(SealOptions::parse(&args(&["--json"])).is_err());
        assert!(SealOptions::parse(&args(&["--nope"])).is_err());
        let options =
            SealOptions::parse(&args(&["repo", "--key", "k", "--yes", "--init"])).unwrap();
        assert!(options.init && options.yes);
        assert_eq!(options.path.as_deref(), Some(Path::new("repo")));
    }
}
