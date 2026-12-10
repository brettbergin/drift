# Read, never run. The environment: any mention of ENV reads it.
port = ENV["PORT"]
key = ENV.fetch("API_KEY")
debug = ENV.key?("DEBUG")
home = ENV.fetch("HOME") { "/" }
ENV.store("MODE", "test")
environment = "ENV"
env = { port: port, key: key, debug: debug, home: home }
env.fetch(:port)
ENV["MODE"] = "test"
ENV["PATH"] += ":/opt/bin"
