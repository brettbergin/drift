//! Only Here: a requirement that the calls of a mark are made only in
//! the places it lists. Each call outside them breaks it, at the call,
//! whatever reaches it: it is about where calls are, not about paths.

mod common;

use common::{PYTHON, read_with, reader};
use drift_flow::{Bounds, Breaks, Catalog, Catalogs, File, Project, Reader, Requirement, check};

/// The test catalog, with a mark of a cipher.
fn catalog() -> String {
    format!(
        "{PYTHON}{}",
        r#"
[[mark]]
name = "Cipher"
kind = "cipher"
symbols = ["Fernet", "AES.new"]
"#
    )
}

fn files(sources: &[(&str, &str)]) -> Vec<File> {
    let reader = reader("python", &catalog());
    sources
        .iter()
        .map(|(path, source)| File {
            path: (*path).to_string(),
            family: "python".to_string(),
            facts: read_with(&reader, "python", source),
        })
        .collect()
}

fn only(calls: &str, only_in: &[&str]) -> Requirement {
    Requirement {
        name: "One way to encrypt".to_string(),
        calls: Some(calls.to_string()),
        only_in: only_in.iter().map(|place| (*place).to_string()).collect(),
        ..Requirement::default()
    }
}

/// What breaks `requirement` in `sources`: each as its file, its line
/// from 1, and what is said there.
fn broken(sources: &[(&str, &str)], requirement: &Requirement) -> Vec<String> {
    check(
        &files(sources),
        std::slice::from_ref(requirement),
        &Bounds::default(),
        &[],
    )
    .broken
    .iter()
    .map(|broken| {
        let (file, at) = broken.at();
        format!("{file}:{} {}", at.line + 1, broken.said())
    })
    .collect()
}

const CRYPTO: &str = "\
from cryptography.fernet import Fernet

def encrypt(key, data):
    return Fernet(key).encrypt(data)

class Vault:
    def seal(self, key, data):
        return AES.new(key).encrypt(data)

    def other(self, key):
        return AES.new(key)
";

const BILLING: &str = "\
def export(key, rows):
    # A fifth way to encrypt.
    sealed = Fernet(key).encrypt(rows)
    return sealed
";

#[test]
fn a_call_outside_the_places_listed_breaks_it_at_the_call() {
    assert_eq!(
        broken(
            &[
                ("app/security/crypto.py", CRYPTO),
                ("app/billing/export.py", BILLING)
            ],
            &only("cipher", &["app/security/crypto.py"])
        ),
        [
            "app/billing/export.py:3 One way to encrypt: Fernet is called here, outside \
          app/security/crypto.py"
        ]
    );
}

#[test]
fn what_it_says_is_its_message_if_it_has_one() {
    let requirement = Requirement {
        message: Some("encrypt with app.security.crypto.encrypt".to_string()),
        ..only("Cipher", &["app/security/crypto.py"])
    };
    assert_eq!(
        broken(&[("app/billing/export.py", BILLING)], &requirement),
        ["app/billing/export.py:3 One way to encrypt: encrypt with app.security.crypto.encrypt"]
    );
}

#[test]
fn a_call_where_it_may_be_is_fine() {
    assert!(
        broken(
            &[("app/security/crypto.py", CRYPTO)],
            &only("cipher", &["app/security/crypto.py"])
        )
        .is_empty()
    );
    // A folder names all that is in it, and a glob what it matches.
    assert!(
        broken(
            &[("app/security/crypto.py", CRYPTO)],
            &only("cipher", &["app/security"])
        )
        .is_empty()
    );
    assert!(
        broken(
            &[
                ("app/security/crypto.py", CRYPTO),
                ("app/billing/export.py", BILLING)
            ],
            &only("*", &["app/**/*.py"])
        )
        .is_empty()
    );
    assert_eq!(
        broken(
            &[
                ("app/security/crypto.py", CRYPTO),
                ("app/billing/export.py", BILLING)
            ],
            &only("cipher", &["app/*/crypto.py"])
        )
        .len(),
        1
    );
}

#[test]
fn a_function_named_is_a_place_and_the_rest_of_its_file_is_not() {
    let broken = broken(
        &[("app/security/crypto.py", CRYPTO)],
        &only(
            "cipher",
            &[
                "app/security/crypto.py::encrypt",
                "app/**/crypto.py::Vault.seal",
            ],
        ),
    );
    assert_eq!(
        broken,
        [
            "app/security/crypto.py:11 One way to encrypt: AES.new is called here, outside \
          app/security/crypto.py::encrypt and app/**/crypto.py::Vault.seal"
        ]
    );
    // A method is known by what it is written in: another class's
    // `seal` is not this one.
    assert_eq!(
        self::broken(
            &[("app/security/crypto.py", CRYPTO)],
            &only("cipher", &["app/security/crypto.py::Safe.seal"]),
        )
        .len(),
        3
    );
    assert_eq!(
        self::broken(
            &[("app/security/crypto.py", CRYPTO)],
            &only("cipher", &["app/security/crypto.py::seal"]),
        )
        .len(),
        2
    );
}

#[test]
fn a_break_is_known_by_its_fingerprint_while_lines_move() {
    let fingerprints = |billing: &str| -> Vec<String> {
        check(
            &files(&[("app/billing/export.py", billing)]),
            &[only("cipher", &["app/security/crypto.py"])],
            &Bounds::default(),
            &[],
        )
        .broken
        .into_iter()
        .map(|broken| broken.fingerprint)
        .collect()
    };
    let before = fingerprints(BILLING);
    let moved = fingerprints(&format!("import os\n\n\n{BILLING}"));
    assert_eq!(before.len(), 1);
    assert_eq!(before, moved);
    assert_eq!(before[0].len(), 16);
    // Another function is another break.
    let renamed = fingerprints(&BILLING.replace("def export", "def export_all"));
    assert_ne!(before, renamed);
    // Two calls in one function are two breaks, each its own.
    let twice = fingerprints(&BILLING.replace(
        "    return sealed",
        "    again = Fernet(key).encrypt(rows)\n    return sealed",
    ));
    assert_eq!(twice.len(), 2);
    assert_ne!(twice[0], twice[1]);
    assert_eq!(twice[0], before[0]);
}

#[test]
fn a_path_break_has_a_fingerprint_of_the_requirement_and_the_path() {
    let app = "\
def search():
    q = request.args.get('q')
    cursor.execute(q)
";
    let requirement = |name: &str| Requirement {
        name: name.to_string(),
        from: "request".to_string(),
        to: "sql".to_string(),
        ..Requirement::default()
    };
    let found = check(
        &files(&[("app.py", app)]),
        &[requirement("one"), requirement("two")],
        &Bounds::default(),
        &[],
    );
    assert_eq!(found.broken.len(), 2);
    assert!(matches!(found.broken[0].breaks, Breaks::Path(_)));
    assert_ne!(found.broken[0].fingerprint, found.broken[1].fingerprint);
    let moved = check(
        &files(&[("app.py", &format!("\n\n{app}"))]),
        &[requirement("one")],
        &Bounds::default(),
        &[],
    );
    assert_eq!(moved.broken[0].fingerprint, found.broken[0].fingerprint);
}

#[test]
fn it_is_read_from_a_folders_file() {
    let project = Project::parse(
        r#"
[[require]]
name = "One way to encrypt"
calls = "cipher"
only_in = ["app/security/crypto.py", "app/legacy.py::seal"]
message = "use app.security.crypto"
"#,
    )
    .expect("it reads");
    assert_eq!(
        project.requirements(),
        [Requirement {
            name: "One way to encrypt".to_string(),
            message: Some("use app.security.crypto".to_string()),
            calls: Some("cipher".to_string()),
            only_in: vec![
                "app/security/crypto.py".to_string(),
                "app/legacy.py::seal".to_string()
            ],
            ..Requirement::default()
        }]
    );
}

#[test]
fn what_cannot_mean_anything_is_refused() {
    let wrong = |body: &str| {
        Project::parse(&format!("[[require]]\nname = \"r\"\n{body}")).expect_err("it is refused")
    };
    let said = wrong("calls = \"cipher\"\nonly_in = [\"a.py\"]\nfrom = \"request\"");
    assert!(said.contains("calls") && said.contains("from"), "{said}");
    let said = wrong("calls = \"cipher\"\nonly_in = [\"a.py\"]\nthrough = \"auth\"");
    assert!(said.contains("goes alone"), "{said}");
    let said = wrong("calls = \"cipher\"\nonly_in = []");
    assert!(said.contains("only_in"), "{said}");
    let said = wrong("calls = \"cipher\"");
    assert!(said.contains("only_in"), "{said}");
    let said = wrong("calls = \"\"\nonly_in = [\"a.py\"]");
    assert!(said.contains("empty"), "{said}");
    let said = wrong("calls = \"cipher\"\nonly_in = [\"a.py::\"]");
    assert!(said.contains("names no place"), "{said}");
    let said = wrong("from = \"request\"\nto = \"sql\"\nonly_in = [\"a.py\"]");
    assert!(said.contains("only_in and no calls"), "{said}");
    let said = wrong("calls = \"cipher\"\nonly_in = [\"a.py\"]\nby = \"value\"");
    assert!(said.contains("goes alone"), "{said}");
    // No `from` at all is every call of the sink; one written empty is
    // a slip, and so is no sink.
    let said = wrong("from = \"\"\nto = \"sql\"");
    assert!(said.contains("no source"), "{said}");
    let said = wrong("from = \"request\"");
    assert!(said.contains("no sink"), "{said}");
}

#[test]
fn calls_of_what_no_mark_is_is_said() {
    let catalog = Catalog::parse(&catalog()).expect("it reads");
    assert!(only("cipher", &["a.py"]).unknown(&[&catalog]).is_empty());
    assert!(only("Cipher", &["a.py"]).unknown(&[&catalog]).is_empty());
    let said = only("cypher", &["a.py"]).unknown(&[&catalog]);
    assert_eq!(said.len(), 1);
    assert!(said[0].contains("\"cypher\"") && said[0].contains("no mark"));
}

/// The families each pack ships: a call that is one, as the rule's
/// name and the line from 1, and a lookalike that is not.
fn families_in(pack: &str, source: &str) -> Vec<(String, u32)> {
    let languages = common::languages();
    let (catalogs, problems) = Catalogs::load(languages.packs());
    assert!(problems.is_empty(), "{problems:?}");
    let catalog = catalogs.get(pack).expect("the pack has a catalog").clone();
    let mut languages = common::languages();
    let loaded = languages.get(pack).expect("the pack loads");
    let (reader, problems) = Reader::new(&loaded, &catalog);
    assert!(problems.is_empty(), "{problems:?}");
    read_with(&reader, pack, source)
        .marks
        .iter()
        .map(|site| (site.kind.clone(), site.at.line + 1))
        .collect()
}

/// Each line of `source` that ends with `# kind` or `// kind` is to be
/// found as that family, and every other line is to be found as none.
fn holds(pack: &str, source: &str, comment: &str) {
    let wanted: Vec<(String, u32)> = source
        .lines()
        .enumerate()
        .filter_map(|(at, line)| {
            let (_, kind) = line.rsplit_once(comment)?;
            let kind = kind.trim();
            (!kind.is_empty() && !kind.contains(' '))
                .then(|| (kind.to_string(), u32::try_from(at).unwrap_or(0) + 1))
        })
        .collect();
    let mut found = families_in(pack, source);
    found.sort_by_key(|(kind, line)| (*line, kind.clone()));
    assert_eq!(found, wanted, "{pack}");
}

#[test]
fn the_python_families_find_the_libraries_and_not_lookalikes() {
    holds(
        "python",
        "\
def f(key, data, pw, url, cmd, blob):
    Fernet(key) # cipher
    AES.new(key, AES.MODE_GCM) # cipher
    AESGCM(key) # cipher
    nacl.secret.SecretBox(key) # cipher
    bcrypt.hashpw(pw, salt) # password-hash
    hashlib.pbkdf2_hmac('sha256', pw, salt, 1000) # password-hash
    generate_password_hash(pw) # password-hash
    PasswordHasher() # password-hash
    hashlib.sha256(data) # hash
    hashlib.md5(data).hexdigest() # hash
    hashlib.new('sha1', data) # hash
    hashlib.blake2b(data) # hash
    hmac.new(key, data, 'sha256') # hash
    hmac.digest(key, data, 'sha256') # hash
    jwt.encode(claims, key) # token
    jwt.decode(token, key) # token
    URLSafeTimedSerializer(key) # token
    secrets.token_hex(16) # random
    os.urandom(16) # random
    random.randint(1, 6) # random
    sqlite3.connect(path) # sql-connect
    create_engine(url) # sql-connect
    psycopg2.connect(url) # sql-connect
    requests.get(url) # http-client
    httpx.AsyncClient() # http-client
    urllib.request.urlopen(url) # http-client
    aiohttp.ClientSession() # http-client
    subprocess.run(cmd) # subprocess
    os.system(cmd) # subprocess
    os.popen(cmd) # subprocess
    pickle.loads(blob) # deserialize
    yaml.load(blob) # deserialize
    marshal.loads(blob) # deserialize
    my_obj.encrypt(data)
    self.cipher.encrypt(data)
    encrypt(data)
    hash_password(pw)
    token.encode()
    random_name()
    connect(url)
    db.connect()
    session.get(url)
    get(url)
    run(cmd)
    json.loads(blob)
    yaml.safe_load(blob)
    sha256(data)
    md5(data)
    digest(key, data)
    self.hasher.sha256(data)
    hmac.compare_digest(a, b)
    hash(data)
    zlib.crc32(data)
",
        "#",
    );
}

#[test]
fn the_javascript_families_find_the_libraries_and_not_lookalikes() {
    let source = "\
function f(key, iv, pw, url, cmd, blob) {
  crypto.createCipheriv('aes-256-gcm', key, iv); // cipher
  CryptoJS.AES.encrypt(data, key); // cipher
  crypto.subtle.encrypt(alg, key, data); // cipher
  bcrypt.hash(pw, 10); // password-hash
  crypto.scryptSync(pw, salt, 64); // password-hash
  argon2.hash(pw); // password-hash
  crypto.createHash('sha256').update(blob).digest('hex'); // hash
  crypto.createHmac('sha256', key); // hash
  crypto.subtle.digest('SHA-256', blob); // hash
  CryptoJS.SHA256(blob); // hash
  jwt.sign(claims, key); // token
  jwt.verify(token, key); // token
  crypto.randomBytes(16); // random
  Math.random(); // random
  mysql.createConnection(opts); // sql-connect
  new pg.Pool(opts); // sql-connect
  new Sequelize(url); // sql-connect
  axios.get(url); // http-client
  fetch(url); // http-client
  https.request(url); // http-client
  child_process.exec(cmd); // subprocess
  execSync(cmd); // subprocess
  serialize.unserialize(blob); // deserialize
  myObj.encrypt(data);
  this.cipher.encrypt(data);
  user.hash();
  token.sign();
  db.connect();
  api.get(url);
  regex.exec(text);
  JSON.parse(blob);
  random();
  createHash('sha256');
  createHmac('sha256', key);
  hasher.createHash('sha256');
  store.hash(key);
  sum.digest('hex');
}
";
    holds("javascript", source, "//");
    holds("typescript", source, "//");
    holds("tsx", source, "//");
}

#[test]
fn the_go_families_find_the_libraries_and_not_lookalikes() {
    holds(
        "go",
        "\
package main

func f(key []byte, pw []byte, url string) {
	aes.NewCipher(key) // cipher
	cipher.NewGCM(block) // cipher
	chacha20poly1305.New(key) // cipher
	bcrypt.GenerateFromPassword(pw, 10) // password-hash
	argon2.IDKey(pw, salt, 1, 64, 4, 32) // password-hash
	md5.Sum(data) // hash
	md5.New() // hash
	sha1.New() // hash
	sha256.Sum256(data) // hash
	sha256.New() // hash
	sha512.Sum512(data) // hash
	hmac.New(sha256.New, key) // hash
	jwt.NewWithClaims(method, claims) // token
	jwt.Parse(token, keyFunc) // token
	rand.Read(buf) // random
	rand.Intn(6) // random
	sql.Open(\"postgres\", url) // sql-connect
	pgxpool.New(ctx, url) // sql-connect
	http.Get(url) // http-client
	http.NewRequest(\"GET\", url, nil) // http-client
	exec.Command(\"ls\") // subprocess
	v.Encrypt(data)
	s.Seal(data)
	user.Hash()
	db.Open()
	client.Get(url)
	cmd.Run()
	strings.NewReader(url)
	h.Sum(nil)
	hasher.New()
	fnv.New32a()
	hmac.Equal(a, b)
	checksum.Sum256(data)
}
",
        "//",
    );
}

#[test]
fn the_rust_families_find_the_libraries_and_not_lookalikes() {
    holds(
        "rust",
        "\
fn f() {
    Aes256Gcm::new(&key); // cipher
    aead::UnboundKey::new(&aead::AES_256_GCM, &key); // cipher
    Cipher::aes_256_cbc(); // cipher
    bcrypt::hash(pw, 12); // password-hash
    Argon2::default(); // password-hash
    Sha256::new(); // hash
    Sha256::digest(&data); // hash
    sha2::Sha512::digest(&data); // hash
    Md5::new(); // hash
    Hmac::<Sha256>::new_from_slice(&key); // hash
    ring::digest::digest(&ring::digest::SHA256, &data); // hash
    jsonwebtoken::encode(&header, &claims, &key); // token
    jsonwebtoken::decode::<Claims>(&token, &key, &validation); // token
    rand::thread_rng(); // random
    OsRng.fill_bytes(&mut buf); // random
    rusqlite::Connection::open(path); // sql-connect
    PgPool::connect(url); // sql-connect
    reqwest::get(url); // http-client
    reqwest::Client::new(); // http-client
    std::process::Command::new(\"ls\"); // subprocess
    Command::new(\"ls\").arg(\"-l\").output(); // subprocess
    Command::new(\"app\").arg(arg).get_matches();
    vault.encrypt(&data);
    user.hash();
    token.encode();
    db.connect();
    client.get(url);
    Client::new();
    rng.gen::<u8>();
    hasher.update(&data);
    hasher.finalize();
    DefaultHasher::new();
    HmacSha256::new_from_slice(&key);
    map.hash(&mut state);
    Digest::new();
}
",
        "//",
    );
}

#[test]
fn the_ruby_families_find_the_libraries_and_not_lookalikes() {
    holds(
        "ruby",
        "\
def f(key, pw, url, cmd, blob)
  OpenSSL::Cipher.new('aes-256-gcm') # cipher
  OpenSSL::Cipher::AES.new(256, :GCM) # cipher
  BCrypt::Password.create(pw) # password-hash
  Digest::MD5.hexdigest(blob) # hash
  Digest::SHA1.digest(blob) # hash
  Digest::SHA256.new # hash
  Digest::SHA256.hexdigest(blob) # hash
  OpenSSL::HMAC.hexdigest('SHA256', key, blob) # hash
  OpenSSL::Digest.new('SHA256') # hash
  JWT.encode(payload, key) # token
  JWT.decode(token, key) # token
  SecureRandom.hex(16) # random
  rand(6) # random
  PG.connect(url) # sql-connect
  SQLite3::Database.new(path) # sql-connect
  Net::HTTP.get(URI(url)) # http-client
  Faraday.new(url) # http-client
  system(cmd) # subprocess
  `ls` # subprocess
  Open3.capture3(cmd) # subprocess
  Marshal.load(blob) # deserialize
  YAML.load(blob) # deserialize
  my_obj.encrypt(data)
  user.password.create(pw)
  token.encode
  conn.connect(url)
  client.get(url)
  obj.system(cmd)
  JSON.parse(blob)
  YAML.safe_load(blob)
  blob.hash
  sum.hexdigest
  Digest::MD5.name
  My::Digest.hexdigest(blob)
  OpenSSL::HMAC
end
",
        "#",
    );
}

#[test]
fn a_ruby_library_named_from_the_top_is_the_library() {
    // `::OpenSSL::Digest` is `OpenSSL::Digest` said from the top; a
    // name that only ends as a library's does is another's.
    holds(
        "ruby",
        "\
def f(key, pw, url, cmd, blob)
  ::OpenSSL::Cipher.new('aes-256-gcm') # cipher
  ::Lockbox.new(key: key) # cipher
  ::BCrypt::Password.new(pw) # password-hash
  ::OpenSSL::Digest::SHA256.hexdigest(blob) # hash
  ::OpenSSL::Digest.new('SHA256') # hash
  ::OpenSSL::HMAC.hexdigest('SHA256', key, blob) # hash
  ::Digest::MD5.file(path) # hash
  ::SecureRandom.hex(16) # random
  ::Kernel.rand(6) # random
  ::ActiveRecord::Base.establish_connection(url) # sql-connect
  ::Net::HTTP.start(host) # http-client
  ::Faraday.new(url) # http-client
  ::Open3.capture3(cmd) # subprocess
  ::Process.spawn(cmd) # subprocess
  ::Marshal.load(blob) # deserialize
  ::YAML.load(blob) # deserialize
  My::OpenSSL::Cipher.new('aes-256-gcm')
  Vault::Lockbox.new(key: key)
  Authn::TokenField::Digest.new(model)
  App::SecureRandom.hex(16)
  Clients::Faraday.new(url)
  Jobs::Open3.capture3(cmd)
  Store::Marshal.load(blob)
  ::Process.pid
end
",
        "#",
    );
}

#[test]
fn the_ruby_ciphers_real_code_used_are_found_and_not_lookalikes() {
    // What GitLab encrypts with (docs/assertions-proof.md, Ruby
    // again): the encryptor gem, Rails' own encryption, Lockbox.
    holds(
        "ruby",
        "\
def f(key, iv, value, cipher)
  Encryptor.encrypt(value: value, key: key, iv: iv) # cipher
  Encryptor.decrypt(value: value, key: key, iv: iv) # cipher
  ::Encryptor.encrypt(value, key: key) # cipher
  ActiveSupport::MessageEncryptor.new(key, cipher: cipher) # cipher
  ActiveSupport::EncryptedFile.new(content_path: path, key_path: key) # cipher
  ActiveRecord::Encryption.encryptor # cipher
  ActiveRecord::Encryption::Encryptor.new # cipher
  Lockbox.new(key: key, encode: false) # cipher
  RbNaCl::SecretBox.new(key) # cipher
  RbNaCl::SimpleBox.from_secret_key(key)
  Devise::Encryptor.digest(User, value) # password-hash
  Gitlab::Encryptor.encrypt(value)
  My::Encryptor.decrypt(value)
  encryptor.encrypt(value)
  @encryptor.decrypt(value)
  Encryptor.default_options
  Encryptor.new(key)
  ActiveSupport::MessageEncryptor.key_len(cipher)
  ActiveSupport::MessageEncryptor::NullSerializer
  ActiveRecord::Encryption.config
  ActiveRecord::Encryption::Key.new(key)
  OpenSSL::Cipher::CipherError.new('bad decrypt')
  Lockbox.master_key
  Lockbox::DecryptionError.new
end
",
        "#",
    );
}

#[test]
fn a_ruby_model_that_declares_an_encrypted_attribute_calls_a_cipher() {
    // `attr_encrypted :name`, `encrypts :name`, `has_encrypted :name`:
    // only as a class says them of itself, a symbol first.
    holds(
        "ruby",
        "\
class RemoteMirror < ApplicationRecord
  include Gitlab::EncryptedAttribute

  attr_encrypted :credentials, # cipher
    key: :db_key_base,
    mode: :per_attribute_iv
  attr_encrypted(:token, key: :db_key_base) # cipher
  encrypts :api_key # cipher
  encrypts :password, :content_key, deterministic: true # cipher
  has_encrypted :email # cipher
  has_secure_password # password-hash
  has_secure_password :recovery_password, validations: false # password-hash
  validates :url, presence: true
  attr_accessor :encrypts
  encrypts
  encrypts column_name
  attr_encrypted attribute, *options
  self.encrypts :api_key
  Other.attr_encrypted :token

  def rotate(value)
    encrypts(value)
    encrypts :value
    attr_encrypted :token, key: :other
    has_encrypted :email
    has_secure_password
    helper.encrypts(:value)
  end

  def self.migrate(attribute, tmp_column_name)
    attr_encrypted attribute, key: :db_key_base
    encrypts tmp_column_name
    encrypts :literal
  end

  scope :sealed, -> { encrypts :nothing }
end

module HasVariable
  extend ActiveSupport::Concern

  included do
    attr_encrypted :value, # cipher
      mode: :per_attribute_iv_and_salt,
      key: :db_key_base
    encrypts :secret_value # cipher
    has_secure_password # password-hash
    encrypts name
  end

  class_methods do
    encrypts :not_in_a_class
  end

  each_setting do
    encrypts :not_a_class_either
  end

  encrypts :in_a_module_and_no_class

  def encrypts(value)
    cipher.update(value)
  end
end

encrypts :at_the_top_of_a_file
attr_encrypted :at_the_top_too

def encrypts(value)
  value
end
",
        "#",
    );
}

#[test]
fn the_ruby_libraries_two_rails_apps_used_are_found_and_not_lookalikes() {
    // GitLab and Discourse, read for what the pack missed: Devise's
    // password hashing, Oj where it makes objects, a YAML stream, and
    // the clients the pack did not name.
    holds(
        "ruby",
        "\
def f(pw, kept, url, blob, key, claims, seed)
  Devise::Encryptor.digest(User, pw) # password-hash
  Devise::Encryptor.compare(User, kept, pw) # password-hash
  Devise::Pbkdf2Encryptable::Encryptors::Pbkdf2Sha512.digest(pw, 20_000, salt) # password-hash
  Devise::Pbkdf2Encryptable::Encryptors::Pbkdf2Sha512.compare(kept, pw) # password-hash
  BCrypt::Engine.hash_secret(pw, salt) # password-hash
  ActiveSupport::Digest.hexdigest(blob) # hash
  JSON::JWT.decode(blob, key) # token
  JOSE::JWT.sign(key, header, claims) # token
  ActiveSupport::MessageVerifier.new(key) # token
  Random.random_bytes(8) # random
  OpenSSL::Random.random_bytes(32) # random
  Random.new_seed # random
  Random.new(seed) # random
  Trilogy.new(host: url) # sql-connect
  Typhoeus.get(url) # http-client
  Typhoeus::Request.new(url) # http-client
  RestClient::Request.execute(method: :get, url: url) # http-client
  HTTPClient.new # http-client
  OpenURI.open_uri(url) # http-client
  Oj.load(blob) # deserialize
  Oj.load_file(path, symbol_keys: true) # deserialize
  Oj.object_load(blob) # deserialize
  YAML.load_stream(blob) # deserialize
  Oj.load(blob, mode: :strict)
  Oj.load(blob, mode: :rails, symbol_keys: true)
  Oj.load(blob, :mode => :compat)
  Oj.safe_load(blob)
  Oj.dump(blob)
  Oj.sc_parse(handler, blob)
  MultiJson.load(blob)
  JSON.parse(blob)
  YAML.safe_load_file(path)
  Devise::Encryptor.name
  Devise::Pbkdf2Encryptable::Encryptors::Pbkdf2Sha512.split_digest(kept)
  Pbkdf2.hash_password(pw, salt, 600_000)
  Devise.friendly_token
  BCrypt::Engine.cost
  ActiveSupport::Digest.hash_digest_class
  Digest::UUID.uuid_v5(namespace, blob)
  JWT::JWK.new(key)
  JSON::JWK.new(key)
  JSONWebToken::HMACToken.new(key)
  ActiveSupport::MessageVerifier::InvalidSignature
  Random.new_seed_for(seed)
  OpenSSL::Random.status?
  Process.fork
  Process.pid
  Kernel.format('%d', 1)
  Kernel.sleep(1)
  Typhoeus::Config.verbose
  Gitlab::HTTP.get(url)
  Clients::HTTP.post(url)
  HTTP.get(url)
  Net::IMAP.new(url)
  Redis.new(url: url)
  Aws::S3::Client.new
  ApplicationRecord.connection
  ActiveRecord::Base.connection
end
",
        "#",
    );
}

#[test]
fn a_python_cipher_real_code_used_is_found_and_not_its_lookalike() {
    // sqlmap's RSA-OAEP. `PKCS1_v1_5` is a cipher in one module of
    // PyCryptodome and a signature in another, so it is not named.
    holds(
        "python",
        "\
def f(key, blob):
    PKCS1_OAEP.new(key, hashAlgo=SHA256) # cipher
    Crypto.Cipher.PKCS1_OAEP.new(key) # cipher
    PKCS1_v1_5.new(key)
    PKCS1_OAEP.name
    oaep.new(key)
",
        "#",
    );
}

#[test]
fn a_pack_family_is_there_in_any_folder_without_a_mark_written() {
    // `calls = "cipher"` names a mark of each language's pack.
    let languages = common::languages();
    let (catalogs, _) = Catalogs::load(languages.packs());
    let every: Vec<&Catalog> = catalogs
        .packs()
        .into_iter()
        .filter_map(|pack| catalogs.get(pack))
        .collect();
    for family in [
        "cipher",
        "password-hash",
        "hash",
        "token",
        "random",
        "sql-connect",
        "http-client",
        "subprocess",
        "deserialize",
    ] {
        assert!(
            only(family, &["a"]).unknown(&every).is_empty(),
            "no pack has {family}"
        );
    }
}

// A family's bare names, and whose they are (`src/own.rs`). The shapes
// are the ones real code had: a test file's own `exec` step runner, a
// vendored library's `var exec = uncurry(...)`, a method handed a
// `fetch` to run, and a component taking `fetch` out of its props.

#[test]
fn a_bare_name_the_file_makes_itself_is_not_the_librarys() {
    let source = "\
const exec = async (description, fn) => { await fn(); };
var randomBytes = uncurry(hex.bytes);
function steps() {
  exec('open the page', () => {});
  randomBytes(4);
}
class Coalesced {
  run(fetch, force) {
    this.current = fetch().finally(() => {});
  }
}
function List({ fetch, options }) {
  return fetch(options);
}
function Other(props) {
  const { fetch } = props;
  return fetch({});
}
const load = (url) => fetch(url); // http-client
function real(url) {
  return fetch(url); // http-client
}
class Store {
  async fetch(id) {
    return fetch('/api/' + id); // http-client
  }
}
class Client {
  fetch = async (path) => {
    return fetch(path); // http-client
  };
}
";
    holds("javascript", source, "//");
    holds("typescript", source, "//");
}

#[test]
fn a_bare_name_imported_from_a_file_beside_is_not_the_librarys() {
    holds(
        "javascript",
        "\
import { execSync } from './steps';
import { randomBytes } from 'node:crypto';
function f(cmd) {
  execSync(cmd);
  randomBytes(16); // random
}
",
        "//",
    );
    holds(
        "python",
        "\
from .net import urlopen
from cryptography.fernet import Fernet

def create_engine(url):
    return url

def f(url, key):
    urlopen(url)
    create_engine(url)
    Fernet(key) # cipher
",
        "#",
    );
    // The library's own, put under its own name, is still the library's.
    holds(
        "python",
        "try:
    urlopen = urllib.request.urlopen
except ImportError:
    urlopen = urllib2.urlopen

def f(url):
    urlopen(url) # http-client
",
        "#",
    );
}

#[test]
fn a_name_imported_from_a_library_is_the_librarys_whatever_it_is_called() {
    holds(
        "javascript",
        "\
import JWT from 'jsonwebtoken';
import { exec } from 'node:child_process';
const { spawn: start } = require('child_process');
import { exec as step } from './steps';
import { createHash, createHmac as keyed } from 'node:crypto';
import { createHash as ours } from './digest';
function f(token, cmd, key) {
  JWT.decode(token); // token
  exec(cmd); // subprocess
  start(cmd); // subprocess
  step(cmd);
  createHash('sha256'); // hash
  keyed('sha256', key); // hash
  ours('sha256');
}
",
        "//",
    );
    holds(
        "python",
        "\
import subprocess as sp
from subprocess import Popen
from hashlib import pbkdf2_hmac
from Crypto.Cipher import AES as A
from hashlib import sha256, md5 as fast
import hmac as mac

def g(data, key):
    sha256(data) # hash
    fast(data) # hash
    mac.new(key, data, 'sha256') # hash

def f(cmd, pw, salt, key):
    sp.run(cmd) # subprocess
    Popen(cmd) # subprocess
    pbkdf2_hmac('sha256', pw, salt, 1000) # password-hash
    A.new(key, A.MODE_GCM) # cipher
",
        "#",
    );
}

#[test]
fn a_bare_exec_no_library_was_imported_as_is_not_a_subprocess() {
    holds(
        "javascript",
        "\
import { exec } from 'k6/execution';
function f(text) {
  exec(text);
}
",
        "//",
    );
}

#[test]
fn the_calls_real_code_made_that_were_missed_are_found() {
    holds(
        "python",
        "\
def f(req, url, pw, salt):
    _urllib.request.urlopen(req) # http-client
    urllib2.urlopen(url) # http-client
    pbkdf2_hmac('sha256', pw, salt, 1000) # password-hash
",
        "#",
    );
    holds(
        "ruby",
        "\
def f(uri, payload, key, token)
  Net::HTTP::Post.new(uri) # http-client
  Net::HTTP::Get.new(uri) # http-client
  ::JWT.encode(payload, key, 'RS256') # token
  ::JWT.decode(token, key) # token
  Net::HTTPSuccess.new(uri)
end
",
        "#",
    );
}

#[test]
fn a_folders_own_mark_names_the_folders_own_function_where_it_is_defined() {
    // What a file makes itself is not a library's; a mark the folder
    // wrote means the folder's own `encrypt`, in the file that defines
    // it too.
    let project = Project::parse(
        "[[mark]]\nname = \"Field encryption\"\nkind = \"encrypt\"\nsymbols = [\"encrypt\"]\n",
    )
    .expect("it reads");
    let languages = common::languages();
    let (catalogs, problems) = Catalogs::load(languages.packs());
    assert!(problems.is_empty(), "{problems:?}");
    let catalog = project.over(
        catalogs.get("typescript").expect("a catalog").clone(),
        "typescript",
    );
    let mut languages = common::languages();
    let loaded = languages.get("typescript").expect("the pack loads");
    let (reader, problems) = Reader::new(&loaded, &catalog);
    assert!(problems.is_empty(), "{problems:?}");
    let source = "\
function encrypt(text: string) {
  return text;
}
export function set(model: Model, key: string, value: string) {
  model.setDataValue(key, encrypt(value));
}
";
    let found: Vec<(String, u32)> = read_with(&reader, "typescript", source)
        .marks
        .iter()
        .filter(|site| site.kind == "encrypt")
        .map(|site| (site.rule.clone(), site.at.line + 1))
        .collect();
    assert_eq!(found, [("Field encryption".to_string(), 5)]);
}
