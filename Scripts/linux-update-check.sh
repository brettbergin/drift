#!/usr/bin/env bash
# Real self-updates of drift for Linux against a local feed (make
# linux-update-check), the Linux half of Scripts/check-update.sh. It makes
# a release key that is thrown away, builds the release files with it
# (Scripts/linux-dist.sh), writes the site the release workflow publishes
# (Scripts/linux-apt-repo.sh), unpacks the tarball into build/, and checks
# that `drift --update-now`:
#
#   A  updates a tarball install to a newer signed release
#   B  refuses a tarball that was changed after signing
#   C  refuses a feed signed with another key
#   D  refuses a tarball that is not the version the feed claims
#   E  refuses a release that cannot start, and keeps the install
#   G  never installs an older release
#   H  leaves an apt install to apt, and says so
#
# The newer releases are small stand-ins: what is checked is the updater,
# which runs the new drift only to ask its version. Nothing outside
# build/linux-update-check is changed.
#
# Usage: Scripts/linux-update-check.sh BINARY   (a release build)
set -uo pipefail
# A missing feed builder or verifier otherwise looks like a failure of
# every update scenario, obscuring the first actionable error.
for tool in apt-ftparchive jq gpg gpgv dpkg-deb; do
  command -v "$tool" >/dev/null || {
    echo "linux-update-check: missing $tool (see docs/linux.md)" >&2
    exit 1
  }
done
cd "$(dirname "$0")/.." || exit 1
binary=$(realpath "$1")
here=$(pwd)
work="$here/build/linux-update-check"
rm -rf "$work"
mkdir -p "$work/files" "$work/gnupg" "$work/other"
chmod 700 "$work/gnupg" "$work/other"
export GNUPGHOME="$work/gnupg"
version=$(sed -n 's/^version = "\(.*\)"/\1/p' engine/Cargo.toml | head -1)
arch=$(uname -m)
IFS=. read -r major minor patch <<<"$version"
newer="$major.$minor.$((patch + 1))"
older="$major.$minor.$((patch - 1))"

failures=0
check() { # check <what> <actual> <expected>
  if [[ $2 == "$3" ]]; then
    printf '  ok    %s: %s\n' "$1" "$2"
  else
    printf '  FAIL  %s: got "%s", expected "%s"\n' "$1" "$2" "$3"
    failures=$((failures + 1))
  fi
}

makekey() { # makekey GNUPGHOME
  GNUPGHOME=$1 gpg --batch --quiet --passphrase '' --quick-gen-key "drift test <test@invalid>" ed25519 sign never
}
makekey "$work/gnupg"
makekey "$work/other"
gpg --batch --export >"$work/release-key.gpg"

site="$work/site"
DRIFT_UPDATE_KEY="$work/release-key.gpg" DRIFT_UPDATE_FEED="file://$site/linux.json" \
  Scripts/linux-dist.sh "$binary" "$work/files" >/dev/null || exit 1

# A stand-in release of drift VERSION, named NAME, that says it is
# SAYS and exits with STATUS when asked its version.
standin() { # standin VERSION SAYS STATUS
  local tree="$work/standin/drift"
  rm -rf "$work/standin"
  mkdir -p "$tree/bin" "$tree/share/drift"
  printf '#!/bin/sh\necho "drift %s"\nexit %s\n' "$2" "$3" >"$tree/bin/drift"
  chmod 755 "$tree/bin/drift"
  tar -C "$work/standin" -czf "$work/files/drift-$1-linux-$arch.tar.gz" drift
  cp "$work/files/drift_${version}_"*.deb "$work/files/drift_${1}_test.deb"
}

publish() { # publish: the site, from what is in files/
  # Relative folders, as the release workflow passes them.
  (cd "$work" && DRIFT_TARBALL_BASE="file://$work/files" "$here/Scripts/linux-apt-repo.sh" site files >/dev/null) || exit 1
}

fresh_install() {
  rm -rf "$work/installed"
  mkdir -p "$work/installed"
  tar -C "$work/installed" -xzf "$work/files/drift-$version-linux-$arch.tar.gz"
}

installed() { "$work/installed/drift/bin/drift" --version; }
update() {
  "$work/installed/drift/bin/drift" --update-now >"$work/said" 2>&1
  echo $?
}
clean() { rm -f "$work/files/drift_"*_test.deb "$work/files/drift-"*"-linux-$arch.tar.gz.keep"; }

echo "A: a newer signed release"
fresh_install
standin "$newer" "$newer" 0
publish
check "update" "$(update)" 0
check "version" "$(installed)" "drift $newer"
check "nothing left beside" "$(find "$work/installed" -mindepth 1 -maxdepth 1 | wc -l)" 1

echo "B: a tarball changed after signing"
fresh_install
publish
printf 'changed' >>"$work/files/drift-$newer-linux-$arch.tar.gz"
check "update" "$(update)" 1
grep -q "not the file that was signed" "$work/said"
check "why" "$?" 0
check "version" "$(installed)" "drift $version"

echo "C: a feed signed with another key"
standin "$newer" "$newer" 0
publish
GNUPGHOME="$work/other" gpg --batch --yes --detach-sign -o "$site/linux.json.sig" "$site/linux.json"
check "update" "$(update)" 1
grep -q "signature is not the release key" "$work/said"
check "why" "$?" 0
check "version" "$(installed)" "drift $version"

echo "D: a tarball that is not the version promised"
standin "$newer" "9.9.9" 0
publish
check "update" "$(update)" 1
check "version" "$(installed)" "drift $version"

echo "E: a release that cannot start"
standin "$newer" "$newer" 1
publish
check "update" "$(update)" 1
grep -q "could not start" "$work/said"
check "why" "$?" 0
check "version" "$(installed)" "drift $version"

echo "G: an older release"
rm -f "$work/files/drift-$newer-linux-$arch.tar.gz" "$work/files/drift_${newer}_test.deb"
standin "$older" "$older" 0
publish
check "update" "$(update)" 3
check "version" "$(installed)" "drift $version"

echo "H: an apt install"
rm -f "$work/files/drift-$older-linux-$arch.tar.gz" "$work/files/drift_${older}_test.deb"
standin "$newer" "$newer" 0
publish
fresh_install
printf '{"kind": "apt", "feed": "file://%s/linux.json"}\n' "$site" >"$work/installed/drift/share/drift/install.json"
check "update" "$(update)" 4
grep -q "apt" "$work/said"
check "why" "$?" 0
check "version" "$(installed)" "drift $version"
clean

if [[ $failures -gt 0 ]]; then
  echo "linux-update-check: $failures failed"
  exit 1
fi
echo "linux-update-check: all passed"
