#!/usr/bin/env bash
# Writes a release into drift's Homebrew cask (docs/releasing.md,
# Homebrew): its version, and the SHA-256 of its disk image.
#
#   Scripts/cask.sh VERSION DMG [CASK]
#
# VERSION is as engine/Cargo.toml has it (0.1.50, or v0.1.50), DMG the
# disk image that release has on GitHub (drift-VERSION.dmg), CASK the
# file to write, Casks/drift.rb unless given. Only the `version` and
# `sha256` lines change; a cask without exactly one of each is left as
# it was. Writing the same release again changes nothing. Nothing is
# committed or published here: .github/workflows/cask.yml runs this when
# a release is published, and commits what it wrote.
set -euo pipefail

if [[ $# -lt 2 || $# -gt 3 ]]; then
  echo "usage: Scripts/cask.sh VERSION DMG [CASK]" >&2
  exit 64
fi
here=$(cd "$(dirname "$0")/.." && pwd)
version=${1#v}
dmg=$2
cask=${3:-$here/Casks/drift.rb}

if [[ ! $version =~ ^[0-9]+(\.[0-9]+)+$ ]]; then
  echo "cask: $1 is not a version" >&2
  exit 64
fi
if [[ ! -s $dmg ]]; then
  echo "cask: there is no disk image at $dmg" >&2
  exit 66
fi
if [[ ! -f $cask ]]; then
  echo "cask: there is no cask at $cask" >&2
  exit 66
fi
for line in version sha256; do
  if [[ $(grep -c "^  $line \"[^\"]*\"\$" "$cask") != 1 ]]; then
    echo "cask: $cask does not have one line that says its $line" >&2
    exit 65
  fi
done

if command -v sha256sum >/dev/null; then
  sum=$(sha256sum "$dmg" | cut -d' ' -f1)
else
  sum=$(shasum -a 256 "$dmg" | cut -d' ' -f1)
fi

written=$(mktemp)
trap 'rm -f "$written"' EXIT
sed -e "s/^  version \"[^\"]*\"\$/  version \"$version\"/" \
  -e "s/^  sha256 \"[^\"]*\"\$/  sha256 \"$sum\"/" "$cask" >"$written"
if cmp -s "$written" "$cask"; then
  echo "cask: $cask already says drift $version"
  exit 0
fi
cat "$written" >"$cask"
echo "cask: $cask says drift $version ($sum)"
