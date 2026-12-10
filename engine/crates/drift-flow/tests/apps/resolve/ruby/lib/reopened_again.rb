# The same class opened again, with the same method: which is the one
# a program gets is decided by what it loads last.
class Report
  def self.build(path)
    File.read(path)
  end
end
