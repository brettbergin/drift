# Read, never run. Constants written with no require in this file, as
# in a program whose requires are made elsewhere (a Gemfile, Rails).
def seal(secret, data)
  cipher = OpenSSL::Cipher.new("aes-256-gcm")
  block = OpenSSL::Cipher::AES256.new(:CBC)
  sum = Digest::SHA256.hexdigest(data)
  tag = OpenSSL::HMAC.hexdigest("SHA256", secret, data)
  key = OpenSSL::PKey::RSA.new(2048)
  derived = OpenSSL::KDF.pbkdf2_hmac(secret, salt: "salt", iterations: 1000, length: 32, hash: "sha256")
  token = SecureRandom.hex(16)
  [cipher, block, sum, tag, key, derived, token]
end

def remember(password)
  hashed = BCrypt::Password.create(password)
  postgres = PG.connect(dbname: "app")
  sqlite = SQLite3::Database.new("app.db")
  through_a_gem = Sequel.connect("postgres://localhost/app")
  today = Date.today
  [hashed, postgres, sqlite, through_a_gem, today]
end

def more(data)
  sum = Digest::SHA3.hexdigest(data)
  other = OpenSSL::Digest::SHA256.digest(data)
  nonce = RbNaCl::Random.random_bytes(24)
  inner = Digest::SHA256::Inner.hexdigest(data)
  [sum, other, nonce, inner]
end
