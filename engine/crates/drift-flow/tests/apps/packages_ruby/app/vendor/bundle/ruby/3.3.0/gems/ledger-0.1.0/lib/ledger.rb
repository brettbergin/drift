# The folder opens a class of this name too: its own stands.
class Ledger
  def self.write(line)
    File.write("ledger.txt", line)
  end
end
