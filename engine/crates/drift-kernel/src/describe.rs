//! What every command takes and gives, as data: `commands.describe`.
//!
//! A description is written here, beside the commands and not made from
//! them, so `tests/describe.rs` holds the two together. A command with
//! no description fails there; so does a description of a command that
//! is not there; and every parameter described is put to its command to
//! see that it is read, and read as the kind it is said to be. A
//! parameter a command reads and nothing here names is the one thing
//! those tests cannot see, unless the command needs it.
//!
//! Besides what a command takes and gives, a description says two
//! things the shell acts on when a program outside drift sends the
//! command (`docs/extending.md`):
//!
//! - `access`: what a feature must be allowed in order to send it.
//!   `read` asks what drift holds; `edit` changes open documents, their
//!   cursors and what is picked out in them; `files` reads and writes
//!   files and folders; `git` changes a repository; `run` has other
//!   programs run, or says where they are looked for. `always` is
//!   refused to nobody.
//! - `changes`: what a window may have to take in again afterwards.
//!   `nothing`, the `document` the command named, or `everything`.
//!   Where there is doubt it is `everything`, which costs time and
//!   never shows a window something stale.

use serde::Deserialize;
use serde_json::{Value, json};

use crate::commands::parse;
use crate::{CommandError, CommandSpec, Engine};

const NUMBER: &str = "number";
const STRING: &str = "string";
const BOOLEAN: &str = "boolean";
const ARRAY: &str = "array";
const OBJECT: &str = "object";
const ANY: &str = "any";

/// Something a command takes.
struct Param {
    name: &'static str,
    kind: &'static str,
    required: bool,
    about: &'static str,
    /// The only values it may have, if they are a few words.
    one_of: &'static [&'static str],
    /// What an array holds, if they are all of one kind.
    items: &'static str,
    /// What an object holds, or each object of an array.
    fields: &'static [Param],
}

/// A parameter a command cannot do without.
const fn req(name: &'static str, kind: &'static str, about: &'static str) -> Param {
    Param {
        name,
        kind,
        required: true,
        about,
        one_of: &[],
        items: "",
        fields: &[],
    }
}

/// A parameter that may be left out.
const fn opt(name: &'static str, kind: &'static str, about: &'static str) -> Param {
    Param {
        required: false,
        ..req(name, kind, about)
    }
}

impl Param {
    const fn one_of(mut self, values: &'static [&'static str]) -> Self {
        self.one_of = values;
        self
    }

    const fn items(mut self, kind: &'static str) -> Self {
        self.items = kind;
        self
    }

    /// An array of objects, each with these fields.
    const fn of(mut self, fields: &'static [Param]) -> Self {
        self.items = OBJECT;
        self.fields = fields;
        self
    }

    const fn fields(mut self, fields: &'static [Param]) -> Self {
        self.fields = fields;
        self
    }

    fn described(&self) -> Value {
        let mut described = json!({
            "name": self.name,
            "type": self.kind,
            "required": self.required,
            "about": self.about,
        });
        if !self.one_of.is_empty() {
            described["one_of"] = json!(self.one_of);
        }
        if !self.items.is_empty() {
            described["items"] = json!(self.items);
        }
        if !self.fields.is_empty() {
            described["fields"] = self.fields.iter().map(Param::described).collect();
        }
        described
    }
}

/// A place in a document.
const PLACE: &[Param] = &[
    req("line", NUMBER, "The line, from 0."),
    req("column", NUMBER, "The column, in UTF-16 units from 0."),
];

/// A cursor, as `cursor.list` writes one.
const CURSOR: &[Param] = &[
    req(
        "anchor",
        OBJECT,
        "Where the selection starts: a `line` and a `column`.",
    )
    .fields(PLACE),
    req(
        "head",
        OBJECT,
        "Where the caret is: a `line` and a `column`.",
    )
    .fields(PLACE),
];

/// A mark, as `marks.set` takes one.
const MARK: &[Param] = &[
    req("line", NUMBER, "The line to mark, from 0."),
    opt("note", STRING, "What the mark says."),
    opt("color", STRING, "Its colour. Blue when left out.")
        .one_of(&["blue", "green", "yellow", "orange", "red", "purple", "gray"]),
];

/// What a language server said a call reaches, as `flow.start` takes it.
const ASK: &[Param] = &[
    req(
        "what",
        STRING,
        "`reaches` for what reaches the function, `goes` for where what it has goes.",
    ),
    req(
        "file",
        STRING,
        "Its file, by its whole path or its path from the folder's root.",
    ),
    req("line", NUMBER, "A line in it, from 0."),
    req(
        "column",
        NUMBER,
        "A column of that line, as an editor counts, from 0. The function is the innermost one the place is in.",
    ),
    opt(
        "name",
        STRING,
        "Its name, if it is known: then it is the function of that name nearest the line, wherever the place now is. For asking again after the file was written in.",
    ),
];
const CALL: &[Param] = &[
    req("path", STRING, "The file the call is in, by its whole path or its path from the folder's root."),
    req("line", NUMBER, "The line of the call, from 0."),
    req("column", NUMBER, "The column of the call."),
    opt("to", OBJECT, "The function it reaches: a `path`, a `line`, and a `column`. Null for nothing in the folder.").fields(SPOT),
];

/// A place a server named.
const SPOT: &[Param] = &[
    req(
        "path",
        STRING,
        "The file, by its whole path or its path from the folder's root.",
    ),
    req("line", NUMBER, "The line, from 0."),
    req("column", NUMBER, "The column."),
];

/// An edit across files, as a server's answer is handed over.
const EDIT: &[Param] = &[
    opt("server", NUMBER, "The originating server for versioned edits."),
    req(
        "files",
        ARRAY,
        "The files that change, each with its `path`, `edits` and optional document `version`. A stale version refuses the whole edit.",
    )
    .items(OBJECT),
    opt(
        "operations",
        ARRAY,
        "The files it makes, renames, or deletes, each with its `kind` and its `path`.",
    )
    .items(OBJECT),
    opt(
        "unsupported",
        ARRAY,
        "What the server asked for that drift does not do, in words.",
    )
    .items(STRING),
];

/// A command, described.
struct Described {
    name: &'static str,
    about: &'static str,
    access: &'static str,
    changes: &'static str,
    params: &'static [Param],
    result: &'static str,
}

impl Described {
    fn described(&self, title: &str) -> Value {
        json!({
            "name": self.name,
            "title": title,
            "about": self.about,
            "access": self.access,
            "changes": self.changes,
            "params": self.params.iter().map(Param::described).collect::<Vec<Value>>(),
            "result": self.result,
        })
    }
}

fn of(name: &str) -> Option<&'static Described> {
    ALL.iter().find(|described| described.name == name)
}

/// A command as it is described; or, for one registered with no
/// description (a test's, never a built-in one: `tests/describe.rs`),
/// as little as can be said, and as much care as can be taken.
fn describe(command: &CommandSpec) -> Value {
    match of(command.name) {
        Some(described) => described.described(command.title),
        None => json!({
            "name": command.name,
            "title": command.title,
            "about": "",
            "access": "run",
            "changes": "everything",
            "params": [],
            "result": "",
        }),
    }
}

#[derive(Deserialize)]
struct DescribeArgs {
    /// The one command to describe. Every command when left out.
    command: Option<String>,
}

fn commands_describe(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let DescribeArgs { command } = parse(args)?;
    let commands: Vec<Value> = match command {
        None => engine.commands().map(describe).collect(),
        Some(name) => {
            let Some(found) = engine.commands().find(|command| command.name == name) else {
                return Err(CommandError::new(
                    "unknown_command",
                    format!("there is no command named {name:?}"),
                ));
            };
            vec![describe(found)]
        }
    };
    Ok(json!({"commands": commands}))
}

pub const COMMANDS: &[CommandSpec] = &[CommandSpec {
    name: "commands.describe",
    title: "Describe Commands",
    run: commands_describe,
}];

/// A row of a table of parameters.
fn row(param: &Param, inside: &str) -> String {
    let mut kind = param.kind.to_owned();
    if !param.items.is_empty() {
        kind = format!("array of {}", param.items);
    }
    let mut about = param.about.to_owned();
    if !param.one_of.is_empty() {
        let values: Vec<String> = param
            .one_of
            .iter()
            .map(|value| format!("`{value}`"))
            .collect();
        about = format!("{about} One of {}.", values.join(", "));
    }
    let mut rows = format!(
        "| `{inside}{}` | {kind} | {} | {} |\n",
        param.name,
        if param.required { "yes" } else { "" },
        about.replace('|', "\\|"),
    );
    for field in param.fields {
        rows.push_str(&row(field, &format!("{inside}{}.", param.name)));
    }
    rows
}

/// `docs/commands.md`: every description, written out for a person.
#[must_use]
pub fn commands_document() -> String {
    let engine = Engine::new();
    let mut text = String::from(
        "# The engine's commands\n\n\
         What each command of the engine takes and gives. This file is written\n\
         by the engine from the same descriptions `commands.describe` answers\n\
         with (`drift ctl commands.describe`), and a test fails when the two\n\
         differ: do not edit it by hand. To write it again:\n\n\
         ```\n\
         DRIFT_WRITE_DOCS=1 cargo test --manifest-path engine/Cargo.toml -p drift-kernel --test describe\n\
         ```\n\n\
         How to send one is in [extending.md](extending.md), with the commands\n\
         that are the shell's (`app.*`, `feature.*`, `panel.*`). There too is\n\
         what **Access** means for a feature: what it must be allowed in order\n\
         to send the command. **Changes** is what drift's windows take in\n\
         again after a program outside drift has sent it.\n\n\
         Numbers that are places count from 0. A `line` and a `column` are a\n\
         line and a UTF-16 column in it; a `start` and an `end` are UTF-16\n\
         offsets into the whole text.\n",
    );
    let mut family = "";
    for command in engine.commands() {
        let Some(described) = of(command.name) else {
            continue;
        };
        let its = command.name.split('.').next().unwrap_or("");
        if its != family {
            family = its;
            text.push_str(&format!("\n## {family}\n"));
        }
        text.push_str(&format!(
            "\n### `{}`\n\n{}: {}\n\n- Access: `{}`\n- Changes: {}\n- Gives: {}\n",
            described.name,
            command.title,
            described.about,
            described.access,
            described.changes,
            described.result,
        ));
        if described.params.is_empty() {
            text.push_str("- Takes: nothing\n");
        } else {
            text.push_str("\n| Takes | Kind | Needed | What it is |\n|---|---|---|---|\n");
            for param in described.params {
                text.push_str(&row(param, ""));
            }
        }
    }
    text
}

/// Every command's description, in order of name.
const ALL: &[Described] = &[
    Described {
        name: "arch.cancel",
        about: "Calls a check of a folder's requirements off and forgets it. What an earlier check marked stays marked.",
        access: "read",
        changes: "nothing",
        params: &[req(
            "check",
            NUMBER,
            "The check, by the number `arch.start` gave it.",
        )],
        result: "Nothing: `null`.",
    },
    Described {
        name: "arch.poll",
        about: "How a check of a folder's requirements is getting on; and, once it is done, what breaks each. The first time it is answered done, what breaks them is marked at each path's sink in every document open on that file, and in any opened later, and said as a problem (`lsp.diagnostics`, `lsp.problems`) by `drift`, with the requirement's name as its `code`, in place of what the check before marked. A break the folder has accepted (`.drift/accepted.toml`, `flow.accept`) is not marked: the editor and the gate agree on what is let through. Secure findings identify the required helper in the evidence and cannot be waived. The gate compares the sink file to a base to decide whether the finding blocks an edit.",
        access: "read",
        changes: "everything",
        params: &[
            req(
                "check",
                NUMBER,
                "The check, by the number `arch.start` gave it.",
            ),
            opt(
                "left_out",
                BOOLEAN,
                "Whether each file the check left out is listed (`left_out.listed`), and not only counted.",
            ),
        ],
        result: "The analysis field reports running, complete or incomplete. Each finding includes evidence with the rule_id, scope, root, capability, confidence, reason, example and one-based locations. would_block applies the local threshold and acceptances before a base comparison. Whether it is `done` or `cancelled`, how many `files` there are and how many are `read`, each of the folder's `requirements` (`{name, from, to, through, calls, only_in, broken}`, `broken` being how many paths or calls break it for sure and are not accepted; `accepted`, if any, how many the folder's `.drift/accepted.toml` accepts, which are counted neither as `broken` nor as `uncertain`; `from` empty for every call of the sink; one about where calls are has `calls` and `only_in` and empty ends; `by: \"value\"` if it is by value; `uncertain`, if any, how many drift could not tell of), what is `broken` (each `{requirement, through, by, uncertain, said, file, at, fingerprint, path}`: `said` is what is said at the place, `file` and `at` where the path's sink is, or the call; `fingerprint` what the break is known by from one check to the next, which lines moving do not change; `path` the path as `flow.poll` gives one (with no `from`, its source is where what the sink is handed is from, with no rule), which for a call made outside where it may be is the call alone, at both ends, and comes with `calls`, `callee`, `shown` (`callee` with what it is sent to, to show: Ruby's `OpenSSL::Cipher.new`; the fingerprint is made of `callee`), and `only_in`; `uncertain` whether drift could not tell, which is marked as information, not a warning; and `accepted: true` on one the folder's `.drift/accepted.toml` accepts by its fingerprint, which is said here and is not marked nor said as a problem; a dependency a manifest lists that `.drift/effects.lock` does not record, where the folder says `[packages] unrecorded = \"block\"`, breaks `New packages are recorded` at its line of the manifest, with no `path` and with `package` (`{language, name}`), and that requirement is summed up last as `{name, packages: \"unrecorded\", broken}`; a place a requirement over a capability seals (`sealed`) that is not as its fingerprint says breaks it at what is there now, with that place alone as its `path` and with `way` (`{place, stored, now, definitions}`: the fingerprint it is held to, or null where none was taken, the fingerprint of what is there, and each definition of it as `{file, at}`), and such a requirement says its `sealed`; a package imported where the folder's `[packages] imports` does not let it be (docs/flow.md, Imports of a package) breaks at the import, with no `path` and with `package` (`{language, name, import, places, loaded}`: `import` is `unrecorded` for one `.drift/effects.lock` has no entry of, `capability` for one the lock records only in the places of a requirement over a capability, which is the requirement it breaks, and `place` for one the lock records in one file; `places` is where the lock records it, and `loaded` whether a call took it in by its name), and `Packages are imported where they are recorded` is summed up after that as `{name, packages: \"imports\", imports, broken}`), whether looking was `truncated`, `problems`, among them a requirement whose source, sink, or mark no catalog has, and `left_out`, what the check did not hold: `{files, ignore, name, tests, judged}`, how many files it left out, and of those how many by each rule (`ignore`: the folder's own rules list it, which an owner seals; `name`: it is under a directory called `node_modules`, `vendor`, `third_party`, `thirdparty`, `.github`, `benches` or `benchsuite` and nothing of the folder's own code imports it or calls into it; `tests`: its pack calls it a test, and the same), and `judged`, each file held under a requirement over a capability though such a name, or its being a test, would leave it out, as `{file, by}`: `by` is the file of the folder's own code that reaches it. Only a requirement over a capability leaves out by `ignore` and `name`; of any other, tests alone are left out. Counted in `files` too, each under its own key, are the files no requirement was held in at all (docs/gate.md, What a check does not read): `encoding` (of a language drift reads, and not UTF-8), `size` (the same, and over 2 MB), `language` (of a language with no table of effects, or none drift reads) and `unknown` (text of no language a pack knows). A call of a door of another effect that may be a requirement's capability (`may_be` in `capabilities.toml`: a socket that names no protocol, a program that is run) is among `broken` as `uncertain`, and never breaks it. With `left_out`, also `listed`: each file left out or not checked as `{file, rule}`.",
    },
    Described {
        name: "arch.start",
        about: "Sets a check of a folder's requirements going: the `[[require]]`s of its `.drift/flow.toml`, each that every path by calls from some sources to some sinks passes a place marked (`[[mark]]`) as being for something (by call, or by value: the sink is handed what the mark made), or that there is none; or, with no `from`, that every call of the sinks is handed what passed the mark; or that the calls of a mark are made only in the places it lists (`calls`, `only_in`). Whatever check the folder had is called off. Text that is open and not saved is read as it is. A folder that requires nothing is checked at once, and reads nothing. Where the folder says `[packages] unrecorded = \"block\"`, it also looks each dependency its manifests list up in `.drift/effects.lock` (docs/flow.md, New packages): a lookup of their text, with no package read, and with no requirement it is all the check does. Where it says `[packages] imports`, it also looks up each package its own files import in the lock and in the places of its requirements over capabilities (docs/flow.md, Imports of a package), reading its files and no package.",
        access: "read",
        changes: "nothing",
        params: &[req(
            "workspace",
            NUMBER,
            "The open folder, by the number `workspace.open` gave it.",
        ),opt("preview",STRING,"Fingerprint from the latest real check. Verify a suggested approved call in memory, preserving the original diagnostics.")],
        result: "`{check, listing}`: the check's number, and whether the folder was still being listed.",
    },
    Described {
        name: "arch.wait",
        about: "Does not answer until a check of a folder's requirements is over. For tests: it holds every window up while it waits.",
        access: "read",
        changes: "nothing",
        params: &[req(
            "check",
            NUMBER,
            "The check, by the number `arch.start` gave it.",
        )],
        result: "Nothing: `null`.",
    },
    Described {
        name: "commands.describe",
        about: "What each command takes and gives, as data: every command, or the one named.",
        access: "always",
        changes: "nothing",
        params: &[opt(
            "command",
            STRING,
            "The one command to describe. Every command when left out.",
        )],
        result: "`{commands}`: each a `name`, a `title`, what it is `about`, the `access` it needs, what it `changes`, its `params` (each a `name`, a `type`, whether it is `required`, what it is `about`, and where they apply `one_of`, `items` and `fields`), and its `result` in words.",
    },
    Described {
        name: "commands.list",
        about: "Every command the engine has, by name, with its title.",
        access: "read",
        changes: "nothing",
        params: &[],
        result: "A list of `{name, title}`, in order of name.",
    },
    Described {
        name: "config.changed",
        about: "Says which kinds of entry in the settings database have changed since a revision, whoever changed them: this window, another, `drift ctl`, or another drift using the same database. A shell asks as often as it looks for anything else, and reads again (`config.list`) the kinds named.",
        access: "read",
        changes: "nothing",
        params: &[
            opt(
                "since",
                NUMBER,
                "The revision the caller last saw. Left out, 0: every kind that has ever changed.",
            ),
        ],
        result: "`{revision, kinds}`: the revision now, and the kinds changed after `since`, by name. Refused as `no_config` until `config.open`.",
    },
    Described {
        name: "config.export",
        about: "Writes out everything the person has set, and nothing drift comes with: what `config.load` takes in, on this machine or another.",
        access: "read",
        changes: "nothing",
        params: &[],
        result: "`{kinds}`: each kind's entries the person set, as `{name: value}`. Refused as `no_config` until `config.open`.",
    },
    Described {
        name: "config.get",
        about: "Reads one entry of the settings database: what the person set, or without that, what drift comes with.",
        access: "read",
        changes: "nothing",
        params: &[
            req(
                "kind",
                STRING,
                "What kind of entry: `setting`, `key`, `theme`, `syntax_color`, `italic`, `server`, `feature`, or a kind of a shell's own, in lower-case letters and underscores.",
            ),
            req(
                "name",
                STRING,
                "The entry's name: a setting's dotted name (`editor.soft_wrap`), a command's (`pane.zoom`), a theme's (`Nord`).",
            ),
        ],
        result: "`{name, value, origin, seed}`: the value that counts (null when there is no such entry), whether it is the person's (`user`) or drift's (`seed`), and what drift comes with (null when it comes with none). Refused as `no_config` until `config.open`.",
    },
    Described {
        name: "config.import",
        about: "Takes in, as the person's entries, the files drift read before it had a database: `config.toml` (a language server's table as one `server` entry, a feature's settings as `feature` entries named `<feature>.<name>`, every other value a `setting` by its dotted name), `keys.toml` (`key`), `theme.toml` (`syntax_color` and `italic`, by role), and each `themes/<Name>.toml` (`theme`). A file that is taken in is renamed `<name>.imported` (`.imported.2` and so on when that is there already), so it is taken in once and nothing is lost; one that cannot be read as TOML is left as it is and said in `problems`. An entry that is what drift comes with is not kept as the person's.",
        access: "files",
        changes: "everything",
        params: &[
            opt(
                "folder",
                STRING,
                "The folder the files are in. Left out, where drift read them: `$DRIFT_CONFIG_DIR`, `$XDG_CONFIG_HOME/drift`, or `~/.config/drift`.",
            ),
            opt(
                "keep",
                BOOLEAN,
                "Leave the files named as they are.",
            ),
        ],
        result: "`{files, entries, problems, revision}`: the files taken in, how many entries they held, each file that could not be read or renamed as `{file, message}`, and the revision now. Refused as `no_config` until `config.open`.",
    },
    Described {
        name: "config.list",
        about: "Lists every entry of one kind in the settings database, by name: what drift comes with, and over it what the person set.",
        access: "read",
        changes: "nothing",
        params: &[
            req(
                "kind",
                STRING,
                "What kind of entry: `setting`, `key`, `theme`, `syntax_color`, `italic`, `server`, `feature`, or a kind of a shell's own, in lower-case letters and underscores.",
            ),
        ],
        result: "`{entries, revision}`: each entry as `{name, value, origin, seed}`, as `config.get` gives it, and the revision now. Refused as `no_config` until `config.open`.",
    },
    Described {
        name: "config.load",
        about: "Takes in entries as the person's, as `config.export` wrote them out. All are taken in, or none.",
        access: "files",
        changes: "everything",
        params: &[
            req(
                "kinds",
                OBJECT,
                "Each kind's entries, as `{kind: {name: value}}`. A null value is passed over.",
            ),
            opt(
                "replace",
                BOOLEAN,
                "Take away everything the person had set first, so that what is loaded is all there is.",
            ),
        ],
        result: "`{loaded, revision}`: how many entries were taken in, and the revision now. Refused as `no_config` until `config.open`.",
    },
    Described {
        name: "config.open",
        about: "Says where the settings database is: one SQLite file for everything a person sets in drift (settings, keys, themes, the colors of syntax roles, language servers' and features' settings), made if it is not there. As it is opened it is seeded: what this drift comes with replaces what an earlier one came with, and nothing the person set is touched. Until this is said there is no database and every other `config.*` command is refused as `no_config`. A folder's own `.drift` files are not in it: they are the repository's.",
        access: "files",
        changes: "nothing",
        params: &[
            opt(
                "path",
                STRING,
                "Where the database is. Left out, the usual place: on macOS `~/Library/Application Support/drift/drift.sqlite`, elsewhere `$XDG_DATA_HOME/drift/drift.sqlite` or `~/.local/share/drift/drift.sqlite`.",
            ),
            opt(
                "off",
                BOOLEAN,
                "Let go of the database. It is left as it is.",
            ),
        ],
        result: "`{path, revision, seeded}`: where the database is (null when off), its revision, and whether seeding changed anything. Refused as `no_config` when it cannot be made or opened, or there is no place for it.",
    },
    Described {
        name: "config.reset",
        about: "Takes away what the person set, so that what drift comes with counts again: one entry, or every entry of a kind (Restore Defaults).",
        access: "files",
        changes: "everything",
        params: &[
            req(
                "kind",
                STRING,
                "What kind of entry: `setting`, `key`, `theme`, `syntax_color`, `italic`, `server`, `feature`, or a kind of a shell's own, in lower-case letters and underscores.",
            ),
            opt(
                "name",
                STRING,
                "The entry. Left out, every entry of the kind.",
            ),
        ],
        result: "`{removed, revision}`: how many of the person's entries were taken away, and the revision now. Refused as `no_config` until `config.open`.",
    },
    Described {
        name: "config.seed",
        about: "Says what a shell comes with for a kind the engine does not know, a command's key for one: these replace what was seeded for the kind before, whole, and nothing the person set is touched, except that an entry the person had set to exactly what is now seeded follows the seed from here on. Seeding the same again changes nothing. `setting` and `theme` are the engine's own to seed (`bad_request`).",
        access: "files",
        changes: "everything",
        params: &[
            req(
                "kind",
                STRING,
                "What kind of entry: `setting`, `key`, `theme`, `syntax_color`, `italic`, `server`, `feature`, or a kind of a shell's own, in lower-case letters and underscores.",
            ),
            req(
                "entries",
                OBJECT,
                "What the shell comes with, as `{name: value}`.",
            ),
        ],
        result: "`{changed, revision}`: whether anything changed, and the revision now. Refused as `no_config` until `config.open`.",
    },
    Described {
        name: "config.set",
        about: "Makes an entry the person's. Set to exactly what drift comes with, the person's entry is taken away instead, so that it follows drift's from then on. What a value may be is its reader's to say: the database keeps any JSON but null.",
        access: "files",
        changes: "everything",
        params: &[
            req(
                "kind",
                STRING,
                "What kind of entry: `setting`, `key`, `theme`, `syntax_color`, `italic`, `server`, `feature`, or a kind of a shell's own, in lower-case letters and underscores.",
            ),
            req(
                "name",
                STRING,
                "The entry's name.",
            ),
            req(
                "value",
                ANY,
                "What it is to be: any JSON but null (`config.reset` takes an entry away).",
            ),
        ],
        result: "`{revision}`: the revision now. Refused as `no_config` until `config.open`.",
    },
    Described {
        name: "cursor.add",
        about: "Adds a cursor at a place, beside the ones the view has.",
        access: "edit",
        changes: "document",
        params: &[
            opt(
                "doc",
                NUMBER,
                "The document, by its number. Its first view is acted through unless `view` is given.",
            ),
            opt(
                "view",
                NUMBER,
                "A view of a document, by its number: the cursors acted on are that view's.",
            ),
            req("line", NUMBER, "The line, from 0."),
            req("column", NUMBER, "The column, in UTF-16 units from 0."),
            opt(
                "extend",
                BOOLEAN,
                "Whether what is selected grows to there, as with Shift held.",
            ),
        ],
        result: "How the view stands now: `view`, whether anything `changed`, the text's `revision`, how many `lines`, whether it is `dirty`, how many `cursors`, the main `caret` (`line`, `column`), its `selection` (`start`, `end`, UTF-16 offsets) and the stretches of lines that are `hidden` in folds.",
    },
    Described {
        name: "cursor.add_vertically",
        about: "Adds a cursor on the line above or below each cursor.",
        access: "edit",
        changes: "document",
        params: &[
            opt(
                "doc",
                NUMBER,
                "The document, by its number. Its first view is acted through unless `view` is given.",
            ),
            opt(
                "view",
                NUMBER,
                "A view of a document, by its number: the cursors acted on are that view's.",
            ),
            req(
                "direction",
                NUMBER,
                "Below for a number above 0, above for one below it.",
            ),
        ],
        result: "How the view stands now: `view`, whether anything `changed`, the text's `revision`, how many `lines`, whether it is `dirty`, how many `cursors`, the main `caret` (`line`, `column`), its `selection` (`start`, `end`, UTF-16 offsets) and the stretches of lines that are `hidden` in folds.",
    },
    Described {
        name: "cursor.keep_primary",
        about: "Lets go of every cursor but the main one.",
        access: "edit",
        changes: "document",
        params: &[
            opt(
                "doc",
                NUMBER,
                "The document, by its number. Its first view is acted through unless `view` is given.",
            ),
            opt(
                "view",
                NUMBER,
                "A view of a document, by its number: the cursors acted on are that view's.",
            ),
        ],
        result: "How the view stands now: `view`, whether anything `changed`, the text's `revision`, how many `lines`, whether it is `dirty`, how many `cursors`, the main `caret` (`line`, `column`), its `selection` (`start`, `end`, UTF-16 offsets) and the stretches of lines that are `hidden` in folds.",
    },
    Described {
        name: "cursor.list",
        about: "Every cursor of a view, in the order of the text: where each is anchored, where its caret is, and which one the view follows.",
        access: "read",
        changes: "nothing",
        params: &[
            opt(
                "doc",
                NUMBER,
                "The document, by its number. Its first view is acted through unless `view` is given.",
            ),
            opt(
                "view",
                NUMBER,
                "A view of a document, by its number: the cursors acted on are that view's.",
            ),
        ],
        result: "`{primary, cursors}`: each cursor an `anchor` and a `head`, each of those a `line` and a `column`; and which of them the view follows.",
    },
    Described {
        name: "cursor.matching_bracket",
        about: "Each cursor that is by a bracket goes to just before that bracket's partner, and lets go of what it had selected.",
        access: "edit",
        changes: "document",
        params: &[
            opt(
                "doc",
                NUMBER,
                "The document, by its number. Its first view is acted through unless `view` is given.",
            ),
            opt(
                "view",
                NUMBER,
                "A view of a document, by its number: the cursors acted on are that view's.",
            ),
        ],
        result: "How the view stands now: `view`, whether anything `changed`, the text's `revision`, how many `lines`, whether it is `dirty`, how many `cursors`, the main `caret` (`line`, `column`), its `selection` (`start`, `end`, UTF-16 offsets) and the stretches of lines that are `hidden` in folds.",
    },
    Described {
        name: "cursor.move",
        about: "Moves every cursor of a view: by a character, a word, a line, a page, or to an end.",
        access: "edit",
        changes: "document",
        params: &[
            opt(
                "doc",
                NUMBER,
                "The document, by its number. Its first view is acted through unless `view` is given.",
            ),
            opt(
                "view",
                NUMBER,
                "A view of a document, by its number: the cursors acted on are that view's.",
            ),
            req("motion", STRING, "Where the cursors go.").one_of(&[
                "left",
                "right",
                "word_left",
                "word_right",
                "line_start",
                "line_end",
                "up",
                "down",
                "page_up",
                "page_down",
                "document_start",
                "document_end",
            ]),
            opt(
                "extend",
                BOOLEAN,
                "Whether what is selected grows to there, as with Shift held.",
            ),
            opt(
                "lines",
                NUMBER,
                "For `page_up` and `page_down`: how many lines a page is.",
            ),
        ],
        result: "How the view stands now: `view`, whether anything `changed`, the text's `revision`, how many `lines`, whether it is `dirty`, how many `cursors`, the main `caret` (`line`, `column`), its `selection` (`start`, `end`, UTF-16 offsets) and the stretches of lines that are `hidden` in folds.",
    },
    Described {
        name: "cursor.select_all",
        about: "Selects the whole text.",
        access: "edit",
        changes: "document",
        params: &[
            opt(
                "doc",
                NUMBER,
                "The document, by its number. Its first view is acted through unless `view` is given.",
            ),
            opt(
                "view",
                NUMBER,
                "A view of a document, by its number: the cursors acted on are that view's.",
            ),
        ],
        result: "How the view stands now: `view`, whether anything `changed`, the text's `revision`, how many `lines`, whether it is `dirty`, how many `cursors`, the main `caret` (`line`, `column`), its `selection` (`start`, `end`, UTF-16 offsets) and the stretches of lines that are `hidden` in folds.",
    },
    Described {
        name: "cursor.select_line",
        about: "Selects the whole line a place is on.",
        access: "edit",
        changes: "document",
        params: &[
            opt(
                "doc",
                NUMBER,
                "The document, by its number. Its first view is acted through unless `view` is given.",
            ),
            opt(
                "view",
                NUMBER,
                "A view of a document, by its number: the cursors acted on are that view's.",
            ),
            req("line", NUMBER, "The line, from 0."),
            req("column", NUMBER, "The column, in UTF-16 units from 0."),
            opt(
                "extend",
                BOOLEAN,
                "Whether what is selected grows to there, as with Shift held.",
            ),
        ],
        result: "How the view stands now: `view`, whether anything `changed`, the text's `revision`, how many `lines`, whether it is `dirty`, how many `cursors`, the main `caret` (`line`, `column`), its `selection` (`start`, `end`, UTF-16 offsets) and the stretches of lines that are `hidden` in folds.",
    },
    Described {
        name: "cursor.select_next_occurrence",
        about: "Selects the word at the main cursor; or, with something selected, adds a cursor at the next place that text is.",
        access: "edit",
        changes: "document",
        params: &[
            opt(
                "doc",
                NUMBER,
                "The document, by its number. Its first view is acted through unless `view` is given.",
            ),
            opt(
                "view",
                NUMBER,
                "A view of a document, by its number: the cursors acted on are that view's.",
            ),
        ],
        result: "How the view stands now: `view`, whether anything `changed`, the text's `revision`, how many `lines`, whether it is `dirty`, how many `cursors`, the main `caret` (`line`, `column`), its `selection` (`start`, `end`, UTF-16 offsets) and the stretches of lines that are `hidden` in folds.",
    },
    Described {
        name: "cursor.select_word",
        about: "Selects the word at a place.",
        access: "edit",
        changes: "document",
        params: &[
            opt(
                "doc",
                NUMBER,
                "The document, by its number. Its first view is acted through unless `view` is given.",
            ),
            opt(
                "view",
                NUMBER,
                "A view of a document, by its number: the cursors acted on are that view's.",
            ),
            req("line", NUMBER, "The line, from 0."),
            req("column", NUMBER, "The column, in UTF-16 units from 0."),
            opt(
                "extend",
                BOOLEAN,
                "Whether what is selected grows to there, as with Shift held.",
            ),
        ],
        result: "How the view stands now: `view`, whether anything `changed`, the text's `revision`, how many `lines`, whether it is `dirty`, how many `cursors`, the main `caret` (`line`, `column`), its `selection` (`start`, `end`, UTF-16 offsets) and the stretches of lines that are `hidden` in folds.",
    },
    Described {
        name: "cursor.set",
        about: "Puts the one cursor at a place; or, extending, selects from where it was to there.",
        access: "edit",
        changes: "document",
        params: &[
            opt(
                "doc",
                NUMBER,
                "The document, by its number. Its first view is acted through unless `view` is given.",
            ),
            opt(
                "view",
                NUMBER,
                "A view of a document, by its number: the cursors acted on are that view's.",
            ),
            req("line", NUMBER, "The line, from 0."),
            req("column", NUMBER, "The column, in UTF-16 units from 0."),
            opt(
                "extend",
                BOOLEAN,
                "Whether what is selected grows to there, as with Shift held.",
            ),
        ],
        result: "How the view stands now: `view`, whether anything `changed`, the text's `revision`, how many `lines`, whether it is `dirty`, how many `cursors`, the main `caret` (`line`, `column`), its `selection` (`start`, `end`, UTF-16 offsets) and the stretches of lines that are `hidden` in folds.",
    },
    Described {
        name: "cursor.set_all",
        about: "Puts every cursor of a view where the caller says, in place of the cursors it had. They may come in any order; ones that overlap become one.",
        access: "edit",
        changes: "document",
        params: &[
            opt(
                "doc",
                NUMBER,
                "The document, by its number. Its first view is acted through unless `view` is given.",
            ),
            opt(
                "view",
                NUMBER,
                "A view of a document, by its number: the cursors acted on are that view's.",
            ),
            req(
                "cursors",
                ARRAY,
                "The cursors, each an `anchor` and a `head`, as `cursor.list` gives them.",
            )
            .of(CURSOR),
            opt("primary", NUMBER, "Which of `cursors` the view follows."),
        ],
        result: "How the view stands now: `view`, whether anything `changed`, the text's `revision`, how many `lines`, whether it is `dirty`, how many `cursors`, the main `caret` (`line`, `column`), its `selection` (`start`, `end`, UTF-16 offsets) and the stretches of lines that are `hidden` in folds.",
    },
    Described {
        name: "cursor.set_range",
        about: "Selects a range of the text, and nothing else.",
        access: "edit",
        changes: "document",
        params: &[
            opt(
                "doc",
                NUMBER,
                "The document, by its number. Its first view is acted through unless `view` is given.",
            ),
            opt(
                "view",
                NUMBER,
                "A view of a document, by its number: the cursors acted on are that view's.",
            ),
            req(
                "start",
                NUMBER,
                "Where the range starts, as a UTF-16 offset into the whole text.",
            ),
            req(
                "end",
                NUMBER,
                "Where the range ends, as a UTF-16 offset into the whole text.",
            ),
        ],
        result: "How the view stands now: `view`, whether anything `changed`, the text's `revision`, how many `lines`, whether it is `dirty`, how many `cursors`, the main `caret` (`line`, `column`), its `selection` (`start`, `end`, UTF-16 offsets) and the stretches of lines that are `hidden` in folds.",
    },
    Described {
        name: "doc.close",
        about: "Closes a document and its views. What was not saved is gone: it is the caller's to ask first.",
        access: "edit",
        changes: "everything",
        params: &[
            opt(
                "doc",
                NUMBER,
                "The document, by its number. Its first view is acted through unless `view` is given.",
            ),
            opt(
                "view",
                NUMBER,
                "A view of a document, by its number: the cursors acted on are that view's.",
            ),
        ],
        result: "Nothing: `null`.",
    },
    Described {
        name: "doc.info",
        about: "Everything about a document that is shown around its text.",
        access: "read",
        changes: "nothing",
        params: &[
            opt(
                "doc",
                NUMBER,
                "The document, by its number. Its first view is acted through unless `view` is given.",
            ),
            opt(
                "view",
                NUMBER,
                "A view of a document, by its number: the cursors acted on are that view's.",
            ),
        ],
        result: "The document: `id`, `view`, `path` and `name`, whether it is `dirty`, its `language` and `language_title`, `revision`, `lines`, `length`, `encoding`, `line_ending`, `indent_tabs`, `indent_width`, whether it is `binary`, how its file on `disk` stands, how many `cursors`, the main `caret` and its `selection`.",
    },
    Described {
        name: "doc.loading",
        about: "How the reading of a document's file is getting on, for a large file that `doc.open` opened with only its first lines. The asking that finds the file read puts the whole text in place of the first lines, with every view's cursors where they were; nothing else does. A document that was never loading answers that it is not.",
        access: "read",
        changes: "document",
        params: &[
            opt(
                "doc",
                NUMBER,
                "The document, by its number. Its first view is acted through unless `view` is given.",
            ),
            opt(
                "view",
                NUMBER,
                "A view of a document, by its number: the cursors acted on are that view's.",
            ),
        ],
        result: "Whether the file is still `loading`; how many bytes have been `read` of its `total` (each `null` when nothing is being read); `done`, true the once, when this asking took the whole text in; `failed`, why the file could not be read, or `null` (the document then keeps its first lines and cannot be changed or saved until `doc.reload`); and `info`, the document as `doc.info` gives it.",
    },
    Described {
        name: "doc.moved",
        about: "A file or a folder was moved, by whoever says so: every document that was open on it, or on something in it, is now open on where that went. Nothing is read or written.",
        access: "files",
        changes: "everything",
        params: &[
            req("from", STRING, "Where it was, by its path."),
            req("to", STRING, "Where it is now, by its path."),
        ],
        result: "`{documents}`: the numbers of the documents that followed.",
    },
    Described {
        name: "doc.new",
        about: "A new document with no file, in the engine and in no window. Given `text`, it starts with that text, which counts as unsaved. Given `like`, it is in the language a file of that name would be.",
        access: "edit",
        changes: "everything",
        params: &[
            opt("text", STRING, "Text for the document to start with."),
            opt(
                "like",
                STRING,
                "The name of a file the text is to be taken as the text of, for its language: a path or just a name. The document still has no file.",
            ),
        ],
        result: "The document: `id`, `view`, `path` and `name`, whether it is `dirty`, its `language` and `language_title`, `revision`, `lines`, `length`, `encoding`, `line_ending`, `indent_tabs`, `indent_width`, whether it is `binary`, how its file on `disk` stands, how many `cursors`, the main `caret` and its `selection`.",
    },
    Described {
        name: "doc.open",
        about: "Opens a file as a document in the engine. It is in no window: `app.open` is what shows a file to a person.",
        access: "files",
        changes: "everything",
        params: &[
            req("path", STRING, "The file to open, by its path."),
            opt(
                "behind_from",
                NUMBER,
                "The size in bytes from which the file is opened with only its first lines while the rest is read. Left out, 32 MB.",
            ),
        ],
        result: "The document: `id`, `view`, `path` and `name`, whether it is `dirty`, its `language` and `language_title`, `revision`, `lines`, `length`, `encoding`, `line_ending`, `indent_tabs`, `indent_width`, whether it is `binary`, how its file on `disk` stands, how many `cursors`, the main `caret` and its `selection`. A file of 32 MB or more answers at once with only its first lines and with `loading`, how many bytes have been `read` of its `total`: until `doc.loading` says the file is read, the document cannot be changed, and `doc.save` and `doc.reload` fail as `loading`.",
    },
    Described {
        name: "doc.reload",
        about: "Reads a document's file again, in place of its text.",
        access: "files",
        changes: "document",
        params: &[
            opt(
                "doc",
                NUMBER,
                "The document, by its number. Its first view is acted through unless `view` is given.",
            ),
            opt(
                "view",
                NUMBER,
                "A view of a document, by its number: the cursors acted on are that view's.",
            ),
        ],
        result: "The document: `id`, `view`, `path` and `name`, whether it is `dirty`, its `language` and `language_title`, `revision`, `lines`, `length`, `encoding`, `line_ending`, `indent_tabs`, `indent_width`, whether it is `binary`, how its file on `disk` stands, how many `cursors`, the main `caret` and its `selection`.",
    },
    Described {
        name: "doc.save",
        about: "Writes a document to its file, or to another, which becomes its file.",
        access: "files",
        changes: "document",
        params: &[
            opt(
                "doc",
                NUMBER,
                "The document, by its number. Its first view is acted through unless `view` is given.",
            ),
            opt(
                "view",
                NUMBER,
                "A view of a document, by its number: the cursors acted on are that view's.",
            ),
            opt(
                "path",
                STRING,
                "An explicit Save As destination, allowing replacement, except of a file that another open document has, by whatever name: that is refused as `open_elsewhere` before anything is written, since a file is held by one document at most. Left out, saves to its own file and refuses as `disk_changed` if it changed on disk.",
            ),
        ],
        result: "The document: `id`, `view`, `path` and `name`, whether it is `dirty`, its `language` and `language_title`, `revision`, `lines`, `length`, `encoding`, `line_ending`, `indent_tabs`, `indent_width`, whether it is `binary`, how its file on `disk` stands, how many `cursors`, the main `caret` and its `selection`.",
    },
    Described {
        name: "doc.selected_text",
        about: "The text each cursor of a view has selected.",
        access: "read",
        changes: "nothing",
        params: &[
            opt(
                "doc",
                NUMBER,
                "The document, by its number. Its first view is acted through unless `view` is given.",
            ),
            opt(
                "view",
                NUMBER,
                "A view of a document, by its number: the cursors acted on are that view's.",
            ),
        ],
        result: "A list of strings, one for each cursor in the order of the text.",
    },
    Described {
        name: "doc.set_language",
        about: "Puts a document in a language whatever its file is called, or with no language named, back to what its file says.",
        access: "edit",
        changes: "document",
        params: &[
            opt(
                "doc",
                NUMBER,
                "The document, by its number. Its first view is acted through unless `view` is given.",
            ),
            opt(
                "view",
                NUMBER,
                "A view of a document, by its number: the cursors acted on are that view's.",
            ),
            opt(
                "language",
                STRING,
                "The language, by its pack's name. Left out, the language its file's name says.",
            ),
        ],
        result: "The document: `id`, `view`, `path` and `name`, whether it is `dirty`, its `language` and `language_title`, `revision`, `lines`, `length`, `encoding`, `line_ending`, `indent_tabs`, `indent_width`, whether it is `binary`, how its file on `disk` stands, how many `cursors`, the main `caret` and its `selection`.",
    },
    Described {
        name: "doc.line_range",
        about: "Locate a line without copying its text.",
        access: "read",
        changes: "nothing",
        params: &[
            opt("doc", NUMBER, "The document number."),
            opt("view", NUMBER, "The view number."),
            opt("index", NUMBER, "UTF-16 offset to locate. Takes precedence over line."),
            opt("line", NUMBER, "Zero-based line number. Defaults to the first line."),
        ],
        result: "The zero-based `line` and its UTF-16 `start` and exclusive `end` including the line break, clamped to the document.",
    },
    Described {
        name: "doc.text",
        about: "The text of a range of a document.",
        access: "read",
        changes: "nothing",
        params: &[
            opt(
                "doc",
                NUMBER,
                "The document, by its number. Its first view is acted through unless `view` is given.",
            ),
            opt(
                "view",
                NUMBER,
                "A view of a document, by its number: the cursors acted on are that view's.",
            ),
            req(
                "start",
                NUMBER,
                "Where the range starts, as a UTF-16 offset into the whole text.",
            ),
            req(
                "end",
                NUMBER,
                "Where the range ends, as a UTF-16 offset into the whole text.",
            ),
        ],
        result: "The text, a string.",
    },
    Described {
        name: "edit.begin_group",
        about: "Starts a run of edits that one undo takes back together.",
        access: "edit",
        changes: "document",
        params: &[
            opt(
                "doc",
                NUMBER,
                "The document, by its number. Its first view is acted through unless `view` is given.",
            ),
            opt(
                "view",
                NUMBER,
                "A view of a document, by its number: the cursors acted on are that view's.",
            ),
        ],
        result: "How the view stands now: `view`, whether anything `changed`, the text's `revision`, how many `lines`, whether it is `dirty`, how many `cursors`, the main `caret` (`line`, `column`), its `selection` (`start`, `end`, UTF-16 offsets) and the stretches of lines that are `hidden` in folds.",
    },
    Described {
        name: "edit.delete",
        about: "Deletes what each cursor has selected; or, with nothing selected, a character, a word, or to an end of the line.",
        access: "edit",
        changes: "document",
        params: &[
            opt(
                "doc",
                NUMBER,
                "The document, by its number. Its first view is acted through unless `view` is given.",
            ),
            opt(
                "view",
                NUMBER,
                "A view of a document, by its number: the cursors acted on are that view's.",
            ),
            req("what", STRING, "How much to delete, from each cursor.").one_of(&[
                "backward",
                "forward",
                "word_backward",
                "word_forward",
                "to_line_start",
                "to_line_end",
            ]),
        ],
        result: "How the view stands now: `view`, whether anything `changed`, the text's `revision`, how many `lines`, whether it is `dirty`, how many `cursors`, the main `caret` (`line`, `column`), its `selection` (`start`, `end`, UTF-16 offsets) and the stretches of lines that are `hidden` in folds.",
    },
    Described {
        name: "edit.delete_to",
        about: "Deletes from each caret to the place named for it: what the shell does for the start or end of a row of a wrapped line.",
        access: "edit",
        changes: "document",
        params: &[
            opt(
                "doc",
                NUMBER,
                "The document, by its number. Its first view is acted through unless `view` is given.",
            ),
            opt(
                "view",
                NUMBER,
                "A view of a document, by its number: the cursors acted on are that view's.",
            ),
            req(
                "to",
                ARRAY,
                "Where each cursor's deletion stops, in the order of `cursor.list`.",
            )
            .of(PLACE),
            req(
                "direction",
                STRING,
                "Which way a caret already at its place deletes a character.",
            )
            .one_of(&["backward", "forward"]),
        ],
        result: "How the view stands now: `view`, whether anything `changed`, the text's `revision`, how many `lines`, whether it is `dirty`, how many `cursors`, the main `caret` (`line`, `column`), its `selection` (`start`, `end`, UTF-16 offsets) and the stretches of lines that are `hidden` in folds.",
    },
    Described {
        name: "edit.end_group",
        about: "Ends a run of edits that one undo takes back together.",
        access: "edit",
        changes: "document",
        params: &[
            opt(
                "doc",
                NUMBER,
                "The document, by its number. Its first view is acted through unless `view` is given.",
            ),
            opt(
                "view",
                NUMBER,
                "A view of a document, by its number: the cursors acted on are that view's.",
            ),
        ],
        result: "How the view stands now: `view`, whether anything `changed`, the text's `revision`, how many `lines`, whether it is `dirty`, how many `cursors`, the main `caret` (`line`, `column`), its `selection` (`start`, `end`, UTF-16 offsets) and the stretches of lines that are `hidden` in folds.",
    },
    Described {
        name: "edit.indent",
        about: "Indents the lines the cursors are on by a level.",
        access: "edit",
        changes: "document",
        params: &[
            opt(
                "doc",
                NUMBER,
                "The document, by its number. Its first view is acted through unless `view` is given.",
            ),
            opt(
                "view",
                NUMBER,
                "A view of a document, by its number: the cursors acted on are that view's.",
            ),
        ],
        result: "How the view stands now: `view`, whether anything `changed`, the text's `revision`, how many `lines`, whether it is `dirty`, how many `cursors`, the main `caret` (`line`, `column`), its `selection` (`start`, `end`, UTF-16 offsets) and the stretches of lines that are `hidden` in folds.",
    },
    Described {
        name: "edit.insert",
        about: "Types text at every cursor.",
        access: "edit",
        changes: "document",
        params: &[
            opt(
                "doc",
                NUMBER,
                "The document, by its number. Its first view is acted through unless `view` is given.",
            ),
            opt(
                "view",
                NUMBER,
                "A view of a document, by its number: the cursors acted on are that view's.",
            ),
            req(
                "text",
                STRING,
                "What to put at every cursor, in place of what each has selected.",
            ),
        ],
        result: "How the view stands now: `view`, whether anything `changed`, the text's `revision`, how many `lines`, whether it is `dirty`, how many `cursors`, the main `caret` (`line`, `column`), its `selection` (`start`, `end`, UTF-16 offsets) and the stretches of lines that are `hidden` in folds.",
    },
    Described {
        name: "edit.newline",
        about: "Return: a new line under the one each cursor left, indented as the document's language would have it.",
        access: "edit",
        changes: "document",
        params: &[
            opt(
                "doc",
                NUMBER,
                "The document, by its number. Its first view is acted through unless `view` is given.",
            ),
            opt(
                "view",
                NUMBER,
                "A view of a document, by its number: the cursors acted on are that view's.",
            ),
        ],
        result: "How the view stands now: `view`, whether anything `changed`, the text's `revision`, how many `lines`, whether it is `dirty`, how many `cursors`, the main `caret` (`line`, `column`), its `selection` (`start`, `end`, UTF-16 offsets) and the stretches of lines that are `hidden` in folds.",
    },
    Described {
        name: "edit.outdent",
        about: "Takes a level of indentation off the lines the cursors are on.",
        access: "edit",
        changes: "document",
        params: &[
            opt(
                "doc",
                NUMBER,
                "The document, by its number. Its first view is acted through unless `view` is given.",
            ),
            opt(
                "view",
                NUMBER,
                "A view of a document, by its number: the cursors acted on are that view's.",
            ),
        ],
        result: "How the view stands now: `view`, whether anything `changed`, the text's `revision`, how many `lines`, whether it is `dirty`, how many `cursors`, the main `caret` (`line`, `column`), its `selection` (`start`, `end`, UTF-16 offsets) and the stretches of lines that are `hidden` in folds.",
    },
    Described {
        name: "edit.paste",
        about: "Pastes text at every cursor.",
        access: "edit",
        changes: "document",
        params: &[
            opt(
                "doc",
                NUMBER,
                "The document, by its number. Its first view is acted through unless `view` is given.",
            ),
            opt(
                "view",
                NUMBER,
                "A view of a document, by its number: the cursors acted on are that view's.",
            ),
            req(
                "text",
                STRING,
                "What to paste. Text of as many lines as there are cursors goes a line to each.",
            ),
        ],
        result: "How the view stands now: `view`, whether anything `changed`, the text's `revision`, how many `lines`, whether it is `dirty`, how many `cursors`, the main `caret` (`line`, `column`), its `selection` (`start`, `end`, UTF-16 offsets) and the stretches of lines that are `hidden` in folds.",
    },
    Described {
        name: "edit.redo",
        about: "Does again the last change that was undone.",
        access: "edit",
        changes: "document",
        params: &[
            opt(
                "doc",
                NUMBER,
                "The document, by its number. Its first view is acted through unless `view` is given.",
            ),
            opt(
                "view",
                NUMBER,
                "A view of a document, by its number: the cursors acted on are that view's.",
            ),
        ],
        result: "How the view stands now: `view`, whether anything `changed`, the text's `revision`, how many `lines`, whether it is `dirty`, how many `cursors`, the main `caret` (`line`, `column`), its `selection` (`start`, `end`, UTF-16 offsets) and the stretches of lines that are `hidden` in folds.",
    },
    Described {
        name: "edit.replace",
        about: "Puts text in place of a range of a document, wherever the cursors are.",
        access: "edit",
        changes: "document",
        params: &[
            opt(
                "doc",
                NUMBER,
                "The document, by its number. Its first view is acted through unless `view` is given.",
            ),
            opt(
                "view",
                NUMBER,
                "A view of a document, by its number: the cursors acted on are that view's.",
            ),
            req(
                "start",
                NUMBER,
                "Where the range starts, as a UTF-16 offset into the whole text.",
            ),
            req(
                "end",
                NUMBER,
                "Where the range ends, as a UTF-16 offset into the whole text.",
            ),
            req("text", STRING, "What to put in place of the range."),
        ],
        result: "How the view stands now: `view`, whether anything `changed`, the text's `revision`, how many `lines`, whether it is `dirty`, how many `cursors`, the main `caret` (`line`, `column`), its `selection` (`start`, `end`, UTF-16 offsets) and the stretches of lines that are `hidden` in folds.",
    },
    Described {
        name: "edit.toggle_comment",
        about: "Comments out the lines the cursors are on, or brings them back, in the way the document's language writes a comment. Text in no language has no comment to toggle.",
        access: "edit",
        changes: "document",
        params: &[
            opt(
                "doc",
                NUMBER,
                "The document, by its number. Its first view is acted through unless `view` is given.",
            ),
            opt(
                "view",
                NUMBER,
                "A view of a document, by its number: the cursors acted on are that view's.",
            ),
        ],
        result: "How the view stands now: `view`, whether anything `changed`, the text's `revision`, how many `lines`, whether it is `dirty`, how many `cursors`, the main `caret` (`line`, `column`), its `selection` (`start`, `end`, UTF-16 offsets) and the stretches of lines that are `hidden` in folds.",
    },
    Described {
        name: "edit.reviewed",
        about: "Applies exact replacements to clean open UTF-8 documents as one undo step each. The caller must have reviewed and authorized the proposed changes. All files and revisions must match before any change is made. Does not save.",
        access: "edit",
        changes: "everything",
        params: &[
            req("snapshot", ARRAY, "The records returned by edit.snapshot.").of(&[
                req("path", STRING, "The absolute file name."),
                req("binding", ARRAY, "The document and revision numbers.").items(NUMBER),
            ]),
            req("edits", ARRAY, "One replacement per file.").of(&[
                req("path", STRING, "The absolute file name."),
                req("before", STRING, "The complete previous contents."),
                req("after", STRING, "The complete proposed contents."),
            ]),
        ],
        result: "The absolute paths of the changed buffers.",
    },
    Described {
        name: "edit.snapshot",
        about: "Identifies one to eight clean open documents for a later reviewed edit. Refuses aliases and unavailable files.",
        access: "read",
        changes: "nothing",
        params: &[req("paths",ARRAY,"Absolute paths of the files.").items(STRING),
            opt("restoring",BOOLEAN,"Allow missing clean tabs when restoring an Agent checkpoint."),
            opt("disk", BOOLEAN, "For a disk change, check up to sixteen targets for conflicting open documents and return an empty list.")],
        result: "One record per path, with path and binding, the document number and revision.",
    },
    Described {
        name: "edit.undo",
        about: "Takes back the last change.",
        access: "edit",
        changes: "document",
        params: &[
            opt(
                "doc",
                NUMBER,
                "The document, by its number. Its first view is acted through unless `view` is given.",
            ),
            opt(
                "view",
                NUMBER,
                "A view of a document, by its number: the cursors acted on are that view's.",
            ),
        ],
        result: "How the view stands now: `view`, whether anything `changed`, the text's `revision`, how many `lines`, whether it is `dirty`, how many `cursors`, the main `caret` (`line`, `column`), its `selection` (`start`, `end`, UTF-16 offsets) and the stretches of lines that are `hidden` in folds.",
    },
    Described {
        name: "find.next",
        about: "Selects the next match of a pattern in a document, after the selection or before it, going round at the ends.",
        access: "edit",
        changes: "document",
        params: &[
            opt(
                "doc",
                NUMBER,
                "The document, by its number. Its first view is acted through unless `view` is given.",
            ),
            opt(
                "view",
                NUMBER,
                "A view of a document, by its number: the cursors acted on are that view's.",
            ),
            req("pattern", STRING, "What to look for."),
            opt(
                "regex",
                BOOLEAN,
                "Whether `pattern` is a regular expression and not plain text.",
            ),
            opt("case_sensitive", BOOLEAN, "Whether capitals matter."),
            opt("whole_word", BOOLEAN, "Whether only whole words match."),
            opt("backward", BOOLEAN, "Toward the start of the text."),
            opt(
                "incremental",
                BOOLEAN,
                "Whether the pattern is still being typed: the match is looked for from where the selection starts, so that it stays put while it grows, and not from where it ends.",
            ),
            opt(
                "within",
                BOOLEAN,
                "Only in what the find is kept to (`find.within`).",
            ),
        ],
        result: "How the view stands now: `view`, whether anything `changed`, the text's `revision`, how many `lines`, whether it is `dirty`, how many `cursors`, the main `caret` (`line`, `column`), its `selection` (`start`, `end`, UTF-16 offsets) and the stretches of lines that are `hidden` in folds. And whether a match was `found`, whether looking went round an end (`wrapped`), the `count` of matches, and the `index` of the one selected, from 1.",
    },
    Described {
        name: "find.replace",
        about: "Replaces the selected match with something else and selects the next one; or, with `all`, replaces every match in the document in one step. With no match selected it only finds the next.",
        access: "edit",
        changes: "document",
        params: &[
            opt(
                "doc",
                NUMBER,
                "The document, by its number. Its first view is acted through unless `view` is given.",
            ),
            opt(
                "view",
                NUMBER,
                "A view of a document, by its number: the cursors acted on are that view's.",
            ),
            req("pattern", STRING, "What to look for."),
            opt(
                "regex",
                BOOLEAN,
                "Whether `pattern` is a regular expression and not plain text.",
            ),
            opt("case_sensitive", BOOLEAN, "Whether capitals matter."),
            opt("whole_word", BOOLEAN, "Whether only whole words match."),
            req("replacement", STRING, "What to put in place of each match."),
            opt(
                "all",
                BOOLEAN,
                "Every match in the document, in one step to undo.",
            ),
            opt(
                "within",
                BOOLEAN,
                "Only in what the find is kept to (`find.within`).",
            ),
        ],
        result: "How the view stands now: `view`, whether anything `changed`, the text's `revision`, how many `lines`, whether it is `dirty`, how many `cursors`, the main `caret` (`line`, `column`), its `selection` (`start`, `end`, UTF-16 offsets) and the stretches of lines that are `hidden` in folds. And how many were `replaced`, with what `find.next` says of the match selected next.",
    },
    Described {
        name: "find.within",
        about: "Keeps the finds in a document to what is selected through one of its views, from now on and through the edits to come; or lets go of that. While it is kept, every viewport of the document marks what it is kept to.",
        access: "edit",
        changes: "document",
        params: &[
            opt(
                "doc",
                NUMBER,
                "The document, by its number. Its first view is acted through unless `view` is given.",
            ),
            opt(
                "view",
                NUMBER,
                "A view of a document, by its number: the cursors acted on are that view's.",
            ),
            req(
                "keep",
                BOOLEAN,
                "Keep finds to what is selected now; or, false, let go of that.",
            ),
        ],
        result: "`{stretches}`: how many stretches of text the finds are kept to.",
    },
    Described {
        name: "flow.accept",
        about: "Accepts breaks of a folder's requirements: writes an `[[accepted]]` entry for each into its `.drift/accepted.toml`, under what the file holds, which stays as it is written, comments too. It is what `drift gate accept` writes, by the same writer: the fingerprint, the requirement, who, when (now, RFC 3339), why, and where. A break accepted already is not written twice. A known secure finding makes the entire request fail without a write. What is accepted is no longer marked in what is open nor said as a problem, and `arch.poll` says it as accepted, as the gate lets it through. Where the folder's assertions are sealed (it has `.drift/owners`), an entry counts for the gate only once an owner has sealed it (`drift gate seal`).",
        access: "files",
        changes: "everything",
        params: &[
            req(
                "workspace",
                NUMBER,
                "The open folder, by the number `workspace.open` gave it.",
            ),
            req(
                "breaks",
                ARRAY,
                "The breaks to accept, each `{fingerprint, requirement?, where?}`: the `fingerprint` `arch.poll` gave it; the name of the `requirement` it breaks and `where` it is (`app/db.py:12`), for a person reading the file. Either left out is filled in from the folder's last check, if the break is in it.",
            )
            .items(OBJECT),
            req("why", STRING, "Why they are accepted. Not empty."),
            req("by", STRING, "Who accepts them. Not empty."),
        ],
        result: "`{path, written, accepted, already, waits_for_seal}`: the file (`.drift/accepted.toml`); how many entries were `written`, and each as it was (`{fingerprint, requirement, by, at, why, where}`); the fingerprints that were accepted `already`; and whether the folder's assertions are sealed, so that what was written waits for an owner's seal. Refused as `bad_arguments` with no break, no `why`, or no `by`; as `not_written`, and nothing is written, when the file cannot be read as it is or cannot be written.",
    },
    Described {
        name: "flow.cancel",
        about: "Calls a look off and forgets it.",
        access: "read",
        changes: "nothing",
        params: &[req(
            "flow",
            NUMBER,
            "The look, by the number `flow.start` gave it.",
        )],
        result: "Nothing: `null`.",
    },
    Described {
        name: "flow.catalog",
        about: "What is looked for in a folder: for each language that has a catalog, its sources and sinks, with the folder's own rules over the pack's.",
        access: "read",
        changes: "nothing",
        params: &[req(
            "workspace",
            NUMBER,
            "The open folder, by the number `workspace.open` gave it.",
        )],
        result: "`{languages, disabled, requirements, problems}`: for each language its `sources`, `sinks` and `marks`; each rule the folder switches off; what the folder requires (`{name, from, to, through, message, by, calls, only_in}`, `from` empty for every call of the sink, `by` `call` or `value`, `calls` and `only_in` for one about where calls are made); and what is wrong with the folder's own rules.",
    },
    Described {
        name: "flow.capabilities_cancel",
        about: "Calls a census over a folder's capabilities off and forgets it.",
        access: "read",
        changes: "nothing",
        params: &[req(
            "capabilities",
            NUMBER,
            "The census, by the number `flow.capabilities_start` gave it.",
        )],
        result: "Nothing: `null`.",
    },
    Described {
        name: "flow.capabilities_claim",
        about: "Claims a package for a capability (docs/flow.md, Unclaimed packages): puts it among the capability's `packages` in the folder's `.drift/flow.toml`, and out of its `dismissed_packages`. Where the census read that the package's calls reach only a socket, its `claims` are written too, the capability's own (the roots of its effects, or what it claims already) and the socket's (`net`), so that those calls carry the capability and not other network; a package that reaches no door is claimed by the capability's own effect, and each call of it is a site of that effect, declared, from the next read on. Written by the writer `flow.config_edit` uses; it waits for a seal where the folder's assertions are sealed.",
        access: "files",
        changes: "everything",
        params: &[
            req(
                "capabilities",
                NUMBER,
                "A census that is done, by the number `flow.capabilities_start` gave it.",
            ),
            req(
                "package",
                STRING,
                "The package, by the name it is imported by: `pg`.",
            ),
            req("capability", STRING, "The capability, by its name: `database`."),
        ],
        result: "`{capability, package, claims, edits, path, written, waits_for_seal}`: the claims written (empty: none), as `flow.config_edit` edits; the rules file; whether it changed; and whether what was written waits for an owner's seal. Refused as `no_such_capability` when there is no capability of the name, as `bad_choice` when it is told by no effect or the package is not a package's name, as `bad_rules` when the rules cannot be read, and as `not_done` when the census is not done.",
    },
    Described {
        name: "flow.capabilities_confirm",
        about: "Confirms what drift read of a package (docs/capabilities.md, Confirmed): a person vouches, in the folder's `.drift/effects.lock`, that the package does the effects named, and from then on a call of a name of it the lock records that reaches one of them certainly blocks where it breaks a requirement, as a door of the runtime's table does. What drift read and nobody confirmed is said, and never blocks. A confirmation is of an effect by its exact name (`net` does not confirm `net.http`), and is kept when the lock is written again for as long as the package reaches the effect; an effect a new version reaches is not confirmed. The lock is written as it was but for the package's `confirmed` (a lock of layout 1 is written in layout 2, with what it counted as confirmed said); it waits for a seal where the folder's assertions are sealed.",
        access: "files",
        changes: "everything",
        params: &[
            req(
                "workspace",
                NUMBER,
                "The open folder, by the number `workspace.open` gave it.",
            ),
            req(
                "package",
                STRING,
                "The package, by the name it is imported by: `pg`.",
            ),
            opt(
                "effects",
                ARRAY,
                "The effects to confirm, by their exact names: `[\"net.http\"]`. Left out, every effect the lock records the package's names reach certainly, and not only inside.",
            ),
            opt(
                "language",
                STRING,
                "The language whose files import it (`python`), where two have a package of the name.",
            ),
        ],
        result: "`{package, language, added, confirmed, path, written, lines, waits_for_seal}`: the package and its language as the lock has them, the effects that were not confirmed before, every effect confirmed of it now, the lock, whether it was written (not where nothing changed), what changed as `drift capabilities sync` says it, a line each, and whether what was written waits for an owner's seal. Refused as `bad_confirmation` when the folder has no lock, the package is not in it or is declared, two languages have a package of the name and none was said, or an effect named is no effect or one the lock does not record of the package; and as `not_written` when the lock cannot be read as it is or written.",
    },
    Described {
        name: "flow.capabilities_demote",
        about: "Takes the requirement over a capability out of the folder's `.drift/flow.toml` (every `[[require]]` that says `capability =` it), and leaves the capability as the folder has it, its sanctioned ways and packages too. What was accepted of the requirement stays in `.drift/accepted.toml` and is said as orphaned: no requirement breaks by it now. The change waits for a seal where the folder's assertions are sealed.",
        access: "files",
        changes: "everything",
        params: &[
            req(
                "workspace",
                NUMBER,
                "The open folder, by the number `workspace.open` gave it.",
            ),
            req("capability", STRING, "The capability, by its name: `http`."),
        ],
        result: "`{capability, removed, edits, orphaned, path, waits_for_seal}`: the names of the requirements taken out, as `flow.config_edit` edits; each accepted entry of theirs as `{fingerprint, where}`; the rules file; and whether what was written waits for an owner's seal. Refused as `no_requirement` when no requirement is about the capability, as `bad_rules` when the rules cannot be read.",
    },
    Described {
        name: "flow.capabilities_poll",
        about: "How a census over a folder's capabilities is getting on, and once it is done every way the folder does each capability today (docs/flow.md, The census over capabilities). A capability is a kind of work told by effects (`packs/capabilities.toml`, and the folder's own `[[capability]]` tables). A way is a function of the folder's, or the top of a file, with a site of its own that carries the capability: its own call of a door, not one it reaches through the functions it calls. A call of a name of a package the folder imports, read where it is installed or recorded in `.drift/effects.lock`, is such a site too. Ways are grouped by what they go through (the package the door is of). Capabilities are ranked by spread: the ways with a sure site, most first, then how many things they go through, then how many files, then every way; the quiet ones after all the others. Inside one, the sanctioned ways come first, then the ways with a sure site by how many files call each surely, then by how many sure calls there are of each, and last the ways none of whose sites is sure. A site counts as sure where it is sure to be the door and what the door does is either worked out with no link by a name alone (read now, or as the folder's effects lock records it) or declared there by a person: an effect of a package's name that drift derived through a link by name is said and not counted, read now or recorded in the lock, until a person declares it. A file the folder leaves out (`ignore` in `.drift/flow.toml`, and what is under a directory called `node_modules`, `vendor`, `third_party`, `thirdparty`, `.github`, `benches` or `benchsuite` unless an entry `!path` says it is the folder's own, and of a Rust file what it writes for its tests: `#[cfg(test)]` items and `mod tests`) is no way and is counted nowhere. A folder can have thousands of ways of one capability, so each comes with a page of them. It says; nothing blocks on it.",
        access: "read",
        changes: "nothing",
        params: &[
            req(
                "capabilities",
                NUMBER,
                "The census, by the number `flow.capabilities_start` gave it.",
            ),
            opt(
                "capability",
                STRING,
                "Only this capability, by its name (`http`). Refused as `no_such_capability` if the census found no way of one so called.",
            ),
            opt(
                "offset",
                NUMBER,
                "How many of the capability's ways to pass over first: only with `capability`. Left out, none.",
            ),
            opt(
                "limit",
                NUMBER,
                "The most ways each capability is answered with: 10 if left out, at most 200.",
            ),
            opt(
                "chains",
                BOOLEAN,
                "Whether each way comes with `chains`: for each effect of its sites, how it reaches the door, as `flow.why` says an effect. Left out, it does not.",
            ),
        ],
        result: "Whether it is `done` or `cancelled`, what it is doing as `phase` (`reading` the files, reading the `packages` they import, `counting` once all is read, `done`, or `cancelled`), how many `files` there are and how many are `read`, how many `tests_left_out`, and `problems` (with the rules, the packs, the packages, or a capability that names a function the folder does not have). Once done: `truncated` and `unfinished` as `flow.summary_poll` says them, `total` (how many capabilities are answered), and `capabilities`, each `{name, title, does, effects, except, quiet, folder, ways_total, ways_sure, vias, files, sanctioned, sanctioned_missing, offset, more, groups}`: what rules call it, what a person calls it, what it is to do after \"one way to\", the effects that tell it and those under them that do not, whether it is one a program does everywhere (`quiet`: said last, for a window to fold away), whether the folder wrote or changed it, how many ways there are and how many have a sure site, how many things they go through and how many files they are in, the ways the folder says are sanctioned and those of them that are no way today, and a page of the ways: from `offset`, with `more` after it. `groups` is the page by what the ways go through, `{via, language, from, total, ways}`, and `version` where it is a package whose version is known: the package (empty for the language's own names and for functions pointed at), the language by its family, where it comes from (`own`: one of the language's own names; `runtime`: its runtime or standard library; `native`: a compiled package the boundary table names; `package`: a package the folder imports, by what was read of it or by the effects lock; `pointed`: a person pointed at the function), and how many ways go through it in all, on the page or not. A way is `{kind, function, file, place, at, via, language, from, effects, sites, sure_sites, sure, shown, callers, unsure_callers, caller_files, users, unsure_users, user_files, sanctioned, pointed}`: `wrapper` if calls elsewhere are worked out to be to it and `direct` if not, its function (null for the top of a file), its `place` as `sanctioned` and `only_in` write it, how many sites of the capability it has itself and how many count as sure, the first five as `{effect, module, name, at, text, indent, call, native, sure}` (a site that is a name of a package has also `origin` (`read`, `lock` or `declared`), `certain` (whether what the package does behind the name was worked out with no link by a name alone), `holds` (whether it counts: `sure`, and declared by a person, or `certain` and confirmed by a person in the lock; what drift read alone never counts), `confirmed` (true where a person confirmed the effect of the package in the lock) and `package`, `{name, version, how}`; a way through a package has its `version` where known), how many calls there are of it, how many of those are not sure and how many files they are in, and how many functions reach it through any number of calls (`users`), how many of those only through a call that is not sure, and how many files they are in. A capability whose doors are named somewhere and not called there (a door handed on as a value, the module that holds its doors handed on, a type whose methods are its doors made: docs/capabilities.md, \"Mentions of a door\") has also `mentions`, `mentions_sure` and `mentioned` (left out where there are none): how many such places there are, how many of them are lookups and so would block outside its places, and the first five as `{file, at, text, indent, kind, door, sure}` (`kind` one of `door`, `holder`, `member`, `made`, `imported`, `loaded`). With `chains`, a way has `chains` too, each as `flow.why` says an effect. A capability whose `functions` or `sanctioned` name functions of the folder that have look-alikes has also `lookalikes` and `lookalikes_more` (left out where there are none): the first five functions shaped like those, as `flow.capability_point` says them (but those it names, those it has `dismissed`, and their callers), and how many more; suggestions, counted in none of the numbers above and never breaking anything; and, where the folder keeps its `fingerprint`, `fingerprint` as `{stored, now, changed}`: whether the function pointed at changed shape since. Asked with no `capability`, a census that suggests packages to claim has also `unclaimed` and `unclaimed_more` (left out where there are none): the first five as `flow.capabilities_unclaimed` says them, and how many more; and one that found packages waiting for a person to confirm them has `unconfirmed` and `unconfirmed_more` (left out where there are none): the first five as `flow.capabilities_review` says them, and how many more.",
    },
    Described {
        name: "flow.capabilities_promote",
        about: "Makes the ways chosen the one way of a capability, as `flow.capabilities_propose` says it would, and writes it: the capability (`[[capability]]`, with `sanctioned` and `packages`) and a requirement `one way to <does>` with `capability`, `only_in`, and a message that names what to call, into `.drift/flow.toml` by the writer `flow.config_edit` uses; `.drift/effects.lock` by the writer `flow.lock_write` uses, where calls of packages that carry the capability were read where they are installed and the lock does not record them (recorded, what drift read still waits for a person to confirm it, `flow.capabilities_confirm`, before it blocks, unless a person confirmed it of the package before; a guess, worked out by a method's name, never blocks until a person declares it); and, unless `accept` is false, an entry in `.drift/accepted.toml` for each call that breaks the requirement today, by the writer `flow.accept` uses, with `why` \"there when <capability> was given one way\": those that block, and those drift is not sure of, so that what is there already never blocks and only what is new does. Choosing the same capability again adds its places to the one requirement. Everything written waits for a seal where the folder's assertions are sealed, as any change to `.drift` does.",
        access: "files",
        changes: "everything",
        params: &[
            req(
                "capabilities",
                NUMBER,
                "A census over capabilities that is done, by the number `flow.capabilities_start` gave it.",
            ),
            req("capability", STRING, "The capability, by its name: `http`."),
            req(
                "sanctioned",
                ARRAY,
                "The ways chosen: a way's `place` (`app/net/client.py::request`), or files by glob (`app/net/**`). At most 100. Added to what the capability's `sanctioned` and its requirement's `only_in` say already.",
            )
            .items(STRING),
            opt(
                "freeze",
                ARRAY,
                "Legacy helpers by file::function whose resolved callers are frozen at adoption. A second promotion keeps the original caller identities.",
            )
            .items(STRING),
            opt(
                "packages",
                ARRAY,
                "Packages, by the name they are imported by, whose calls are this capability and no other of what it claims (`httpx` is HTTP): added to the capability's `packages`.",
            )
            .items(STRING),
            opt(
                "no_unrecorded",
                BOOLEAN,
                "Whether a call of a package `.drift/effects.lock` does not name breaks the requirement too, whatever the package does. Left out: as the requirement says already, else false.",
            ),
            opt(
                "sealed",
                BOOLEAN,
                "Whether the places chosen are sealed (docs/capabilities.md, Sealing the way itself): each is added to the requirement's `sealed`, with no fingerprint yet, which `seal_way` of `flow.config_edit` writes once a check (`arch.poll`) has said what is there. Left out: `sealed` is left as the requirement says it.",
            ),
            opt(
                "accept",
                BOOLEAN,
                "Whether what breaks it today is accepted, as debt. Left out: true.",
            ),
            opt(
                "by",
                STRING,
                "Who accepts it, for the entries. Left out: `drift capabilities`.",
            ),
        ],
        result: "The legacy array lists eligible helpers, existing caller locations, ambiguous calls and the selected state. What `flow.capabilities_propose` answers, and `{wrote, accepted, waits_for_seal}`: `wrote` is `{flow, lock, accepted}`, whether the rules and the lock were written and how many entries were accepted; `accepted` each entry as it was written. Refused as `flow.capabilities_propose` is, and as `not_written` when a file cannot be read as it is or written.",
    },
    Described {
        name: "flow.capabilities_propose",
        about: "What choosing ways as the one way of a capability would write and what it would break today, writing nothing (docs/capabilities.md, Definition): the capability (`[[capability]]` with the places added to its `sanctioned`), and a requirement over it (Only Here over every call that carries the capability across the folder's edge: `capability`, `only_in` the places, a message that names the function to use). Each call that would break it is said, split into those that would block (they hold: sure, and a door of the runtime's table, declared or claimed by a person, or certain and confirmed by a person in `.drift/effects.lock`, the lock promoting writes keeping what was confirmed) and those drift is not sure of; with the lock entries promoting would record, and how many break in each file. It reads what the census read.",
        access: "read",
        changes: "nothing",
        params: &[
            req(
                "capabilities",
                NUMBER,
                "A census over capabilities that is done, by the number `flow.capabilities_start` gave it.",
            ),
            req("capability", STRING, "The capability, by its name: `http`."),
            req(
                "sanctioned",
                ARRAY,
                "The ways chosen: a way's `place` (`app/net/client.py::request`), or files by glob (`app/net/**`). At most 100. Added to what the capability's `sanctioned` and its requirement's `only_in` say already.",
            )
            .items(STRING),
            opt(
                "freeze",
                ARRAY,
                "Legacy helpers by file::function whose resolved callers are frozen at adoption. A second promotion keeps the original caller identities.",
            )
            .items(STRING),
            opt(
                "packages",
                ARRAY,
                "Packages, by the name they are imported by, whose calls are this capability and no other of what it claims (`httpx` is HTTP): added to the capability's `packages`.",
            )
            .items(STRING),
            opt(
                "no_unrecorded",
                BOOLEAN,
                "Whether a call of a package `.drift/effects.lock` does not name breaks the requirement too, whatever the package does. Left out: as the requirement says already, else false.",
            ),
            opt(
                "sealed",
                BOOLEAN,
                "Whether the places chosen are sealed (docs/capabilities.md, Sealing the way itself): each is added to the requirement's `sealed`, with no fingerprint yet, which `seal_way` of `flow.config_edit` writes once a check (`arch.poll`) has said what is there. Left out: `sealed` is left as the requirement says it.",
            ),
        ],
        result: "The legacy array lists eligible helpers, existing caller locations, ambiguous calls and the selected state. `{capability, title, entry, requirement, edits, written, path, allowed, blocking, not_sure, files, lock, lock_changes, already, problems}`: the capability's entry and the requirement as `flow.config_edit` takes them, and both as its `edits`; `written`, what the edits alone write, as TOML; `allowed`, how many calls that carry the capability are inside the places; `blocking` and `not_sure`, each break as `{fingerprint, requirement, file, function, at, text, said, where, callee, door, why, holds, origin}`; `files`, each file with how many of each (`{file, blocking, not_sure}`), the most first; `lock`, each package read now that the lock would record (`{package, version, names}`), and `lock_changes` what the lock would say changed, a line each; `already`, the name of the requirement over the capability the folder has, which the choice adds to, or null. Refused as `bad_choice` when no place is chosen, or nothing that carries the capability is done in the places; as `no_such_capability`; as `bad_rules` when the rules cannot be read; as `not_done` while the census is not done.",
    },
    Described {
        name: "flow.capabilities_record",
        about: "Records packages in the folder's `.drift/effects.lock` as a person's, each declared to reach nothing (`how = \"declared\"`, no effects; docs/flow.md, New packages): for a dependency the folder's manifests list that drift cannot read because it is installed nowhere it looks, so that it no longer breaks `New packages are recorded`. Its calls then reach nothing, whatever is installed. All are recorded or none is. The lock is written by the writer `flow.lock_write` uses (made if there is none) and waits for a seal where the folder's assertions are sealed.",
        access: "files",
        changes: "everything",
        params: &[
            req(
                "workspace",
                NUMBER,
                "The open folder, by the number `workspace.open` gave it.",
            ),
            req(
                "packages",
                ARRAY,
                "The packages, by the names the folder's manifests list them by: `[\"left-pad\"]`.",
            ),
            opt(
                "language",
                STRING,
                "Their language (`javascript`, `python`, `go`, `rust`, `ruby`). Left out, the language of the manifest that names each, listed or beside what is listed (docs/flow.md, What a commit adds); where manifests of two languages list it, the one whose entry the lock lacks.",
            ),
            opt(
                "none",
                BOOLEAN,
                "That each reaches nothing (`drift capabilities record NAME --none`): the only way a package is recorded here, and to be said. What one that is installed reaches is read and recorded by `flow.lock_write`.",
            ),
        ],
        result: "`{recorded, path, written, lines, not_recorded, waits_for_seal}`: each package recorded, `{language, name}`; the lock; whether it was written; what changed, a line each (`left-pad is added, declared to reach nothing`); each dependency the manifests list that the lock still does not record, as `flow.packages_poll` says one; and whether what was written waits for an owner's seal. Refused as `bad_record` when `none` is not said, no package is named, the lock records one already, or no manifest lists one and no language is said (or two languages list it); and as `not_written` when the lock cannot be read as it is or written.",
    },
    Described {
        name: "flow.capabilities_review",
        about: "A page of the packages a census found waiting for a person (docs/capabilities.md, Confirmed): those the folder's own code calls whose names reach, by what drift read of them, certainly and not only inside, an effect that carries a capability that is not quiet (as the call is weighed), which no person confirmed of them in `.drift/effects.lock`. Their calls are said, and do not block, until a person confirms them (`flow.capabilities_confirm`). An effect only a quiet capability carries (the clock, logging, files read), one reached only by a guess, and a call a person claimed for a capability are not listed. Ranked by how many files call them for those effects, then how many calls there are. Nothing is written.",
        access: "read",
        changes: "nothing",
        params: &[
            req(
                "capabilities",
                NUMBER,
                "A census that is done, by the number `flow.capabilities_start` gave it.",
            ),
            opt("offset", NUMBER, "How many to pass over first. Left out, none."),
            opt(
                "limit",
                NUMBER,
                "The most answered: 20 if left out, at most 200.",
            ),
        ],
        result: "`{offset, unconfirmed, more}`: each package as `{language, package, version, how, recorded, effects, confirmed, files, calls, first, command}`: the language whose files import it, the name it is imported by, its version where known, how it is known (`lock`, or `read` where it is installed and not recorded), whether the lock records every name the effects are of (if not, `drift capabilities sync` records them first), the effects to confirm, the most spread first, each `{effect, capabilities, via, chain, names, files, calls}` (the capabilities a call that reaches it carries, the door at its end, the calls from the first name that reaches it to the door, a line each, empty where the lock alone says it, the names of the package called that reach it, and how many files call them and how many calls there are), what is confirmed of it already, how many files call it for those effects and how many calls there are, where it is first called (`{file, at}`), what to run (`drift capabilities confirm pg db`), and `constants` (left out where none): the constants of an algorithm or a wire protocol its own files carry, as `flow.capabilities_unclaimed` says them, evidence for a person, which never blocks. And how many come after. Refused as `no_such_capabilities` when there is no such census, and as `not_done` when it is not done.",
    },
    Described {
        name: "flow.capabilities_start",
        about: "Sets a census over a folder's capabilities going: every way the folder does each capability today (docs/flow.md, The census over capabilities). Whatever such census the folder had is called off. Text that is open and not saved is read as it is; tests are left out unless the folder's own rules say `tests = true`. The folder is read as `flow.summary_start` reads it, its packages too: by its effects lock, or where they are installed. Nothing is parsed that a look, a census, or a summary has read already. Handed a `summary` that is done, it reads nothing and sums nothing up again.",
        access: "read",
        changes: "nothing",
        params: &[
            req(
                "workspace",
                NUMBER,
                "The open folder, by the number `workspace.open` gave it.",
            ),
            opt(
                "summary",
                NUMBER,
                "A summary of the same folder that is done, by the number `flow.summary_start` gave it: the ways are counted in what it read, as it was then. Refused as `no_such_summary`, as `not_done`, or, if it is another folder's, as `bad_arguments`. Left out, the folder is read and summed up.",
            ),
            opt(
                "depth",
                NUMBER,
                "The most calls a chain is kept with, at most 32, where the census sums the folder up itself. Left out, as the folder's `[look] depth` says, and if it says nothing, 8.",
            ),
        ],
        result: "`{capabilities, listing}`: the census's number, and whether the folder was still being listed.",
    },
    Described {
        name: "flow.capabilities_unclaimed",
        about: "A page of the packages a census suggests claiming (docs/flow.md, Unclaimed packages): those the folder's own code calls whose calls carry no capability but other network (a database driver written in the language reaches only a socket), or none (a cipher written in the language reaches no door), each with the capabilities it could be claimed for, by the words of each (`words` in `packs/capabilities.toml`) that the names its own code defines and the folder calls say, and by the constants of an algorithm or a wire protocol its own files carry (`packs/constants.toml`: SHA-256's round constants, Postgres's startup codes), which suggest it for their capability though its names say no word. Ranked first by whether it carries such constants, then by whether its names say any words, then by how many files call it and how many calls there are, a package that reaches no door and is called from one file after the others that say words. Suggestions: never a way, never counted, never a break.",
        access: "read",
        changes: "nothing",
        params: &[
            req(
                "capabilities",
                NUMBER,
                "A census that is done, by the number `flow.capabilities_start` gave it.",
            ),
            opt("offset", NUMBER, "How many to pass over first. Left out, none."),
            opt(
                "limit",
                NUMBER,
                "The most answered: 20 if left out, at most 200.",
            ),
        ],
        result: "`{offset, unclaimed, more}`: each package as `{language, package, version, how, reaches, known, effects, certain, files, calls, names, first, could, suggested}`: the language whose files import it, the name it is imported by, its version where known, how it is known (`read` or `lock`), what it reaches (`socket` or `nothing`) and that in words, the effects of its calls as the census weighs them and whether any was worked out with no link by a name alone, how many files call it and how many calls there are, the names of it called most, where it is first called (`{file, at}`), `could`, each `{capability, title, words, names, claims, constants}`: the words its names say and how many of its names say one, the effects a claim adds to the capability's claims (`net` for a socket), and the sets of constants that suggest it (left out where none); `constants` (left out where none), the evidence for the capabilities it could be claimed for, each `{set, capability, found, needed, of, file, line, said}`: the set, the capability it tells, how many of the set's values were found, how many it needs and how many it has, the file of the package with the most of them and the line (from 0) of the first, and that in words (`contains 64 of 64 SHA-256 round constants (sha/index.js:40)`); `suggested` is `true`. And how many come after. Refused as `no_such_capabilities` when there is no such census, and as `not_done` when it is not done.",
    },
    Described {
        name: "flow.capabilities_unconfirm",
        about: "Takes back what a person confirmed of a package in the folder's `.drift/effects.lock` (docs/capabilities.md, Confirmed): calls of it that reach those effects are said from then on, and do not block. The lock is written as it was but for the package's `confirmed`; it waits for a seal where the folder's assertions are sealed.",
        access: "files",
        changes: "everything",
        params: &[
            req(
                "workspace",
                NUMBER,
                "The open folder, by the number `workspace.open` gave it.",
            ),
            req(
                "package",
                STRING,
                "The package, by the name it is imported by: `pg`.",
            ),
            opt(
                "effects",
                ARRAY,
                "The effects to take back, by their exact names. Left out, every one confirmed of it.",
            ),
            opt(
                "language",
                STRING,
                "The language whose files import it (`python`), where two have a package of the name.",
            ),
        ],
        result: "`{package, language, removed, confirmed, path, written, lines, waits_for_seal}`: the package and its language as the lock has them, the effects that were confirmed and are not now, every effect still confirmed of it, the lock, whether it was written (not where nothing changed), what changed, a line each, and whether what was written waits for an owner's seal. Refused as `bad_confirmation` when the folder has no lock, the package is not in it, two languages have a package of the name and none was said, or an effect named is no effect; and as `not_written` when the lock cannot be read as it is or written.",
    },
    Described {
        name: "flow.capabilities_wait",
        about: "Does not answer until a census over a folder's capabilities is over. For tests: it holds every window up while it waits.",
        access: "read",
        changes: "nothing",
        params: &[req(
            "capabilities",
            NUMBER,
            "The census, by the number `flow.capabilities_start` gave it.",
        )],
        result: "Nothing: `null`.",
    },
    Described {
        name: "flow.capability_define",
        about: "Makes the function a person points at the sanctioned way (docs/capabilities.md, Definition: choosing the way). Where its effects fit a capability that is not a quiet one (the sure ones first, then the heaviest), it is added to that capability's `sanctioned`, as `flow.config_edit`'s `sanction` would. Otherwise, or with `new`, the folder's `[[capability]]` called `name` is written (made, or changed where the folder has one) with the function among its `functions` and its `sanctioned` and its fingerprint kept as `fingerprint` (`f1-` and twelve hexadecimal digits: the number of its normalised body and shape, so that a later census can say it changed). Written into `.drift/flow.toml` by the writer `flow.config_edit` uses; it holds nothing alone, and waits for a seal where the folder's assertions are sealed. It answers from a census that is done and reads nothing again.",
        access: "files",
        changes: "everything",
        params: &[
            req(
                "workspace",
                NUMBER,
                "The open folder, by the number `workspace.open` gave it.",
            ),
            opt(
                "capabilities",
                NUMBER,
                "A census of it that is done, by the number `flow.capabilities_start` gave it. Left out, the folder's latest.",
            ),
            req(
                "name",
                STRING,
                "What to call a capability of the folder's own: lower-case words with hyphens between.",
            ),
            opt("title", STRING, "What a person calls it."),
            opt("does", STRING, "What it is to do, after \"one way to\"."),
            req(
                "file",
                STRING,
                "The file, by its whole path or its path from the folder's root.",
            ),
            req(
                "function",
                STRING,
                "The function in it, with what it is written in where that is needed (`Money.round`).",
            ),
            opt(
                "new",
                BOOLEAN,
                "A capability of its own, whatever its effects fit. False if left out.",
            ),
        ],
        result: "`{did, capability, place, fingerprint, edits, path, written, waits_for_seal}`: `sanctioned` (added to the `sanctioned` of a capability its effects fit), `defined` (a new capability) or `pointed` (the folder's capability of that name, changed); the capability's name; the function as `file::function`; its fingerprint; the edits as `flow.config_edit` takes them; the rules file; whether it changed; and whether what was written waits for an owner's seal. Refused as `not_done` without a census that is done, as `no_such_function` when the place is not one function of the folder's own code, as `bad_rules` when the rules cannot be read, and as `bad_choice` when what it would write is refused.",
    },
    Described {
        name: "flow.capability_lookalikes",
        about: "A page of the look-alikes of a function (docs/flow.md, Fingerprints and look-alikes): the functions of the folder's own code shaped like it, best first, from what a census that is done read. A look-alike is a suggestion: never a way, never counted, never a break.",
        access: "read",
        changes: "nothing",
        params: &[
            req(
                "capabilities",
                NUMBER,
                "A census that is done, by the number `flow.capabilities_start` gave it.",
            ),
            req(
                "place",
                STRING,
                "The function, `file::function`.",
            ),
            opt("offset", NUMBER, "How many to pass over first. Left out, none."),
            opt(
                "limit",
                NUMBER,
                "The most answered: 10 if left out, at most 200.",
            ),
        ],
        result: "`{place, offset, lookalikes, more}`: each look-alike as `flow.capability_point` says one, and how many come after. Refused as `no_such_function` when the place is not one function of the folder's own code, and as `not_done` when the census is not done.",
    },
    Described {
        name: "flow.capability_point",
        about: "What the function at a place looks like, and what is like it (docs/flow.md, Fingerprints and look-alikes): its fingerprint (the effects it reaches, sure and not; its shape: its parameters' names in lower-case words, whether it hands a value back, whether it is async; the functions its calls are worked out to be to and the names it calls, with their packages; its normalised body), the capabilities its effects fit with their ways, and its look-alikes. It answers from a census that is done: handed `workspace` instead of `capabilities`, it uses the folder's latest that is done, or sets one going (or names the one going) and answers with its number and `done` false, to point again when it is.",
        access: "read",
        changes: "nothing",
        params: &[
            opt(
                "capabilities",
                NUMBER,
                "A census that is done, by the number `flow.capabilities_start` gave it.",
            ),
            opt(
                "workspace",
                NUMBER,
                "Or the open folder, whose census is used or set going.",
            ),
            req(
                "file",
                STRING,
                "The file, by its whole path or its path from the folder's root.",
            ),
            req("line", NUMBER, "A line in the function, from 0."),
            req(
                "column",
                NUMBER,
                "A column on it, in UTF-16 units, as an editor counts.",
            ),
            opt(
                "limit",
                NUMBER,
                "The most look-alikes answered: 10 if left out, at most 200.",
            ),
        ],
        result: "Not yet done: `{capabilities, done: false, started}`, the census to wait for. Done: `{capabilities, done, function, fingerprint, trivial, fits, named_by, lookalikes, more}`: the function as `{file, function, place, at}`; its fingerprint as `{file, function, place, at, effects_sure, effects_unsure, shape, resolved, calls, tokens, loops, catches, id, body}` (`shape` `{parameters, returns, async}`, `calls` each `{name, package?}`, `body` the first 60 tokens of its normalised body, `id` the number `flow.capability_define` keeps); whether it is too small to compare (`trivial`, under 24 tokens: it has no look-alikes); each capability its effects fit, `{name, title, weight, quiet, sure, ways_total, ways}`, not quiet ones first, then those it reaches surely, then the heaviest, with the first five ways as `{place, kind, via, from, sanctioned}`; the capabilities whose `functions` or `sanctioned` name it already; and its look-alikes, best first, each `{file, function, place, at, score, body, evidence, suggested, like}` (`score` from 0 to 1, at least 0.6; `body` how alike the bodies alone are, at least 0.3; `evidence` what they share in words; `suggested` always true), with how many `more` there are. Refused as `no_such_function` where the place is in no function of the folder's own code, as `not_done` when the census named is not done.",
    },
    Described {
        name: "flow.census_cancel",
        about: "Calls a census off and forgets it.",
        access: "read",
        changes: "nothing",
        params: &[req(
            "census",
            NUMBER,
            "The census, by the number `flow.census_start` gave it.",
        )],
        result: "Nothing: `null`.",
    },
    Described {
        name: "flow.census_poll",
        about: "How a census is getting on, and once it is done how the folder does each thing today: for each family (the marks of one kind) with a call in the folder, every way it is done. A family the packs once listed (`cipher`, `password-hash`, `hash`, `token`, `random`, `sql-connect`, `http-client`, `subprocess`) is made now of the calls that carry its capability, by the runtime's doors and the folder's packages (docs/capabilities.md), presented as it was; `deserialize` and a folder's own marks are as they were. A way is a function that calls the family itself, with how many calls there are of it elsewhere in the folder, worked out as a look works out calls (imports, names); or a use at the top of a file or in a function nothing calls.",
        access: "read",
        changes: "nothing",
        params: &[req(
            "census",
            NUMBER,
            "The census, by the number `flow.census_start` gave it.",
        )],
        result: "Whether it is `done` or `cancelled`, what it is doing as `phase` (`reading` the files, `counting` who calls what once every file is read, `done`, or `cancelled`), how many `files` there are and how many are `read`, how many `tests_left_out`, `problems`, and `families`, empty until it is done: each `{kind, title, capability, calls, uses, ways, libraries, callees}`. `kind` is the marks' kind (`cipher`) and `title` what a person calls it (`Encryption`); `capability`, of a family read as one, its name (`encryption`), and left out of any other; `calls` how many calls of the family itself there are and `uses` how many places the folder does it (the calls of each wrapper, and the calls made outside any); `libraries` the names of the rules found; `callees` what is called as it is written, each `{callee, shown, calls}`, the most called first: `shown` is `callee` with what it is sent to where the language's catalog takes a call's name alone as what is called (Ruby's `OpenSSL::Cipher.new`, whose `callee` is `new`), and is what to show; nothing is known by it. A way is `{kind, function, file, place, at, calls, direct, callers, unsure, caller_sites}`: `kind` is `wrapper` (a function others call) or `direct`; `function` its name with what it is written in (`Vault.seal`), null at the top of a file, and `at` where its name is; `place` is the way as a requirement's `only_in` writes it (`file::function`, or the file); `calls` how many calls of the family it makes and `direct` the first 20, each `{callee, shown, rule, at, text}`; `callers` how many calls there are of it from outside it, `unsure` how many of those drift is not sure are to it (matched by name alone from another file, or to a name several functions have), and `caller_sites` the first 5, each `{file, function, at, unsure}`. Ways are the most called first. Lines count from 0.",
    },
    Described {
        name: "flow.census_propose",
        about: "What choosing where a family is called would write, and what would break it today: a requirement that the family's calls are made only in the places chosen (Only Here), a mark tied to the definition if one function was chosen, and each call elsewhere, by the fingerprint a check gives it, so that what is there already can be accepted and only what is new blocks. It reads what the census read. Nothing is written: hand `edits` to `flow.config_edit` when the person says.",
        access: "read",
        changes: "nothing",
        params: &[
            req(
                "census",
                NUMBER,
                "A census that is done, by the number `flow.census_start` gave it.",
            ),
            req("kind", STRING, "The family: `cipher`."),
            req(
                "places",
                ARRAY,
                "Where its calls may be made: a way's `place` (`app/security/crypto.py::seal`), or files by glob. At most 100.",
            )
            .items(STRING),
        ],
        result: "`{kind, requirement, mark, edits, written, allowed, breaks, already, path, problem}`: the `requirement` and the `mark` (null when a file was chosen, several places were, or the function is not found alone) as `flow.config_edit` takes them, and both as its `edits`; `written`, what the edits alone write, as TOML; `allowed`, how many calls of the family are inside the places; `breaks`, each call outside them as `{fingerprint, requirement, file, function, at, callee, shown, text, said}`; `already`, the names of requirements the folder has about the same calls; `path`, the rules file; and `problem`, why that file would not take the edits, or null. Refused as `bad_choice` when nothing calls the family, or no call of it is in the places; as `not_done` while the census is not done.",
    },
    Described {
        name: "flow.census_start",
        about: "Sets a census of a folder going: how it does each thing today, before anything is required of it. Whatever census the folder had is called off. Text that is open and not saved is read as it is; tests are left out unless the folder's own rules say `tests = true`.",
        access: "read",
        changes: "nothing",
        params: &[
            req(
                "workspace",
                NUMBER,
                "The open folder, by the number `workspace.open` gave it.",
            ),
            opt(
                "kinds",
                ARRAY,
                "Only these families (`cipher`, `password-hash`); left out, every kind of mark with a call in the folder.",
            )
            .items(STRING),
        ],
        result: "`{census, listing}`: the census's number, and whether the folder was still being listed.",
    },
    Described {
        name: "flow.census_wait",
        about: "Does not answer until a census is over. For tests: it holds every window up while it waits.",
        access: "read",
        changes: "nothing",
        params: &[req(
            "census",
            NUMBER,
            "The census, by the number `flow.census_start` gave it.",
        )],
        result: "Nothing: `null`.",
    },
    Described {
        name: "flow.config",
        about: "Everything that sets what flow looks for in a folder, for a window to show as one thing: every pack's rules and the folder's own, each saying where it comes from and whether it is switched off; what the folder requires; the capabilities it goes by; how far a look goes; whether tests are read; and how many paths have been reviewed.",
        access: "read",
        changes: "nothing",
        params: &[req(
            "workspace",
            NUMBER,
            "The open folder, by the number `workspace.open` gave it.",
        )],
        result: "Versioned capability requirements include scope and root relative to the checked folder and any explicit authority (mode, approvals, separate and delegates). `{path, exists, version, problem, disable, tests, ignore, servers, look, look_set, usual, most, rules, requirements, capabilities, reviews, reviews_path, problems}`: the folder's `.drift/flow.toml`, whether it is there, its `version` for `flow.config_edit` (`\"\"` for none), and what is wrong with it; the names it switches off; whether tests are read; what it leaves out of its ways, as it writes it (`ignore`); whether a look's calls are put to the language servers (`[look] servers`); the bounds a look goes by (`{depth, returns, each, limit}`), those `[look]` sets, the usual ones, and the most each may be; each rule as `{as, name, kind, framework, language, symbols, query, defined, argument, builds, from, on, overridden}`, `argument` and `builds` saying, for a sink, which argument is judged and whether its calls build what they hand on, `from` being `pack` or `folder` and `overridden` a pack's rule one of the folder's takes the place of (a family the packs once listed that no pack's rule is of any more is a mark of its kind with no symbols, `from` `pack`, and its `capability`); each requirement (`{name, from, to, through, message, by, calls, only_in}`, `from` empty for every call of the sink, `by` `call` or `value`, `calls` and `only_in` for one about where calls are made, and `capability` and `no_unrecorded` only for one over a capability, and `sealed` only for one that seals a place: each place, and after it its fingerprint once one is taken) with what it names that nothing is (`unknown`); each capability as it stands, what drift ships (`packs/capabilities.toml`) with the folder's own `[[capability]]` over it, `{name, title, does, effects, except, quiet, functions, sanctioned, folder}`, `folder` saying the folder wrote or changed it; `{fine, fix, paths, problem}` of the reviews, each path said of as `{fingerprint, title, verdict, note}`; and every problem with the rules.",
    },
    Described {
        name: "flow.config_edit",
        about: "Changes a folder's `.drift/flow.toml` an entry at a time, as text: comments, order, and every other line stay as written. The edits are made together, or, if any cannot be or what they make could not be read by a look, none is and nothing is written (`bad_rules`).",
        access: "files",
        changes: "everything",
        params: &[
            req(
                "workspace",
                NUMBER,
                "The open folder, by the number `workspace.open` gave it.",
            ),
            req(
                "edits",
                ARRAY,
                "The changes, in order, each an object with an `op`: `disable` or `enable` with a `name`; `tests` with a boolean `value`; `look` with a `bound` (`depth`, `returns`, `each`, `limit`) and a `value`, null for the usual; `servers` with a boolean `on`; `put` with `as` (`source`, `sink`, `mark`), a `rule` (`{name, kind, framework?, language?, query?, symbols?, defined?, argument?, builds?}`, the last two a sink's only), and `was`, the name of the one it changes if another; `remove` with `as` and `name`; `require` with a `requirement` (`{name, from?, to, through?, message?, by?}`: `from` empty or left out for every call of the sink; `by` `call` (not written) or `value`, left out to leave it as it is; or `{name, calls, only_in, message?}` for one about where calls are made) and `was`; `unrequire` with a `name`; `capability` with a `capability` (`{name, title?, does?, effects?, except?, quiet?, functions?, sanctioned?, weight?, packages?, claims?, fingerprint?, dismissed?, words?, dismissed_packages?}`: the table is made to say what it says, and of a name drift ships a key left out is as drift ships it) and `was`; `uncapability` with a `name`; `sanction` with a `capability` (its name) and `places` (the sanctioned ways, each `file::function` or a file; none takes the line out), which leaves the rest of what the folder says of it; `confirm` with a `capability` and a `place` (`file::function`), which puts a look-alike among its `functions`, once, and out of its `dismissed`; `dismiss` with a `capability` and a `place`, which puts it among its `dismissed`, once, so that it is not suggested again; `claim` with a `capability`, a `package` (by the name it is imported by) and `claims` (effects, may be empty), which puts the package among its `packages`, once, and out of its `dismissed_packages`, and each claim among its `claims`; `dismiss_package` with a `capability` and a `package`, which puts the package among its `dismissed_packages`, once, so that it is not suggested for that capability again; `seal_way` with a `requirement`, a `place` and a `fingerprint` (as `arch.poll` says a sealed place's `now`), which writes the fingerprint after the place in the requirement's `sealed`, adding the place where it is not sealed yet. A `require`'s requirement over a capability may say `sealed`, the places held as they are with their fingerprints: left out, the line is left as it is; empty, it is taken out.",
            )
            .items(OBJECT),
            opt(
                "version",
                STRING,
                "The file's version as `flow.config` said it. If the file has been changed since, nothing is changed (`changed`).",
            ),
        ],
        result: "`{path, changed, version}`: the rules file, whether it was written, and its version now.",
    },
    Described {
        name: "flow.config_try",
        about: "Finds the places one rule, not yet written, would find in a folder's files of one language, with the packs' rules as they are: what a console shows while a rule is typed. Nothing is written.",
        access: "read",
        changes: "nothing",
        params: &[
            req(
                "workspace",
                NUMBER,
                "The open folder, by the number `workspace.open` gave it.",
            ),
            req("as", STRING, "`source`, `sink`, or `mark`.").one_of(&["source", "sink", "mark"]),
            req("language", STRING, "The pack whose files are read: `python`."),
            opt(
                "query",
                STRING,
                "A query over the language's trees that captures each place as `@source`, `@sink`, or `@mark`.",
            ),
            opt("symbols", ARRAY, "Names whose calls are its places: `*.execute`.").items(STRING),
        ],
        result: "`{places, truncated, problem}`: each place as `{file, line, column, end_line, end_column, text}`, at most 200; whether there were more (or more than 5000 files); and why the rule finds nothing, if it cannot (no query and no symbols, a query that is wrong, a language with no catalog).",
    },
    Described {
        name: "flow.effects",
        about: "The effect sites of one file: each call its imports say is a call of one of its runtime's doors (`packs/<language>/effects.toml`: the network, files, the environment, another program, the clock, randomness, a cipher or digest, a database, standard output, native code), and each mention of a door whose mention is the effect (`os.environ`). Of an open document as it stands, or of a path with its text, or of a file as it is on disk. A call of a name of a package that reaches a door is a site too where the file is in an open folder whose read of its packages (`flow.packages_start`) is done and the file is as it was read: that read is used, and nothing more is read. Otherwise the file is read by its pack's table alone (`table_only`), with no folder to say where its packages are, so only the runtime's own names are sites, and a few compiled packages for `crypto.*`, `random.secure` and `db`. What a package reaches is among a folder's sites in `flow.summary_poll` and `flow.why` too, and is said of each package by `flow.packages_poll`. Answers at once: one file is read.",
        access: "read",
        changes: "nothing",
        params: &[
            opt(
                "doc",
                NUMBER,
                "An open document, by its number: its text as it stands, saved or not. Either this or `path`.",
            ),
            opt(
                "path",
                STRING,
                "The file, whose name says its language. Either this or `doc`.",
            ),
            opt(
                "text",
                STRING,
                "With `path`: the file's text. Left out, the file is read where it is.",
            ),
        ],
        result: "`{language, effects, table_only, problems}`: the language it was read as (null, with no effects, for one with no catalog); each site as `{effect, module, name, bytes, at, text, indent, sure, how, call, native, origin, certain}`, in the order of the file: the `effect`, the door's `module` (empty for one of the language's own names) and `name`, where it is as `bytes` (`[start, end]`) and `at` (`{line, column, end_line, end_column}`, from 0, columns in UTF-16 units), the line to show as `text` and where that starts on the line (`indent`), whether it is `sure` (false where the file imports the name from two places, of which the door is one; where what says whether an `open` reads or writes is not written out; and where only the name of a method says so), `how` (`import`, `global`, or `name`: a method of a type, by its name alone in a file that imports the type's module), whether it is a `call` (false: a mention), whether the door is `native` (a compiled package), and where the door comes from (`origin`: `table` with `certain` true for the runtime's own; for a name of a package `read`, `lock` or `declared`, `certain` whether what the package does behind the name was worked out with no link by a name alone, `inside` true where what it reads of the environment it uses inside and does not hand out of the name (then `certain` is false), `confirmed` true where a person confirmed the effect of the package in the lock, and `package` `{name, version, how}`); whether only the packs' tables were read (`table_only`: no read of the folder's packages is done, or the file changed since it); and what is wrong with the packs' tables.",
    },
    Described {
        name: "flow.export",
        about: "What a look found, written out.",
        access: "read",
        changes: "nothing",
        params: &[
            req(
                "flow",
                NUMBER,
                "The look, by the number `flow.start` gave it.",
            ),
            req("format", STRING, "`markdown` or `sarif`."),
        ],
        result: "`{text}`: the report, as Markdown or as SARIF.",
    },
    Described {
        name: "flow.lock_read",
        about: "A folder's effects lock as it is (`.drift/effects.lock`, docs/flow.md \"The effects lock\"): what was read of the packages the folder uses, written down so that the same commit gets the same answer on every machine. Answers at once: one file is read.",
        access: "read",
        changes: "nothing",
        params: &[req(
            "workspace",
            NUMBER,
            "The open folder, by the number `workspace.open` gave it.",
        )],
        result: "`{path, exists, packages, problems}`: the file (`.drift/effects.lock`), whether the folder has one, and each package as `{language, name, version, digest, how, reaches, effects, names, confirmed}`: the `language` whose files import it, the `name` it is imported by, the `version` and a `digest` of the files that were read (null where there is none), `how` it is known (`read` by drift, or `declared` by a person), every effect it `reaches` at all, for a declared package the `effects` of every name of it that is not listed, and the `names` the folder calls, each `{name, effects, unresolved}` with each effect `{effect, certain, via}`: whether no call between the name and the door was worked out by a name alone, and the door; and the effects a person `confirmed` of a package drift read, by their exact names (docs/capabilities.md, Confirmed: only those block; a lock of layout 1, written before there were confirmations, counts every effect it records as certain as confirmed). `problems` says what is wrong with the file: an entry that is wrong is left out, and the rest stand.",
    },
    Described {
        name: "flow.lock_write",
        about: "Writes a folder's effects lock (`.drift/effects.lock`) from a read of its packages that is done (`flow.packages_start`): an entry for each package the folder imports whose effects are known, with the names the folder calls and what each reaches. A read asked for with `live` writes every package that is installed as it is now; one without keeps what the lock had and adds what it lacked. One asked for with `recording` records each dependency the folder's manifests list that is installed, called or not; the entry of one the manifests still list is kept though nothing calls it, and goes once they do not. The file is written one way, packages and names in order, with nothing of when or where, so the same packages give the same bytes. An entry a person wrote (`how = \"declared\"`) is kept as it is said, though not its comments. A lock that cannot be read in full is left alone.",
        access: "files",
        changes: "everything",
        params: &[
            req(
                "workspace",
                NUMBER,
                "The open folder, by the number `workspace.open` gave it.",
            ),
            req(
                "packages",
                NUMBER,
                "The read to write it from, by the number `flow.packages_start` gave it: one of this folder's, and done.",
            ),
            opt(
                "dry_run",
                BOOLEAN,
                "Whether to write nothing and only say what would change (`drift capabilities sync --check`). Left out: false.",
            ),
        ],
        result: "`{path, written, differs, packages, bytes, changes, unknown, not_recorded, live}`: the file (`.drift/effects.lock`); whether it was `written` (false: it was this already, or `dry_run` said not to); whether what would be written `differs` from it; how many `packages` it has and how many `bytes` it is; what differs from the lock before, as `changes`: `{packages_added, packages_removed, packages_changed, names_added, names_removed, effects_gained, effects_lost, lines}`, the last all of it in words, a line each (`requests was 2.31.0 and is 2.32.3`, `requests.post is added: net.http`, `requests.get gains fs.read`); the packages the folder imports that are still `unknown`, in no lock and not installed here; each dependency the folder's manifests list that the lock written still does not record, as `flow.packages_poll` says one (`not_recorded`: installed nowhere drift looks, for a person to record, `flow.capabilities_record`); and whether the read was `live`. Refused as `not_done` while the read is not done; as `bad_arguments` for a read of another folder; as `not_written`, and nothing is written, when the lock as it is cannot be read in full or the file cannot be written.",
    },
    Described {
        name: "flow.mark",
        about: "Adds a rule to a folder's own that makes calls of a name sources, or sinks; or marks them as being for something (`mark`), for its requirements to name.",
        access: "files",
        changes: "everything",
        params: &[
            req(
                "workspace",
                NUMBER,
                "The open folder, by the number `workspace.open` gave it.",
            ),
            req(
                "name",
                STRING,
                "The name whose calls are to be sources, or sinks.",
            ),
            req("as", STRING, "`source`, `sink`, or `mark`.")
                .one_of(&["source", "sink", "mark"]),
            opt(
                "kind",
                STRING,
                "For a mark, what its places are for, in a word: `auth`, `sanitize`. A requirement names a mark by its kind or its name.",
            ),
        ],
        result: "`{path, changed, defined}`: the rules file, whether it was changed, and whether the rule is tied to one definition.",
    },
    Described {
        name: "flow.origin",
        about: "Sets a look going for the commit that brought one of a look's paths in. The commits from the one checked out back along each first parent are halved: the folder is read as a commit has it, by the rules as they are now and as far as the look looked, and the path is there if one of its shape is (the same rule at each end and the same functions, by name, wherever they are written, so that a file renamed does not bring it in again). The answer is a commit at which the path is there and at whose first parent it is not: one of them, if it came and went. Whatever look of this kind the folder had is called off.",
        access: "read",
        changes: "nothing",
        params: &[
            req(
                "flow",
                NUMBER,
                "The look that found the path, by the number `flow.start` gave it. It must be done.",
            ),
            req(
                "fingerprint",
                STRING,
                "The path, by the `fingerprint` that look gave it.",
            ),
        ],
        result: "`{origin}`: the look's number. A look that has no such path, or is not done, is refused (`no_such_path`).",
    },
    Described {
        name: "flow.origin_cancel",
        about: "Calls off a look for where a path came in, and forgets it.",
        access: "read",
        changes: "nothing",
        params: &[req(
            "origin",
            NUMBER,
            "The look, by the number `flow.origin` gave it.",
        )],
        result: "Nothing: `null`.",
    },
    Described {
        name: "flow.origin_poll",
        about: "How a look for where a path came in is getting on; and, once it is done, what it found.",
        access: "read",
        changes: "nothing",
        params: &[req(
            "origin",
            NUMBER,
            "The look, by the number `flow.origin` gave it.",
        )],
        result: "Whether it is `done` or `cancelled`, how many commits it looks between (`searched`) and at how many it has read the folder (`checked`), the `commit` the path came in with (`{id, parents, author, email, time, refs, subject}`, or null), the commit before it at which the path was not there (`before`, or null), whether it came in with what is not committed (`uncommitted`) or with the first commit there is (`first`), and `problems`.",
    },
    Described {
        name: "flow.origin_wait",
        about: "Does not answer until a look for where a path came in is over. For tests: it holds every window up while it waits.",
        access: "read",
        changes: "nothing",
        params: &[req(
            "origin",
            NUMBER,
            "The look, by the number `flow.origin` gave it.",
        )],
        result: "Nothing: `null`.",
    },
    Described {
        name: "flow.packages_cancel",
        about: "Calls a read of a folder's packages off and forgets it.",
        access: "read",
        changes: "nothing",
        params: &[req(
            "packages",
            NUMBER,
            "The read, by the number `flow.packages_start` gave it.",
        )],
        result: "Nothing: `null`.",
    },
    Described {
        name: "flow.packages_poll",
        about: "How a read of a folder's packages is getting on, and once it is done what the packages its files import reach (docs/flow.md, Dependencies). A package the folder's lock names is as the lock says, on every machine; one it does not name is read where it is installed, with the reader that reads the folder, and is `unrecorded`; one that is in no lock and not installed is `unknown`, and nothing is known of it. A package is read by its files alone: a call inside it is followed where its imports say what is called, where it is a call on the function's own, where the class of the value is written beside it, and otherwise by the method's name among the package's classes, which makes what it reaches not `certain`. A class the folder calls has the effects of all its methods.",
        access: "read",
        changes: "nothing",
        params: &[
            req(
                "packages",
                NUMBER,
                "The read, by the number `flow.packages_start` gave it.",
            ),
            opt(
                "chains",
                BOOLEAN,
                "Whether each effect of each name comes with the calls from the name to its door, as lines to show. Left out, it does not.",
            ),
        ],
        result: "Whether it is `done` or `cancelled`, what it is doing as `phase` (`reading` the folder's files, reading its `packages`, `done`, or `cancelled`), how many `files` the folder has and how many are `read`, the `package` being read, how many are read (`packages_read`) of how many known to be wanted (`packages_wanted`), `problems`, and where the folder's lock is (`lock`). Once it is done: whether the folder has a lock that was used (`locked`) and whether every installed package was read whatever it says (`live`); the folders of packages looked in (`roots`); `packages`, by name, each `{language, name, direct, version, distribution, found, how, digest, reaches, names, native, imports, not_found, files, parsed, cached, millis, cut, dropped}`: whether the folder's own files import it (`direct`; false for one only a package imports), its `version` and what it was installed as (`distribution`), where it was `found` (null if it is not installed here), `how` it is known (`lock`, `declared`, `read`, or `unknown`), the `digest` of its files, every effect a sure site in it or in a package it imports has (`reaches`: what none of its names can go beyond), whether it holds compiled code (`native`), the packages it `imports` that were read and those `not_found`, how many `files` of it were read, how many of those were `parsed` now and whether all of it was had from what is kept (`cached`), how long it took (`millis`), what was left out at a bound (`cut`), how many calls by name alone were `dropped` for having too many methods they could be to, of a package the lock records, the effects a person `confirmed` of it there (left out where none), and `constants` (left out where none): the constants of an algorithm or a wire protocol its own files carry, as `flow.capabilities_unclaimed` says them (of a package that is installed and read; one known only by the lock has none). `names` is each name of it the folder calls, `{name, effects, origin, calls, unresolved, recorded}`: written out from the package (`requests.get`), each effect as `{effect, certain, via}` (and `chain` with `chains`), where that comes from (`origin`: `lock`, `declared`, or `read`), how many `calls` of it the folder has, whether it was not found in the package as read (`unresolved`: its effects are not known), and whether the lock has it (`recorded`). Then `unrecorded` (packages the lock does not name, read where they are), `unrecorded_names` (names of packages it does name that it lacks), `unknown` (in no lock and not installed), `stale` (each `{name, locked, installed, why}`: a lock entry that is not what is installed, used all the same), how many files of packages were `parsed` now, how many effect `sites` the folder's calls of packages make, whether a bound was met (`truncated`), and `not_recorded`: each dependency the folder's manifests list that the lock does not record (all of them where there is no lock), `{language, name, file, at, text, indent}`, at its line of the manifest (docs/flow.md, New packages).",
    },
    Described {
        name: "flow.packages_start",
        about: "Sets a read of a folder's packages going: the packages its files import, each from the folder's lock (`.drift/effects.lock`) if that names it, or read where it is installed: a virtualenv inside the folder, the folders its `.drift/flow.toml` lists (`[dependencies] python = [\"../venv\"]`), and `$VIRTUAL_ENV`. No interpreter is run and nothing is installed. What is read of a package is kept by its content (`flow.store`), so a package read once, by any folder, is not read through again. Python's packages are read; another language's imports are not looked at yet. Whatever read the folder had is called off.",
        access: "read",
        changes: "nothing",
        params: &[
            req(
                "workspace",
                NUMBER,
                "The open folder, by the number `workspace.open` gave it.",
            ),
            opt(
                "live",
                BOOLEAN,
                "Read every package that is installed as it is now, whatever the lock says of it: for writing the lock again (`flow.lock_write`). A person's entries in the lock stand, and so does the entry of a package that is not installed here. Left out, the lock stands for every package it names.",
            ),
            opt(
                "recording",
                BOOLEAN,
                "Read each package the folder's manifests list where it is installed, though nothing of it is called, unless the lock records it (or `live`): for writing the lock (`drift capabilities sync`), so that every dependency installed here is recorded (docs/flow.md, New packages). Left out, only what the folder calls is read.",
            ),
        ],
        result: "`{packages, listing}`: the read's number, and whether the folder was still being listed.",
    },
    Described {
        name: "flow.packages_wait",
        about: "Does not answer until a read of a folder's packages is done. For tests: it holds every window up while it waits.",
        access: "read",
        changes: "nothing",
        params: &[req(
            "packages",
            NUMBER,
            "The read, by the number `flow.packages_start` gave it.",
        )],
        result: "Nothing: `null`.",
    },
    Described {
        name: "flow.poll",
        about: "How a look is getting on; and, once it is done, what it found.",
        access: "read",
        changes: "nothing",
        params: &[req(
            "flow",
            NUMBER,
            "The look, by the number `flow.start` gave it.",
        )],
        result: "Whether it is `done` or `cancelled`, how many `files` there are, how many are `read` and how many of those were `parsed` this time (the rest being as they were the look before), how many test files were left out (`tests_left_out`), the `paths` found, each with its `fingerprint` and what has been said of it (`review`, `{verdict, note}` or null, as `.drift/flow-reviews.toml` has it now) and how it stands against a change (`changed`, `{touched, new}`, or null for a look that was not compared), what the look was compared with (`since`, `{name, commit}` or null), the one function it was asked about (`asked`, `{what, file, function, at}` or null), whether they were `truncated`, what was put to the language servers (`servers`, `{asking, asked, answered}`, or null for a look that did not), and `problems`.",
    },
    Described {
        name: "flow.review",
        about: "Says of a path that it was looked at and is fine, or that it needs fixing, with a note; or takes back what was said. Kept in the folder's `.drift/flow-reviews.toml`, by the path's fingerprint, and put on the path wherever a look hands it over or writes it out. A file that cannot be read is not written over (`bad_reviews`).",
        access: "files",
        changes: "nothing",
        params: &[
            req(
                "workspace",
                NUMBER,
                "The open folder, by the number `workspace.open` gave it.",
            ),
            req(
                "fingerprint",
                STRING,
                "The path, by the `fingerprint` a look gave it.",
            ),
            opt(
                "verdict",
                STRING,
                "`fine`, or `fix` for one that needs fixing. Left out, what was said of the path is taken back.",
            )
            .one_of(&["fine", "fix"]),
            opt("note", STRING, "Why, in a person's words."),
            opt(
                "title",
                STRING,
                "What the path is called, written beside it for a person reading the file.",
            ),
        ],
        result: "`{path, changed}`: the file, and whether it was changed.",
    },
    Described {
        name: "flow.start",
        about: "Sets a look through a folder going. Whatever look that folder had is called off.",
        access: "read",
        changes: "nothing",
        params: &[
            req(
                "workspace",
                NUMBER,
                "The open folder, by the number `workspace.open` gave it.",
            ),
            opt("depth", NUMBER, "The most hops a path may have."),
            opt(
                "returns",
                NUMBER,
                "The most of them that may go back to a caller.",
            ),
            opt(
                "each",
                NUMBER,
                "The most paths kept from one source to one sink.",
            ),
            opt("limit", NUMBER, "The most paths kept in all."),
            opt("calls", ARRAY, "What a language server said calls reach, to follow besides what drift reads for itself.").of(CALL),
            opt(
                "servers",
                BOOLEAN,
                "Whether, once the look is done, the calls on its paths that were followed by name are put to the language servers (`lsp.definition`), and the look made again with what they said: it is not done until then, or until the servers have had 30 seconds. Left out, as the folder's `[look] servers` says, and if it says nothing, not.",
            ),
            opt(
                "tests",
                BOOLEAN,
                "Whether the files each language's pack calls tests are looked through. Left out, as the folder's own `.drift/flow.toml` says (`tests = true`), and if it says nothing, they are not.",
            ),
            opt(
                "since",
                STRING,
                "A commit to compare the folder with, by a name git knows it by: `HEAD` for what is not committed, or a branch, which is compared from where the checkout left it. Each path then says whether a step of it is on a line written since (`changed.touched`) and whether no path of its fingerprint was there at that commit (`changed.new`).",
            ),
            opt(
                "ask",
                OBJECT,
                "One function to ask about in place of the rules' ends. What reaches it: it is the one sink, and every source is as the rules have it. Where what it has goes: it is the one source. Not with `since`.",
            )
            .fields(ASK),
        ],
        result: "`{flow, listing}`: the look's number, and whether the folder was still being listed.",
    },
    Described {
        name: "flow.store",
        about: "Says where what Flow finds in files is kept beyond this run: a SQLite database, one for every folder and every drift this person runs, so that a look, a census, a check, or a look at a commit does not read through a file whose text drift has read before, even after it is started again. What is kept is what each file's tree says, known by the file's text, its language's grammar, the queries that find functions, calls and imports, and this drift: never by where the file is. The rules are judged over it as files are read, so that a rule changed by its names, or switched off or on, reads no file through. Until this is said nothing is kept beyond the run. Entries not asked for in thirty days are let go of as the store is opened, and the oldest past a gigabyte.",
        access: "files",
        changes: "nothing",
        params: &[
            opt(
                "path",
                STRING,
                "Where the store is. Left out, the usual place: on macOS `~/Library/Caches/drift/flow.sqlite`, elsewhere `$XDG_CACHE_HOME/drift/flow.sqlite` or `~/.cache/drift/flow.sqlite`.",
            ),
            opt(
                "off",
                BOOLEAN,
                "Keep nothing beyond this run, from now on. The store is left as it is.",
            ),
        ],
        result: "`{path, files, bytes}`: where the store is (null when off), how many files it holds, and how large it is. Refused as `no_store` when it cannot be made or opened, or there is no place for it.",
    },
    Described {
        name: "flow.store_clear",
        about: "Empties the store `flow.store` said: every file is read through again the next time it is read. What is kept for this run is kept.",
        access: "files",
        changes: "nothing",
        params: &[],
        result: "`{path, files, bytes}`, as `flow.store` gives them.",
    },
    Described {
        name: "flow.summary_cancel",
        about: "Calls a folder's effect summaries off and forgets them.",
        access: "read",
        changes: "nothing",
        params: &[req(
            "summary",
            NUMBER,
            "The summary, by the number `flow.summary_start` gave it.",
        )],
        result: "Nothing: `null`.",
    },
    Described {
        name: "flow.summary_poll",
        about: "How a folder's effect summaries are getting on, and once they are done what each function reaches: its own effect sites (`flow.effects`, and each call of a name of a package the folder uses that reaches an effect, by the folder's lock or as the package is installed: `flow.packages_poll`) and those of the functions it calls, followed up the calls a look follows (imports, a language server's answers, names). An effect is sure for a function when a chain of calls leads from it to a door in which every call is sure (worked out by an import, by a language server, by a bare name only one function of the calling file has, or as a call on its own, `self.run()`, of a method written in the same class) and the door's site is sure; a call matched by its name in another file, a name several functions have, and a method of a value make it not sure, as does a door whose package a file of the folder's could be instead (`import random` beside a `random.py`). A place is a function with a name, or the top of a file; what a lambda or a closure does, the function it is written in does. The answer is a page: the functions that reach something, narrowed by `file`, `effect` and `sure`, from `offset`, at most `limit`.",
        access: "read",
        changes: "nothing",
        params: &[
            req(
                "summary",
                NUMBER,
                "The summary, by the number `flow.summary_start` gave it.",
            ),
            opt(
                "file",
                STRING,
                "Only the functions of this file, by its whole path or its path from the folder's root.",
            ),
            opt(
                "effect",
                STRING,
                "Only this effect (`net.http`), or every effect under it (`net`): only the functions that reach it are listed, with it alone.",
            ),
            opt(
                "sure",
                BOOLEAN,
                "Only what is sure, or only what is not. Left out, both.",
            ),
            opt(
                "chains",
                BOOLEAN,
                "Whether each effect comes with the chain of calls to its door. Left out, it does not: `flow.why` gives one function's.",
            ),
            opt("offset", NUMBER, "How many of the functions to pass over first. Left out, none."),
            opt("limit", NUMBER, "The most functions to answer with: 50 if left out, at most 500."),
        ],
        result: "Whether it is `done` or `cancelled`, what it is doing as `phase` (`reading` the files, reading the `packages` they import, `following` the calls once all is read, `done`, or `cancelled`), how many `files` there are and how many are `read`, how many `tests_left_out`, and `problems`. Once it is done: whether a bound was met (`truncated`: an effect is further from some function than the depth kept, or the work ran out) and the effects the work ran out before following (`unfinished`: of these a function has only what it does itself); how many `places` there are (functions with a name, and the tops of files); `counts`, for each effect with a site in the folder `{effect, sure, unsure}`, how many places reach it surely and how many not; `left_out`, how many files that were read are listed and counted nowhere here because the folder leaves them out of its ways (`ignore` in `.drift/flow.toml`, and code kept for others: docs/flow.md), unless `file` asks for one; `total`, how many functions the page is of; the `offset` asked; and `functions`, each `{file, function, place, at, effects, crossings, wrapper, callers, unsure_callers}`, in the order of the files. `function` is its name with what it is written in (`Vault.seal`), null at the top of a file, and `at` where its name is; `place` is how a requirement's `only_in` writes it (`file::function`, or the file). An effect is `{effect, sure, depth, cut}`: `depth` how many calls away the door is (0: the function has the site itself), and `cut` whether that is further than the depth kept, in which case it is not sure. With `chains`, also `chain`, `door` and `lines`, as `flow.why` gives them. `crossings` is where the function reaches a door itself, each `{via, effect, sites, sure}`: the package the doors are of (`urllib`, `requests`; empty for the language's own names), which of the file's effect sites they are (the table's as `flow.effects` lists them, and those of packages among them in the order of the file), and how many are sure. `packages` is what the folder's packages came to, `{locked, used, sites, unrecorded, unknown, stale}`, as `flow.packages_poll` says them. `wrapper` is whether calls elsewhere in the folder are worked out to be to it, `callers` how many, and `unsure_callers` how many of those are not sure. Lines count from 0.",
    },
    Described {
        name: "flow.summary_start",
        about: "Sets the effect summaries of a folder going: what each of its functions reaches through the functions it calls (docs/flow.md, Effect summaries). Whatever summary the folder had is called off. Text that is open and not saved is read as it is; tests are left out unless the folder's own rules say `tests = true`. The packages the folder's files import are taken from its lock, or read where they are installed (`flow.packages_start`). Nothing is parsed that a look, a census, or a check has read already.",
        access: "read",
        changes: "nothing",
        params: &[
            req(
                "workspace",
                NUMBER,
                "The open folder, by the number `workspace.open` gave it.",
            ),
            opt(
                "depth",
                NUMBER,
                "The most calls a chain is kept with, at most 32: an effect further away than that is said, cut, and is not sure. Left out, as the folder's `[look] depth` says, and if it says nothing, 8.",
            ),
            opt("calls", ARRAY, "What a language server said calls reach, as `flow.start` takes it: such a call is sure.").of(CALL),
        ],
        result: "`{summary, listing}`: the summary's number, and whether the folder was still being listed.",
    },
    Described {
        name: "flow.summary_wait",
        about: "Does not answer until a folder's effect summaries are done. For tests: it holds every window up while it waits.",
        access: "read",
        changes: "nothing",
        params: &[req(
            "summary",
            NUMBER,
            "The summary, by the number `flow.summary_start` gave it.",
        )],
        result: "Nothing: `null`.",
    },
    Described {
        name: "flow.unaccept",
        about: "Takes accepted breaks back: removes the `[[accepted]]` entry of each fingerprint from the folder's `.drift/accepted.toml`, by the writer `flow.accept` and `drift gate accept` write through. Every other entry stays as it is written, its comments too; a comment straight over an entry taken out goes with it. A break taken back is marked again in what is open and said as a problem, `arch.poll` no longer says it as accepted, and the gate holds it again. Where the folder's assertions are sealed (it has `.drift/owners`), the file as it now is counts for the gate only once an owner has sealed it (`drift gate seal`).",
        access: "files",
        changes: "everything",
        params: &[
            req(
                "workspace",
                NUMBER,
                "The open folder, by the number `workspace.open` gave it.",
            ),
            req(
                "fingerprints",
                ARRAY,
                "The fingerprints of the accepted breaks to take back, as `arch.poll` and the file give them.",
            )
            .items(STRING),
        ],
        result: "`{path, removed, waits_for_seal}`: the file (`.drift/accepted.toml`); the fingerprints whose entries were `removed`, in the order asked (one that was not accepted is left out, and is no error); and whether the folder's assertions are sealed, so that the change waits for an owner's seal. Refused as `bad_arguments` with no fingerprint or an empty one; as `not_written`, and nothing is written, when the file cannot be read as it is or cannot be written.",
    },
    Described {
        name: "flow.wait",
        about: "Does not answer until a look is over. For tests: it holds every window up while it waits.",
        access: "read",
        changes: "nothing",
        params: &[req(
            "flow",
            NUMBER,
            "The look, by the number `flow.start` gave it.",
        )],
        result: "Nothing: `null`.",
    },
    Described {
        name: "flow.why",
        about: "Why a place has the effects it has, from summaries that are done: of the call written there, if one is, what it reaches (the door it is itself a call of, and each effect of each function it is worked out to be to); and of the function round it, each effect with the chain of calls to its door. A chain is the shortest in which every call is sure, if there is one, or else the shortest. It reads what the summary read, and answers at once.",
        access: "read",
        changes: "nothing",
        params: &[
            req(
                "summary",
                NUMBER,
                "Summaries that are done, by the number `flow.summary_start` gave them.",
            ),
            req(
                "file",
                STRING,
                "The file, by its whole path or its path from the folder's root.",
            ),
            req("line", NUMBER, "The line of the place, from 0."),
            req("column", NUMBER, "Its column, in UTF-16 units."),
            opt(
                "effect",
                STRING,
                "Only this effect (`net.http`), or every effect under it (`net`).",
            ),
        ],
        result: "`{call, function, truncated, unfinished}`. `function` is the function the place is written in (the nearest with a name, or the top of the file), as `flow.summary_poll` gives one, each of its effects with its chain. `call` is null where no call is written at the place, or `{file, function, at, callee, text, indent, door, effects}`: what is called as it is written, its line to show, the effect site it is itself if it is a call of a door (`door`, as below), and each effect it reaches, the chain starting with the call. An effect is `{effect, sure, depth, cut, chain, door, lines}`. `chain` is each call in order, `{file, function, at, callee, text, indent, to_file, to, to_at, resolved, sure}`: where the call is and the function it is in, what is called, its line to show, the function it is worked out to be to and where that is, how it was worked out (`resolved`, as a hop of a path says it: `how` is `import`, `server`, or `name`), and whether it is sure. `door` is the site the chain ends at, `{file, function, effect, module, name, at, text, indent, call, native, sure}`, or null where the chain was cut. A door that is a call of a package's name has three things more: `origin`, where it comes from (`read`: the package read where it is installed; `lock`: the folder's lock; `declared`: a person's entry in it), `certain`, whether no call between the name and the runtime's door was worked out by a name alone (false makes the effect not sure), and `package`, `{name, version, how, via}`: `via` is the runtime's door it reaches. `lines` is the chain as lines to show, one a call and one for the door, each starting with its file and line from 1; after a door that is a package's name come the calls inside the package from the name to the runtime's door, where it was read now, or one line saying what the lock says. Refused as `not_done` while the summaries are not done, and as `no_such_place` for a file they did not read or a line it does not have.",
    },
    Described {
        name: "fold.all",
        about: "Folds everything that can be, at every depth: opening one fold then shows the folds inside it.",
        access: "edit",
        changes: "document",
        params: &[
            opt(
                "doc",
                NUMBER,
                "The document, by its number. Its first view is acted through unless `view` is given.",
            ),
            opt(
                "view",
                NUMBER,
                "A view of a document, by its number: the cursors acted on are that view's.",
            ),
            opt(
                "line",
                NUMBER,
                "The line to fold or unfold at, from 0. Left out, it is the line of each of the view's cursors.",
            ),
        ],
        result: "How the view stands now: `view`, whether anything `changed`, the text's `revision`, how many `lines`, whether it is `dirty`, how many `cursors`, the main `caret` (`line`, `column`), its `selection` (`start`, `end`, UTF-16 offsets) and the stretches of lines that are `hidden` in folds.",
    },
    Described {
        name: "fold.at",
        about: "Folds what a line starts, or the innermost thing it is in; or, if that is folded already, the innermost thing around it that is not.",
        access: "edit",
        changes: "document",
        params: &[
            opt(
                "doc",
                NUMBER,
                "The document, by its number. Its first view is acted through unless `view` is given.",
            ),
            opt(
                "view",
                NUMBER,
                "A view of a document, by its number: the cursors acted on are that view's.",
            ),
            opt(
                "line",
                NUMBER,
                "The line to fold or unfold at, from 0. Left out, it is the line of each of the view's cursors.",
            ),
        ],
        result: "How the view stands now: `view`, whether anything `changed`, the text's `revision`, how many `lines`, whether it is `dirty`, how many `cursors`, the main `caret` (`line`, `column`), its `selection` (`start`, `end`, UTF-16 offsets) and the stretches of lines that are `hidden` in folds.",
    },
    Described {
        name: "fold.none",
        about: "Shows every line.",
        access: "edit",
        changes: "document",
        params: &[
            opt(
                "doc",
                NUMBER,
                "The document, by its number. Its first view is acted through unless `view` is given.",
            ),
            opt(
                "view",
                NUMBER,
                "A view of a document, by its number: the cursors acted on are that view's.",
            ),
            opt(
                "line",
                NUMBER,
                "The line to fold or unfold at, from 0. Left out, it is the line of each of the view's cursors.",
            ),
        ],
        result: "How the view stands now: `view`, whether anything `changed`, the text's `revision`, how many `lines`, whether it is `dirty`, how many `cursors`, the main `caret` (`line`, `column`), its `selection` (`start`, `end`, UTF-16 offsets) and the stretches of lines that are `hidden` in folds.",
    },
    Described {
        name: "fold.open",
        about: "Shows what is folded under a line; or, for a line that is itself folded away, shows it.",
        access: "edit",
        changes: "document",
        params: &[
            opt(
                "doc",
                NUMBER,
                "The document, by its number. Its first view is acted through unless `view` is given.",
            ),
            opt(
                "view",
                NUMBER,
                "A view of a document, by its number: the cursors acted on are that view's.",
            ),
            opt(
                "line",
                NUMBER,
                "The line to fold or unfold at, from 0. Left out, it is the line of each of the view's cursors.",
            ),
        ],
        result: "How the view stands now: `view`, whether anything `changed`, the text's `revision`, how many `lines`, whether it is `dirty`, how many `cursors`, the main `caret` (`line`, `column`), its `selection` (`start`, `end`, UTF-16 offsets) and the stretches of lines that are `hidden` in folds.",
    },
    Described {
        name: "fold.toggle",
        about: "What a click in a line's margin does: unfolds what is folded under the line, or else folds what the line starts.",
        access: "edit",
        changes: "document",
        params: &[
            opt(
                "doc",
                NUMBER,
                "The document, by its number. Its first view is acted through unless `view` is given.",
            ),
            opt(
                "view",
                NUMBER,
                "A view of a document, by its number: the cursors acted on are that view's.",
            ),
            req("line", NUMBER, "The line clicked beside, from 0."),
        ],
        result: "How the view stands now: `view`, whether anything `changed`, the text's `revision`, how many `lines`, whether it is `dirty`, how many `cursors`, the main `caret` (`line`, `column`), its `selection` (`start`, `end`, UTF-16 offsets) and the stretches of lines that are `hidden` in folds.",
    },
    Described {
        name: "git.blame",
        about: "Which commit each line of a file is from.",
        access: "read",
        changes: "nothing",
        params: &[
            req(
                "workspace",
                NUMBER,
                "The open folder, by the number `workspace.open` gave it.",
            ),
            req(
                "path",
                STRING,
                "The file, by its path from the repository's root.",
            ),
            opt(
                "doc",
                NUMBER,
                "The open document to lay to commits as it is now, saved or not, in place of the file as it is on disk.",
            ),
        ],
        result: "`{request}`: a number. The answer comes as an event of `git.poll` with that `request`, and its `result` is `{lines}`: for each line, the commit it is from.",
    },
    Described {
        name: "git.branch_create",
        about: "Makes a branch, and checks it out if asked.",
        access: "git",
        changes: "everything",
        params: &[
            req(
                "workspace",
                NUMBER,
                "The open folder, by the number `workspace.open` gave it.",
            ),
            req("name", STRING, "The branch's name."),
            opt(
                "base",
                STRING,
                "The commit or branch to start a new branch from.",
            ),
            opt("switch", BOOLEAN, "Check a new branch out once it is made."),
            opt(
                "confirmed",
                BOOLEAN,
                "True once the person has been asked and has said yes. Without it, a command that would lose work does nothing and answers with the question.",
            ),
        ],
        result: "`{request}`: a number. The answer comes as an event of `git.poll` with that `request`, and its `result` is `{}` when it is done; an `error` if git refused.",
    },
    Described {
        name: "git.branch_delete",
        about: "Deletes a branch. Asks first if it has commits that are nowhere else.",
        access: "git",
        changes: "everything",
        params: &[
            req(
                "workspace",
                NUMBER,
                "The open folder, by the number `workspace.open` gave it.",
            ),
            req("name", STRING, "The branch's name."),
            opt(
                "base",
                STRING,
                "The commit or branch to start a new branch from.",
            ),
            opt("switch", BOOLEAN, "Check a new branch out once it is made."),
            opt(
                "confirmed",
                BOOLEAN,
                "True once the person has been asked and has said yes. Without it, a command that would lose work does nothing and answers with the question.",
            ),
        ],
        result: "`{request}`: a number. The answer comes as an event of `git.poll` with that `request`, and its `result` is `{}` when it is done; or `{confirm: {message, detail}}`, the question to ask first, with nothing done.",
    },
    Described {
        name: "git.branch_rename",
        about: "Gives a branch another name.",
        access: "git",
        changes: "everything",
        params: &[
            req(
                "workspace",
                NUMBER,
                "The open folder, by the number `workspace.open` gave it.",
            ),
            req("from", STRING, "What the branch is called now."),
            req("to", STRING, "What it is to be called."),
        ],
        result: "`{request}`: a number. The answer comes as an event of `git.poll` with that `request`, and its `result` is `{}` when it is done; an `error` if git refused.",
    },
    Described {
        name: "git.branches",
        about: "The branches, local and remote.",
        access: "read",
        changes: "nothing",
        params: &[req(
            "workspace",
            NUMBER,
            "The open folder, by the number `workspace.open` gave it.",
        )],
        result: "`{request}`: a number. The answer comes as an event of `git.poll` with that `request`, and its `result` is `{branches}`.",
    },
    Described {
        name: "git.cancel",
        about: "Calls off a fetch, a pull, or a push, running or waiting its turn. The request's own answer, when it comes, is a refusal that says it was called off.",
        access: "git",
        changes: "nothing",
        params: &[
            req("request", NUMBER, "The request, by the number its command answered with."),
        ],
        result: "`{cancelled}`: whether there was one to call off. Answers at once.",
    },
    Described {
        name: "git.commit",
        about: "Commits what is staged. Its answer is the commit. Amending with an empty message keeps the message the last commit had.",
        access: "git",
        changes: "everything",
        params: &[
            req(
                "workspace",
                NUMBER,
                "The open folder, by the number `workspace.open` gave it.",
            ),
            req("message", STRING, "The commit's message."),
            opt("amend", BOOLEAN, "Put it in place of the last commit."),
        ],
        result: "`{request}`: a number. The answer comes as an event of `git.poll` with that `request`, and its `result` is the commit that was made.",
    },
    Described {
        name: "git.configure",
        about: "Says where git is, or is to be looked for.",
        access: "run",
        changes: "everything",
        params: &[
            opt(
                "path",
                ARRAY,
                "The folders to look for git in, before the search path.",
            )
            .items(STRING),
            opt("program", STRING, "The program to run, wherever it is."),
            opt(
                "env",
                OBJECT,
                "What every run of git is also told. For tests, which keep a person's own settings out of what they make.",
            ),
        ],
        result: "Nothing: `null`.",
    },
    Described {
        name: "git.conflicts",
        about: "The blocks git marked in a file it could not merge.",
        access: "read",
        changes: "nothing",
        params: &[
            req("workspace", NUMBER, "The open folder, by the number `workspace.open` gave it."),
            req("path", STRING, "The file, by its path from the repository's root."),
        ],
        result: "`{request}`: a number. The answer comes as an event of `git.poll` with that `request`, and its `result` is `{regions}`: each with its `start_line` and `end_line` from 0, the labels of its sides (`ours_label`, `base_label`, `theirs_label`), and each side's lines (`ours`, `base`, `theirs`).",
    },
    Described {
        name: "git.diff",
        about: "The changes to a file: what is not staged, what is, or what a commit did.",
        access: "read",
        changes: "nothing",
        params: &[
            req(
                "workspace",
                NUMBER,
                "The open folder, by the number `workspace.open` gave it.",
            ),
            req(
                "path",
                STRING,
                "The file, by its path from the repository's root.",
            ),
            opt(
                "staged",
                BOOLEAN,
                "What is staged, rather than what is not.",
            ),
            opt(
                "commit",
                STRING,
                "What this commit did to the file, rather than what has changed since the last.",
            ),
            opt(
                "from",
                STRING,
                "What the file was called before the commit, if it renamed it.",
            ),
        ],
        result: "`{request}`: a number. The answer comes as an event of `git.poll` with that `request`, and its `result` is the file's hunks, each with its lines. Working and staged diffs include a review identifier for guarded edits.",
    },
    Described {
        name: "git.discard",
        about: "Throws away what is not staged of some files. Asks first.",
        access: "git",
        changes: "everything",
        params: &[
            opt("review", STRING, "Check the review identifier from git.diff for this file before changing it."),
            req(
                "workspace",
                NUMBER,
                "The open folder, by the number `workspace.open` gave it.",
            ),
            req(
                "paths",
                ARRAY,
                "The files, by their paths from the repository's root.",
            )
            .items(STRING),
            opt(
                "confirmed",
                BOOLEAN,
                "True once the person has been asked and has said yes. Without it, a command that would lose work does nothing and answers with the question.",
            ),
        ],
        result: "`{request}`: a number. The answer comes as an event of `git.poll` with that `request`, and its `result` is `{}` when it is done; or `{confirm: {message, detail}}`, the question to ask first, with nothing done.",
    },
    Described {
        name: "git.discard_hunk",
        about: "Throws away one hunk of what is not staged of a file. Asks first.",
        access: "git",
        changes: "everything",
        params: &[
            opt("review", STRING, "Check the review identifier from git.diff for this file before changing it."),
            req(
                "workspace",
                NUMBER,
                "The open folder, by the number `workspace.open` gave it.",
            ),
            req(
                "path",
                STRING,
                "The file, by its path from the repository's root.",
            ),
            req("hunk", NUMBER, "Which hunk of the file's changes, from 0."),
            opt(
                "lines",
                ARRAY,
                "Which lines of the hunk, counting every one of its lines from 0.",
            )
            .items(NUMBER),
            opt(
                "confirmed",
                BOOLEAN,
                "True once the person has been asked and has said yes. Without it, a command that would lose work does nothing and answers with the question.",
            ),
        ],
        result: "`{request}`: a number. The answer comes as an event of `git.poll` with that `request`, and its `result` is `{}` when it is done; or `{confirm: {message, detail}}`, the question to ask first, with nothing done.",
    },
    Described {
        name: "git.discard_lines",
        about: "Throws away some lines of a hunk of what is not staged of a file. Asks first.",
        access: "git",
        changes: "everything",
        params: &[
            opt("review", STRING, "Check the review identifier from git.diff for this file before changing it."),
            req(
                "workspace",
                NUMBER,
                "The open folder, by the number `workspace.open` gave it.",
            ),
            req(
                "path",
                STRING,
                "The file, by its path from the repository's root.",
            ),
            req("hunk", NUMBER, "Which hunk of the file's changes, from 0."),
            opt(
                "lines",
                ARRAY,
                "Which lines of the hunk, counting every one of its lines from 0.",
            )
            .items(NUMBER),
            opt(
                "confirmed",
                BOOLEAN,
                "True once the person has been asked and has said yes. Without it, a command that would lose work does nothing and answers with the question.",
            ),
        ],
        result: "`{request}`: a number. The answer comes as an event of `git.poll` with that `request`, and its `result` is `{}` when it is done; or `{confirm: {message, detail}}`, the question to ask first, with nothing done.",
    },
    Described {
        name: "git.fetch",
        about: "Fetches from the remote.",
        access: "git",
        changes: "everything",
        params: &[req(
            "workspace",
            NUMBER,
            "The open folder, by the number `workspace.open` gave it.",
        )],
        result: "`{request}`: a number. The answer comes as an event of `git.poll` with that `request`, and its `result` is `{}` when it is done; an `error` if git refused.",
    },
    Described {
        name: "git.history",
        about: "A function's history: each version of a stretch of a file's lines, newest first. git follows the lines through every commit that changed them and through a file's new name. Where a commit wrote them all at once, the files it took lines out of are looked through as its parent had them, and if the lines are there (their first line the same, and at least half the rest) the history goes on from there: that version says where they were moved from. The lines are found in the last commit by comparing the text with it; if they are not as it has them, the text is the newest version, in no commit.",
        access: "read",
        changes: "nothing",
        params: &[
            req(
                "workspace",
                NUMBER,
                "The open folder, by the number `workspace.open` gave it.",
            ),
            req(
                "path",
                STRING,
                "The file, by its path from the repository's root.",
            ),
            req(
                "start",
                NUMBER,
                "The stretch's first line, from 0, in the text as it is now.",
            ),
            req(
                "end",
                NUMBER,
                "Its last line, from 0, counted.",
            ),
            opt(
                "doc",
                NUMBER,
                "The open document whose text that is, saved or not, in place of the file as it is on disk.",
            ),
            opt(
                "name",
                STRING,
                "What the lines define, if it is known: a move from another file is believed only if the first line there has it.",
            ),
        ],
        result: "`{request}`: a number. The answer comes as an event of `git.poll` with that `request`, and its `result` is `{versions}`, newest first: each with its `commit` (as `git.log` gives one, or null for the text now), the `path` and first `line` (from 0) it was at, its `lines` (`{text, came}`, `came` for a line this version wrote), how many lines it took out (`gone`), whether it is where the lines were first written (`born`), and where they were before if this is where they were moved to (`moved_from`, `{path, line}`, or null).",
    },
    Described {
        name: "git.lines",
        about: "The runs of an open document's lines that are not as the index has them, as last compared; and whether that was of the text as it is now. Answers at once.",
        access: "read",
        changes: "nothing",
        params: &[req("doc", NUMBER, "The open document, by its number.")],
        result: "`{tracked, current, changes}`: whether the document is tracked, whether the comparison is of the text as it is now, and the runs of changed lines.",
    },
    Described {
        name: "git.log",
        about: "The log, and where each of its commits goes in a drawing of it.",
        access: "read",
        changes: "nothing",
        params: &[
            req(
                "workspace",
                NUMBER,
                "The open folder, by the number `workspace.open` gave it.",
            ),
            opt("count", NUMBER, "How many to give at most."),
            opt("skip", NUMBER, "How many of the newest to pass over."),
            opt(
                "all",
                BOOLEAN,
                "Of every branch, not only the one checked out.",
            ),
            opt("path", STRING, "Only the commits that changed this file."),
            opt("waiting", ARRAY, "The commit each column of the graph was waiting for under the last commit of the page before: what that page answered as `waiting`. Each a hash, or null."),
        ],
        result: "`{request}`: a number. The answer comes as an event of `git.poll` with that `request`, and its `result` is `{graph, waiting, commits}`: `waiting` is what the next page is to be asked with.",
    },
    Described {
        name: "git.poll",
        about: "What has happened since events were last asked for: answers, and repositories that may have changed. An event is handed over once: a program that asks takes them from the window that would have.",
        access: "read",
        changes: "everything",
        params: &[],
        result: "`{events, busy}`: each event an answer (`type: \"answer\"`, `request`, and `result` or `error`) or a change (`type: \"changed\"`, `workspace`); and whether a comparison is still going on.",
    },
    Described {
        name: "git.pull",
        about: "Pulls the branch that is checked out.",
        access: "git",
        changes: "everything",
        params: &[req(
            "workspace",
            NUMBER,
            "The open folder, by the number `workspace.open` gave it.",
        )],
        result: "`{request}`: a number. The answer comes as an event of `git.poll` with that `request`, and its `result` is `{}` when it is done; an `error` if git refused.",
    },
    Described {
        name: "git.push",
        about: "Pushes the branch that is checked out. Asks first if told to overwrite.",
        access: "git",
        changes: "everything",
        params: &[
            req(
                "workspace",
                NUMBER,
                "The open folder, by the number `workspace.open` gave it.",
            ),
            opt(
                "force",
                BOOLEAN,
                "Overwrite what the remote has, if it is still what was last seen there. There is no overwriting without that check.",
            ),
            opt(
                "set_upstream",
                BOOLEAN,
                "Push to a branch of the same name, and follow it.",
            ),
            opt(
                "confirmed",
                BOOLEAN,
                "True once the person has been asked and has said yes. Without it, a command that would lose work does nothing and answers with the question.",
            ),
        ],
        result: "`{request}`: a number. The answer comes as an event of `git.poll` with that `request`, and its `result` is `{}` when it is done; or `{confirm: {message, detail}}`, the question to ask first, with nothing done.",
    },
    Described {
        name: "git.reflog",
        about: "Where the checkout has been, newest first.",
        access: "read",
        changes: "nothing",
        params: &[
            req(
                "workspace",
                NUMBER,
                "The open folder, by the number `workspace.open` gave it.",
            ),
            opt("count", NUMBER, "How many to give at most."),
        ],
        result: "`{request}`: a number. The answer comes as an event of `git.poll` with that `request`, and its `result` is `{entries}`.",
    },
    Described {
        name: "git.resolve",
        about: "Settles a conflict by taking one side of it whole. Asks first.",
        access: "git",
        changes: "everything",
        params: &[
            req(
                "workspace",
                NUMBER,
                "The open folder, by the number `workspace.open` gave it.",
            ),
            req(
                "path",
                STRING,
                "The file in conflict, by its path from the repository's root.",
            ),
            req("side", STRING, "`ours` or `theirs`."),
            opt(
                "confirmed",
                BOOLEAN,
                "True once the person has been asked and has said yes. Without it, a command that would lose work does nothing and answers with the question.",
            ),
        ],
        result: "`{request}`: a number. The answer comes as an event of `git.poll` with that `request`, and its `result` is `{}` when it is done; or `{confirm: {message, detail}}`, the question to ask first, with nothing done.",
    },
    Described {
        name: "git.resolve_region",
        about: "Settles one block of a conflict with one side's lines, both, or the lines both started from. Asks first unless it is both. Once no block is left in a file git has as unmerged, the file is staged.",
        access: "git",
        changes: "everything",
        params: &[
            req("workspace", NUMBER, "The open folder, by the number `workspace.open` gave it."),
            req("path", STRING, "The file in conflict, by its path from the repository's root."),
            req("region", NUMBER, "Which block, from 0, as `git.conflicts` lists them now."),
            req("key", STRING, "The block's key, as `git.conflicts` gave it: if the file has changed so that block `region` is no longer that block, nothing is done and nothing is asked."),
            req("take", STRING, "`ours`, `theirs`, `both`, or `base`."),
            opt("confirmed", BOOLEAN, "True once the person has been asked and has said yes. Without it, a command that would lose work does nothing and answers with the question."),
        ],
        result: "`{request}`: a number. The answer comes as an event of `git.poll` with that `request`, and its `result` is `{}` when it is done; or `{confirm: {message, detail}}`, the question to ask first, with nothing done.",
    },
    Described {
        name: "git.show",
        about: "A commit: itself as the log lists it, its whole message, and the files it changed.",
        access: "read",
        changes: "nothing",
        params: &[
            req(
                "workspace",
                NUMBER,
                "The open folder, by the number `workspace.open` gave it.",
            ),
            req(
                "commit",
                STRING,
                "The commit, by its hash or any name git knows it by.",
            ),
        ],
        result: "`{request}`: a number. The answer comes as an event of `git.poll` with that `request`, and its `result` is the commit, its whole message, and the files it changed.",
    },
    Described {
        name: "git.stage",
        about: "Stages files.",
        access: "git",
        changes: "everything",
        params: &[
            opt("review", STRING, "Check the review identifier from git.diff for this file before changing it."),
            req(
                "workspace",
                NUMBER,
                "The open folder, by the number `workspace.open` gave it.",
            ),
            req(
                "paths",
                ARRAY,
                "The files, by their paths from the repository's root.",
            )
            .items(STRING),
            opt(
                "confirmed",
                BOOLEAN,
                "True once the person has been asked and has said yes. Without it, a command that would lose work does nothing and answers with the question.",
            ),
        ],
        result: "`{request}`: a number. The answer comes as an event of `git.poll` with that `request`, and its `result` is `{}` when it is done; an `error` if git refused.",
    },
    Described {
        name: "git.stage_all",
        about: "Stages everything that has changed.",
        access: "git",
        changes: "everything",
        params: &[req(
            "workspace",
            NUMBER,
            "The open folder, by the number `workspace.open` gave it.",
        )],
        result: "`{request}`: a number. The answer comes as an event of `git.poll` with that `request`, and its `result` is `{}` when it is done; an `error` if git refused.",
    },
    Described {
        name: "git.stage_hunk",
        about: "Stages one hunk of a file's changes.",
        access: "git",
        changes: "everything",
        params: &[
            opt("review", STRING, "Check the review identifier from git.diff for this file before changing it."),
            req(
                "workspace",
                NUMBER,
                "The open folder, by the number `workspace.open` gave it.",
            ),
            req(
                "path",
                STRING,
                "The file, by its path from the repository's root.",
            ),
            req("hunk", NUMBER, "Which hunk of the file's changes, from 0."),
            opt(
                "lines",
                ARRAY,
                "Which lines of the hunk, counting every one of its lines from 0.",
            )
            .items(NUMBER),
            opt(
                "confirmed",
                BOOLEAN,
                "True once the person has been asked and has said yes. Without it, a command that would lose work does nothing and answers with the question.",
            ),
        ],
        result: "`{request}`: a number. The answer comes as an event of `git.poll` with that `request`, and its `result` is `{}` when it is done; an `error` if git refused.",
    },
    Described {
        name: "git.stage_lines",
        about: "Stages some lines of a hunk.",
        access: "git",
        changes: "everything",
        params: &[
            opt("review", STRING, "Check the review identifier from git.diff for this file before changing it."),
            req(
                "workspace",
                NUMBER,
                "The open folder, by the number `workspace.open` gave it.",
            ),
            req(
                "path",
                STRING,
                "The file, by its path from the repository's root.",
            ),
            req("hunk", NUMBER, "Which hunk of the file's changes, from 0."),
            opt(
                "lines",
                ARRAY,
                "Which lines of the hunk, counting every one of its lines from 0.",
            )
            .items(NUMBER),
            opt(
                "confirmed",
                BOOLEAN,
                "True once the person has been asked and has said yes. Without it, a command that would lose work does nothing and answers with the question.",
            ),
        ],
        result: "`{request}`: a number. The answer comes as an event of `git.poll` with that `request`, and its `result` is `{}` when it is done; an `error` if git refused.",
    },
    Described {
        name: "git.stash",
        about: "Puts away what has changed. Says whether there was anything.",
        access: "git",
        changes: "everything",
        params: &[
            req(
                "workspace",
                NUMBER,
                "The open folder, by the number `workspace.open` gave it.",
            ),
            opt("message", STRING, "What to say of it."),
            opt(
                "untracked",
                BOOLEAN,
                "Put away the files git does not know too.",
            ),
            opt("paths", ARRAY, "Put away only what has changed in these files, by their paths from the repository's top. Everything when none or left out.").items(STRING),
        ],
        result: "`{request}`: a number. The answer comes as an event of `git.poll` with that `request`, and its `result` is `{stashed}`: whether there was anything to put away.",
    },
    Described {
        name: "git.stash_apply",
        about: "Brings back what a stash holds, and keeps the stash.",
        access: "git",
        changes: "everything",
        params: &[
            req(
                "workspace",
                NUMBER,
                "The open folder, by the number `workspace.open` gave it.",
            ),
            req("index", NUMBER, "Which stash, the newest 0."),
            opt(
                "confirmed",
                BOOLEAN,
                "True once the person has been asked and has said yes. Without it, a command that would lose work does nothing and answers with the question.",
            ),
        ],
        result: "`{request}`: a number. The answer comes as an event of `git.poll` with that `request`, and its `result` is `{}` when it is done; an `error` if git refused.",
    },
    Described {
        name: "git.stash_drop",
        about: "Lets a stash go. Asks first.",
        access: "git",
        changes: "everything",
        params: &[
            req(
                "workspace",
                NUMBER,
                "The open folder, by the number `workspace.open` gave it.",
            ),
            req("index", NUMBER, "Which stash, the newest 0."),
            opt(
                "confirmed",
                BOOLEAN,
                "True once the person has been asked and has said yes. Without it, a command that would lose work does nothing and answers with the question.",
            ),
        ],
        result: "`{request}`: a number. The answer comes as an event of `git.poll` with that `request`, and its `result` is `{}` when it is done; or `{confirm: {message, detail}}`, the question to ask first, with nothing done.",
    },
    Described {
        name: "git.stash_pop",
        about: "Brings back what a stash holds, and lets the stash go.",
        access: "git",
        changes: "everything",
        params: &[
            req(
                "workspace",
                NUMBER,
                "The open folder, by the number `workspace.open` gave it.",
            ),
            req("index", NUMBER, "Which stash, the newest 0."),
            opt(
                "confirmed",
                BOOLEAN,
                "True once the person has been asked and has said yes. Without it, a command that would lose work does nothing and answers with the question.",
            ),
        ],
        result: "`{request}`: a number. The answer comes as an event of `git.poll` with that `request`, and its `result` is `{}` when it is done; an `error` if git refused.",
    },
    Described {
        name: "git.stashes",
        about: "The stashes, newest first.",
        access: "read",
        changes: "nothing",
        params: &[req(
            "workspace",
            NUMBER,
            "The open folder, by the number `workspace.open` gave it.",
        )],
        result: "`{request}`: a number. The answer comes as an event of `git.poll` with that `request`, and its `result` is `{stashes}`.",
    },
    Described {
        name: "git.status",
        about: "Where the checkout is and what has changed in it. A folder that is in no repository answers `{\"repository\": false}`.",
        access: "read",
        changes: "nothing",
        params: &[req(
            "workspace",
            NUMBER,
            "The open folder, by the number `workspace.open` gave it.",
        )],
        result: "`{request}`: a number. The answer comes as an event of `git.poll` with that `request`, and its `result` is the branch, how it stands against its remote, and the files that have changed; or `{repository: false}`.",
    },
    Described {
        name: "git.submodule_update",
        about: "Checks out in each submodule the commit the repository records for it, cloning those not yet checked out if told to. It may go to the network. Asks first if one of them has moved to another commit or has changes of its own.",
        access: "git",
        changes: "everything",
        params: &[
            req("workspace", NUMBER, "The open folder, by the number `workspace.open` gave it."),
            opt("paths", ARRAY, "The submodules to update, by path: every one, if none.").items(STRING),
            opt("init", BOOLEAN, "Clone those not yet checked out."),
            opt("confirmed", BOOLEAN, "True once the person has been asked and has said yes. Without it, a command that would lose work does nothing and answers with the question."),
        ],
        result: "`{request}`: a number. The answer comes as an event of `git.poll` with that `request`, and its `result` is `{}` when it is done; or `{confirm: {message, detail}}`, the question to ask first, with nothing done.",
    },
    Described {
        name: "git.submodules",
        about: "Every submodule the repository records, with how each stands.",
        access: "read",
        changes: "nothing",
        params: &[
            req("workspace", NUMBER, "The open folder, by the number `workspace.open` gave it."),
        ],
        result: "`{request}`: a number. The answer comes as an event of `git.poll` with that `request`, and its `result` is `{submodules}`.",
    },
    Described {
        name: "git.switch",
        about: "Checks a branch out.",
        access: "git",
        changes: "everything",
        params: &[
            req(
                "workspace",
                NUMBER,
                "The open folder, by the number `workspace.open` gave it.",
            ),
            req("name", STRING, "The branch's name."),
            opt(
                "base",
                STRING,
                "The commit or branch to start a new branch from.",
            ),
            opt("switch", BOOLEAN, "Check a new branch out once it is made."),
            opt(
                "confirmed",
                BOOLEAN,
                "True once the person has been asked and has said yes. Without it, a command that would lose work does nothing and answers with the question.",
            ),
        ],
        result: "`{request}`: a number. The answer comes as an event of `git.poll` with that `request`, and its `result` is `{}` when it is done; an `error` if git refused.",
    },
    Described {
        name: "git.tag_create",
        about: "Makes a tag: on a commit or branch, or on what is checked out; annotated if it is given a message.",
        access: "git",
        changes: "everything",
        params: &[
            req("workspace", NUMBER, "The open folder, by the number `workspace.open` gave it."),
            req("name", STRING, "The tag's name."),
            opt("target", STRING, "The commit or branch to put a new tag on."),
            opt("message", STRING, "What a new tag says, which makes it annotated."),
            opt("confirmed", BOOLEAN, "True once the person has been asked and has said yes. Without it, a command that would lose work does nothing and answers with the question."),
        ],
        result: "`{request}`: a number. The answer comes as an event of `git.poll` with that `request`, and its `result` is `{}` when it is done; an `error` if git refused.",
    },
    Described {
        name: "git.tag_delete",
        about: "Deletes a tag, here only. Asks first, saying which commit it is on.",
        access: "git",
        changes: "everything",
        params: &[
            req("workspace", NUMBER, "The open folder, by the number `workspace.open` gave it."),
            req("name", STRING, "The tag's name."),
            opt("target", STRING, "The commit or branch to put a new tag on."),
            opt("message", STRING, "What a new tag says, which makes it annotated."),
            opt("confirmed", BOOLEAN, "True once the person has been asked and has said yes. Without it, a command that would lose work does nothing and answers with the question."),
        ],
        result: "`{request}`: a number. The answer comes as an event of `git.poll` with that `request`, and its `result` is `{}` when it is done; or `{confirm: {message, detail}}`, the question to ask first, with nothing done.",
    },
    Described {
        name: "git.tag_push",
        about: "Pushes one tag to the remote the branch follows, or `origin`.",
        access: "git",
        changes: "everything",
        params: &[
            req("workspace", NUMBER, "The open folder, by the number `workspace.open` gave it."),
            req("name", STRING, "The tag's name."),
            opt("target", STRING, "The commit or branch to put a new tag on."),
            opt("message", STRING, "What a new tag says, which makes it annotated."),
            opt("confirmed", BOOLEAN, "True once the person has been asked and has said yes. Without it, a command that would lose work does nothing and answers with the question."),
        ],
        result: "`{request}`: a number. The answer comes as an event of `git.poll` with that `request`, and its `result` is `{}` when it is done; an `error` if git refused.",
    },
    Described {
        name: "git.tags",
        about: "The tags, each with the commit it is on.",
        access: "read",
        changes: "nothing",
        params: &[
            req("workspace", NUMBER, "The open folder, by the number `workspace.open` gave it."),
        ],
        result: "`{request}`: a number. The answer comes as an event of `git.poll` with that `request`, and its `result` is `{tags}`.",
    },
    Described {
        name: "git.track",
        about: "Has the engine keep what the index holds of an open document's file, and from then on mark the document's lines with how they stand against it.",
        access: "read",
        changes: "document",
        params: &[
            req(
                "workspace",
                NUMBER,
                "The open folder, by the number `workspace.open` gave it.",
            ),
            req("doc", NUMBER, "The open document, by its number."),
        ],
        result: "`{request}`: a number. The answer comes as an event of `git.poll` with that `request`, and its `result` is `{tracked}`: whether git knows the file.",
    },
    Described {
        name: "git.unstage",
        about: "Takes files out of what is staged. A file staged as renamed is named by its new path, and its old one comes out with it.",
        access: "git",
        changes: "everything",
        params: &[
            req(
                "workspace",
                NUMBER,
                "The open folder, by the number `workspace.open` gave it.",
            ),
            req(
                "paths",
                ARRAY,
                "The files, by their paths from the repository's root.",
            )
            .items(STRING),
            opt(
                "confirmed",
                BOOLEAN,
                "True once the person has been asked and has said yes. Without it, a command that would lose work does nothing and answers with the question.",
            ),
        ],
        result: "`{request}`: a number. The answer comes as an event of `git.poll` with that `request`, and its `result` is `{}` when it is done; an `error` if git refused.",
    },
    Described {
        name: "git.unstage_all",
        about: "Takes everything out of what is staged.",
        access: "git",
        changes: "everything",
        params: &[req(
            "workspace",
            NUMBER,
            "The open folder, by the number `workspace.open` gave it.",
        )],
        result: "`{request}`: a number. The answer comes as an event of `git.poll` with that `request`, and its `result` is `{}` when it is done; an `error` if git refused.",
    },
    Described {
        name: "git.unstage_hunk",
        about: "Takes one hunk out of what is staged.",
        access: "git",
        changes: "everything",
        params: &[
            opt("review", STRING, "Check the review identifier from git.diff for this file before changing it."),
            req(
                "workspace",
                NUMBER,
                "The open folder, by the number `workspace.open` gave it.",
            ),
            req(
                "path",
                STRING,
                "The file, by its path from the repository's root.",
            ),
            req("hunk", NUMBER, "Which hunk of the file's changes, from 0."),
            opt(
                "lines",
                ARRAY,
                "Which lines of the hunk, counting every one of its lines from 0.",
            )
            .items(NUMBER),
            opt(
                "confirmed",
                BOOLEAN,
                "True once the person has been asked and has said yes. Without it, a command that would lose work does nothing and answers with the question.",
            ),
        ],
        result: "`{request}`: a number. The answer comes as an event of `git.poll` with that `request`, and its `result` is `{}` when it is done; an `error` if git refused.",
    },
    Described {
        name: "git.unstage_lines",
        about: "Takes some lines of a hunk out of what is staged.",
        access: "git",
        changes: "everything",
        params: &[
            opt("review", STRING, "Check the review identifier from git.diff for this file before changing it."),
            req(
                "workspace",
                NUMBER,
                "The open folder, by the number `workspace.open` gave it.",
            ),
            req(
                "path",
                STRING,
                "The file, by its path from the repository's root.",
            ),
            req("hunk", NUMBER, "Which hunk of the file's changes, from 0."),
            opt(
                "lines",
                ARRAY,
                "Which lines of the hunk, counting every one of its lines from 0.",
            )
            .items(NUMBER),
            opt(
                "confirmed",
                BOOLEAN,
                "True once the person has been asked and has said yes. Without it, a command that would lose work does nothing and answers with the question.",
            ),
        ],
        result: "`{request}`: a number. The answer comes as an event of `git.poll` with that `request`, and its `result` is `{}` when it is done; an `error` if git refused.",
    },
    Described {
        name: "git.untrack",
        about: "Lets go of what the index holds of an open document's file: its lines are no longer marked or compared, until it is tracked again.",
        access: "read",
        changes: "document",
        params: &[req("doc", NUMBER, "The open document, by its number.")],
        result: "`{}`.",
    },
    Described {
        name: "git.wait",
        about: "Does not answer until a request has been answered, or something has happened, or the time is up. For tests: it holds every window up while it waits.",
        access: "read",
        changes: "everything",
        params: &[
            opt(
                "request",
                NUMBER,
                "The request to wait for. Without one, anything.",
            ),
            opt(
                "lines",
                NUMBER,
                "A document, by its number, to wait for a comparison of.",
            ),
            opt(
                "timeout_ms",
                NUMBER,
                "How long to wait at most, in milliseconds.",
            ),
        ],
        result: "What `git.poll` gives.",
    },
    Described {
        name: "git.worktree_add",
        about: "Makes a worktree: on a new `branch` (from `base`), of an `existing` branch, or of a commit `detached`. One of the three.",
        access: "git",
        changes: "everything",
        params: &[
            req(
                "workspace",
                NUMBER,
                "The open folder, by the number `workspace.open` gave it.",
            ),
            req("path", STRING, "The folder to make it in."),
            opt("branch", STRING, "A new branch to make for it."),
            opt("base", STRING, "Where to start that branch from."),
            opt(
                "existing",
                STRING,
                "A branch there already is, to check out in it.",
            ),
            opt("detached", STRING, "A commit to check out in it by itself."),
        ],
        result: "`{request}`: a number. The answer comes as an event of `git.poll` with that `request`, and its `result` is `{}` when it is done; an `error` if git refused.",
    },
    Described {
        name: "git.worktree_lock",
        about: "Locks a worktree, so that it is not pruned.",
        access: "git",
        changes: "everything",
        params: &[
            req(
                "workspace",
                NUMBER,
                "The open folder, by the number `workspace.open` gave it.",
            ),
            req("path", STRING, "The worktree's folder."),
            opt("reason", STRING, "Why it is being locked."),
            opt(
                "confirmed",
                BOOLEAN,
                "True once the person has been asked and has said yes. Without it, a command that would lose work does nothing and answers with the question.",
            ),
        ],
        result: "`{request}`: a number. The answer comes as an event of `git.poll` with that `request`, and its `result` is `{}` when it is done; an `error` if git refused.",
    },
    Described {
        name: "git.worktree_prune",
        about: "Forgets the worktrees whose folders have gone.",
        access: "git",
        changes: "everything",
        params: &[req(
            "workspace",
            NUMBER,
            "The open folder, by the number `workspace.open` gave it.",
        )],
        result: "`{request}`: a number. The answer comes as an event of `git.poll` with that `request`, and its `result` is `{}` when it is done; an `error` if git refused.",
    },
    Described {
        name: "git.worktree_remove",
        about: "Removes a worktree's folder. Asks first if work in it would be lost, or if it is locked.",
        access: "git",
        changes: "everything",
        params: &[
            req(
                "workspace",
                NUMBER,
                "The open folder, by the number `workspace.open` gave it.",
            ),
            req("path", STRING, "The worktree's folder."),
            opt("reason", STRING, "Why it is being locked."),
            opt(
                "confirmed",
                BOOLEAN,
                "True once the person has been asked and has said yes. Without it, a command that would lose work does nothing and answers with the question.",
            ),
        ],
        result: "`{request}`: a number. The answer comes as an event of `git.poll` with that `request`, and its `result` is `{}` when it is done; or `{confirm: {message, detail}}`, the question to ask first, with nothing done.",
    },
    Described {
        name: "git.worktree_unlock",
        about: "Unlocks a worktree.",
        access: "git",
        changes: "everything",
        params: &[
            req(
                "workspace",
                NUMBER,
                "The open folder, by the number `workspace.open` gave it.",
            ),
            req("path", STRING, "The worktree's folder."),
            opt("reason", STRING, "Why it is being locked."),
            opt(
                "confirmed",
                BOOLEAN,
                "True once the person has been asked and has said yes. Without it, a command that would lose work does nothing and answers with the question.",
            ),
        ],
        result: "`{request}`: a number. The answer comes as an event of `git.poll` with that `request`, and its `result` is `{}` when it is done; an `error` if git refused.",
    },
    Described {
        name: "git.worktrees",
        about: "The repository's worktrees.",
        access: "read",
        changes: "nothing",
        params: &[req(
            "workspace",
            NUMBER,
            "The open folder, by the number `workspace.open` gave it.",
        )],
        result: "`{request}`: a number. The answer comes as an event of `git.poll` with that `request`, and its `result` is `{worktrees}`.",
    },
    Described {
        name: "highlight.clear",
        about: "Stops picking out what a slot picked out.",
        access: "edit",
        changes: "everything",
        params: &[
            req(
                "slot",
                NUMBER,
                "Which highlight: 0 is what is being looked for, 1 and up are pins.",
            ),
            opt(
                "scope",
                NUMBER,
                "Who is looking: a number of the caller's own, a window's. 0 when left out.",
            ),
        ],
        result: "Nothing: `null`.",
    },
    Described {
        name: "highlight.list",
        about: "What a scope draws: what it is looking for, and the pins.",
        access: "read",
        changes: "nothing",
        params: &[opt(
            "scope",
            NUMBER,
            "Who is looking: a number of the caller's own, a window's. 0 when left out.",
        )],
        result: "`{highlights}`: each with its `slot` and what it looks for.",
    },
    Described {
        name: "highlight.set",
        about: "Picks text out in every document: slot 0 is what is being looked for, by the scope that is looking, and the slots after it are pins, which every scope draws.",
        access: "edit",
        changes: "everything",
        params: &[
            req(
                "slot",
                NUMBER,
                "Which highlight: 0 is what is being looked for, 1 and up are pins.",
            ),
            opt(
                "scope",
                NUMBER,
                "Who is looking, for slot 0: each window has its own.",
            ),
            opt(
                "within",
                NUMBER,
                "A document: only in it, in what its find is kept to.",
            ),
            req("pattern", STRING, "What to look for."),
            opt(
                "regex",
                BOOLEAN,
                "Whether `pattern` is a regular expression and not plain text.",
            ),
            opt("case_sensitive", BOOLEAN, "Whether capitals matter."),
            opt("whole_word", BOOLEAN, "Whether only whole words match."),
        ],
        result: "Nothing: `null`.",
    },
    Described {
        name: "lsp.apply",
        about: "Makes an edit across files: what a rename answered with, or a code action holds.",
        access: "files",
        changes: "everything",
        params: &[
            req(
                "edit",
                OBJECT,
                "The edit, as the answer to `lsp.rename` or a code action holds it.",
            )
            .fields(EDIT),
            opt(
                "confirmed",
                BOOLEAN,
                "True once the person has been asked and has said yes. Without it, a command that would lose work does nothing and answers with the question.",
            ),
        ],
        result: "`{changed, written, failed, created, renamed, deleted}`: the open documents changed, the files written, the files that could not be, each with `why`, and the files made, renamed (`from`, `to`, and the `doc` that followed), and deleted. With `asked` (`message`, `detail`) and nothing done, when it would delete a file or put one over another and was not `confirmed`. A file made or moved over one that is open is read again into its document before what follows is written; that is refused, in `failed`, when the document has unsaved changes or what is moved is open too. A link that is moved takes no document with it.",
    },
    Described {
        name: "lsp.call_hierarchy",
        about: "Asks the document's server for the function at a place, to ask who calls it and whom it calls.",
        access: "read",
        changes: "nothing",
        params: &[
            opt(
                "doc",
                NUMBER,
                "The document, by its number. Its first view is acted through unless `view` is given.",
            ),
            opt(
                "view",
                NUMBER,
                "A view of a document, by its number: the cursors acted on are that view's.",
            ),
            opt(
                "line",
                NUMBER,
                "Where to ask about: the view's caret, unless both are given.",
            ),
            opt("column", NUMBER, "The column, in UTF-16 units from 0."),
            opt("name", STRING, "For a rename: what to call it."),
            opt(
                "trigger",
                STRING,
                "For a completion: the key that asked for it, if a key did.",
            ),
            opt(
                "include_declaration",
                BOOLEAN,
                "For references: whether the definition is one of them.",
            ),
        ],
        result: "`{request}`: a number. The answer comes as an event of `lsp.poll` with that `request`.",
    },
    Described {
        name: "lsp.cancel",
        about: "Calls a request off. There will be no answer.",
        access: "read",
        changes: "nothing",
        params: &[req(
            "request",
            NUMBER,
            "The request, by the number its command answered with.",
        )],
        result: "Nothing: `null`.",
    },
    Described {
        name: "lsp.close",
        about: "Stops showing a document to its server, as closing it would, while it stays open: for one put in another language, before `lsp.open` shows it to its new language's server. The server keeps running with what else it was shown.",
        access: "run",
        changes: "everything",
        params: &[
            opt(
                "doc",
                NUMBER,
                "The document, by its number. Its first view is acted through unless `view` is given.",
            ),
            opt(
                "view",
                NUMBER,
                "A view of a document, by its number: the cursors acted on are that view's.",
            ),
        ],
        result: "Nothing: `null`.",
    },
    Described {
        name: "lsp.code_actions",
        about: "Asks the document's server what can be done at a place: fixes and refactorings.",
        access: "read",
        changes: "nothing",
        params: &[
            opt(
                "doc",
                NUMBER,
                "The document, by its number. Its first view is acted through unless `view` is given.",
            ),
            opt(
                "view",
                NUMBER,
                "A view of a document, by its number: the cursors acted on are that view's.",
            ),
            opt(
                "line",
                NUMBER,
                "Where to ask about: the view's caret, unless both are given.",
            ),
            opt("column", NUMBER, "The column, in UTF-16 units from 0."),
            opt("name", STRING, "For a rename: what to call it."),
            opt(
                "trigger",
                STRING,
                "For a completion: the key that asked for it, if a key did.",
            ),
            opt(
                "include_declaration",
                BOOLEAN,
                "For references: whether the definition is one of them.",
            ),
        ],
        result: "`{request}`: a number. The answer comes as an event of `lsp.poll` with that `request`.",
    },
    Described {
        name: "lsp.completion",
        about: "Asks the document's server what could be typed at a place.",
        access: "read",
        changes: "nothing",
        params: &[
            opt(
                "doc",
                NUMBER,
                "The document, by its number. Its first view is acted through unless `view` is given.",
            ),
            opt(
                "view",
                NUMBER,
                "A view of a document, by its number: the cursors acted on are that view's.",
            ),
            opt(
                "line",
                NUMBER,
                "Where to ask about: the view's caret, unless both are given.",
            ),
            opt("column", NUMBER, "The column, in UTF-16 units from 0."),
            opt("name", STRING, "For a rename: what to call it."),
            opt(
                "trigger",
                STRING,
                "For a completion: the key that asked for it, if a key did.",
            ),
            opt(
                "include_declaration",
                BOOLEAN,
                "For references: whether the definition is one of them.",
            ),
        ],
        result: "`{request}`: a number. The answer comes as an event of `lsp.poll` with that `request`.",
    },
    Described {
        name: "lsp.configure",
        about: "Says where language servers are looked for, how long one is given to answer, and where your settings for them are.",
        access: "run",
        changes: "everything",
        params: &[
            opt(
                "path",
                ARRAY,
                "The folders to look for servers' programs in, after a project's own.",
            )
            .items(STRING),
            opt(
                "timeout_ms",
                NUMBER,
                "How long a server is given to answer.",
            ),
            opt(
                "settings",
                STRING,
                "Where your settings file is, for what it says of servers (`[servers.<name>]`). Read each time it is given: a server whose settings changed is told, and one to be started another way is started again.",
            ),
            opt(
                "database",
                BOOLEAN,
                "Your settings for servers are in the settings database (`config.open`), each server an entry of kind `server` holding its `command` and `settings`. Read each time it is given, as a file is. Refused as `no_config` when no database is open.",
            ),
        ],
        result: "Nothing: `null`.",
    },
    Described {
        name: "lsp.definition",
        about: "Asks the document's server where the name at a place is defined.",
        access: "read",
        changes: "nothing",
        params: &[
            opt(
                "doc",
                NUMBER,
                "The document, by its number. Its first view is acted through unless `view` is given.",
            ),
            opt(
                "view",
                NUMBER,
                "A view of a document, by its number: the cursors acted on are that view's.",
            ),
            opt(
                "line",
                NUMBER,
                "Where to ask about: the view's caret, unless both are given.",
            ),
            opt("column", NUMBER, "The column, in UTF-16 units from 0."),
            opt("name", STRING, "For a rename: what to call it."),
            opt(
                "trigger",
                STRING,
                "For a completion: the key that asked for it, if a key did.",
            ),
            opt(
                "include_declaration",
                BOOLEAN,
                "For references: whether the definition is one of them.",
            ),
        ],
        result: "`{request}`: a number. The answer comes as an event of `lsp.poll` with that `request`.",
    },
    Described {
        name: "lsp.diagnostics",
        about: "What is wrong with a document, where its text is now.",
        access: "read",
        changes: "nothing",
        params: &[
            opt(
                "doc",
                NUMBER,
                "The document, by its number. Its first view is acted through unless `view` is given.",
            ),
            opt(
                "view",
                NUMBER,
                "A view of a document, by its number: the cursors acted on are that view's.",
            ),
        ],
        result: "`{diagnostics}`: what is wrong with the document, where its text is now.",
    },
    Described {
        name: "lsp.execute",
        about: "Has a server run one of its own commands: what a code action that is a command asks for.",
        access: "run",
        changes: "everything",
        params: &[
            req(
                "server",
                NUMBER,
                "The server, by its number in `lsp.status`.",
            ),
            req("command", STRING, "The server's command, by its name."),
            opt(
                "arguments",
                ANY,
                "What the server's command takes, as the code action gave it.",
            ),
        ],
        result: "`{request}`: a number. The answer comes as an event of `lsp.poll` with that `request`.",
    },
    Described {
        name: "lsp.format",
        about: "Asks for the document to be laid out as its language's formatter would. The answer is made to the text when it comes, as one step, unless more has been typed by then.",
        access: "edit",
        changes: "document",
        params: &[
            opt(
                "doc",
                NUMBER,
                "The document, by its number. Its first view is acted through unless `view` is given.",
            ),
            opt(
                "view",
                NUMBER,
                "A view of a document, by its number: the cursors acted on are that view's.",
            ),
            opt(
                "line",
                NUMBER,
                "Where to ask about: the view's caret, unless both are given.",
            ),
            opt("column", NUMBER, "The column, in UTF-16 units from 0."),
            opt("name", STRING, "For a rename: what to call it."),
            opt(
                "trigger",
                STRING,
                "For a completion: the key that asked for it, if a key did.",
            ),
            opt(
                "include_declaration",
                BOOLEAN,
                "For references: whether the definition is one of them.",
            ),
        ],
        result: "`{request}`: a number. The answer comes as an event of `lsp.poll` with that `request`.",
    },
    Described {
        name: "lsp.hover",
        about: "Asks the document's server what it knows of the name at a place.",
        access: "read",
        changes: "nothing",
        params: &[
            opt(
                "doc",
                NUMBER,
                "The document, by its number. Its first view is acted through unless `view` is given.",
            ),
            opt(
                "view",
                NUMBER,
                "A view of a document, by its number: the cursors acted on are that view's.",
            ),
            opt(
                "line",
                NUMBER,
                "Where to ask about: the view's caret, unless both are given.",
            ),
            opt("column", NUMBER, "The column, in UTF-16 units from 0."),
            opt("name", STRING, "For a rename: what to call it."),
            opt(
                "trigger",
                STRING,
                "For a completion: the key that asked for it, if a key did.",
            ),
            opt(
                "include_declaration",
                BOOLEAN,
                "For references: whether the definition is one of them.",
            ),
        ],
        result: "`{request}`: a number. The answer comes as an event of `lsp.poll` with that `request`.",
    },
    Described {
        name: "lsp.implementation",
        about: "Asks the document's server where the name at a place is implemented.",
        access: "read",
        changes: "nothing",
        params: &[
            opt(
                "doc",
                NUMBER,
                "The document, by its number. Its first view is acted through unless `view` is given.",
            ),
            opt(
                "view",
                NUMBER,
                "A view of a document, by its number: the cursors acted on are that view's.",
            ),
            opt(
                "line",
                NUMBER,
                "Where to ask about: the view's caret, unless both are given.",
            ),
            opt("column", NUMBER, "The column, in UTF-16 units from 0."),
            opt("name", STRING, "For a rename: what to call it."),
            opt(
                "trigger",
                STRING,
                "For a completion: the key that asked for it, if a key did.",
            ),
            opt(
                "include_declaration",
                BOOLEAN,
                "For references: whether the definition is one of them.",
            ),
        ],
        result: "`{request}`: a number. The answer comes as an event of `lsp.poll` with that `request`.",
    },
    Described {
        name: "lsp.incoming_calls",
        about: "Asks a server who calls a function `lsp.call_hierarchy` gave.",
        access: "read",
        changes: "nothing",
        params: &[
            req(
                "server",
                NUMBER,
                "The server, by its number in `lsp.status`.",
            ),
            req("item", ANY, "The function, as the server gave it (`raw`)."),
        ],
        result: "`{request}`: a number. The answer comes as an event of `lsp.poll` with that `request`.",
    },
    Described {
        name: "lsp.open",
        about: "Shows a document to the server for its language, starting one if need be.",
        access: "run",
        changes: "everything",
        params: &[
            opt(
                "doc",
                NUMBER,
                "The document, by its number. Its first view is acted through unless `view` is given.",
            ),
            opt(
                "view",
                NUMBER,
                "A view of a document, by its number: the cursors acted on are that view's.",
            ),
        ],
        result: "The server shown the document, with its number, name, and state; or the one that is missing, with how to get it (`install`, and, where drift gets it itself, `provide`); or `null` where the language has none.",
    },
    Described {
        name: "lsp.outgoing_calls",
        about: "Asks a server whom a function `lsp.call_hierarchy` gave calls.",
        access: "read",
        changes: "nothing",
        params: &[
            req(
                "server",
                NUMBER,
                "The server, by its number in `lsp.status`.",
            ),
            req("item", ANY, "The function, as the server gave it (`raw`)."),
        ],
        result: "`{request}`: a number. The answer comes as an event of `lsp.poll` with that `request`.",
    },
    Described {
        name: "lsp.poll",
        about: "What has happened since the last time: answers, what is wrong, servers starting and failing, what they say. An event is handed over once: a program that asks takes them from the window that would have.",
        access: "read",
        changes: "everything",
        params: &[],
        result: "`{events}`: each with a `type`; an answer has the `request` it answers.",
    },
    Described {
        name: "lsp.problems",
        about: "What is wrong, in every file a server has said anything about.",
        access: "read",
        changes: "nothing",
        params: &[],
        result: "`{files}`: each a `path`, its count of `errors` and `warnings`, and its `diagnostics`.",
    },
    Described {
        name: "lsp.references",
        about: "Asks the document's server where the name at a place is used.",
        access: "read",
        changes: "nothing",
        params: &[
            opt(
                "doc",
                NUMBER,
                "The document, by its number. Its first view is acted through unless `view` is given.",
            ),
            opt(
                "view",
                NUMBER,
                "A view of a document, by its number: the cursors acted on are that view's.",
            ),
            opt(
                "line",
                NUMBER,
                "Where to ask about: the view's caret, unless both are given.",
            ),
            opt("column", NUMBER, "The column, in UTF-16 units from 0."),
            opt("name", STRING, "For a rename: what to call it."),
            opt(
                "trigger",
                STRING,
                "For a completion: the key that asked for it, if a key did.",
            ),
            opt(
                "include_declaration",
                BOOLEAN,
                "For references: whether the definition is one of them.",
            ),
        ],
        result: "`{request}`: a number. The answer comes as an event of `lsp.poll` with that `request`.",
    },
    Described {
        name: "lsp.rename",
        about: "Asks what a rename would change. It changes nothing: the answer is the edit, for `lsp.apply`.",
        access: "read",
        changes: "nothing",
        params: &[
            opt(
                "doc",
                NUMBER,
                "The document, by its number. Its first view is acted through unless `view` is given.",
            ),
            opt(
                "view",
                NUMBER,
                "A view of a document, by its number: the cursors acted on are that view's.",
            ),
            opt(
                "line",
                NUMBER,
                "Where to ask about: the view's caret, unless both are given.",
            ),
            opt("column", NUMBER, "The column, in UTF-16 units from 0."),
            opt("name", STRING, "What to call it."),
            opt(
                "trigger",
                STRING,
                "For a completion: the key that asked for it, if a key did.",
            ),
            opt(
                "include_declaration",
                BOOLEAN,
                "For references: whether the definition is one of them.",
            ),
        ],
        result: "`{request}`: a number. The answer comes as an event of `lsp.poll` with that `request`.",
    },
    Described {
        name: "lsp.resolve_completion",
        about: "Asks the server of the last list of completions for more about one of them: its documentation, which a server may leave out of a list.",
        access: "read",
        changes: "nothing",
        params: &[
            req(
                "request",
                NUMBER,
                "The request the list of completions answered.",
            ),
            req(
                "index",
                NUMBER,
                "Which of its items, in the order it listed them.",
            ),
        ],
        result: "`{request}`: a number. The answer comes as an event of `lsp.poll` with that `request`.",
    },
    Described {
        name: "lsp.restart",
        about: "Lets a server go and starts it again, with what it had been shown.",
        access: "run",
        changes: "everything",
        params: &[opt(
            "server",
            NUMBER,
            "The server, by its number in `lsp.status`.",
        )],
        result: "Nothing: `null`.",
    },
    Described {
        name: "lsp.servers",
        about: "Every server the language packs name, and where each is on the search path.",
        access: "read",
        changes: "nothing",
        params: &[],
        result: "`{servers}`: each its pack's `language` and `title`, its `name`, the `command` it is started with (as your settings say when `yours`), `install` (what a person would run to get it), `provide` (how drift gets it itself, or null), and `found` (its program's path, or null).",
    },
    Described {
        name: "lsp.signature_help",
        about: "Asks the document's server what the call at a place takes.",
        access: "read",
        changes: "nothing",
        params: &[
            opt(
                "doc",
                NUMBER,
                "The document, by its number. Its first view is acted through unless `view` is given.",
            ),
            opt(
                "view",
                NUMBER,
                "A view of a document, by its number: the cursors acted on are that view's.",
            ),
            opt(
                "line",
                NUMBER,
                "Where to ask about: the view's caret, unless both are given.",
            ),
            opt("column", NUMBER, "The column, in UTF-16 units from 0."),
            opt("name", STRING, "For a rename: what to call it."),
            opt(
                "trigger",
                STRING,
                "For a completion: the key that asked for it, if a key did.",
            ),
            opt(
                "include_declaration",
                BOOLEAN,
                "For references: whether the definition is one of them.",
            ),
        ],
        result: "`{request}`: a number. The answer comes as an event of `lsp.poll` with that `request`.",
    },
    Described {
        name: "lsp.status",
        about: "The servers that have been started, and the ones that are missing.",
        access: "read",
        changes: "nothing",
        params: &[],
        result: "`{servers, missing}`. Each server says how it counts columns, once it has said (`encoding`: `utf-16`, `utf-8`, or `utf-32`).",
    },
    Described {
        name: "lsp.stop",
        about: "Lets a server go, or all of them.",
        access: "run",
        changes: "everything",
        params: &[opt(
            "server",
            NUMBER,
            "The server, by its number in `lsp.status`.",
        )],
        result: "Nothing: `null`.",
    },
    Described {
        name: "lsp.type_definition",
        about: "Asks the document's server where the type of the name at a place is defined.",
        access: "read",
        changes: "nothing",
        params: &[
            opt(
                "doc",
                NUMBER,
                "The document, by its number. Its first view is acted through unless `view` is given.",
            ),
            opt(
                "view",
                NUMBER,
                "A view of a document, by its number: the cursors acted on are that view's.",
            ),
            opt(
                "line",
                NUMBER,
                "Where to ask about: the view's caret, unless both are given.",
            ),
            opt("column", NUMBER, "The column, in UTF-16 units from 0."),
            opt("name", STRING, "For a rename: what to call it."),
            opt(
                "trigger",
                STRING,
                "For a completion: the key that asked for it, if a key did.",
            ),
            opt(
                "include_declaration",
                BOOLEAN,
                "For references: whether the definition is one of them.",
            ),
        ],
        result: "`{request}`: a number. The answer comes as an event of `lsp.poll` with that `request`.",
    },
    Described {
        name: "lsp.wait",
        about: "Does not answer until something has happened, or the answer to one request has come, or the time is up. For tests: it holds every window up while it waits.",
        access: "read",
        changes: "everything",
        params: &[
            opt(
                "request",
                NUMBER,
                "Wait for the answer to this; without it, for anything at all.",
            ),
            opt(
                "timeout_ms",
                NUMBER,
                "How long to wait at most, in milliseconds.",
            ),
        ],
        result: "What `lsp.poll` gives.",
    },
    Described {
        name: "mark.drop",
        about: "Forgets places kept with `mark.set`. One that is not this document's is passed over.",
        access: "edit",
        changes: "nothing",
        params: &[
            opt(
                "doc",
                NUMBER,
                "The document, by its number. Its first view is acted through unless `view` is given.",
            ),
            opt(
                "view",
                NUMBER,
                "A view of a document, by its number: the cursors acted on are that view's.",
            ),
            req("marks", ARRAY, "The marks to forget, by their numbers.").items(NUMBER),
        ],
        result: "Nothing: `null`.",
    },
    Described {
        name: "mark.places",
        about: "Where places kept with `mark.set` are now, after whatever was edited since.",
        access: "read",
        changes: "nothing",
        params: &[
            opt(
                "doc",
                NUMBER,
                "The document, by its number. Its first view is acted through unless `view` is given.",
            ),
            opt(
                "view",
                NUMBER,
                "A view of a document, by its number: the cursors acted on are that view's.",
            ),
            req("marks", ARRAY, "The marks asked about, by their numbers.").items(NUMBER),
        ],
        result: "`{places}`: each a `mark`, and the `line` and `column` it is at now. One that is not this document's, or is gone, is left out.",
    },
    Described {
        name: "mark.set",
        about: "Keeps a place in a document that stays on its text through every edit, to come back to. Nothing shows it; the jump list keeps one for each place Back can go.",
        access: "edit",
        changes: "nothing",
        params: &[
            opt(
                "doc",
                NUMBER,
                "The document, by its number. Its first view is acted through unless `view` is given.",
            ),
            opt(
                "view",
                NUMBER,
                "A view of a document, by its number: the cursors acted on are that view's.",
            ),
            req("line", NUMBER, "The line, from 0."),
            req("column", NUMBER, "The column, in UTF-16 units."),
        ],
        result: "`{mark}`: the mark's number. No two marks have the same number, whatever documents they are in.",
    },
    Described {
        name: "marks.list",
        about: "A document's marks, in the order of its lines and then of their owners' names.",
        access: "read",
        changes: "nothing",
        params: &[
            req("doc", NUMBER, "The document, by its number."),
            opt("since", NUMBER, "The revision the asker last listed: when it is still the one, the answer lists nothing."),
        ],
        result: "`{marks, revision}`: each mark an `owner`, the `line` it is on now, a `note`, and a `color`; or `{revision, unchanged: true}` when `since` is still the revision.",
    },
    Described {
        name: "marks.set",
        about: "Makes an owner's marks in a document the ones given, in place of those it had. Over the socket this is the shell's command, which takes a `feature` in place of an `owner`.",
        access: "edit",
        changes: "document",
        params: &[
            req("doc", NUMBER, "The document, by its number."),
            req("owner", STRING, "Whose marks they are, by a name."),
            req("marks", ARRAY, "The marks, each on a line.").of(MARK),
        ],
        result: "`{marks}`: how many the owner has there now.",
    },
    Described {
        name: "search.cancel",
        about: "Calls a search off and forgets it.",
        access: "read",
        changes: "nothing",
        params: &[
            req(
                "search",
                NUMBER,
                "The search, by the number `search.start` gave it.",
            ),
            opt(
                "after",
                NUMBER,
                "How many files with matches the caller has already: the answer starts after them.",
            ),
        ],
        result: "Nothing: `null`.",
    },
    Described {
        name: "search.poll",
        about: "What a search has found: the files with matches after the first `after` of them, and how far it has got.",
        access: "read",
        changes: "nothing",
        params: &[
            req(
                "search",
                NUMBER,
                "The search, by the number `search.start` gave it.",
            ),
            opt(
                "after",
                ANY,
                "How many files with matches the caller has already: the answer starts after them. Of a search across folders, a list of as many for each folder, in their order.",
            ),
        ],
        result: "The files with matches after the first `after`, each with its matches (`line`, `column`, `length`, `text`), and how far the search has got. Of a search across folders, the same for each folder in `folders`, each with its `workspace`, and over them how far the whole has got.",
    },
    Described {
        name: "search.replace",
        about: "Replaces every match in a folder's files with something else, in the files themselves.",
        access: "files",
        changes: "everything",
        params: &[
            req(
                "workspace",
                NUMBER,
                "The open folder, by the number `workspace.open` gave it.",
            ),
            opt("search", NUMBER, "A completed preview of this query, including one across folders. Changes only its matching files and reports changed files as conflicts."),
            req("pattern", STRING, "What to look for."),
            opt(
                "regex",
                BOOLEAN,
                "Whether `pattern` is a regular expression and not plain text.",
            ),
            opt("case_sensitive", BOOLEAN, "Whether capitals matter."),
            opt("whole_word", BOOLEAN, "Whether only whole words match."),
            opt(
                "include",
                ARRAY,
                "Patterns of paths to keep to, as .gitignore writes them. Every file when empty.",
            )
            .items(STRING),
            opt(
                "exclude",
                ARRAY,
                "Patterns of paths to leave out, as .gitignore writes them.",
            )
            .items(STRING),
            req("replacement", STRING, "What to put in place of each match."),
            opt(
                "files",
                ARRAY,
                "The files to change, by their paths from the root. All that match, when left out.",
            )
            .items(STRING),
            opt(
                "leave_out",
                ARRAY,
                "What to leave as it is: each `{path, hits}`, a file by its path from the root and the matches in it to leave, each `{line, column}` where a search said it starts (the line from 0, the column in UTF-16 units). The whole file, without `hits`.",
            )
            .items(OBJECT),
        ],
        result: "`{files, replacements, skipped, failed, reloaded, undo}`: how many files were changed and matches replaced, the files passed over, the ones that could not be written, the open documents read again, and the number `search.undo` takes it back by.",
    },
    Described {
        name: "search.stale",
        about: "Which files a search found matches in are not as they were when it searched them: changed on disk or in the editor, or gone.",
        access: "read",
        changes: "nothing",
        params: &[
            req(
                "search",
                NUMBER,
                "The search, by the number `search.start` gave it.",
            ),
            opt(
                "after",
                NUMBER,
                "How many files with matches the caller has already: the answer starts after them.",
            ),
        ],
        result: "`{files, unmatched_changed}`: the paths of the files listed that have changed since, and of those it found nothing in that have. Of a search across folders, `{folders}`: the same for each folder, each with its `workspace`.",
    },
    Described {
        name: "search.start",
        about: "Sets a search of a folder going, or of each of several at once. Whatever search a folder had is called off, and with it any search across folders that was of it.",
        access: "read",
        changes: "nothing",
        params: &[
            opt(
                "workspace",
                NUMBER,
                "The open folder, by the number `workspace.open` gave it. Give this or `workspaces`.",
            ),
            opt(
                "workspaces",
                ARRAY,
                "Several open folders at once, in their order, in place of `workspace`: for a window of several folders.",
            )
            .items(NUMBER),
            req("pattern", STRING, "What to look for."),
            opt(
                "regex",
                BOOLEAN,
                "Whether `pattern` is a regular expression and not plain text.",
            ),
            opt("case_sensitive", BOOLEAN, "Whether capitals matter."),
            opt("whole_word", BOOLEAN, "Whether only whole words match."),
            opt(
                "include",
                ARRAY,
                "Patterns of paths to keep to, as .gitignore writes them. Every file when empty.",
            )
            .items(STRING),
            opt(
                "exclude",
                ARRAY,
                "Patterns of paths to leave out, as .gitignore writes them.",
            )
            .items(STRING),
            opt(
                "replacement",
                STRING,
                "What each match would become: the answer then shows each line as it would be.",
            ),
            opt("limit", NUMBER, "The most matches to find before stopping."),
        ],
        result: "`{search}`: the search's number, for `search.poll`. Asked of `workspaces`, also `folders`: each folder's own `{workspace, search}`, which can be asked on its own.",
    },
    Described {
        name: "search.undo",
        about: "Undoes a replace across files: puts back each file it wrote as it was, unless it has changed since or is open with unsaved changes. A replace is undone once.",
        access: "files",
        changes: "everything",
        params: &[req(
            "undo",
            NUMBER,
            "The replace, by the number `search.replace` answered with as `undo`.",
        )],
        result: "`{files, skipped, changed, failed, reloaded}`: how many files were put back, the ones passed over, the ones that had changed since, the ones that could not be written, and the open documents read again.",
    },
    Described {
        name: "search.wait",
        about: "Does not answer until a search is over. For tests and measurements: it holds every window up while it waits.",
        access: "read",
        changes: "nothing",
        params: &[
            req(
                "search",
                NUMBER,
                "The search, by the number `search.start` gave it.",
            ),
            opt(
                "after",
                NUMBER,
                "How many files with matches the caller has already: the answer starts after them.",
            ),
        ],
        result: "Nothing: `null`.",
    },
    Described {
        name: "selection.expand",
        about: "Grows each selection to the next thing around it in the document's syntax.",
        access: "edit",
        changes: "document",
        params: &[
            opt(
                "doc",
                NUMBER,
                "The document, by its number. Its first view is acted through unless `view` is given.",
            ),
            opt(
                "view",
                NUMBER,
                "A view of a document, by its number: the cursors acted on are that view's.",
            ),
        ],
        result: "How the view stands now: `view`, whether anything `changed`, the text's `revision`, how many `lines`, whether it is `dirty`, how many `cursors`, the main `caret` (`line`, `column`), its `selection` (`start`, `end`, UTF-16 offsets) and the stretches of lines that are `hidden` in folds.",
    },
    Described {
        name: "selection.shrink",
        about: "Takes each selection back to what it was before it last grew.",
        access: "edit",
        changes: "document",
        params: &[
            opt(
                "doc",
                NUMBER,
                "The document, by its number. Its first view is acted through unless `view` is given.",
            ),
            opt(
                "view",
                NUMBER,
                "A view of a document, by its number: the cursors acted on are that view's.",
            ),
        ],
        result: "How the view stands now: `view`, whether anything `changed`, the text's `revision`, how many `lines`, whether it is `dirty`, how many `cursors`, the main `caret` (`line`, `column`), its `selection` (`start`, `end`, UTF-16 offsets) and the stretches of lines that are `hidden` in folds.",
    },
    Described {
        name: "symbols.definitions",
        about: "Where a name is defined: every file that defines it, the file it was asked from first.",
        access: "read",
        changes: "nothing",
        params: &[
            req(
                "workspace",
                NUMBER,
                "The open folder, by the number `workspace.open` gave it.",
            ),
            req("name", STRING, "The name, whole and as it is written."),
            opt(
                "near",
                STRING,
                "The file it is asked from, by its path from the folder's root: what that file defines comes first, then files of its kind.",
            ),
        ],
        result: "`{definitions, indexing}`: each definition with its file and place, and whether more may be coming.",
    },
    Described {
        name: "symbols.find",
        about: "The names that what was typed fits best, best first; with nothing typed, every name in order. Of several folders, ranked together.",
        access: "read",
        changes: "nothing",
        params: &[
            opt(
                "workspace",
                NUMBER,
                "The open folder, by the number `workspace.open` gave it. Give this or `workspaces`.",
            ),
            opt(
                "workspaces",
                ARRAY,
                "Several open folders at once, in their order, in place of `workspace`: for a window of several folders.",
            )
            .items(NUMBER),
            opt("query", STRING, "What was typed."),
            opt("limit", NUMBER, "The most to give."),
        ],
        result: "`{symbols, total, indexing}`: asked of `workspaces`, each symbol also says the `workspace` it is of.",
    },
    Described {
        name: "symbols.status",
        about: "How far the folder's index has got.",
        access: "read",
        changes: "nothing",
        params: &[req(
            "workspace",
            NUMBER,
            "The open folder, by the number `workspace.open` gave it.",
        )],
        result: "`{indexing, files, symbols}`.",
    },
    Described {
        name: "symbols.wait",
        about: "Does not answer until every file has been asked what it defines. For tests and measurements: it holds every window up while it waits.",
        access: "read",
        changes: "nothing",
        params: &[req(
            "workspace",
            NUMBER,
            "The open folder, by the number `workspace.open` gave it.",
        )],
        result: "`{indexing, files, symbols}`.",
    },
    Described {
        name: "symbols.word",
        about: "The name under the main caret of a view: the word the caret is in or at the end of; or, if something is selected on one line, that. Given a place, the word the character at that place is in, whatever the caret is on: what a pointer there is over.",
        access: "read",
        changes: "nothing",
        params: &[
            opt(
                "doc",
                NUMBER,
                "The document, by its number. Its first view is acted through unless `view` is given.",
            ),
            opt(
                "view",
                NUMBER,
                "A view of a document, by its number: the cursors acted on are that view's.",
            ),
            opt(
                "line",
                NUMBER,
                "With `column`: the place to ask about, its line counted from 0.",
            ),
            opt(
                "column",
                NUMBER,
                "With `line`: the place's column, in UTF-16 units.",
            ),
        ],
        result: "`{word, start, end}`: the name, and where it starts and ends (each `{line, column}`); or `{word: null}` where there is none.",
    },
    Described {
        name: "syntax.configure",
        about: "Tells the engine where the language packs and their built grammars are. Documents already open get their languages.",
        access: "run",
        changes: "everything",
        params: &[
            req("packs", STRING, "The folder the language packs are in."),
            req(
                "grammars",
                STRING,
                "The folder the packs' built grammars are in.",
            ),
        ],
        result: "`{packs, problems}`: the packs found, by name, and what is wrong with any.",
    },
    Described {
        name: "syntax.languages",
        about: "The languages there are packs for.",
        access: "read",
        changes: "nothing",
        params: &[],
        result: "`{languages}`: each a `name` and a `title`.",
    },
    Described {
        name: "syntax.outline",
        about: "What a document defines, in the order of its text.",
        access: "read",
        changes: "nothing",
        params: &[
            opt(
                "doc",
                NUMBER,
                "The document, by its number. Its first view is acted through unless `view` is given.",
            ),
            opt(
                "view",
                NUMBER,
                "A view of a document, by its number: the cursors acted on are that view's.",
            ),
        ],
        result: "`{symbols, pending}`: each symbol with its `name`, `kind`, `depth`, `start` and `end`; and whether the document is still being parsed.",
    },
    Described {
        name: "syntax.problems",
        about: "What went wrong loading languages since this was last asked, for the shell to report.",
        access: "read",
        changes: "nothing",
        params: &[],
        result: "`{problems}`: what went wrong loading languages since this was last asked.",
    },
    Described {
        name: "syntax.roles",
        about: "The name of each role a stretch of text can be colored as, by number.",
        access: "read",
        changes: "nothing",
        params: &[],
        result: "`{roles}`: the names, in the order of their numbers.",
    },
    Described {
        name: "syntax.wait",
        about: "Does not answer until the document's tree is the tree of its text. For tests and measurements.",
        access: "read",
        changes: "nothing",
        params: &[
            opt(
                "doc",
                NUMBER,
                "The document, by its number. Its first view is acted through unless `view` is given.",
            ),
            opt(
                "view",
                NUMBER,
                "A view of a document, by its number: the cursors acted on are that view's.",
            ),
        ],
        result: "`{pending}`: whether there is still parsing to do.",
    },
    Described {
        name: "view.close",
        about: "Closes one view of a document that has others. The document's last view goes when the document is closed.",
        access: "edit",
        changes: "document",
        params: &[req("view", NUMBER, "The view to close, by its number.")],
        result: "Nothing: `null`.",
    },
    Described {
        name: "view.open",
        about: "Another view of a document, with its cursors where those of the view it was opened from are: what a split shows at first.",
        access: "edit",
        changes: "document",
        params: &[
            opt(
                "doc",
                NUMBER,
                "The document, by its number. Its first view is acted through unless `view` is given.",
            ),
            opt(
                "view",
                NUMBER,
                "A view of a document, by its number: the cursors acted on are that view's.",
            ),
        ],
        result: "How the view stands now: `view`, whether anything `changed`, the text's `revision`, how many `lines`, whether it is `dirty`, how many `cursors`, the main `caret` (`line`, `column`), its `selection` (`start`, `end`, UTF-16 offsets) and the stretches of lines that are `hidden` in folds.",
    },
    Described {
        name: "view.state",
        about: "How a view stands: its cursors and what it has folded.",
        access: "read",
        changes: "nothing",
        params: &[
            opt(
                "doc",
                NUMBER,
                "The document, by its number. Its first view is acted through unless `view` is given.",
            ),
            opt(
                "view",
                NUMBER,
                "A view of a document, by its number: the cursors acted on are that view's.",
            ),
        ],
        result: "How the view stands now: `view`, whether anything `changed`, the text's `revision`, how many `lines`, whether it is `dirty`, how many `cursors`, the main `caret` (`line`, `column`), its `selection` (`start`, `end`, UTF-16 offsets) and the stretches of lines that are `hidden` in folds.",
    },
    Described {
        name: "workspace.children",
        about: "One folder's entries: folders first, then files, each by name.",
        access: "read",
        changes: "nothing",
        params: &[
            req(
                "workspace",
                NUMBER,
                "The open folder, by the number `workspace.open` gave it.",
            ),
            opt(
                "folder",
                STRING,
                "The folder to list, from the root. The root itself when left out.",
            ),
        ],
        result: "`{entries}`: each a `name`, a `path`, its `kind` (`folder` or `file`), and whether it is `ignored`. A file a language pack knows, by its name or by the `#!` line of one with no extension, also has its `language`: the pack's name.",
    },
    Described {
        name: "workspace.close",
        about: "Releases one owner. On final close, lets go of the folder, its searches, its index, and what git was asked about it.",
        access: "files",
        changes: "everything",
        params: &[req(
            "workspace",
            NUMBER,
            "The open folder, by the number `workspace.open` gave it.",
        )],
        result: "Nothing: `null`.",
    },
    Described {
        name: "workspace.find",
        about: "The files that what was typed fits best, best first; of several folders, ranked together.",
        access: "read",
        changes: "nothing",
        params: &[
            opt(
                "workspace",
                NUMBER,
                "The open folder, by the number `workspace.open` gave it. Give this or `workspaces`.",
            ),
            opt(
                "workspaces",
                ARRAY,
                "Several open folders at once, in their order, in place of `workspace`: for a window of several folders.",
            )
            .items(NUMBER),
            req("query", STRING, "What was typed."),
            opt("limit", NUMBER, "The most to give."),
        ],
        result: "`{matches, total, indexing}`: each match a `path` and the `positions` in it that fit what was typed; asked of `workspaces`, each also says the `workspace` it is of.",
    },
    Described {
        name: "workspace.open",
        about: "Opens a folder. The same folder opened again is the same workspace, listed as it was first opened.",
        access: "files",
        changes: "everything",
        params: &[
            req("path", STRING, "The folder to open, by its path."),
            opt("lease", BOOLEAN, "Keep a share of this workspace until a matching workspace.close. Use for independent window owners."),
            opt(
                "whole",
                BOOLEAN,
                "Whether to list every file in it, also those an ignore file names (`.gitignore`, `.ignore`, git's own excludes). For a tree written out of git, where each file is one git holds: `drift check --staged` and `--commit` open what they check so, since git ignores nothing it holds. Without it, what git would leave out is not listed.",
            ),
        ],
        result: "`{id, root, name}`: the number commands know the folder by, its path, and its name.",
    },
    Described {
        name: "workspace.profile",
        about: "What kind of project a folder is: the projects in it, and its files counted by language.",
        access: "read",
        changes: "nothing",
        params: &[req(
            "workspace",
            NUMBER,
            "The open folder, by the number `workspace.open` gave it.",
        )],
        result: "`{projects, languages, indexing}`.",
    },
    Described {
        name: "workspace.refresh",
        about: "Gathers a folder's files again: something under it has changed.",
        access: "read",
        changes: "everything",
        params: &[req(
            "workspace",
            NUMBER,
            "The open folder, by the number `workspace.open` gave it.",
        )],
        result: "Nothing: `null`.",
    },
    Described {
        name: "workspace.status",
        about: "How far the gathering of a folder's files has got.",
        access: "read",
        changes: "nothing",
        params: &[req(
            "workspace",
            NUMBER,
            "The open folder, by the number `workspace.open` gave it.",
        )],
        result: "`{indexing, files, truncated}`: whether its files are still being gathered, how many there are, and whether there were too many to list.",
    },
    Described {
        name: "workspace.wait",
        about: "Does not answer until a folder's files have been gathered. For tests and measurements: it holds every window up while it waits.",
        access: "read",
        changes: "nothing",
        params: &[req(
            "workspace",
            NUMBER,
            "The open folder, by the number `workspace.open` gave it.",
        )],
        result: "`{indexing, files, truncated}`: whether its files are still being gathered, how many there are, and whether there were too many to list.",
    },
];
