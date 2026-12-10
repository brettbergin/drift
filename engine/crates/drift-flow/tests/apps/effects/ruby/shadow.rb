# Read, never run. A class with an `open` and a `system` of its own,
# and a module with a `Random` of its own.
class Shell
  def initialize
    @ran = []
  end

  def system(command)
    @ran << command
  end

  def open(path)
    @ran << path
  end

  def build
    system("make")
    open("build.log")
    Kernel.system("make", "install")
  end
end

shell = Shell.new
shell.system("ls")
shell.open("out.log")

module Billing
  class Random
    def self.rand(limit)
      limit - 1
    end
  end

  def self.pick
    Random.rand(6)
  end

  def self.really
    ::Random.rand(6)
  end
end
