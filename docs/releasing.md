# Releasing

A release is a signed zip of the app on GitHub Releases, with a small
manifest beside it, and a disk image of the same app for a person to
download. A running drift asks for the newest one when it
starts and once an hour, and offers it in the status line of every
window as "New version <version> available"; clicking it installs the
release and relaunches. Nothing is published until you run `make publish`
and answer its question.

A release carries the Quick Look extension and says which files drift
opens, as the installed app does and the app `make check` builds does
not. So a Mac that updates to it gets drift's preview when Space is
pressed on a source file in Finder; System Settings turns an app's
Quick Look extension off.

## Once: the release key

```bash
make release-key
```

This makes an Ed25519 key. The private half goes into your login
Keychain ("drift release key") and nowhere else. The public half goes
into `Resources/update-key.txt`; commit it. Every release build carries
the public half and installs only what the private half signed.

If the private half is lost, no installed drift accepts another update
and each one has to be replaced by hand. Keep the Keychain backed up.

## Signing

`make release` signs the app with the first "Developer ID Application"
identity in your Keychain, or the one `DRIFT_SIGN_IDENTITY` names. Its
signature then names your team in every release, so macOS knows each
update as the same app: a Keychain item drift was allowed to read (the
update token, below) stays allowed after an update. With no Developer
ID the release is signed ad hoc, and macOS asks again after each update.

A Developer ID signature carries the hardened runtime and a secure
timestamp on every executable, which notarization requires. Ad hoc
builds (`make app`, `make check`) are signed as before.

## The oldest macOS

A build runs on the macOS `Package.swift` names (`.macOS(.v14)`) and
on nothing older. That is the only place it is written:
`Scripts/macos-target.sh` reads it, the Makefile builds the engine
(rustc and the C its crates compile) and every grammar for it through
`MACOSX_DEPLOYMENT_TARGET`, and `Scripts/bundle.sh` stamps it into
both Info.plists as `LSMinimumSystemVersion`. A grammar built for
another macOS is built again.

Every build of the app (`make app`, `make check`, `make release`) ends
with `Scripts/minos-check.sh`, which fails when any Mach-O file in the
bundle (the executable, the helpers, the grammars, the Quick Look
extension) says another minimum than the executable, when the
executable says another than `Package.swift`, or when `libdrift.a`
holds an object for a newer macOS. `xcrun vtool -show-build` shows what
one file says. To move the floor, change `Package.swift` alone.

## Once: notary credentials

A Developer ID release is notarized: `make release` sends a zip of the
signed app to Apple's notary service, waits for it to be accepted, and
staples the ticket to the app before zipping the release. Gatekeeper
then opens a downloaded drift without a warning, offline too.

The notary service signs in with an app-specific password, which
`notarytool` keeps in your Keychain. Make one at
[account.apple.com](https://account.apple.com) (Sign-In and Security,
App-Specific Passwords), then:

```bash
xcrun notarytool store-credentials drift-notary --apple-id <your Apple ID> --team-id <your team ID>
```

It asks for the password and checks it with Apple. The team ID is the
one in parentheses in `security find-identity -v -p codesigning`.
`DRIFT_NOTARY_PROFILE` names another profile. `DRIFT_NOTARIZE=0`
builds a release that is not notarized, for this Mac only.

If Apple refuses the app, `make release` prints Apple's log and stops.
After stapling it runs `spctl --assess`, which must say
`source=Notarized Developer ID`.

## The disk image

`drift-<version>.dmg` holds the stapled app beside a link to
`/Applications`, to drag one onto the other. It is signed with the same
Developer ID, notarized on its own, and stapled, so opening a
downloaded one asks nothing. Updates never use it: the manifest names
the zip, and an installed drift downloads only that. An ad hoc release
still gets a disk image, unsigned.

## Each release

1. Set the version in `engine/Cargo.toml` (`[workspace.package]`). It
   must be greater than the last release: drift never installs an equal
   or older version.
2. Optionally write `docs/releases/<version>.md`. It is what the Update
   button shows.
3. Commit, then:

```bash
make check
```

```bash
make check-update
```

```bash
make release
```

```bash
make publish
```

`make release` builds `dist/drift-<version>.zip`, `dist/drift.json`,
and `dist/drift-<version>.dmg` from the commit you are on and refuses a working tree with changes.
Notarizing usually takes a few minutes of it, twice: once for the app,
once for the disk image. It stops if the zip's language packs are not
the checkout's (`Scripts/pack-check.sh`), as `Scripts/linux-dist.sh`
does for the Linux tarballs: a seal pins the packs' digest, so every
drift of a release must carry the same ones (docs/gate.md, The pin).
`make publish` creates the GitHub release `v<version>` with all three,
using `gh`. Installed copies see it within an hour, or at once with
drift > Check for Updates.

## Linux

Nothing to do for each release: publishing it is enough. The workflow
`.github/workflows/linux-release.yml` runs on GitHub's runners when a
release is published. It builds drift for Linux at the release's tag
on x86-64 and arm64 (`Scripts/linux-dist.sh`), adds
`drift-<version>-linux-<arch>.tar.gz` and `drift_<version>_<arch>.deb`
to the release, and the gate alone for CI,
`drift-check-<version>-linux-<arch>.tar.gz` with its `.sha256` and a
detached signature `.sig` (docs/gate.md, In CI). When it succeeds, `.github/workflows/linux-pages.yml`
writes the apt repository and the update feed from the three newest
releases that have .debs (`Scripts/linux-apt-repo.sh`) and deploys
them to GitHub Pages, https://brettbergin.github.io/drift. That is a
workflow of its own because the `github-pages` environment deploys
from main only, and a release's run is on its tag; a `workflow_run`
runs on main. Actions > Linux release > Run workflow, with a tag,
builds a release by hand (and then writes the site); Actions > Linux
pages > Run workflow writes the site alone.

The repository's `Release` file, the update feed (`linux.json`, with a
detached signature `linux.json.sig`), the gate's tarballs (each with
its `.sig`) and nothing else are signed with
the Linux release key, an OpenPGP key kept apart from the Mac's so
that the Mac's never leaves the Keychain. Its secret half is the
repository secret `DRIFT_LINUX_SIGNING_KEY`. Each Linux release build
carries the public half in `share/drift/release-key.gpg`, with
`share/drift/install.json` saying how it was installed (`apt` or
`tarball`) and where the feed is.

Once, the owner runs

```bash
Scripts/linux-release-key.sh
```

which makes the key, sets the secret, keeps a copy in the Keychain, and
turns on GitHub Pages built by Actions. A new key later would make
every install refuse updates until it had the new one, so the script
will not replace the secret unless told to.

What a Linux drift does with the feed (`drift_shell::updates`): an apt
install never touches its own files; it says a newer version is out,
and Check for Updates runs `apt-get update` and `apt-get install
--only-upgrade drift` through `pkexec`, or copies the command. A
tarball install downloads the tarball, checks it against the SHA-256
in the signed feed, unpacks it beside itself, runs the new `drift
--version` and only then swaps the two folders and restarts. `make
linux-update-check` tries each of these, and each refusal, against a
local feed made with a key it throws away.

## Homebrew

Nothing to do for each release: publishing it is enough.
`Casks/drift.rb` is a cask of the release's notarized disk image, and
this repository is its tap:

```bash
brew tap brettbergin/drift https://github.com/brettbergin/drift
brew install --cask brettbergin/drift/drift
```

The workflow `.github/workflows/cask.yml` runs when a release is
published. It downloads `drift-<version>.dmg` from the release, writes
its version and SHA-256 into the cask (`Scripts/cask.sh VERSION DMG`,
which changes those two lines and nothing else), and commits that to
main as github-actions. Actions > Homebrew cask > Run workflow, with a
tag, writes a release by hand. A pre-release is not written. If main
takes only pull requests, the push fails and says so: let
github-actions past the rule, or run `Scripts/cask.sh` and open the
pull request yourself.

The cask says `auto_updates true`: drift updates itself, so `brew
upgrade` leaves an installed drift alone unless told `--greedy`, and
either way of updating ends at the same app. `brew uninstall --cask
--zap drift` also removes `~/.config/drift` and drift's folders under
`~/Library`.

`make cask-check` holds the script and the cask to this (it writes a
made-up disk image into a copy; with ruby, checks the cask as Ruby).
It does not run `brew`: `brew audit --cask --online
brettbergin/drift/drift` and `brew style` on a Mac do that.

To move the cask to a tap of its own (`brettbergin/homebrew-drift`,
which makes the first line `brew tap brettbergin/drift` alone): copy
`Casks/drift.rb` there as it is, and point the workflow's last step
at that repository with a token that may push to it.

The cask links the `drift` command into Homebrew's bin: the app
carries the launcher at `Contents/Resources/drift` (`Scripts/bundle.sh`
copies `Scripts/drift` there; a script goes with the resources, which
the app's signature seals, and would break `codesign --verify --deep
--strict` under `Helpers`). The launcher follows that link to the app it
is in, so `drift check` and `drift gate` run that app's drift-check
wherever the app is; `drift gate install` writes the link's path into
the hooks, which stays put across upgrades. A disk image from before
0.1.51 has no launcher in it, and `brew install` of it with this cask
stops at the `binary` line: the cask's version must name a release
built with it. `make cask-check` holds the cask's line and bundle.sh's
copy to the same path.

## What an installed drift does

1. Asks the feed (`github:brettbergin/drift`: GitHub's API for the
   latest release) for `drift.json`: the version, the archive, the
   archive's signature, the notes.
2. Stops unless the version is newer than its own.
3. When the notice in the status line is clicked, or Install and
   Relaunch is chosen after Check for Updates: downloads the archive
   and checks its signature against the key it carries. Nothing is unpacked before
   that passes.
4. Unpacks beside the installed app and checks the result: one app, its
   code signature intact, drift, at the version the feed said.
5. Starts a helper and quits. The helper exchanges the two bundles in
   one step, starts the new one, and waits ten seconds for it to say it
   is up. If it does not, the old bundle is put back and started.

`updates.check = false` in `config.toml` stops drift from asking by
itself; Check for Updates still works. A debug build, and a release
built before there is a key, never updates.

## A private repository

The repository is public, so drift needs no token to see its releases.
The token still works, for a fork or a feed kept private: the feed goes
through GitHub's API, so a private repository works with a token that
can read its releases:

```bash
security add-generic-password -s com.brettbergin.drift.update-token -a github -w
```

drift sends the token to `api.github.com` and nowhere else; it is
dropped when GitHub redirects a download to its storage. GitHub answers
a request with no token for a private repository as if it had no
release, so with no token Check for Updates does not say "up to date":
it says it found no release, and that a private repository needs this
token. (`-w` with nothing after it asks for the token; `-w "$(gh auth
token)"` uses the one `gh` is signed in with.)

## Not yet tried

- A real release: there is no GitHub remote yet. Every round trip so far
  is `make check-update`, against a feed that is a file.
- A private repository and its token, beyond tests against a scripted
  server.
- A download marked by Gatekeeper's quarantine, and any other Mac.

## Standalone archives

See [checker installation](standalone.md) for the archive names and
verification commands. The Mac release stages the signed arm64 checker,
signed grammars, packs and notices from the app. It checks pack parity,
submits the separate zip for notarization when enabled, signs the zip
bytes with the release key and verifies the detached signature.
Publishing verifies the signature again and uploads both files alongside
the app. The desktop updater still reads only its own manifest.

Run `make check` on Apple silicon and `make linux-check` in the Linux
build environment. For a cross-platform check after unpacking both
standalone archives from the same release, run the following on Mac
in the source checkout. Supply the absolute path to the extracted
checker. The script creates a disposable policy and signing key.

```sh
bash Scripts/checker-smoke.sh "$checker" "$PWD/build/example.bundle"
```

Transfer only example.bundle to a temporary Linux directory. With
`checker` set to the extracted Linux executable, run the following there.

```sh
git clone -b main example.bundle sample
cd sample
"$checker" check --commit HEAD --base HEAD^
```

Expect a verified seal, one accepted legacy file and no new violation.
The bundle contains just the example history and public identity.
