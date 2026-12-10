# Read, never run. Ruby's own doors to the network, written after the
# requires that load them, and a gem that is in no table.
require "net/http"
require "open-uri"
require "socket"
require "resolv"
require "faraday"

def fetch(url)
  uri = URI(url)
  body = Net::HTTP.get(uri)
  response = Net::HTTP.get_response(uri)
  http = Net::HTTP.new(uri.host, uri.port)
  answer = http.request(Net::HTTP::Get.new(uri))
  page = URI.open(url).read
  [body, response, answer, page]
end

def probe(host)
  socket = TCPSocket.new(host, 80)
  other = ::TCPSocket.open(host, 443)
  address = Resolv.getaddress(host)
  server = TCPServer.new("127.0.0.1", 0)
  socket.write("ping")
  [socket, other, address, server]
end

def through_a_gem(url)
  first = Faraday.get(url)
  connection = Faraday.new(url: url)
  second = connection.get("/status")
  [first, second]
end
