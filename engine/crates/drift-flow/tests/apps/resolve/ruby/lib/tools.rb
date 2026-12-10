# A module whose methods are its own too.
module Tools
  extend self

  def wipe(path)
    File.delete(path)
  end
end

module Util
  module_function

  def read(path)
    File.read(path)
  end
end
