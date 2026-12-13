<h1 align="center">drift</h1>

<p align="center">
  <b>A code editor that holds your codebase's foundations in place while AI agents change everything around them.</b>
</p>

<p align="center">
  <a href="https://github.com/brettbergin/drift/releases/latest"><img alt="Latest release" src="https://img.shields.io/github/v/release/brettbergin/drift?label=release"></a>
  <img alt="macOS 14 or later" src="https://img.shields.io/badge/macOS-14%2B-informational">
  <img alt="Linux GTK4" src="https://img.shields.io/badge/Linux-GTK4-informational">
</p>

## What drift is for

drift is an editor (Mac and Linux) and a commit gate that hold a
codebase's foundations still while agents change what is around them.
It keeps one sanctioned way to do each common thing (call out over
HTTP, read configuration and secrets, log, read the clock, run a
program, encrypt, reach the database), finds where it is done several
ways today, and refuses a commit that adds another. The gate is drift's
own and provider-neutral: whatever made the change, a person, a script,
or any agent, meets the same check.

Why: an agent without the whole codebase in view makes up what it is
missing. Ask for a feature that calls an API and you get a second HTTP
client; ask to store a field and it is encrypted with a library nothing
else uses. Each change looks fine on its own, and the codebase drifts:
four ways to read configuration, three ways to encrypt.

How:

- **Found from effects, not from lists.** drift works out what code
  does from the doors of the language's runtime it reaches (a socket,
  a file, the environment, a process, the clock, a cipher, a database
  driver), followed up the call graph and into the packages the folder
  imports, read where they are installed and recorded in
  `.drift/effects.lock`. A library written next year, or a folder's own
  wrapper round `socket`, is found because of what it does.
- **The census.** `drift capabilities` (and the console in the editor)
  says, for each capability, every way the folder does it today, ranked
  by how far each has spread.
- **Held by the gate.** Choose the sanctioned way (`drift capabilities
  choose http=app/net/client.py::request`, or Make This the Sanctioned
  Way in the editor) and drift writes the rule, accepts what is there
  today as debt, and from then on refuses a commit that adds a call
  carrying that capability anywhere else, with what to use instead. It
  blocks only on a lookup: a door in the language's table, or what a
  person declared or confirmed. What drift read of a package is said
  until a person confirms it (`drift capabilities confirm`), and a
  guess is never enforced. A dependency a manifest adds that
  `.drift/effects.lock` does not record is refused at its line, once
  `drift gate init` turns that on: record it with `drift capabilities
  sync`, or `drift capabilities record NAME --none`.
- **Sealed by its owners.** The rules and the accepted debt in `.drift/`
  count only once an owner signs them with their SSH key, so an agent
  cannot loosen what holds it.

drift also holds paths: you mark the places that hold your codebase up
(the one `encrypt`, the one login check, the data layer) and state what
must stay true over them, and drift underlines the exact line where an
assertion breaks as you type and as an agent edits. The design is in
[docs/capabilities.md](docs/capabilities.md) and
[docs/assertions.md](docs/assertions.md).

![Find Flows on a small Flask app, then F9 walking one path from request.args through two calls to cursor.execute](docs/images/demo.gif)

## How it works: Flow

**Flow** follows the calls in your code from where data comes in (a
request, an argument, the environment) to where it lands (SQL, a shell,
`eval`, a file, your data layer).

- **Assertions.** Declare marks and requirements in `.drift/flow.toml`.
  A broken one is a problem like any compiler error: underlined, listed,
  and reachable with F8.
- **Find Flows.** List every source-to-sink path, each with a trust
  score. F9 and Shift+F9 walk a path one step at a time, and the editor
  follows into each file.
- **Flow Console** (Cmd+Opt+Shift+F). One tab for everything Flow knows
  about a folder: sources, sinks, marks, requirements and how each
  stands, reviewed paths, and how far a look goes. Every change is
  written back to `.drift/flow.toml`, comments kept.
- **Graph and reports.** Draw the paths as a graph, or write them out as
  Markdown or SARIF.

```toml
# .drift/flow.toml
[[mark]]
name = "Login check"
kind = "auth"
symbols = ["require_login", "*.require_login"]

[[require]]
name = "Handlers check the login before the database"
from = "request"
to = "sql"
through = "auth"
message = "call require_login first"
```

Flow is reachability, not proof: it follows calls, and values only by
name. [docs/flow.md](docs/flow.md) has the rules, the bounds, and what
it does not do.

![The list of paths with the SQL path open, and the source and current call tinted in the editor](docs/images/flow.png)

## It is also a full editor

A native app with its own Rust engine, not a browser in disguise: the
Mac app is Swift/AppKit and the Linux app is GTK4. Multiple cursors,
tabs and split panes, a command palette, fuzzy file finder, find in
files, git (staging, history, blame, worktrees), language servers,
Markdown preview, several folders in one window, and seventeen
languages out of the box.

Save, Replace in Files and its Undo stop before replacing a file with
multiple hard links. This keeps the names attached to the same data.
Use Save As with a fresh name to make an independent copy.

## Install

**macOS 14+ (Apple silicon).** Download `drift-<version>.dmg` from the
[latest release](https://github.com/brettbergin/drift/releases/latest)
and drag drift into Applications. Releases are signed and notarized,
and drift updates itself (drift > Check for Updates). Or with
Homebrew:

```bash
brew tap brettbergin/drift https://github.com/brettbergin/drift
brew install --cask brettbergin/drift/drift
```

**Linux (Ubuntu 24.04+, Debian 13+, x86-64 and arm64).** Install from
the apt repository at <https://brettbergin.github.io/drift/>:

```bash
curl -fsSL https://brettbergin.github.io/drift/drift.gpg | sudo tee /usr/share/keyrings/drift.gpg >/dev/null
echo "deb [signed-by=/usr/share/keyrings/drift.gpg] https://brettbergin.github.io/drift stable main" | sudo tee /etc/apt/sources.list.d/drift.list
sudo apt update && sudo apt install drift
```

**Command line.** `drift file`, `drift folder`, and
`git config --global core.editor "drift --wait"`. On the Mac,
`make install` puts the launcher in `~/.local/bin`.

**The commit gate (Mac and Linux).** `drift gate install` in a
repository sets git hooks so that a commit breaking an assertion in
`.drift/flow.toml` cannot be made, by a person or any agent, with
`--no-verify` or without. `drift check` runs the same check by hand;
`drift gate seal` signs the assertions so agents cannot weaken them;
`drift gate init` adopts an existing codebase
([docs/gate.md](docs/gate.md)). On Linux the Flow Console shows all of
it, under Assertions.

**In CI.** A GitHub action holds every pull request to the same
assertions, as a required check that nothing local can skip
([docs/gate.md](docs/gate.md), In CI):

```yaml
- uses: actions/checkout@v5
  with:
    fetch-depth: 0
- uses: brettbergin/drift/.github/actions/drift-check@v0.1.77
```

Full history lets the action compare the change with its base. The
revision after @ selects the action. By default the checker comes from
the release recorded in the folder's seal. Without a pin, the action
selects the newest release with a checker for the runner.

## Coming

Tracked in [docs/assertions.md](docs/assertions.md):

- **`drift-check` alone for macOS CI runners.** Each release has it
  for Linux.

## Build from source

```bash
git clone https://github.com/brettbergin/drift.git && cd drift
make run            # Mac: debug build, opened (Xcode, Swift 6.2+, rustup)
make linux-check    # Linux: build and test the GTK app (docs/linux.md)
```

`make check` is the full gate on a Mac. Read [AGENTS.md](AGENTS.md)
before contributing.

## Docs

The [product strategy](docs/strategy.md), [enforcement and assistant
design](docs/enforcement-architecture.md) and [delivery roadmap](docs/roadmap.md)
describe planned work and how to check its progress.

| | |
|---|---|
| [docs/capabilities.md](docs/capabilities.md) | Capabilities: one way to do each common thing, found from effects |
| [docs/assertions.md](docs/assertions.md) | Assertions and the commit gate: the design |
| [docs/gate.md](docs/gate.md) | `drift check` and `drift gate`: the commit gate |
| [docs/flow.md](docs/flow.md) | Flow: paths, catalogs, a folder's rules, the console |
| [docs/config.md](docs/config.md), [docs/keys.md](docs/keys.md), [docs/theme.md](docs/theme.md) | Settings, keys, colors |
| [docs/linux.md](docs/linux.md) | drift for Linux |
| [docs/extending.md](docs/extending.md) | `drift ctl` and features |
| [docs/PLAN.md](docs/PLAN.md) | The architecture and milestones |

## License

drift is [source-available](LICENSE). You can use, build and modify the
engine, CLI, native apps and release artifacts free for personal and
internal business use, including CI for a commercial product. You can
share copies at no charge under the same terms. Resale, commercial
embedding or bundling, and paid hosted drift require a separate
written agreement. See [CONTRIBUTING.md](CONTRIBUTING.md) to contribute.

Run `drift check --license` or `drift-check --license` for the full
terms. The Mac app carries `LICENSE` in `Contents/Resources`, Linux
installs it in `share/drift`, and the standalone checker includes it
beside the binary.

Third-party components retain their licenses. See the
[dependency notices](THIRD_PARTY_NOTICES.txt), [language pack credits](packs/NOTICE.md)
and [icon credits](icons/NOTICE.md).
