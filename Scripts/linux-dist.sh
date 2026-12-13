#!/usr/bin/env bash
# The release files of drift for Linux (make linux-dist, and the release
# workflow, .github/workflows/linux-release.yml):
#
#   Scripts/linux-dist.sh BINARY OUT_DIR
#
#   OUT_DIR/drift-VERSION-linux-ARCH.tar.gz   ARCH as uname -m says
#   OUT_DIR/drift_VERSION_DEBARCH.deb         DEBARCH as dpkg says (with dpkg-deb)
#   OUT_DIR/drift-check-VERSION-linux-ARCH.tar.gz, and its .sha256
#
# The last is the gate alone, for CI (docs/gate.md, In CI): one folder,
# drift-check/, holding the program, packs/ and grammars/ beside it,
# where it looks for them, and THIRD_PARTY_NOTICES.txt. It links no GTK.
# The .sha256 is what `sha256sum -c` reads. DRIFT_CHECK names the built
# drift-check, as Scripts/linux-install.sh takes it.
#
# The tarball holds the installed layout (Scripts/linux-install.sh) under
# one folder, drift/, so `drift/bin/drift` runs from wherever it is
# unpacked. The .deb is the same layout under /usr, for the apt
# repository. Both link the system's GTK 4 (4.14 or later) and libadwaita
# (1.5 or later), which they do not carry.
#
# A release build says how it was installed and carries the release
# key's public half, so that it can update (drift_shell::updates):
#
#   DRIFT_UPDATE_KEY=release-key.gpg   the public key, a binary keyring
#   DRIFT_UPDATE_FEED=https://.../linux.json
#
# Without both, the files are made without them, and drift built so never
# offers an update.
set -euo pipefail

binary=$1
out=$2
here=$(cd "$(dirname "$0")/.." && pwd)
version=$(sed -n 's/^version = "\(.*\)"/\1/p' "$here/engine/Cargo.toml" | head -1)
arch=$(uname -m)
stage=$(mktemp -d)
trap 'rm -rf "$stage"' EXIT
mkdir -p "$out"
out=$(cd "$out" && pwd)

if [[ -n ${DRIFT_UPDATE_KEY:-} && -z ${DRIFT_UPDATE_FEED:-} || -z ${DRIFT_UPDATE_KEY:-} && -n ${DRIFT_UPDATE_FEED:-} ]]; then
  echo "linux-dist: DRIFT_UPDATE_KEY and DRIFT_UPDATE_FEED go together" >&2
  exit 1
fi

# Says, in an installed layout's share/drift, how it was installed.
updates() { # updates SHARE KIND
  [[ -n ${DRIFT_UPDATE_KEY:-} ]] || return 0
  install -m644 "$DRIFT_UPDATE_KEY" "$1/release-key.gpg"
  printf '{"kind": "%s", "feed": "%s"}\n' "$2" "$DRIFT_UPDATE_FEED" >"$1/install.json"
  chmod 644 "$1/install.json"
}

# Empty leaves Scripts/linux-install.sh to find it.
check=${DRIFT_CHECK:-}

# The tarball.
tree="$stage/tarball/drift"
"$here/Scripts/linux-install.sh" "$binary" "$tree" ${check:+"$check"} >/dev/null
strip "$tree/bin/drift" "$tree/bin/drift-check" "$tree/bin/drift-chat" 2>/dev/null || true
updates "$tree/share/drift" tarball
tarball="$out/drift-$version-linux-$arch.tar.gz"
tar -C "$stage/tarball" --owner=0 --group=0 -czf "$tarball" drift
echo "linux-dist: $tarball"

# The gate alone, from the same layout: what CI downloads.
alone="$stage/gate/drift-check"
mkdir -p "$alone"
cp "$tree/bin/drift-check" "$alone/drift-check"
cp -R "$tree/share/drift/packs" "$tree/share/drift/grammars" "$alone/"
cp "$tree/share/drift/LICENSE" "$tree/share/drift/THIRD_PARTY_NOTICES.txt" "$alone/"
gate="drift-check-$version-linux-$arch.tar.gz"
tar -C "$stage/gate" --owner=0 --group=0 -czf "$out/$gate" drift-check
(cd "$out" && sha256sum "$gate" >"$gate.sha256")
echo "linux-dist: $out/$gate"
# Both carry the packs the Mac app does (Scripts/packs.sh), or a seal
# made on one would be refused by the other (docs/gate.md, The pin).
"$here/Scripts/pack-check.sh" "$tree/bin/drift-check" "$tarball" "$out/$gate"

# The .deb, where dpkg is.
if ! command -v dpkg-deb >/dev/null; then
  exit 0
fi
deb_arch=$(dpkg --print-architecture)
root="$stage/deb"
"$here/Scripts/linux-install.sh" "$binary" "$root/usr" ${check:+"$check"} >/dev/null
strip "$root/usr/bin/drift" "$root/usr/bin/drift-check" "$root/usr/bin/drift-chat" 2>/dev/null || true
updates "$root/usr/share/drift" apt
# What the binary and the grammars link, as package names and versions.
mkdir -p "$stage/shlibs/debian"
printf 'Source: drift\n\nPackage: drift\nArchitecture: any\n' >"$stage/shlibs/debian/control"
depends=$(cd "$stage/shlibs" && dpkg-shlibdeps -O -e "$root/usr/bin/drift" -e "$root/usr/bin/drift-check" -e "$root/usr/bin/drift-chat" "$root"/usr/share/drift/grammars/*.so 2>/dev/null |
  sed -n 's/^shlibs:Depends=//p')
if [[ -z $depends ]]; then
  echo "linux-dist: dpkg-shlibdeps found nothing drift links" >&2
  exit 1
fi
size=$(du -sk "$root/usr" | cut -f1)
mkdir -p "$root/DEBIAN"
cat >"$root/DEBIAN/control" <<EOF
Package: drift
Version: $version
Architecture: $deb_arch
Maintainer: Brett Bergin <brettbergin@users.noreply.github.com>
Installed-Size: $size
Depends: $depends
Section: editors
Priority: optional
Homepage: https://github.com/brettbergin/drift
Description: fast code editor that follows where data goes
 drift is a native code editor with a Rust engine: tree-sitter syntax,
 git, language servers, search, and Flow, which follows calls from where
 input comes in to where it can end up.
EOF
deb="$out/drift_${version}_$deb_arch.deb"
dpkg-deb --root-owner-group -Zxz --build "$root" "$deb" >/dev/null
echo "linux-dist: $deb"
