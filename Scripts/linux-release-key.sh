#!/usr/bin/env bash
# Makes drift's Linux release key and hands it to GitHub, once (the owner
# runs this; docs/releasing.md). After it, the release workflow
# (.github/workflows/linux-release.yml) can build, sign and publish the
# Linux files and the apt repository of each release.
#
#   Scripts/linux-release-key.sh
#
# It:
#   1. makes an OpenPGP key (Ed25519, no passphrase, no expiry) in a
#      folder of its own, which it deletes at the end;
#   2. stores its secret half as the repository secret
#      DRIFT_LINUX_SIGNING_KEY (gh secret set), and a copy in this Mac's
#      Keychain (service com.brettbergin.drift.linux-signing-key), or, off
#      a Mac, in ~/.config/drift-release/linux-signing-key.asc;
#   3. turns on GitHub Pages for the repository, built by Actions.
#
# Every Linux release carries the public half, and apt users add it, so
# a new key means every install refuses updates until it is added again:
# this stops if the secret is already set, unless DRIFT_REPLACE_KEY=1.
#
# Needs gpg (brew install gnupg) and gh, signed in as the owner.
set -euo pipefail

REPO="${DRIFT_REPO:-brettbergin/drift}"
SECRET=DRIFT_LINUX_SIGNING_KEY
SERVICE=com.brettbergin.drift.linux-signing-key

if ! command -v gpg >/dev/null; then
  echo "linux-release-key: gpg is not installed (brew install gnupg)" >&2
  exit 1
fi
if ! command -v gh >/dev/null; then
  echo "linux-release-key: gh is not installed (brew install gh)" >&2
  exit 1
fi
if gh secret list --repo "$REPO" | cut -f1 | grep -qx "$SECRET" && [[ ${DRIFT_REPLACE_KEY:-0} != 1 ]]; then
  echo "linux-release-key: $REPO already has $SECRET; DRIFT_REPLACE_KEY=1 makes a new one" >&2
  echo "  (every Linux install would then refuse updates until it has the new key)" >&2
  exit 1
fi

home=$(mktemp -d)
trap 'rm -rf "$home"' EXIT
export GNUPGHOME="$home"
gpg --batch --quiet --passphrase '' --quick-gen-key "drift releases <brettbergin@users.noreply.github.com>" ed25519 sign never
fingerprint=$(gpg --batch --list-secret-keys --with-colons | awk -F: '/^fpr/ {print $10; exit}')
secret=$(gpg --batch --armor --export-secret-keys "$fingerprint")

# A copy, for the day the secret has to be set again.
if command -v security >/dev/null; then
  security add-generic-password -U -s "$SERVICE" -a "$fingerprint" -w "$secret"
  kept="your Keychain ($SERVICE)"
else
  mkdir -p "$HOME/.config/drift-release"
  chmod 700 "$HOME/.config/drift-release"
  (umask 077 && printf '%s\n' "$secret" >"$HOME/.config/drift-release/linux-signing-key.asc")
  kept="$HOME/.config/drift-release/linux-signing-key.asc"
fi

printf '%s\n' "$secret" | gh secret set "$SECRET" --repo "$REPO"

# GitHub Pages, published by the workflow rather than from a branch.
if gh api "repos/$REPO/pages" >/dev/null 2>&1; then
  gh api -X PUT "repos/$REPO/pages" -f build_type=workflow >/dev/null
else
  gh api -X POST "repos/$REPO/pages" -f build_type=workflow >/dev/null
fi

echo "linux-release-key: key $fingerprint"
echo "  secret half: the repository secret $SECRET, and a copy in $kept"
echo "  GitHub Pages: on, built by Actions (https://${REPO%%/*}.github.io/${REPO#*/})"
echo "The next release (or Actions > Linux release > Run workflow) publishes the apt repository."
