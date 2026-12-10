module Webby
  # What it does is what the class it is made from does.
  class SecureClient < Client
    def verify?
      true
    end
  end
end
