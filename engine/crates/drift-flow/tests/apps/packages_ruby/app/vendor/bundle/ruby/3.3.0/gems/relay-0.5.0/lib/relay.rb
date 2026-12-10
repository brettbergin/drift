require "webby"

# Another gem's client, through its constant.
module Relay
  def self.ping(url)
    Webby::Client.get(url)
  end

  def self.label(text)
    text.to_s.upcase
  end

  # Made from another gem's class, and handing on to it.
  class Pinger < Webby::Client
    def self.fetch(url) = new.get(url)

    def get(url)
      super
    end
  end
end
