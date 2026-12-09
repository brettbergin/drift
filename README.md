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

AI agents write code without the whole codebase in view, so they make
up what they are missing. Ask for a feature that checks a token and you
get a fourth way to check a token. Ask to store a field and it gets
encrypted with a library nothing else uses. Each change looks fine on
its own, and the codebase drifts: three ways to log in, four ways to
encrypt.

drift stops that. You mark the places that hold your codebase up (the
one `encrypt`, the one login check, the data layer) and state what must
stay true over them:

> Every path from a request to the database goes through `require_login`.
> Data-layer input passes through our one `encrypt` method.

drift checks those assertions as you type and as an agent edits, and
underlines the exact line where one breaks. Its commit gate refuses a
commit that breaks an assertion, no matter who or what made it, on
your machine and again in CI (see [Install](#install)).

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
- uses: brettbergin/drift/.github/actions/drift-check@v0.1.51
  with:
    version: 0.1.51
```

## Coming

Tracked in [docs/assertions.md](docs/assertions.md):

- **Assertions in the Flow Console on the Mac**, and "Make This the
  Sanctioned Way" on a function. Linux has both.
- **The `drift` command from the DMG and Homebrew.** Today the Mac's
  launcher, which `drift check` and `drift gate` are typed through,
  comes from `make install`.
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

| | |
|---|---|
| [docs/assertions.md](docs/assertions.md) | Assertions and the commit gate: the design |
| [docs/gate.md](docs/gate.md) | `drift check` and `drift gate`: the commit gate |
| [docs/flow.md](docs/flow.md) | Flow: paths, catalogs, a folder's rules, the console |
| [docs/config.md](docs/config.md), [docs/keys.md](docs/keys.md), [docs/theme.md](docs/theme.md) | Settings, keys, colors |
| [docs/linux.md](docs/linux.md) | drift for Linux |
| [docs/extending.md](docs/extending.md) | `drift ctl` and features |
| [docs/PLAN.md](docs/PLAN.md) | The architecture and milestones |

## License

No license has been chosen yet. The language packs' queries began as
their tree-sitter grammars' own (MIT, and Apache 2.0 for Markdown); see
[packs/NOTICE.md](packs/NOTICE.md).
