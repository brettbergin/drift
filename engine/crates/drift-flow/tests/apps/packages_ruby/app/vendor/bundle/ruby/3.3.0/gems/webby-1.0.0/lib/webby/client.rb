module Webby
  class Client
    def self.get(*args) = new.get(*args)

    def self.post(url, body)
      new.post(url, body)
    end

    def initialize(timeout: 5)
      @timeout = timeout
    end

    def get(url)
      @url = url
      perform
    end

    def perform
      request("GET", @url)
    end

    def post(url, body)
      request("POST", url, body)
    end

    private

    def request(verb, url, body = nil)
      uri = URI(url)
      Net::HTTP.start(uri.host, uri.port) do |http|
        http.send_request(verb, uri.path, body)
      end
    end
  end
end
