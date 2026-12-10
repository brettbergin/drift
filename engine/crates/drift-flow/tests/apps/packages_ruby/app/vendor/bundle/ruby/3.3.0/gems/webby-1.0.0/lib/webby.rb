require "net/http"
require "webby/client"
require "webby/secure_client"

# An HTTP library the way one is written: a module that hands each
# verb to a client it makes.
module Webby
  VERSION = "1.0.0"

  def self.get(url, **options)
    Client.new(**options).get(url)
  end
end
