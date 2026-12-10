# Pure: nothing outside the program, beside methods named like an
# HTTP library's.
module Tidy
  def self.squish(text)
    text.to_s.strip.gsub(/\s+/, " ")
  end

  class Box
    def initialize
      @items = {}
    end

    def get(key)
      @items[key]
    end

    def post(key, value)
      @items[key] = value
    end
  end
end
