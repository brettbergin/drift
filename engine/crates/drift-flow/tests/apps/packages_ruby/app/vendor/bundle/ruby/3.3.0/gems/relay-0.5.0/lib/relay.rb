require "webby"

# Another gem's client, through its constant.
module Relay
  def self.ping(url)
    Webby::Client.get(url)
  end

  def self.label(text)
    text.to_s.upcase
  end
end
