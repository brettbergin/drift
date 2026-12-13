#!/usr/bin/env bash
# Build drift (the Rust engine, then the Swift package) and assemble the app.
# Usage: Scripts/bundle.sh [debug|release]   (default: release)
#
#   DRIFT_APP=path        assemble there instead of build/drift.app
#   DRIFT_VERSION=x.y.z   stamp this version instead of the engine's
#                         (release tooling and update tests)
#   DRIFT_QUICKLOOK=1     make the app part of Finder: include the Quick
#                         Look extension, and say which files it opens
#                         (see below)
#   DRIFT_SIGN_IDENTITY   codesign identity; ad hoc when unset
#   DRIFT_UPDATE_FEED     where a release asks for updates
#                         (default github:brettbergin/drift)
#   DRIFT_UPDATE_KEY      the public key its updates must be signed with
#                         (default: what Resources/update-key.txt holds)
#   DRIFT_UPDATE_TEST_FEED=1  the feed may be a file (update tests only)
set -euo pipefail
cd "$(dirname "$0")/.."

CONFIG="${1:-release}"
make --no-print-directory engine CONFIG="$CONFIG"
make --no-print-directory grammars
swift build -c "$CONFIG"
BIN="$(swift build -c "$CONFIG" --show-bin-path)"

VERSION="${DRIFT_VERSION:-$(Scripts/version.sh)}"
# Build number: commits on this branch, so it only ever goes up.
BUILD="$(git rev-list --count HEAD 2>/dev/null || echo 1)"

APP="${DRIFT_APP:-build/drift.app}"
rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
# The oldest macOS it runs on, from Package.swift, as every binary in it
# is built (the Makefile; Scripts/minos-check.sh holds them to it).
MACOS="$(Scripts/macos-target.sh)"
stamp() { sed -e "s/__VERSION__/$VERSION/g" -e "s/__BUILD__/$BUILD/g" -e "s/__MACOS__/$MACOS/g" "$1" >"$2"; }
stamp Resources/Info.plist "$APP/Contents/Info.plist"
cp "$BIN/Drift" "$APP/Contents/MacOS/Drift"

# What macOS calls each language's files comes from the packs (a
# [types] table in a language.toml): the types the app declares because
# macOS lacks them and, with DRIFT_QUICKLOOK=1, what it can open and what
# its Quick Look extension is offered. A language is previewed because
# its pack names its files' type, and for no other reason.
types() { make --no-print-directory -s pack-types KIND="$1"; }
DECLARATIONS="$(types declarations)"
plutil -replace UTImportedTypeDeclarations -json "$DECLARATIONS" "$APP/Contents/Info.plist"

# What a release needs in order to update itself: where to ask, and the
# public half of the key its updates are signed with. A debug build
# carries neither and never updates, and neither does a release built
# before there is a key (make release-key).
if [[ $CONFIG == release ]]; then
  UPDATE_KEY="${DRIFT_UPDATE_KEY:-}"
  if [[ -z $UPDATE_KEY && -f Resources/update-key.txt ]]; then
    UPDATE_KEY="$(tr -d '[:space:]' <Resources/update-key.txt)"
  fi
  if [[ -n $UPDATE_KEY ]]; then
    plutil -insert DriftUpdateFeed -string "${DRIFT_UPDATE_FEED:-github:brettbergin/drift}" "$APP/Contents/Info.plist"
    plutil -insert DriftUpdateKey -string "$UPDATE_KEY" "$APP/Contents/Info.plist"
    if [[ ${DRIFT_UPDATE_TEST_FEED:-} == 1 ]]; then
      plutil -insert DriftUpdateTestFeed -bool true "$APP/Contents/Info.plist"
    fi
  fi
fi

# The helpers: one swaps the bundle during an update, one is what
# `drift --wait` runs, one is what `drift ctl` runs, and one, the
# engine's, is what `drift check` and `drift gate` run (docs/gate.md).
# It finds the packs and the grammars in this bundle from where it is.
mkdir -p "$APP/Contents/Helpers"
cp "$BIN/drift-updater" "$APP/Contents/Helpers/drift-updater"
cp "$BIN/drift-wait" "$APP/Contents/Helpers/drift-wait"
cp "$BIN/drift-ctl" "$APP/Contents/Helpers/drift-ctl"
cp "engine/target/$CONFIG/drift-check" "$APP/Contents/Helpers/drift-check"

# The language packs (data: a language.toml and queries each, and a
# flow.toml and an effects.toml where a pack has them) and the grammars `make grammars`
# built from them. A grammar is code, so it goes where code goes and is
# signed like the rest.
for pack in packs/*/; do
  name="$(basename "$pack")"
  [[ -f $pack/language.toml ]] || continue
  mkdir -p "$APP/Contents/Resources/packs/$name"
  cp "$pack/language.toml" "$APP/Contents/Resources/packs/$name/"
  if [[ -d $pack/queries ]]; then
    cp -R "$pack/queries" "$APP/Contents/Resources/packs/$name/"
  fi
  if [[ -f $pack/flow.toml ]]; then
    cp "$pack/flow.toml" "$APP/Contents/Resources/packs/$name/"
  fi
  if [[ -f $pack/effects.toml ]]; then
    cp "$pack/effects.toml" "$APP/Contents/Resources/packs/$name/"
  fi
done
# The capabilities drift ships, the same for every language: beside the
# packs, where the engine looks for it.
if [[ -f packs/capabilities.toml ]]; then
  cp packs/capabilities.toml "$APP/Contents/Resources/packs/"
fi
# drift's own lockfile of the language servers it gets by npm when one
# is found nowhere (ServerSupply): data, which nothing runs from here.
mkdir -p "$APP/Contents/Resources/servers/npm"
cp servers/npm/package.json servers/npm/package-lock.json "$APP/Contents/Resources/servers/npm/"
# The pictures the folder tree shows beside its names, and the table
# that says which name gets which (docs/icons.md): data.
mkdir -p "$APP/Contents/Resources/icons"
cp icons/icons.json "$APP/Contents/Resources/icons/"
cp -R icons/svg "$APP/Contents/Resources/icons/"
# The licenses of what drift is built from, which drift > Third-Party
# Notices shows (`make notices` writes it; a test keeps it current).
cp THIRD_PARTY_NOTICES.txt "$APP/Contents/Resources/"
# The `drift` command (Scripts/drift), for whoever installs the app
# without `make install`: the cask links it into Homebrew's bin
# (Casks/drift.rb, `binary`). It finds the app it is in through that
# link. A script, so it goes with the resources, which the app's own
# signature seals, and not in Helpers, where code is signed on its own.
install -m 0755 Scripts/drift "$APP/Contents/Resources/drift"
mkdir -p "$APP/Contents/Frameworks/grammars"
cp build/grammars/*.dylib "$APP/Contents/Frameworks/grammars/"

# Signing, inside out. Ad hoc ("-") by default: Apple Silicon runs nothing
# unsigned.
IDENTITY="${DRIFT_SIGN_IDENTITY:--}"
# A real identity signs for notarization, which wants the hardened
# runtime on every executable and a secure timestamp on every signature.
# The runtime's library validation still lets the engine dlopen the
# grammars: they are signed here, by the same team. Ad hoc builds stay
# as they were, quick and offline.
SIGN=(codesign --force --sign "$IDENTITY")
if [[ $IDENTITY != - ]]; then
  SIGN+=(--options runtime --timestamp)
fi

# The Quick Look preview extension: the SwiftPM executable wrapped in an
# .appex by hand, since SwiftPM has no app extension product. It carries
# its sandbox entitlements in its own signature, so the app is signed
# without --deep, which would strip them.
#
# Left out unless DRIFT_QUICKLOOK=1, and with it the list of what the
# app opens. macOS takes both in as soon as the app runs: every build
# that carried them would become this Mac's space-bar preview for source
# files and turn up in Finder's Open With. So `make app`, `make debug`,
# and `make check` build without, and `make install`, `make release`,
# and `make register` build with.
if [[ ${DRIFT_QUICKLOOK:-} == 1 ]]; then
  DOCUMENTS="$(types documents)"
  QUICKLOOK="$(types quicklook)"
  plutil -replace CFBundleDocumentTypes -json "$DOCUMENTS" "$APP/Contents/Info.plist"
  QL="$APP/Contents/PlugIns/DriftQuickLook.appex"
  mkdir -p "$QL/Contents/MacOS"
  stamp Resources/QuickLook/Info.plist "$QL/Contents/Info.plist"
  plutil -replace NSExtension.NSExtensionAttributes.QLSupportedContentTypes -json "$QUICKLOOK" "$QL/Contents/Info.plist"
  cp "$BIN/DriftQuickLook" "$QL/Contents/MacOS/DriftQuickLook"
  # Its own copy of the packs and the grammars. The extension's sandbox
  # lets it read its own bundle and not the app's (tried in M6: the
  # app's Resources can be seen from in there and not read), so the
  # ones the app has are no use to it.
  mkdir -p "$QL/Contents/Resources" "$QL/Contents/Frameworks"
  cp -R "$APP/Contents/Resources/packs" "$QL/Contents/Resources/packs"
  cp -R "$APP/Contents/Frameworks/grammars" "$QL/Contents/Frameworks/grammars"
  for grammar in "$QL"/Contents/Frameworks/grammars/*.dylib; do
    "${SIGN[@]}" "$grammar" >/dev/null
  done
  "${SIGN[@]}" --entitlements Resources/QuickLook/QuickLook.entitlements "$QL" >/dev/null
fi

for grammar in "$APP"/Contents/Frameworks/grammars/*.dylib; do
  "${SIGN[@]}" "$grammar" >/dev/null
done
"${SIGN[@]}" "$APP/Contents/Helpers/drift-updater" >/dev/null
"${SIGN[@]}" "$APP/Contents/Helpers/drift-wait" >/dev/null
"${SIGN[@]}" "$APP/Contents/Helpers/drift-ctl" >/dev/null
"${SIGN[@]}" "$APP/Contents/Helpers/drift-check" >/dev/null
"${SIGN[@]}" "$APP" >/dev/null
# Every binary in it, and the engine linked into it, for that macOS.
Scripts/minos-check.sh "$APP" build/engine/libdrift.a
echo "Built $APP ($VERSION build $BUILD, $CONFIG)"
