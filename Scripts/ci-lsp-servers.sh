#!/usr/bin/env bash
# Puts Node and the pinned Python and TypeScript language servers on PATH
# for tests/lsp_real.rs in CI: .berg-runner/ci.yaml runs it, with a
# cached folder for Node. Without them those tests skip, and CI never
# ran them. Node is checked against the release's own SHA-256; the
# servers come from the lockfile in tests/lsp-servers.
#
#   Scripts/ci-lsp-servers.sh /cache/node
set -euo pipefail

version=v26.14.0
case "$(uname -m)" in
x86_64) arch=x64 sum=9d71dc178e15eb59247e7acfc863b1ad501d0c8feffbec81ff775d43cfb0e8f1 ;;
aarch64) arch=arm64 sum=99064162db575e6a4cf77a6c34ea278b41d535808078766ec6ebd833915e872b ;;
*)
    echo "ci-lsp-servers: no Node for $(uname -m)" >&2
    exit 1
    ;;
esac

root=${1:?usage: ci-lsp-servers.sh FOLDER}
node=$root/node-$version-linux-$arch
if [[ ! -x $node/bin/node ]]; then
    mkdir -p "$root"
    tarball=$root/node-$version-linux-$arch.tar.xz
    curl -fsSL --retry 3 -o "$tarball" "https://nodejs.org/dist/$version/node-$version-linux-$arch.tar.xz"
    echo "$sum  $tarball" | sha256sum --check --quiet
    # A CI container has no capabilities, so tar must not try to chown.
    rm -rf "$node.part" && mkdir "$node.part"
    tar -xJf "$tarball" -C "$node.part" --strip-components 1 --no-same-owner
    rm "$tarball"
    mv "$node.part" "$node"
fi
export PATH=$node/bin:$PATH

servers=engine/crates/drift-kernel/tests/lsp-servers
npm ci --prefix "$servers" --ignore-scripts --no-audit --no-fund
"$servers/node_modules/.bin/pyright" --version
"$servers/node_modules/.bin/typescript-language-server" --version

if [[ -n ${GITHUB_PATH:-} ]]; then
    echo "$node/bin" >>"$GITHUB_PATH"
    echo "$PWD/$servers/node_modules/.bin" >>"$GITHUB_PATH"
fi
