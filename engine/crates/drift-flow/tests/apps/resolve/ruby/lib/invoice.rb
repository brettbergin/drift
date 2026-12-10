# Another class whose name ends the same.
class Invoice
  def self.create(path)
    File.delete(path)
  end
end
