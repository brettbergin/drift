<h1 align="center">drift</h1>

<p align="center">
  <b>Keep architecture rules consistent across human and agent changes.</b>
</p>

<p align="center">
  <a href="https://github.com/brettbergin/drift/releases/latest"><img alt="Latest release" src="https://img.shields.io/github/v/release/brettbergin/drift?label=release"></a>
  <img alt="macOS 14 or later" src="https://img.shields.io/badge/macOS-14%2B-informational">
  <img alt="Linux GTK4" src="https://img.shields.io/badge/Linux-GTK4-informational">
  <img alt="Windows x64 preview" src="https://img.shields.io/badge/Windows-x64_preview-informational">
</p>

drift checks architecture rules in Git. If a change reads configuration
directly, for example, drift can point to the exact call and the team's
approved reader. Use it from any editor, a coding agent or CI.

- [Try the checker](#try-the-checker) or [check pull requests](#check-pull-requests).
- [Install the native editor](#install) for code navigation, Git, call
  paths and optional [chat](docs/chat.md).
- [Browse the documentation](docs/README.md) or [build from source](CONTRIBUTING.md#build-from-source).

## Try the checker

[Watch the refusal and correction](docs/demo/config.cast) or
[read the transcript](docs/demo/README.md). The demo uses a seeded
mistake in a disposable project.

[Install the standalone checker](docs/standalone.md) for Apple silicon
or Linux and set `checker` to the verified executable's absolute path.
For Drift 0.1.109 or later, try the offline rule trial first.

```sh
"$checker" --identity
"$checker" --demo
```

Check for `brettbergin/drift` and the expected path. The trial checks a
disposable project, refuses a new direct configuration read, and checks
the corrected code. In a real project, use `"$checker" --start` for a
read-only suggestion. The desktop equivalents are `drift check --identity`,
`drift check --demo` and `drift check --start`.

### Walk through the same example by hand

Use a new Bash shell. The first command only prints the version.
The rest creates a temporary Git repository with two ways to read
configuration. It leaves your other repositories and hooks alone.

```sh
"$checker" --version
trial=$(mktemp -d) && cd "$trial" || exit 1
export GIT_CONFIG_NOSYSTEM=1 GIT_CONFIG_GLOBAL=/dev/null DRIFT_FLOW_STORE=off
git init -q -b main
git config user.name Example
git config user.email example@example.invalid
printf 'import os\n\ndef read(key):\n    return os.getenv(key)\n' >settings.py
printf 'import os\nlegacy = os.getenv("LEGACY")\n' >legacy.py
git add settings.py legacy.py
git commit -qm initial
"$checker" capabilities
"$checker" gate init --capability config=settings.py::read --dry-run
```

The census and preview leave policy untouched. Choose `settings.read`
as the approved path. The next command writes local rules and a baseline
under `.drift/`. Review the exception for `legacy.py` before committing.
Try adding one direct read in a new file.

```sh
"$checker" gate init --capability config=settings.py::read
cat .drift/accepted.toml
git add .drift
git commit -qm 'Use settings.read for configuration'
printf 'import os\nregion = os.getenv("REGION")\n' >feature.py
git add feature.py
"$checker" check --staged --base HEAD || test "$?" -eq 1
```

Expect a block at `feature.py:2:10` pointing to `settings.py::read`.
The existing exception applies only in the legacy file. Replace the
direct read and run the same check again.

```sh
printf 'from settings import read\nregion = read("REGION")\n' >feature.py
git add feature.py
"$checker" check --staged --base HEAD
```

Expect no new break and one accepted finding. Close the trial shell
and discard the temporary folder when finished. This trial leaves
the policy unsigned. For a shared project, an owner reviews and
[signs the policy](docs/gate.md#drift-gate-seal). See [local hooks](docs/gate.md#the-gate)
and [how to interpret a check](docs/gate.md#what-blocks) before rolling
it out. The [language matrix](docs/conformance.md) shows tested coverage.

## Install

**macOS 14+ (Apple silicon).** Download `drift-<version>.dmg` from the
[latest release](https://github.com/brettbergin/drift/releases/latest)
and drag drift into Applications. Mac releases are signed and notarized,
and drift updates itself (drift > Check for Updates). For Homebrew,
run the following commands.

```bash
brew tap brettbergin/drift https://github.com/brettbergin/drift
brew install --cask brettbergin/drift/drift
```

**Linux (Ubuntu 24.04+, Debian 13+, x86-64 and arm64).** Install from
the [apt repository](https://brettbergin.github.io/drift/).

```bash
curl -fsSL https://brettbergin.github.io/drift/drift.gpg | sudo tee /usr/share/keyrings/drift.gpg >/dev/null
echo "deb [signed-by=/usr/share/keyrings/drift.gpg] https://brettbergin.github.io/drift stable main" | sudo tee /etc/apt/sources.list.d/drift.list
sudo apt update && sudo apt install drift
```

**Windows (x64 preview).** From the
[latest release](https://github.com/brettbergin/drift/releases/latest),
download `Drift-<version>-windows-x64-setup.exe` for a per-user install
or extract `Drift-<version>-windows-x64.zip` and run `Drift\drift.exe`.
Both downloads are unsigned. See [Drift for Windows](docs/windows.md)
for checksum verification, upgrades and build instructions.

## Check pull requests

Save this as `.github/workflows/architecture.yml`. The action needs
full history. Start with an advisory job and review the [action inputs
and trust boundaries](docs/gate.md#in-ci) before requiring it.

```yaml
name: Architecture
on: pull_request
permissions:
  contents: read
jobs:
  architecture:
    runs-on: ubuntu-24.04
    steps:
      - uses: actions/checkout@v5
        with:
          fetch-depth: 0
      - uses: brettbergin/drift/.github/actions/drift-check@v0.1.77
```

## Explore a call path

[Flow](docs/flow.md) lets you step from a source to a sink and inspect
each call in the [editor](docs/editor.md). A path shows possible
reachability. Inspect the code before drawing conclusions about the data.

![Find Flows on a small Flask app, then F9 walking one path from request.args through two calls to cursor.execute](docs/images/demo.gif)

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
