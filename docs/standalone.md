# Install the standalone checker

Choose a reviewed [brettbergin/drift release](https://github.com/brettbergin/drift/releases).
These examples start at 0.1.109. For an existing signed project, read
`drift` and `packs` in its trusted base revision's `.drift/seal` first.
Install that exact release. Older Mac releases carry the checker inside
drift.app. Do not change a seal to make a newer binary run.

## Identify the tool

[Another Drift](https://github.com/dadbodgeoff/drift) uses the command
`drift check` and the directory `.drift/` too. Run `type -a drift drift-check`
to find aliases and other installations. Use an absolute path to the
verified archive's executable. The desktop launcher uses `drift check`.
The standalone executable uses `drift-check check`. Do not initialize
a directory managed by another tool. A version string alone cannot
authenticate an installation. Avoid packages picked by name from npm
or PyPI.

Drift retains its name so existing installations, hooks, signed policy
pins, update feeds and action references continue working. This decision
leaves a name collision. Use the repository name when sharing installation
instructions. Keep the two installations in separate directories. After
verifying the download, use its absolute path for every command here.

```sh
"$checker" --identity
"$checker" --identity --json
```

Expect `brettbergin/drift`, the intended version and executable, and the
project root you mean to inspect. On desktop the equivalent command is
`drift check --identity`. An older checker may reject this flag. Confirm
the pinned version and origin separately. The report is self-description.
Only verification of the archive establishes its provenance.

A regular `.drift/flow.toml` is a filename hint. Confirm ownership with
the maintainer even when it is present. A directory containing only known
side files (for example `servers.toml`) may precede the first rule.
`--start` and `gate init` stop on an unrecognized or empty directory,
a linked directory or a linked policy. Do not remove, rename or combine
another tool's files. Use `--demo` while ownership is uncertain.

The suggested preview uses that same executable by absolute path, even
when another tool comes first on PATH. For scripts use the argument array
`preview_args` from `--start --json` with your verified checker path.
It is absent when there is no candidate.

## Download

Use Bash with Git, curl and OpenSSH. Run in a temporary directory.
Keep the installation folder separate from your repository.

```sh
set -eu
v=0.1.109
dest="$HOME/.local/share/brettbergin-drift/$v"
base="https://github.com/brettbergin/drift/releases/download/v$v"
work=$(mktemp -d)
cd "$work"
test ! -e "$dest"
```

### macOS 14 or later on Apple silicon

Use Swift from the Command Line Tools. In a trusted source checkout of
the corresponding tag, find the small verification script and public
key below. Set `src` to the absolute checkout path. Verify the signature
before unpacking. There is no need to build or install the desktop app.

```sh
archive="drift-check-$v-macos-arm64.zip"
curl -fsSLO "$base/$archive"
curl -fsSLO "$base/$archive.sig"
swift "$src/Scripts/verify-checker.swift" "$src/Resources/update-key.txt" "$archive"
ditto -x -k "$archive" extracted
codesign --verify --strict extracted/drift-check/drift-check
```

### Linux x86_64 or aarch64

Use glibc 2.39 or later, tar, sha256sum and gpgv. The public key
checksum below is for the current Linux release key. Confirm a key
rotation independently before changing it.

```sh
archive="drift-check-$v-linux-$(uname -m).tar.gz"
for name in "$archive" "$archive.sha256" "$archive.sig"; do
  curl -fsSLO "$base/$name"
done
curl -fsSLO https://brettbergin.github.io/drift/drift.gpg
echo 'c8f3becc4a874f81ae4d5e0a59b8ca14bb6cd4f8e67570778d921a52eeab2a69  drift.gpg' | sha256sum -c -
gpgv --keyring "$PWD/drift.gpg" "$archive.sig" "$archive"
sha256sum -c "$archive.sha256"
mkdir extracted
tar -xzf "$archive" -C extracted
```

### Both platforms

```sh
mkdir -p "$(dirname "$dest")"
mv extracted/drift-check "$dest"
checker="$dest/drift-check"
"$checker" --version
"$checker" check --packs-digest
```

Expect `drift check 0.1.109` for this example. Compare the pack digest
with the seal when present. Keep the adjacent packs, grammars, license
and third-party notices. Remove the temporary download directory once
you have left it. In a new shell set `checker` to the same absolute path.

## Hooks, upgrades and removal

Start with [the disposable trial](../README.md#try-the-checker). In an existing project
run `"$checker" gate status` before installing any hooks. Install only
after reviewing the existing hooks and the project's baseline. Store
the checker outside the repository. Keep the old directory when you
install a new version alongside it. In each repository, use the old
checker to run `gate uninstall`, then the new one to run `gate install`,
`gate status` and `check`. Stay on the old version if the policy pins it.
An owner must review and sign an intentional pin change. Reinstall the
old hooks if validation fails. Do not remove an old directory until no
repository refers to it.

To remove, run `"$checker" gate uninstall` in each repository that uses
it, then remove that version's installation directory. Policy and
accepted exceptions are tracked project files. Leave them in place.

For automated checks, see [CI setup](gate.md#in-ci).
