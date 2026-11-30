#!/usr/bin/env bash
# Print drift's version: the engine's Cargo workspace version, which is the
# single source for the app bundle too.
set -euo pipefail
cd "$(dirname "$0")/.."

version="$(sed -n '/^\[workspace\.package\]/,/^\[/s/^version = "\(.*\)"$/\1/p' engine/Cargo.toml)"
if [[ ! $version =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]]; then
  echo "version.sh: no MAJOR.MINOR.PATCH version in engine/Cargo.toml [workspace.package]" >&2
  exit 1
fi
echo "$version"
