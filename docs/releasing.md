# Releasing drift

Only the owner creates release keys and publishes a release. For an
existing installation, see [desktop downloads](../README.md#install)
or [checker verification](standalone.md). For a new build, follow
[the release checklist](#each-release).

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

The Copilot SDK ships as a separate process and its adjacent library.
`Scripts/copilot-sdk.sh` verifies the platform package against its
pinned SHA-512 digest before extracting just this pair and notices.
The first build needs network access. On Mac, bundling verifies GitHub's
original signatures and leaves them intact so that the SDK's library
validation and Keychain identity stay consistent.

Every build of the app (`make app`, `make check`, `make release`) ends
with `Scripts/minos-check.sh`, which fails when any Drift-built Mach-O file in the
bundle (the executable, the helpers, the grammars, the Quick Look
extension) says another minimum than the executable, when the
executable says another than `Package.swift`, or when `libdrift.a`
holds an object for a newer macOS. Only the two Copilot SDK files can
target macOS 13, and neither can require a newer system than the app.
`xcrun vtool -show-build` shows what
one file says. To move the floor, change `Package.swift` alone.

## Once: notary credentials

A Developer ID release is notarized: `make release` sends a zip of the
signed app to Apple's notary service, waits for it to be accepted, and
staples the ticket to the app before zipping the release. Gatekeeper
then opens a downloaded drift without a warning, offline too.

The notary service signs in with an app-specific password, which
`notarytool` keeps in your Keychain. Make one at
[account.apple.com](https://account.apple.com) (Sign-In and Security,
App-Specific Passwords). Set `APPLE_ID` and `TEAM_ID` before running

```bash
xcrun notarytool store-credentials drift-notary --apple-id "$APPLE_ID" --team-id "$TEAM_ID"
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

1. Increase `[workspace.package].version` in `engine/Cargo.toml`.
   Add optional update notes in `docs/releases/<version>.md` and commit.
2. On Apple silicon run `make check` and `make check-update`. In the
   Linux build environment run `make linux-check` and `make linux-update-check`.
3. Run `make release` on the clean Mac checkout. It bundles Quick Look
   and file associations, signs the app and prepares the disk image,
   update zip, `drift.json` and [standalone checker](#standalone-archives)
   with its detached signature under `dist/`. Verify notarization and
   [pack parity](gate.md#the-pin-which-drift-checks).
4. After reviewing the artifacts, the owner runs `make publish` and
   confirms. [The publish script](../Scripts/publish.sh) uses `gh` to
   create `v<version>` on GitHub. Monitor the Windows, Linux and Homebrew jobs.

## Windows

Publishing a release starts [Windows release](../.github/workflows/windows-release.yml).
It runs the [Windows editor workflow](../.github/workflows/windows.yml)
on the tag. The tag must match the version in `engine/Cargo.toml`.
Windows runners test the portable app, compare the installed files with
the ZIP, and check removal before the workflow uploads anything.

The release gets `Drift-<version>-windows-x64-setup.exe`,
`Drift-<version>-windows-x64.zip` and their two `.sha256` files. The
publisher verifies the tag still points to the tested commit and
checks GitHub's digests after upload. The [Windows preview](windows.md)
is unsigned and updates manually.

To rebuild an existing release, run **Windows release** from `main`
with the published tag, for example `v0.1.112`. This replaces only the
four Windows assets. Running **Windows editor** directly tests the build
without publishing it.

## Linux

[Linux release](../.github/workflows/linux-release.yml) builds x86-64
and arm64 artifacts at the published tag. It uploads the desktop
tarballs, Debian packages and checker archives with checksums and
detached signatures. Rerun the workflow with a tag to rebuild.

[Linux pages](../.github/workflows/linux-pages.yml) runs on main after
a successful build because the Pages environment only deploys from
main. It uses the three newest releases with Debian packages for
[the apt repository and update feed](https://brettbergin.github.io/drift).
Run this workflow alone to regenerate the site.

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

[The cask workflow](../.github/workflows/cask.yml) downloads a published
release's disk image and updates the version and SHA-256 in
[the cask](../Casks/drift.rb). It skips prereleases. Rerun it with a tag
to retry. If branch protection prevents the automated commit, run
`Scripts/cask.sh VERSION DMG` and submit the change for review.

`auto_updates true` leaves upgrades to drift unless you request
`brew upgrade --greedy`. Uninstalling with `--zap` also removes
`~/.config/drift` and drift's folders under `~/Library`.

The cask links the bundled launcher at `Contents/Resources/drift`.
The signature covers that path and the link stays stable for installed
hooks. Images before 0.1.51 lack the launcher. `make cask-check` tests
the path and script in a copy. For Homebrew's checks use
`brew audit --cask --online brettbergin/drift/drift` and `brew style`.

## What an installed drift does

On Mac, [update settings](config.md#every-setting) control automatic
polling. **Check for Updates** starts a manual check. Debug builds
and builds without a release key cannot update.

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

## A private repository

Public releases require no token. For a private GitHub feed, store a
token with read access to the releases. Enter it at the prompt.

```bash
security add-generic-password -s com.brettbergin.drift.update-token -a github -w
```

drift sends it only to `api.github.com` and drops it on redirects.
If the updater cannot find a release, check token access.

## Standalone archives

See [checker installation](standalone.md) for the archive names and
verification commands. The Mac release stages the signed arm64 checker,
signed grammars, packs and notices from the app. It checks pack parity,
submits the separate zip for notarization when enabled, signs the zip
bytes with the release key and verifies the detached signature.
Publishing verifies the signature again and uploads both files alongside
the app. The desktop updater still reads only its own manifest.

For a cross-platform check, unpack both standalone archives from
the same release. Run this on Mac from the source checkout, with
`checker` set to the absolute path of the extracted executable.
The script creates a disposable policy and signing key.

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
