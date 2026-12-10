# Opens another gem's module to put one of its own in it.
module Toolkit
  module Extras
    def self.env_name
      ENV.fetch("APP_ENV", "development")
    end
  end
end
