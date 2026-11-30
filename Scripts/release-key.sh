#!/usr/bin/env bash
# Make the key drift's releases are signed with. Once, ever.
#
# The private half goes into your login Keychain and nowhere else. The
# public half goes into Resources/update-key.txt, which is committed:
# every release build carries it and installs only what that key signed.
#
# Lose the private half and no installed drift will accept another
# update; it would have to be installed again by hand. Keep the Keychain
# backed up.
#
# Usage: Scripts/release-key.sh
set -euo pipefail
cd "$(dirname "$0")/.."

if [[ -s Resources/update-key.txt ]]; then
  echo "release-key: Resources/update-key.txt exists already:" >&2
  echo "  $(cat Resources/update-key.txt)" >&2
  echo "A new key would cut off every drift built with that one." >&2
  exit 1
fi

# A clone on the Mac that already holds the key: write its public half.
if PUBLIC="$(swift Scripts/sign-update.swift keychain-public 2>/dev/null)"; then
  echo "Using the release key already in your Keychain."
else
  PUBLIC="$(swift Scripts/sign-update.swift keychain-keygen)"
  echo "The release key is in your Keychain (drift release key)."
fi
printf '%s\n' "$PUBLIC" >Resources/update-key.txt
echo "Its public half is in Resources/update-key.txt; commit that file."
