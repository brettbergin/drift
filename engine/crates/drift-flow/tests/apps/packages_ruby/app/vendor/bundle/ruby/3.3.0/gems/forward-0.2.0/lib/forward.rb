require "forwardable"
require "forward/session"

# Its module's methods are handed on to a session it keeps.
module Forward
  class << self
    extend Forwardable
    def_delegators :session, :fetch, :store

    def session
      @session ||= Session.new
    end
  end
end
