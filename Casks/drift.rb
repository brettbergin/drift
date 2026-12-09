# drift from Homebrew (docs/releasing.md, Homebrew): the notarized disk
# image of a release, as a cask.
#
#   brew tap brettbergin/drift https://github.com/brettbergin/drift
#   brew install --cask brettbergin/drift/drift
#
# The version and sha256 lines are written by Scripts/cask.sh, which the
# workflow .github/workflows/cask.yml runs when a release is published.
# Do not change them by hand. Nothing else here names this repository's
# layout: in a tap of its own this file is Casks/drift.rb as it is.
cask "drift" do
  version "0.1.48"
  sha256 "05a04ed9be43be8ac120c356c8e1b6962ac9841224a6ea107e3531fce8780998"

  url "https://github.com/brettbergin/drift/releases/download/v#{version}/drift-#{version}.dmg"
  name "drift"
  desc "Code editor that follows where data goes"
  homepage "https://github.com/brettbergin/drift"

  livecheck do
    url :url
    strategy :github_latest
  end

  # drift updates itself (drift > Check for Updates): brew upgrade leaves
  # it alone unless told --greedy.
  auto_updates true
  depends_on macos: ">= :sonoma"
  depends_on arch: :arm64

  app "drift.app"
  # TODO(A6, Mac half): the `drift` command. The app carries drift-check
  # (Contents/Helpers) but not the launcher that runs it: Scripts/drift
  # is installed by `make install` alone, so a drift from Homebrew has
  # no `drift check` or `drift gate` to type. Once Scripts/bundle.sh
  # puts the launcher in the bundle, name it here, e.g.:
  # binary "#{appdir}/drift.app/Contents/Resources/drift"

  zap trash: [
    "~/.config/drift",
    "~/Library/Application Support/drift",
    "~/Library/Caches/com.brettbergin.drift",
    "~/Library/HTTPStorages/com.brettbergin.drift",
    "~/Library/Preferences/com.brettbergin.drift.plist",
    "~/Library/Saved Application State/com.brettbergin.drift.savedState",
  ]
end
