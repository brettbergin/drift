//! Effects: what a program does to the world outside itself, told at
//! the doors its runtime gives it.
//!
//! A pack's `effects.toml` is its boundary table: the names of the
//! language's own runtime and standard library that are doors
//! ([`Door`]), each with the one effect it has ([`EFFECTS`]). A call
//! in a file that the file's imports say is a call of a door, or of
//! one of the language's own names that the file has not made its
//! own, is an [`EffectSite`]; so is a mention of a door that says a
//! mention is enough (`os.environ`). They are judged from what a
//! file's tree said ([`crate::Scanned`]), as marks are, so a table
//! changed reads no file through again.
//!
//! A site is found only where the file itself says what is called: a
//! method of a value (`conn.request(...)`) is none, and the call that
//! made the value is. A library that reaches a door (`requests.get`)
//! is in no table: its effects are for reading it to say.

use std::collections::HashMap;
use std::ops::Range;

use serde::{Deserialize, Serialize};

use crate::catalog::said;
use crate::own;
use crate::{Call, Function, Import, Place};

#[path = "effects_ruby.rs"]
mod ruby;
#[path = "effects_rust.rs"]
mod rust;

/// Every effect a door can have (docs/capabilities.md).
pub const EFFECTS: &[&str] = &[
    "net",
    "net.http",
    "net.smtp",
    "net.dns",
    "net.raw",
    "fs.read",
    "fs.write",
    "env",
    "env.write",
    "proc",
    "clock",
    "clock.sleep",
    "random",
    "random.secure",
    "crypto.cipher",
    "crypto.digest",
    "crypto.sign",
    "crypto.kdf",
    "db",
    "stream",
    "native",
];

/// The most of a mention that is kept, in bytes: a chain of names
/// longer than this is nobody's door.
const MOST_USE_BYTES: usize = 200;

/// Names of one module that are doors, with the one effect they have.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Door {
    /// The effect: one of [`EFFECTS`].
    pub effect: String,
    /// The module, as a file imports it: `http.client`. Empty for the
    /// language's own names, which no file imports (`open`, `print`).
    pub module: String,
    /// The names in the module: `urlopen`, or a member of one
    /// (`environ.get`). `*` is every name of the module, and of what
    /// is in it.
    pub names: Vec<String>,
    /// Whether a mention of a name is the effect, and not only a call
    /// of it: `os.environ["HOME"]`.
    pub uses: bool,
    /// Whether it is a package drift cannot read (compiled code) that
    /// is itself the door: only for `crypto.*` and `db`.
    pub native: bool,
}

/// What a pack's `effects.toml` says.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Effects {
    /// Its doors, in the order it writes them.
    pub doors: Vec<Door>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DoorFile {
    effect: String,
    module: String,
    names: Vec<String>,
    #[serde(default)]
    uses: bool,
    #[serde(default)]
    native: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct EffectsFile {
    #[serde(default, rename = "door")]
    doors: Vec<DoorFile>,
}

/// `door` as a table writes it, if it can find something.
fn checked(door: DoorFile) -> Result<Door, String> {
    let module = door.module.trim().to_string();
    let of = if module.is_empty() {
        "the door of the language's own names".to_string()
    } else {
        format!("the door of {module}")
    };
    let effect = door.effect.trim().to_string();
    if !EFFECTS.contains(&effect.as_str()) {
        return Err(format!(
            "{of} has the effect \"{effect}\", which is none: an effect is one of {}",
            EFFECTS.join(", ")
        ));
    }
    let names: Vec<String> = door
        .names
        .iter()
        .map(|name| name.trim().to_string())
        .collect();
    if names.is_empty() {
        return Err(format!(
            "{of} ({effect}) has no names: it would find nothing"
        ));
    }
    if names.iter().any(|name| {
        name.is_empty()
            || dotted(name)
                .split('.')
                .any(|part| part.is_empty() || (part.contains('*') && name != "*"))
    }) {
        return Err(format!(
            "{of} ({effect}) has a name that is none: a name is a word, a member of one \
             (environ.get), or * alone"
        ));
    }
    if module.is_empty() && names.iter().any(|name| name == "*") {
        return Err(format!(
            "{of} ({effect}) has *: every name a file does not import cannot be a door"
        ));
    }
    if door.native && !(effect.starts_with("crypto.") || effect == "db") {
        return Err(format!(
            "{of} ({effect}) is native: only a door of crypto.* or db is a package that cannot \
             be read"
        ));
    }
    if door.native && module.is_empty() {
        return Err(format!("{of} ({effect}) is native and names no package"));
    }
    Ok(Door {
        effect,
        module,
        names,
        uses: door.uses,
        native: door.native,
    })
}

impl Effects {
    /// Reads an `effects.toml`: its doors, and what is wrong with it.
    /// A door that is wrong is left out and said; the rest stand. A
    /// file that cannot be read at all has no doors.
    #[must_use]
    pub fn parse(text: &str) -> (Self, Vec<String>) {
        let file: EffectsFile = match toml::from_str(text) {
            Ok(file) => file,
            Err(wrong) => return (Self::default(), vec![said(&wrong, text)]),
        };
        let mut doors = Vec::new();
        let mut problems = Vec::new();
        for door in file.doors {
            match checked(door) {
                Ok(door) => doors.push(door),
                Err(why) => problems.push(why),
            }
        }
        (Self { doors }, problems)
    }
}

/// How a place was worked out to be a door.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EffectHow {
    /// The file imports the door, or the module it is in, and what is
    /// written starts with the name it imports it as.
    Import,
    /// It is one of the language's own names, which no file imports,
    /// and the file makes nothing of that name.
    Global,
}

impl EffectHow {
    /// How a report writes it.
    #[must_use]
    pub fn word(self) -> &'static str {
        match self {
            Self::Import => "import",
            Self::Global => "global",
        }
    }
}

/// A place in a file that has an effect: a call of a door, or a
/// mention of one.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EffectSite {
    /// The effect: one of [`EFFECTS`].
    pub effect: String,
    /// The door's module, as its table writes it. Empty for one of
    /// the language's own names.
    pub module: String,
    /// The door's name in that module, as the place was worked out to
    /// be: `urlopen`, `environ`, and under a table's `*` what was
    /// written after the module (`fernet.Fernet`).
    pub name: String,
    /// All of it, as bytes of the file: the whole call, or of a
    /// mention as much as names the door.
    pub bytes: Range<usize>,
    /// Where it is: what is called, or the mention.
    pub at: Place,
    /// The line it starts on, to show.
    pub text: String,
    /// Where `text` starts on the line, in UTF-16 units.
    pub indent: u32,
    /// Whether it is certain to be the door: worked out by the file's
    /// imports or as the language's own name. False where the file
    /// imports the name from more than one place, of which the door
    /// is one (`try: from Crypto.Cipher.DES import new as des`, and
    /// `except ImportError: from pydes import des`). Only a sure site
    /// can ever stop a commit.
    pub sure: bool,
    /// How it was worked out.
    pub how: EffectHow,
    /// Whether it is a call. False: a mention of a door whose mention
    /// is the effect.
    pub call: bool,
    /// Whether the door is a package that cannot be read
    /// ([`Door::native`]).
    pub native: bool,
}

/// A chain of names written in a file that is not what a call calls,
/// or not only: `os.environ`, `environ`, `sys.stdout.write`. Kept of
/// a file only where it names a door whose mention is the effect.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Use {
    /// The chain as written, without space.
    pub written: String,
    /// All of it, as bytes of the file.
    pub bytes: Range<usize>,
}

/// One name of a door, made ready.
#[derive(Clone, Debug)]
struct Named {
    effect: String,
    module: String,
    uses: bool,
    native: bool,
}

/// A pack's doors made ready to judge what a file writes.
#[derive(Clone, Debug, Default)]
pub(crate) struct Doors {
    /// By module and name together (`os.environ`, `os.path.exists`):
    /// the doors of names a file imports.
    imported: HashMap<String, Named>,
    /// By name: the doors that are the language's own names.
    global: HashMap<String, Named>,
    /// The modules every name of which is a door, the longest first.
    whole: Vec<(String, Named)>,
    /// Whether any door is one by a mention.
    any_uses: bool,
    /// How a call is told to be one.
    told: Told,
}

/// What says which door a call of one file is.
type Own<'a> = Box<dyn Fn(&Call) -> Option<Hit<'a>> + 'a>;

/// How a language's calls are told to be doors.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Told {
    /// By what the file imports ([`Import`]), and as the language's
    /// own names.
    #[default]
    Imports,
    /// Rust: a path, written out by the file's `use`s (`rust`).
    Paths,
    /// Ruby: by what a call is sent to, as it is written (`ruby`).
    Receivers,
}

/// `written` with `::` as a dot: how a chain is told apart into its
/// names in every language.
fn dotted(written: &str) -> String {
    written.replace("::", ".")
}

fn word(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'$' || byte >= 0x80
}

/// What is written as a chain of names, without its space and with
/// one way of writing a dot: `os.environ.get`. None if it is not
/// names alone (`f(x).y`, `rows[0].get`).
fn chain(written: &str) -> Option<String> {
    let spaced: String = written.chars().filter(|c| !c.is_whitespace()).collect();
    let chain = dotted(&spaced.replace("?.", ".").replace("!.", "."));
    let right = !chain.is_empty()
        && chain
            .split('.')
            .all(|part| !part.is_empty() && part.bytes().all(word));
    right.then_some(chain)
}

/// Whether `module`, as an import writes it, is a file of the
/// folder's by how it is written.
fn beside(module: &str) -> bool {
    module.starts_with(['.', '/', '~', '#']) || module.starts_with("@/")
}

/// What a chain was worked out to be.
enum Whose {
    /// Something the file imports: all of it written out from the
    /// module (`urllib.request.urlopen`), and how many of the chain's
    /// names the import stood for, and how many it stands for written
    /// out.
    Imported {
        full: String,
        short: usize,
        long: usize,
    },
    /// The folder's own, by how its import is written.
    Folder,
    /// Nothing the file imports: one of the language's own names, if
    /// the file does not make the name itself.
    Unbound,
}

/// Whose `chain` is, by `imports`: each thing it may be, where the
/// file imports the name it starts with from more than one place
/// (`try: from a import f` and `except ImportError: from b import f`).
fn whose(chain: &str, imports: &[Import]) -> Vec<Whose> {
    let parts: Vec<&str> = chain.split('.').collect();
    // The import whose name in the file is the most of the chain's
    // start: `os.path` before `os`.
    let mut best: Vec<&Import> = Vec::new();
    let mut short = 0;
    for import in imports {
        let local = dotted(&import.local);
        let count = local.split('.').count();
        let starts = count <= parts.len() && local.split('.').eq(parts[..count].iter().copied());
        if starts && count > short {
            best.clear();
            short = count;
        }
        if starts && count == short {
            best.push(import);
        }
    }
    let one = |import: &Import| {
        if beside(&import.module) {
            return Whose::Folder;
        }
        let module = dotted(
            import
                .module
                .strip_prefix("node:")
                .unwrap_or(&import.module),
        );
        let mut full = module;
        if let Some(name) = &import.name {
            full.push('.');
            full.push_str(&dotted(name));
        }
        let long = full.split('.').count();
        for part in &parts[short..] {
            full.push('.');
            full.push_str(part);
        }
        Whose::Imported { full, short, long }
    };
    if !best.is_empty() {
        return best.into_iter().map(one).collect();
    }
    // `import os.path` makes `os` a name too: what follows it is
    // written out already.
    let bound = imports.iter().any(|import| {
        import.name.is_none()
            && import.local == import.module
            && !beside(&import.module)
            && dotted(&import.module).split('.').next() == Some(parts[0])
    });
    if bound {
        return vec![Whose::Imported {
            full: chain.to_string(),
            short: 1,
            long: 1,
        }];
    }
    vec![Whose::Unbound]
}

/// Whether `function`, called `name`, is written as a method of a
/// class is in Python: handed `self` or `cls` first. A bare call of
/// the name is never a call of it.
fn handed_itself(text: &str, function: &Function, name: &str) -> bool {
    let Some(written) = text.get(function.bytes.clone()) else {
        return false;
    };
    let written = written.trim_start();
    let written = written
        .strip_prefix("async ")
        .unwrap_or(written)
        .trim_start();
    let Some(rest) = written.strip_prefix("def ") else {
        return false;
    };
    let Some(rest) = rest.trim_start().strip_prefix(name) else {
        return false;
    };
    let Some(rest) = rest.trim_start().strip_prefix('(') else {
        return false;
    };
    let first: String = rest
        .trim_start()
        .bytes()
        .take_while(|byte| word(*byte))
        .map(char::from)
        .collect();
    first == "self" || first == "cls"
}

/// What a file says, for judging whose a name is.
pub(crate) struct Written<'a> {
    pub functions: &'a [Function],
    pub imports: &'a [Import],
    pub text: &'a str,
}

impl Written<'_> {
    /// Whether `name`, written at byte `at`, is a name the file makes
    /// itself: a function it defines, something it is handed or puts
    /// a value in.
    fn made_here(&self, name: &str, at: usize) -> bool {
        let methods: Vec<Function>;
        let functions = if self
            .functions
            .iter()
            .any(|function| function.name == name && handed_itself(self.text, function, name))
        {
            methods = self
                .functions
                .iter()
                .map(|function| {
                    let mut function = function.clone();
                    if function.name == name && handed_itself(self.text, &function, name) {
                        function.name.clear();
                    }
                    function
                })
                .collect();
            &methods[..]
        } else {
            self.functions
        };
        own::made_here(name, at, functions, &[], self.text)
    }

    /// Whether `name`, written at byte `at`, is what a function round
    /// it is handed: `def wait(time): time.sleep(1)`.
    fn handed(&self, name: &str, at: usize) -> bool {
        self.functions.iter().any(|function| {
            function.bytes.start <= at
                && at < function.bytes.end
                && own::handed(self.text, &function.bytes, name)
        })
    }
}

/// A door found for what is written: its name ready, the name in the
/// module the place has, how many of the chain's names name the door
/// (None: all of them), and how it was worked out.
struct Hit<'a> {
    door: &'a Named,
    name: String,
    names: Option<usize>,
    how: EffectHow,
    /// Whether the file says only one thing the name can be.
    sure: bool,
}

impl Doors {
    /// `doors` made ready.
    pub(crate) fn new(doors: &[Door]) -> Self {
        let mut ready = Self::default();
        for door in doors {
            let named = Named {
                effect: door.effect.clone(),
                module: door.module.clone(),
                uses: door.uses,
                native: door.native,
            };
            ready.any_uses |= door.uses;
            let module = dotted(door.module.strip_prefix("node:").unwrap_or(&door.module));
            for name in &door.names {
                if name == "*" {
                    ready.whole.push((module.clone(), named.clone()));
                } else if module.is_empty() {
                    ready.global.entry(dotted(name)).or_insert(named.clone());
                } else {
                    ready
                        .imported
                        .entry(format!("{module}.{}", dotted(name)))
                        .or_insert(named.clone());
                }
            }
        }
        ready
            .whole
            .sort_by(|a, b| b.0.len().cmp(&a.0.len()).then_with(|| a.0.cmp(&b.0)));
        ready
    }

    /// These doors, for files of the language whose pack is
    /// `language`: a call in Rust or in Ruby is told to be a door in
    /// that language's own way.
    #[must_use]
    pub(crate) fn told_as(mut self, language: &str) -> Self {
        self.told = match language {
            "rust" => Told::Paths,
            "ruby" => Told::Receivers,
            _ => Told::Imports,
        };
        self
    }

    /// What says which door a call in the file that is `written` is,
    /// where that is not told by imports. None where it is.
    fn own<'a>(&'a self, written: &'a Written<'a>) -> Option<Own<'a>> {
        match self.told {
            Told::Imports => None,
            Told::Paths => {
                let file = rust::File::default();
                Some(Box::new(move |call| file.hit(self, call, written)))
            }
            Told::Receivers => {
                let file = ruby::File::new(written);
                Some(Box::new(move |call| file.hit(self, call, written)))
            }
        }
    }

    /// Whether there is no door at all.
    pub(crate) fn is_empty(&self) -> bool {
        self.imported.is_empty() && self.global.is_empty() && self.whole.is_empty()
    }

    /// Whether any door is one by a mention.
    pub(crate) fn any_uses(&self) -> bool {
        self.any_uses
    }

    /// The door of a module every name of which is one, that `full`
    /// is a name of, and that name.
    fn of_whole(&self, full: &str) -> Option<(&Named, String)> {
        self.whole.iter().find_map(|(module, named)| {
            let name = full.strip_prefix(module.as_str())?.strip_prefix('.')?;
            Some((named, name.to_string()))
        })
    }

    /// The door `chain`, written at byte `at`, is: all of it if
    /// `mention` is false (a call is of the door itself), or its
    /// start if it is a mention. `written` is None where only the
    /// imports are known: a name of the language's own is then taken
    /// to be nobody else's.
    fn hit(
        &self,
        chain: &str,
        at: usize,
        mention: bool,
        imports: &[Import],
        written: Option<&Written<'_>>,
    ) -> Option<Hit<'_>> {
        let all = whose(chain, imports);
        let sure = all.len() == 1;
        all.into_iter()
            .find_map(|one| self.hit_one(chain, one, at, mention, written))
            .map(|hit| Hit { sure, ..hit })
    }

    /// [`Doors::hit`], of one thing the chain may be.
    fn hit_one(
        &self,
        chain: &str,
        whose: Whose,
        at: usize,
        mention: bool,
        written: Option<&Written<'_>>,
    ) -> Option<Hit<'_>> {
        let wanted = |named: &&Named| !mention || named.uses;
        let head = chain.split('.').next().unwrap_or(chain);
        match whose {
            Whose::Folder => None,
            Whose::Imported { full, short, long } => {
                if written.is_some_and(|written| written.handed(head, at)) {
                    return None;
                }
                let how = EffectHow::Import;
                let name_of = |named: &Named, full: &str| {
                    let module =
                        dotted(named.module.strip_prefix("node:").unwrap_or(&named.module));
                    full[module.len() + 1..].to_string()
                };
                if !mention {
                    if let Some(named) = self.imported.get(&full) {
                        return Some(Hit {
                            door: named,
                            name: name_of(named, &full),
                            names: None,
                            how,
                            sure: true,
                        });
                    }
                } else {
                    // The most of it that is a door: `os.environ` of
                    // `os.environ.get`.
                    let mut end = full.len();
                    loop {
                        let start = &full[..end];
                        if let Some(named) = self.imported.get(start).filter(wanted) {
                            // How many of the names written name it:
                            // the import stands for `long` of them.
                            let count = start.split('.').count();
                            let names = (count >= long).then(|| count - long + short);
                            return Some(Hit {
                                door: named,
                                name: name_of(named, start),
                                names,
                                how,
                                sure: true,
                            });
                        }
                        match start.rfind('.') {
                            Some(dot) => end = dot,
                            None => break,
                        }
                    }
                }
                let (named, name) = self.of_whole(&full)?;
                wanted(&named).then_some(Hit {
                    door: named,
                    name,
                    names: None,
                    how,
                    sure: true,
                })
            }
            Whose::Unbound => {
                let how = EffectHow::Global;
                let mut found: Option<(&Named, &str, Option<usize>)> = None;
                if !mention {
                    found = self.global.get(chain).map(|named| (named, chain, None));
                } else {
                    let mut end = chain.len();
                    loop {
                        let start = &chain[..end];
                        if let Some(named) = self.global.get(start).filter(wanted) {
                            found = Some((named, start, Some(start.split('.').count())));
                            break;
                        }
                        match start.rfind('.') {
                            Some(dot) => end = dot,
                            None => break,
                        }
                    }
                }
                let (named, name, names) = found?;
                if written.is_some_and(|written| written.made_here(head, at)) {
                    return None;
                }
                Some(Hit {
                    door: named,
                    name: name.to_string(),
                    names,
                    how,
                    sure: true,
                })
            }
        }
    }

    /// Whether `written`, a chain of names in a file with `imports`,
    /// may be a mention of a door: what a scan keeps of a file.
    pub(crate) fn mentions(&self, written: &str, imports: &[Import]) -> bool {
        self.any_uses
            && chain(written)
                .is_some_and(|chain| self.hit(&chain, 0, true, imports, None).is_some())
    }

    /// The effect sites among `calls`, `macros` (calls of macros) and
    /// `uses`, in the order of the file. `place` says where bytes are, and `shown` what the line
    /// a place starts on is shown as, and its indent.
    pub(crate) fn sites(
        &self,
        calls: &[Call],
        macros: &[Call],
        uses: &[Use],
        written: &Written<'_>,
        place: &dyn Fn(&Range<usize>) -> Place,
        shown: &dyn Fn(u32) -> (String, u32),
    ) -> Vec<EffectSite> {
        if self.is_empty() {
            return Vec::new();
        }
        let site = |hit: Hit<'_>, bytes: Range<usize>, at: Place, call: bool| {
            let (text, indent) = shown(at.line);
            EffectSite {
                effect: hit.door.effect.clone(),
                module: hit.door.module.clone(),
                name: hit.name,
                bytes,
                at,
                text,
                indent,
                sure: hit.sure,
                how: hit.how,
                call,
                native: hit.door.native,
            }
        };
        let mut found: Vec<EffectSite> = Vec::new();
        let own = self.own(written);
        for call in calls.iter().chain(macros) {
            if let Some(own) = &own {
                if let Some(hit) = own(call) {
                    found.push(site(hit, call.bytes.clone(), call.at, true));
                }
                continue;
            }
            let Some(chain) = chain(&call.callee) else {
                continue;
            };
            if let Some(hit) = self.hit(
                &chain,
                call.bytes.start,
                false,
                written.imports,
                Some(written),
            ) {
                found.push(site(hit, call.bytes.clone(), call.at, true));
            }
        }
        let called = found.len();
        for used in uses {
            // A call found already is the one place.
            if found[..called]
                .iter()
                .any(|site| site.bytes.start == used.bytes.start)
            {
                continue;
            }
            let Some(chain) = chain(&used.written) else {
                continue;
            };
            let Some(hit) = self.hit(
                &chain,
                used.bytes.start,
                true,
                written.imports,
                Some(written),
            ) else {
                continue;
            };
            // As much of it as names the door, where that can be
            // told: what is written has no space in it.
            let mut bytes = used.bytes.clone();
            let text = written.text.get(bytes.clone()).unwrap_or_default();
            if let Some(names) = hit.names
                && !text.contains("::")
                && text.bytes().all(|byte| word(byte) || byte == b'.')
            {
                let end: usize = text
                    .split('.')
                    .take(names)
                    .map(|part| part.len() + 1)
                    .sum::<usize>()
                    .saturating_sub(1);
                bytes.end = bytes.start + end.min(text.len());
            }
            let at = place(&bytes);
            found.push(site(hit, bytes, at, false));
        }
        found.sort_by_key(|site| (site.bytes.start, std::cmp::Reverse(site.bytes.end)));
        found
    }
}

/// The chains among `captured`, places a catalog's `uses` query found
/// in a file whose text is `text`, that may be mentions of a door of
/// `doors`: the longest of those that start in one place, and none
/// that is inside one of `skipped` (an import).
pub(crate) fn uses(
    doors: &Doors,
    mut captured: Vec<Range<usize>>,
    skipped: &[Range<usize>],
    imports: &[Import],
    text: &str,
) -> Vec<Use> {
    captured.sort_by_key(|bytes| (bytes.start, std::cmp::Reverse(bytes.end)));
    captured.dedup();
    let mut found: Vec<Use> = Vec::new();
    for bytes in captured {
        if bytes.len() > MOST_USE_BYTES
            || found
                .last()
                .is_some_and(|had| had.bytes.start == bytes.start)
            || skipped
                .iter()
                .any(|skip| skip.start <= bytes.start && bytes.end <= skip.end)
        {
            continue;
        }
        let (Some(before), Some(after), Some(written)) = (
            text.get(..bytes.start),
            text.get(bytes.end..),
            text.get(bytes.clone()),
        ) else {
            continue;
        };
        // A name after a dot is a part of something else, and one
        // that something is put in, or handed by, is not read.
        if before.trim_end().ends_with('.') {
            continue;
        }
        let after = after.trim_start_matches([' ', '\t']);
        if after.starts_with('=') && !after.starts_with("==") {
            continue;
        }
        let Some(written) = chain(written) else {
            continue;
        };
        if doors.mentions(&written, imports) {
            found.push(Use { written, bytes });
        }
    }
    found
}
