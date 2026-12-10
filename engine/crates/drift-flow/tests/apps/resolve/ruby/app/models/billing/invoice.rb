module Billing
  class Invoice
    # The class's own, by `def self.`.
    def self.create(path)
      File.write(path, "")
    end

    # Its values': `Billing::Invoice.save` is not this.
    def save(path)
      File.write(path, "saved")
    end

    class << self
      # The class's own, by `class << self`.
      def find(path)
        File.read(path)
      end
    end
  end
end
