#!/usr/bin/env bash
# Writes drift's apt repository and Linux update feed into a folder, the
# site the release workflow puts on GitHub Pages
# (.github/workflows/linux-release.yml, docs/releasing.md):
#
#   Scripts/linux-apt-repo.sh SITE FILES
#
# FILES holds the .debs and tarballs of the releases to offer
# (Scripts/linux-dist.sh); the newest version among them is the one the
# feed names. SITE gets:
#
#   pool/main/d/drift/*.deb
#   dists/stable/{Release,InRelease,Release.gpg}
#   dists/stable/main/binary-{amd64,arm64}/Packages{,.gz}
#   drift.gpg, drift.asc        the release key's public half
#   linux.json, linux.json.sig  the update feed drift asks (drift_shell::updates)
#   index.html                  how to add the repository
#
# Signs with the secret key in gpg's keyring (DRIFT_SIGNING_KEY names
# which, by id or fingerprint; else gpg's default key). The tarballs are
# not copied: the feed names them where the release has them,
# DRIFT_TARBALL_BASE with {version} in it, by default
# https://github.com/brettbergin/drift/releases/download/v{version}.
set -euo pipefail

# Both made absolute: the site is written from inside SITE.
mkdir -p "$1"
site=$(cd "$1" && pwd)
files=$(cd "$2" && pwd)
repo=${DRIFT_REPO:-brettbergin/drift}
releases="https://github.com/$repo/releases/download/v{version}"
base=${DRIFT_TARBALL_BASE:-$releases}
pages=${DRIFT_PAGES_URL:-https://${repo%%/*}.github.io/${repo#*/}}
key=()
exported=()
if [[ -n ${DRIFT_SIGNING_KEY:-} ]]; then
  key=(--local-user "$DRIFT_SIGNING_KEY")
  exported=("$DRIFT_SIGNING_KEY")
fi
archs=(amd64 arm64)

shopt -s nullglob
debs=("$files"/drift_*.deb)
# drift's own, not the gate's alone (drift-check-*), which no feed names.
tarballs=("$files"/drift-[0-9]*-linux-*.tar.gz)
if [[ ${#debs[@]} == 0 ]]; then
  echo "linux-apt-repo: there are no .debs in $files" >&2
  exit 1
fi

rm -rf "$site"
mkdir -p "$site/pool/main/d/drift"
cp "${debs[@]}" "$site/pool/main/d/drift/"

cd "$site"
for arch in "${archs[@]}"; do
  dir="dists/stable/main/binary-$arch"
  mkdir -p "$dir"
  apt-ftparchive --arch "$arch" packages pool >"$dir/Packages"
  gzip -9nk "$dir/Packages"
done
apt-ftparchive \
  -o APT::FTPArchive::Release::Origin=drift \
  -o APT::FTPArchive::Release::Label=drift \
  -o APT::FTPArchive::Release::Suite=stable \
  -o APT::FTPArchive::Release::Codename=stable \
  -o "APT::FTPArchive::Release::Architectures=${archs[*]}" \
  -o APT::FTPArchive::Release::Components=main \
  -o "APT::FTPArchive::Release::Description=drift, a code editor" \
  release dists/stable >Release.tmp
mv Release.tmp dists/stable/Release
rm -f dists/stable/InRelease dists/stable/Release.gpg
gpg --batch --yes "${key[@]}" --digest-algo SHA512 --clearsign -o dists/stable/InRelease dists/stable/Release
gpg --batch --yes "${key[@]}" --digest-algo SHA512 -abs -o dists/stable/Release.gpg dists/stable/Release
gpg --batch --yes --export "${exported[@]}" >drift.gpg
gpg --batch --yes --armor --export "${exported[@]}" >drift.asc
if [[ ! -s drift.gpg ]]; then
  echo "linux-apt-repo: gpg has no key to export" >&2
  exit 1
fi

# The feed: the newest version, and its tarball for each machine.
newest=$(printf '%s\n' "${debs[@]##*/}" | sed -n 's/^drift_\([0-9.]*\)_.*\.deb$/\1/p' | sort -t. -k1,1n -k2,2n -k3,3n | tail -1)
url_base=${base//\{version\}/$newest}
notes=""
if [[ -n ${DRIFT_NOTES_FILE:-} && -f ${DRIFT_NOTES_FILE:-} ]]; then
  notes=$(cat "$DRIFT_NOTES_FILE")
fi
{
  printf '{\n  "version": "%s",\n  "notes": %s,\n  "tarballs": {' "$newest" "$(printf %s "$notes" | jq -Rs .)"
  separator=""
  for tarball in "${tarballs[@]}"; do
    name=${tarball##*/}
    [[ $name == "drift-$newest-linux-"*.tar.gz ]] || continue
    machine=${name#"drift-$newest-linux-"}
    machine=${machine%.tar.gz}
    sum=$(sha256sum "$tarball" | cut -d' ' -f1)
    printf '%s\n    "%s": {"url": "%s/%s", "sha256": "%s"}' "$separator" "$machine" "$url_base" "$name" "$sum"
    separator=","
  done
  printf '\n  }\n}\n'
} >linux.json
jq -e . linux.json >/dev/null
gpg --batch --yes "${key[@]}" --digest-algo SHA512 --detach-sign -o linux.json.sig linux.json

cat >index.html <<EOF
<!DOCTYPE html>
<html lang="en">
<head><meta charset="utf-8"><title>drift for Linux</title></head>
<body>
<h1>drift for Linux</h1>
<p>drift $newest. Add the apt repository, then install drift (Ubuntu 24.04 or later, Debian 13 or later; amd64 and arm64):</p>
<pre>curl -fsSL $pages/drift.gpg | sudo tee /usr/share/keyrings/drift.gpg &gt;/dev/null
echo "deb [signed-by=/usr/share/keyrings/drift.gpg] $pages stable main" | sudo tee /etc/apt/sources.list.d/drift.list
sudo apt update &amp;&amp; sudo apt install drift</pre>
<p>Tarballs and the Mac app are on the <a href="https://github.com/$repo/releases">releases page</a>.</p>
</body>
</html>
EOF
echo "linux-apt-repo: drift $newest in $site"
