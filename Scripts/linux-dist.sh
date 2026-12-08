#!/usr/bin/env bash
# A release tarball of drift for Linux (make linux-dist):
#
#   Scripts/linux-dist.sh BINARY OUT_DIR
#
# dist/drift-VERSION-linux-ARCH.tar.gz holds the installed layout
# (Scripts/linux-install.sh) under drift-VERSION/, so `bin/drift` runs from
# wherever it is unpacked. It links the system's GTK 4 (4.14 or later) and
# libadwaita (1.5 or later), which it does not carry.
set -euo pipefail

binary=$1
out=$2
here=$(cd "$(dirname "$0")/.." && pwd)
version=$(sed -n 's/^version = "\(.*\)"/\1/p' "$here/engine/Cargo.toml" | head -1)
arch=$(uname -m)
name="drift-$version-linux-$arch"
stage=$(mktemp -d)
trap 'rm -rf "$stage"' EXIT

"$here/Scripts/linux-install.sh" "$binary" "$stage/$name" >/dev/null
mkdir -p "$out"
tar -C "$stage" -czf "$out/$name.tar.gz" "$name"
echo "linux-dist: $out/$name.tar.gz"
