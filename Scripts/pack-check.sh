#!/usr/bin/env bash
# Holds what drift ships to one set of language packs: every packs
# folder in each ARTIFACT must have the digest of this checkout's packs/
# (docs/gate.md, The pin). A seal pins that digest, so a Mac app and a
# Linux drift of one release that carried different packs would refuse
# each other's seals (issue 209).
#
#   Scripts/pack-check.sh DRIFT_CHECK ARTIFACT...
#
# DRIFT_CHECK is any drift-check that runs here; it says each digest
# (`drift check --packs-digest`). An ARTIFACT is a folder (drift.app, a
# Linux prefix, the gate alone), a .zip (the Mac release) or a .tar.gz
# (the Linux tarballs). `make check` runs this on build/drift.app,
# `make release` on the zip it ships, and Scripts/linux-dist.sh on both
# Linux tarballs.
set -euo pipefail

if [[ $# -lt 2 ]]; then
  echo "usage: Scripts/pack-check.sh DRIFT_CHECK ARTIFACT..." >&2
  exit 2
fi
drift_check=$1
shift
here=$(cd "$(dirname "$0")/.." && pwd)

digest() {
  "$drift_check" check --packs-digest --packs "$1"
}

ours=$(digest "$here/packs")
scratch=$(mktemp -d)
trap 'rm -rf "$scratch"' EXIT

failed=0
n=0
for artifact in "$@"; do
  n=$((n + 1))
  case $artifact in
  *.zip)
    root="$scratch/$n"
    mkdir -p "$root"
    ditto -x -k "$artifact" "$root" 2>/dev/null || unzip -q "$artifact" -d "$root"
    ;;
  *.tar.gz | *.tgz)
    root="$scratch/$n"
    mkdir -p "$root"
    tar -xzf "$artifact" -C "$root"
    ;;
  *)
    if [[ ! -d $artifact ]]; then
      echo "pack-check: $artifact is not a folder, a .zip or a .tar.gz" >&2
      failed=1
      continue
    fi
    root=$artifact
    ;;
  esac
  # Check the first-party terms and third-party notices beside the
  # main packs. Quick Look lives inside the app that carries them.
  for notice in LICENSE THIRD_PARTY_NOTICES.txt; do
    carried=0
    while IFS= read -r copy; do
      if [[ -d $(dirname "$copy")/packs ]] && cmp -s "$here/$notice" "$copy"; then
        carried=1
        break
      fi
    done < <(find "$root" -type f -name "$notice")
    if [[ $carried == 0 ]]; then
      echo "pack-check: FAIL $artifact lacks the checkout's $notice beside its packs" >&2
      failed=1
    fi
  done
  # Every folder of packs in it: the Quick Look extension carries its
  # own copy of the app's.
  found=0
  while IFS= read -r packs; do
    ls "$packs"/*/language.toml >/dev/null 2>&1 || continue
    found=1
    theirs=$(digest "$packs") || theirs="(unreadable)"
    where=${packs#"$root"/}
    if [[ $theirs == "$ours" ]]; then
      echo "pack-check: ok   $artifact: $where"
    else
      echo "pack-check: FAIL $artifact: $where is $theirs, the checkout's packs are $ours" >&2
      failed=1
    fi
  done < <(find "$root" -type d -name packs)
  if [[ $found == 0 ]]; then
    echo "pack-check: FAIL $artifact carries no language packs" >&2
    failed=1
  fi
done

if [[ $failed != 0 ]]; then
  echo "pack-check: what drift ships must carry the checkout's packs, through Scripts/packs.sh" >&2
  exit 1
fi
echo "pack-check: every artifact carries the packs $ours"
