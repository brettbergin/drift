#!/usr/bin/env bash
# Puts the language packs a drift carries into DEST, which it makes
# again: the one place that says which they are, for the Mac app
# (Scripts/bundle.sh) and for Linux (Scripts/linux-install.sh, and so
# the tarballs, the .deb and the Flatpak).
#
#   Scripts/packs.sh DEST [FROM]
#
# FROM is this checkout's packs/ unless given (a test gives its own).
set -euo pipefail

dest=$1
here=$(cd "$(dirname "$0")/.." && pwd)
from=${2:-$here/packs}

# All of them, as they are in FROM: every table and query a check reads
# (the packs_digest of drift-gate's resources.rs), those shared by every
# language at the top (capabilities.toml, constants.toml) and any added
# later, so the same packs have one digest wherever drift is installed.
# Not a pack's own tests, which only `cargo test` reads.
rm -rf "$dest"
mkdir -p "$dest"
cp -R "$from/." "$dest/"
rm -rf "$dest"/*/tests
