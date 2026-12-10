# Two gems open one module, and neither is the file of its name.
module Shared
  def self.run(command)
    system(command)
  end
end
