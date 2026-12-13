#!/bin/bash
# Run on the Ubuntu release runners. Leave unrelated feeds and indexes
# alone. A failure fetching the selected Ubuntu indexes must stop the job.
set -euo pipefail
case ${1:-} in
  build) packages=(libgtk-4-dev libadwaita-1-dev dpkg-dev) ;;
  pages) packages=(apt-utils) ;;
  *) echo "usage: $0 build|pages" >&2; exit 2 ;;
esac

sources=/etc/apt/sources.list.d/ubuntu.sources
if [[ ! -s $sources ]]; then
  sources=/etc/apt/sources.list
  if ! grep -Eq '^deb[[:space:]]' "$sources"; then
    echo "No Ubuntu package sources on this runner" >&2
    exit 1
  fi
fi
options=(-o "Dir::Etc::sourcelist=$sources" -o Dir::Etc::sourceparts=-
         -o APT::Get::List-Cleanup=false -o Acquire::Retries=3)
apt-get "${options[@]}" -o APT::Update::Error-Mode=any update -q
apt-get "${options[@]}" install -y -q --no-install-recommends "${packages[@]}"
