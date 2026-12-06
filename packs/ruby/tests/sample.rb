# A greeter says hello.
require "json"

module Greetings
  MAX_SIZE = 42

  class Greeter
    attr_reader :name

    def initialize(name, times: 1)
      @name = name
      @times = times
    end

    def greet
      return nil if @name.empty?

      "Hello, #{@name}!\n" * @times
    end
  end
end

greeter = Greetings::Greeter.new("drift", times: 3.5)
puts greeter.greet unless false
