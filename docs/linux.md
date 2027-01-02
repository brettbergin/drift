# drift on Linux

For the desktop app, use the [apt installation](#install-with-apt)
on Ubuntu 24.04 or Debian 13 and later, on x86-64 or arm64. For CI or
a terminal without GTK, install the [standalone checker](standalone.md).

![GTK editor with a source file open](images/linux/l0-editor.png)

## Install with apt

Use the [Drift apt repository](https://brettbergin.github.io/drift/) to get updates through apt.

```bash
curl -fsSL https://brettbergin.github.io/drift/drift.gpg | sudo tee /usr/share/keyrings/drift.gpg >/dev/null
echo "deb [signed-by=/usr/share/keyrings/drift.gpg] https://brettbergin.github.io/drift stable main" | sudo tee /etc/apt/sources.list.d/drift.list
sudo apt update && sudo apt install drift
```

## Desktop conventions

Open a file or folder with `drift PATH`. Use Ctrl+Shift+P for the
command palette and Ctrl+P for the file finder. In [custom bindings](keys.md),
`cmd` maps to Ctrl, `opt` to Alt and `ctrl+cmd` to Ctrl+Super.
The [Linux key map](../linux/crates/drift-shell/src/keys.rs)
resolves desktop conflicts. Finder's Quick Edit and the Mac Hide commands
have no Linux equivalents.

Right-click a tab, project file, text selection or Git row to see
[actions for that item](keys.md#context-menus-and-command-search).
History, blame, commits and patches share the editing area. Press
Escape in the review or choose **Back to Editor** to return. When
reviewing proposed edits to buffers, choose a file and line from the
list. **Review in Editor** shows the selected hunk beside the conversation.
Accept or reject a hunk or the whole file. **Check** runs on
accepted changes. **Apply** is a separate decision.

The session lives in `$XDG_STATE_HOME/drift/session.json` (default
`~/.local/state/drift/session.json`). `DRIFT_SESSION_FILE` overrides it.
Unsaved new documents have drafts beside the session. Closing the last
window quits the app. [Settings](config.md#the-settings-database) and
the [control socket](extending.md#the-socket) have separate locations.

## Build from source

Use rustup, a C toolchain, pkg-config, GTK 4.14+ and libadwaita 1.5+.
On Debian or Ubuntu, use `libgtk-4-dev` and `libadwaita-1-dev`.
The smoke test also uses `xvfb`, `xdotool`, `dbus-x11` and `imagemagick`.
The separate `make linux-update-check` builds a local signed feed. It
needs `apt-utils` (for `apt-ftparchive`), `jq`, `gnupg`, `gpgv` and `dpkg-dev`.
See the [CI setup](../.berg-runner/ci.yaml) for the build environment.

```sh
make linux-run FILE=README.md
make linux-check
```

The first build fetches grammars. The [Linux workspace](../linux/)
builds independently of Swift. For a regression in a view model,
run `cargo test --manifest-path linux/Cargo.toml -p drift-shell`.
Use [editor validation](editor-validation.md) to measure responsiveness.

## Installation layouts

- `make linux-install CONFIG=release` installs under `~/.local` by
  default. Override `PREFIX` to change it. Executables live in `bin`
  and shared resources in `share/drift`.
- `make linux-dist` builds the relocatable tarball and, with
  `dpkg-deb`, the Debian package. [Release automation](releasing.md#linux)
  handles signing, apt publishing and updates for each format.
- `make linux-flatpak` builds `dist/drift.flatpak` from the
  [manifest](../linux/flatpak/). Read the [host Git hook limitation](gate.md#on-linux)
  before choosing it for a repository.
