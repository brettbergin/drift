# frozen_string_literal: true

# A gem that reads the environment for itself, and hands some of it out.
module Envpkg
  # A warning switch, as rubyzip's `RUBYZIP_V3_API_WARN`: the read is
  # only tested, in a `return`'s modifier.
  def self.warn_about(name)
    return unless ENV['ENVPKG_WARN']

    warn "#{name} is changing"
  end

  # Reaches the switch, and hands back something else.
  def self.render(text)
    warn_about('render')
    text.upcase
  end

  # A mode told by a switch, as labkit's `FIPS_MODE`: tested in a
  # `return`'s modifier, the value handed back is the literal.
  def self.strict?
    return false if %w[0 false no].include?(ENV['ENVPKG_STRICT'])

    true
  end

  # A getter that hands back what it read, with a `return`.
  def self.secret
    return ENV.fetch('ENVPKG_SECRET') if ENV.key?('ENVPKG_SECRET')

    nil
  end

  # A getter that hands back what it read, as its last value.
  def self.token
    ENV['ENVPKG_TOKEN']
  end

  # A getter whose last value takes a block, as octokit's
  # `ENV.fetch('OCTOKIT_WEB_ENDPOINT') { WEB_ENDPOINT }`.
  def self.endpoint
    ENV.fetch('ENVPKG_ENDPOINT') { 'https://example.com' }
  end

  # A settings object that keeps what it read in a member, which is
  # not what `initialize` ends with.
  class Settings
    def initialize
      @home = ENV['ENVPKG_HOME']
      @ready = true
    end
  end
end
