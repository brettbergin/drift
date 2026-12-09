#!/usr/bin/env bash
# Installs drift for Linux under a prefix (make linux-install, docs/linux.md):
#
#   Scripts/linux-install.sh BINARY PREFIX [DRIFT_CHECK]
#
# PREFIX/bin/drift, and beside it PREFIX/bin/drift-check, the gate
# (docs/gate.md), which `drift check` and `drift gate` run and whose git
# hooks name it there. DRIFT_CHECK is the built one: by default the one
# beside BINARY, or the engine's build of the same kind
# (engine/target/release for linux/target/release/drift), which `make
# linux` builds. It reads the
# same packs and grammars. In PREFIX/share: drift's language packs,
# their built grammars, the file icons, the lockfile of the language
# servers drift gets itself (servers/npm) and THIRD_PARTY_NOTICES.txt
# (share/drift, where the app looks first), the desktop file, the AppStream
# metadata and the app's icon. The Flatpak and the release tarball are this
# layout.
set -euo pipefail

binary=$1
prefix=$2
here=$(cd "$(dirname "$0")/.." && pwd)
share="$prefix/share"
app_id=io.github.brettbergin.drift

# Beside BINARY where one target folder holds both builds
# (CARGO_TARGET_DIR, as CI sets it).
built=$(dirname "$binary")
check=${3:-}
if [[ -z $check ]]; then
  check="$built/drift-check"
  [[ -x $check ]] || check="$here/engine/target/$(basename "$built")/drift-check"
fi
if [[ ! -x $check ]]; then
  echo "linux-install: there is no drift-check at $check; make linux builds it" >&2
  exit 1
fi

install -Dm755 "$binary" "$prefix/bin/drift"
install -Dm755 "$check" "$prefix/bin/drift-check"
mkdir -p "$share/drift/grammars"
rm -rf "$share/drift/packs" "$share/drift/icons"
cp -R "$here/packs" "$share/drift/packs"
cp -R "$here/icons" "$share/drift/icons"
# What drift gets language servers from, when one is found nowhere.
install -Dm644 "$here/servers/npm/package.json" "$share/drift/servers/npm/package.json"
install -Dm644 "$here/servers/npm/package-lock.json" "$share/drift/servers/npm/package-lock.json"
# Only the built grammars themselves; the build's markers stay behind.
# (The trailing slash: build/grammars may be a link, as in CI.)
find "$here/build/grammars/" -maxdepth 1 -name '*.so' -exec install -m644 {} "$share/drift/grammars/" \;
# The licenses of what drift is built from, which drift > Third-Party
# Notices shows.
install -Dm644 "$here/THIRD_PARTY_NOTICES.txt" "$share/drift/THIRD_PARTY_NOTICES.txt"
install -Dm644 "$here/linux/data/$app_id.desktop" "$share/applications/$app_id.desktop"
install -Dm644 "$here/linux/data/$app_id.metainfo.xml" "$share/metainfo/$app_id.metainfo.xml"
install -Dm644 "$here/linux/data/icons/$app_id.svg" "$share/icons/hicolor/scalable/apps/$app_id.svg"
echo "linux-install: drift is in $prefix/bin/drift"
