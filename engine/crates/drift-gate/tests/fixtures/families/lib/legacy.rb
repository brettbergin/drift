# Written before the assertions: each a second way, accepted as debt.
require 'openssl'
require 'securerandom'
require 'net/http'

class Legacy
  def seal
    OpenSSL::Cipher.new('aes-256-gcm')
  end

  def digest(data)
    OpenSSL::Digest.new('SHA256').digest(data)
  end

  def nonce
    SecureRandom.hex(16)
  end

  def fetch(uri)
    Net::HTTP.get(uri)
  end

  def run(command)
    system(command)
  end
end
