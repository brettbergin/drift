# Spike 3: self-update

Run 2026-11-29 on macOS 27.2.1, Apple M5 Max. Code:
`Sources/DriftCore/Update.swift`, `Sources/Drift/UpdateSpike.swift`,
`Sources/drift-updater`, `Scripts/spike-update.sh`,
`Scripts/sign-update.swift`.

Since M2 the spike's code is gone. The decisions it tested are the
updater (`Sources/DriftCore/Update*.swift`,
`Sources/Drift/UpdateController.swift`), and its seven round trips are
`make check-update` (`Scripts/check-update.sh`). This report is kept as
what was found at the time; see [releasing.md](../releasing.md) for how
it works now.

## Answer

A self-signed drift can replace itself with a newer release, refuses
anything it should not install, and puts the old version back when the new
one does not start. No Apple Developer ID was needed on this Mac.

`Scripts/spike-update.sh` runs seven real round trips against a local feed
and all of them pass, twice in a row:

| Case                                              | Result                                   |
|---------------------------------------------------|------------------------------------------|
| A. A newer signed release (0.0.1 to 0.0.2)        | Installed, new version running           |
| B. Archive changed by one byte after signing      | Refused before unpacking                 |
| C. Archive signed with a different key            | Refused before unpacking                 |
| D. Archive that is not the version the feed claims | Refused after unpacking, nothing left behind |
| E. A release that cannot start                    | Swapped in, then rolled back; old version running again |
| F. App started through LaunchServices (as from Finder) | Installed (0.0.2 to 0.0.4)          |
| G. An older release                               | Not installed ("up to date")             |

## How the spike updates

1. Read the feed: version, archive URL, Ed25519 signature of the archive.
2. Stop unless the offered version is strictly newer than the installed one.
3. Download the archive and verify its signature. Nothing is unpacked
   before this passes.
4. Unpack into a scratch folder beside the installed app (same volume, so
   the swap is a rename).
5. Check the unpacked bundle: its code signature verifies, it is drift,
   and it is the version the feed claimed.
6. Copy the helper out of the bundle, start it, and quit.
7. The helper waits for the app to exit, moves the old bundle aside, moves
   the new one in, starts it, and waits up to 10 seconds for it to confirm
   it launched. Confirmed: delete the old bundle. Not confirmed: stop the
   new app, restore the old bundle, start it.

Steps 1, 2, 3, and the two renames are `DriftCore` types with unit tests
written first: `UpdateManifest`, `UpdatePolicy`, `UpdateSignature`,
`BundleSwap`.

## Findings

1. **The helper survives the app quitting.** A plain child process in its
   own session was enough, both when the app was started directly and when
   it was started through LaunchServices. No launchd job was needed.
2. **The Quick Look extension follows the update.** Right after the swap,
   macOS listed the extension at the new version with no extra
   registration step.
3. **Ad hoc signatures survive the zip.** `codesign --verify --deep
   --strict` passes on the unpacked and the installed bundle.
4. **Signatures interoperate.** drift verifies with Apple CryptoKit; a unit
   test verifies a signature made by OpenSSL 3.5, so releases can be signed
   with either.
5. **No quarantine attribute** on the installed app. The archive came from
   a file URL here, so this says nothing about a download over HTTPS.
6. **Running a build registers its Quick Look extension.** Found while
   cleaning up: macOS registers an app's extension as soon as the app runs,
   even started from a terminal. A dev build would silently become this
   Mac's previewer for source files, so ordinary builds now leave the
   extension out (`DRIFT_QUICKLOOK=1` or `make register` includes it).

## Security notes

- **What is trusted.** Only the Ed25519 public key. An ad hoc code
  signature proves the bundle is intact, not who made it; the archive
  signature is what ties a release to you.
- **The key on the command line is test-only.** The spike takes the feed
  and the public key as arguments. Shipping that would let anyone who can
  start the app point it at their own feed and key. M2 compiles the key in
  and removes both flags.
- **File feeds are test-only too.** The parser accepts a `file:` archive
  only when the feed itself is a file; a shipped feed must be HTTPS.
- **Same-user tampering is out of scope.** Between verification and the
  swap, the unpacked bundle sits in a folder the user can write. Another
  process running as you could change it. So could it change the installed
  app.
- **"Started" is a weak health check.** The new version confirms by
  writing a file once its window is up. That catches a release that
  crashes on launch, not one that is broken later.

## Not tested

- A feed over HTTPS, GitHub Releases, or a private repository's token.
  There is no remote yet.
- Quarantine and Gatekeeper on a build downloaded over HTTPS or by a
  browser, and any other Mac.
- The app installed in /Applications, or run from a quarantined location
  where macOS moves it to a read-only path.
- A crash or power loss between the two renames. That leaves no app at the
  installed path but the old bundle still in the scratch folder; nothing
  recovers it yet.
- Updating with open documents; there are none yet.

## What this means for M2

- Build the Update button on these four types and this helper; the flow
  holds.
- Compile in the public key, remove the command-line flags, and make the
  feed GitHub Releases over HTTPS.
- `make release`: build, sign, zip, sign the zip with the key from the
  Keychain, publish.
- Recover an interrupted swap on next launch.
- Decide whether dev builds may update at all (the spike lets any build
  update itself).
