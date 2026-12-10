require "quickjson/quickjson"

# The methods are the C extension's; this is the one written in Ruby.
module QuickJson
  def self.pretty(object)
    object.inspect
  end
end
