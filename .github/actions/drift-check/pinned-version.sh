#!/usr/bin/env bash
# The drift release a folder's seal records (docs/gate.md, The pin):
# what the drift-check action runs when it is not told a version.
#
#   pinned-version.sh [FOLDER] [COMMIT]
#
# Prints the version (0.1.67) that `drift = "..."` in FOLDER/.drift/seal
# says, as COMMIT has the file (else as it is on disk), and nothing
# where there is no seal or it records no drift. Exit 2 where it says
# something that is no version: a seal is not to choose what runs by
# anything but a release's number.
#
# The line is read as text, before there is a drift-check to verify the
# seal with. That is safe: the line is under the seal's signature, so
# the release it names refuses a seal whose line was rewritten, and a
# release from before the pin does not read a pinned seal at all.
set -euo pipefail

folder=${1:-.}
commit=${2:-}

sub=${folder#./}
sub=${sub%/}
if [[ -z $sub || $sub == . ]]; then
    seal=.drift/seal
else
    seal=$sub/.drift/seal
fi

text=
if [[ -n $commit ]] && git cat-file -e "$commit^{commit}" 2>/dev/null; then
    # As the commit has it; a commit with no seal has no pin, whatever
    # is on disk.
    text=$(git show "$commit:$seal" 2>/dev/null || true)
elif [[ -r $seal ]]; then
    text=$(cat "$seal")
fi

version=$(printf '%s\n' "$text" | sed -n 's/^drift = "\(.*\)"[[:space:]]*$/\1/p' | head -n 1)
if [[ -z $version ]]; then
    exit 0
fi
if [[ ! $version =~ ^[0-9]+(\.[0-9]+)*$ ]]; then
    echo "drift check: $seal says drift = \"$version\", which is no release's number" >&2
    exit 2
fi
printf '%s\n' "$version"
