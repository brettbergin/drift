#!/usr/bin/env bash
# Installs drift for Linux under a prefix (make linux-install, docs/linux.md):
#
#   Scripts/linux-install.sh BINARY PREFIX
#
# PREFIX/bin/drift, and beside it in PREFIX/share: drift's language packs,
# their built grammars, the file icons and THIRD_PARTY_NOTICES.txt
# (share/drift, where the app looks first), the desktop file, the AppStream
# metadata and the app's icon. The Flatpak and the release tarball are this
# layout.
set -euo pipefail

binary=$1
prefix=$2
here=$(cd "$(dirname "$0")/.." && pwd)
share="$prefix/share"
app_id=io.github.brettbergin.drift

install -Dm755 "$binary" "$prefix/bin/drift"
mkdir -p "$share/drift/grammars"
rm -rf "$share/drift/packs" "$share/drift/icons"
cp -R "$here/packs" "$share/drift/packs"
cp -R "$here/icons" "$share/drift/icons"
# Only the built grammars themselves; the build's markers stay behind.
find "$here/build/grammars" -maxdepth 1 -name '*.so' -exec install -m644 {} "$share/drift/grammars/" \;
# The licenses of what drift is built from, which drift > Third-Party
# Notices shows.
install -Dm644 "$here/THIRD_PARTY_NOTICES.txt" "$share/drift/THIRD_PARTY_NOTICES.txt"
install -Dm644 "$here/linux/data/$app_id.desktop" "$share/applications/$app_id.desktop"
install -Dm644 "$here/linux/data/$app_id.metainfo.xml" "$share/metainfo/$app_id.metainfo.xml"
install -Dm644 "$here/linux/data/icons/$app_id.svg" "$share/icons/hicolor/scalable/apps/$app_id.svg"
echo "linux-install: drift is in $prefix/bin/drift"
