#!/usr/bin/env bash
# Extract only the native SDK's stdio host, runtime and notices. No npm,
# package scripts, plugins, browser automation or Microsoft OneAuth.
set -euo pipefail
platform=$1
dest=$2
resources=$3
here=$(cd "$(dirname "$0")/.." && pwd)
version=2.0.16
case "$platform" in
  darwin-x86_64) platform=darwin-x64 ;;
  linux-x86_64) platform=linux-x64 ;;
  linux-aarch64) platform=linux-arm64 ;;
esac
# npm dist.integrity for @microsoft/copilot-sdk-<platform>. Keep the
# protocol handshake and the two SDK notices in sync when updating.
case "$platform" in
  darwin-arm64) digest='u4HI+WyZCZh80S/hYpiTzsBZ0yzkjFEz2vhLcCJIYHVZDcJ8QkMmEFlCFnBT5byGc0VctrPBr9wzc3pGBpv4nQ==' ;;
  darwin-x64) digest='yStb+HwFXHv8p9zAQVKC0wd4syI/7MeKbwxqYUeDffP1wTIN95Q7STb7nJoD3YMsqwPKH+tvEpSIr1H2PrDssQ==' ;;
  linux-arm64) digest='PziGp6fVYlRs9Ab76Ct8zP41QsIdu6IQK+0CVMKEahCSVMG5zwnGgDIFv5RkvzTiWfkk2w3UjGQ6OZBZ9lufgw==' ;;
  linux-x64) digest='GOMrPzcwbcKgehRsRuCJXEU1YnMLvYC2RWq9ZYOFnXg2kur0cAkv2uH8a6jRvnOy9Ot3qXiima+gkloNUDARXw==' ;;
  win32-x64) digest='ulFSaRYoaG9iyr80msxvPCkKej4k70KT1eIhuwKYMxiX9RDHI4RaK/M4Wb+JGJVAXOiSZItGe01/+1qYnMevsw==' ;;
  *) echo "Unsupported Copilot SDK platform: $platform" >&2; exit 1 ;;
esac

cache="$here/build/copilot"
mkdir -p "$cache" "$dest" "$resources"
stage=$(mktemp -d "$cache/stage.XXXXXXXX")
trap 'rm -rf "$stage"' EXIT
archive="$cache/$platform-$version.tgz"
if [[ -f $archive ]]; then
  cp "$archive" "$stage/package.tgz"
else
  name="copilot-sdk-$platform"
  curl --retry 3 --max-time 240 -fsSL --proto '=https' \
    "https://registry.npmjs.org/@microsoft/$name/-/$name-$version.tgz" -o "$stage/package.tgz"
fi
if [[ $(openssl dgst -sha512 -binary "$stage/package.tgz" | openssl base64 -A) != "$digest" ]]; then
  echo "Bad checksum for Copilot SDK $platform $version" >&2
  exit 1
fi
host=copilot-runtime
if [[ $platform == win32-* ]]; then host=copilot-runtime.exe; fi
prefix="package/prebuilds/$platform"
tar -xzf "$stage/package.tgz" -C "$stage" "$prefix/$host" "$prefix/runtime.node" "$prefix/Unicode.LICENSE.txt"
install -m 755 "$stage/$prefix/$host" "$stage/$prefix/runtime.node" "$dest/"
{
  echo "Microsoft Copilot SDK $version ($platform)"
  cat "$here/Resources/copilot/LICENSE"
  echo
  cat "$stage/$prefix/Unicode.LICENSE.txt"
} >"$resources/COPILOT_NOTICES.txt"
mv "$stage/package.tgz" "$archive"
