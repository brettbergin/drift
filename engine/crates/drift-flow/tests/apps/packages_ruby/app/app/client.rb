require "json"
require "net/http"

module Shop
  class Client
    def sync(url)
      page = Webby::Client.get(url)
      Webby.get(url)
      Webby::Client.new(timeout: 1)
      Webby::SecureClient.new
      page
    end

    def stored(key)
      Forward.fetch(key)
      Forward.store(key, "1")
    end

    def relayed(url)
      [Relay.ping(url), Relay.label(url), Relay::Pinger.fetch(url)]
    end

    def settings
      [Toolkit.now, Toolkit::Extras.env_name]
    end

    def shared
      Shared.run("ls")
    end

    def tidy(text)
      box = Tidy::Box.new
      [Tidy.squish(text), box]
    end

    def native(object)
      [QuickJson.dump(object), QuickJson.pretty(object)]
    end

    def own(line)
      [Ledger.write(line), Inhouse.stamp]
    end

    def elsewhere(url)
      [Ghost.haunt(url), Gitty.clone_repo(url), JSON.parse("{}"), Net::HTTP.get(URI(url))]
    end
  end
end
