module Forward
  class Session
    def fetch(key)
      File.read(path_for(key))
    end

    def store(key, value)
      File.write(path_for(key), value)
    end

    def path_for(key) = "/tmp/#{key}"
  end
end
