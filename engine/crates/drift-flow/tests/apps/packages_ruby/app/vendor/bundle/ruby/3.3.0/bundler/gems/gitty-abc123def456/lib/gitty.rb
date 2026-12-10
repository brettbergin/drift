# Installed from git, where bundler puts such gems.
module Gitty
  def self.clone_repo(url)
    system("git", "clone", url)
  end
end
