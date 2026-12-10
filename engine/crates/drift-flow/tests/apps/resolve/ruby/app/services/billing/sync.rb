module Billing
  class Sync
    # A constant is looked for from where the call is written outward:
    # this is Billing::Invoice.
    def run
      Invoice.create("a")
    end

    # And this the one at the top.
    def top
      ::Invoice.create("a")
    end
  end
end
