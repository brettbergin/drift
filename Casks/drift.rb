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
  version "0.1.114"
  sha256 "ae68c2b6d805db5316b0d01f099b0d6bffdab3895d69f717ceda794cf03029f8"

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
  depends_on arch: :arm64
  depends_on macos: :sonoma

  app "drift.app"
  # The `drift` command: open files, `drift check`, `drift gate`. The
  # app carries it (Scripts/bundle.sh), and it finds the app through
  # this link.
  binary "#{appdir}/drift.app/Contents/Resources/drift"

  zap trash: [
    "~/.config/drift",
    "~/Library/Application Support/drift",
    "~/Library/Caches/com.brettbergin.drift",
    "~/Library/HTTPStorages/com.brettbergin.drift",
    "~/Library/Preferences/com.brettbergin.drift.plist",
    "~/Library/Saved Application State/com.brettbergin.drift.savedState",
  ]
end
