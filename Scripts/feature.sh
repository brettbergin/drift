#!/usr/bin/env bash
# feature.sh: start a feature for drift, in a folder of its own.
#
#   Scripts/feature.sh <name> [<folder to make it in>]
#   make feature NAME=todo [DIR=~/drift-features]
#
# A feature is a program outside drift that talks to a running drift
# over its socket: it adds commands and panels, and is told when they
# are used (docs/extending.md). This makes one that works, to change
# into the one you want: a command that adds an item to a panel. It is
# Python and needs nothing but Python 3.
#
# The folder is `features/` here unless one is named, and may be
# anywhere: a feature is not built with drift and drift is not rebuilt
# for it.
set -euo pipefail

usage() {
  sed -n '2,5p' "$0" | sed 's/^# \{0,1\}//' >&2
}

name="${1:-}"
into="${2:-features}"
templates="$(cd "$(dirname "$0")" && pwd)/feature"

if [[ -z $name ]]; then
  usage
  exit 64
fi
# What drift takes as a feature's name: small letters, digits, - and _,
# starting with a letter.
if [[ ! $name =~ ^[a-z][a-z0-9_-]*$ ]]; then
  echo "feature: a name is small letters, digits, - and _, starting with a letter: not \"$name\"" >&2
  exit 64
fi

folder="$into/$name"
if [[ -e $folder ]]; then
  echo "feature: $folder is there already" >&2
  exit 73
fi

# What a person calls it: the name with a capital, and spaces for the
# marks between its words.
title="$(printf '%s' "$name" | tr '_-' '  ')"
title="$(printf '%s' "${title:0:1}" | tr '[:lower:]' '[:upper:]')${title:1}"
# What Python calls its file as a module: the name with no hyphens.
module="${name//-/_}"

fill() {
  sed -e "s/__NAME__/$name/g" -e "s/__TITLE__/$title/g" -e "s/__MODULE__/$module/g" "$1"
}

mkdir -p "$folder"
fill "$templates/feature.py" >"$folder/$name.py"
fill "$templates/test_feature.py" >"$folder/test_$module.py"
fill "$templates/feature.toml" >"$folder/feature.toml"
fill "$templates/README.md" >"$folder/README.md"
chmod +x "$folder/$name.py"

echo "Made $folder: start drift, then run python3 $folder/$name.py"
