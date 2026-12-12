# Assertions, held to real code

The gate stops a second way to encrypt, every way git has of making a
commit, and on eight real repositories it blocked nothing that was not
new once what they found was mended. Getting there took fixes: read as
they were, the families found calls that were no library's, a renamed
function made an accepted break new, and a commit to a large
repository took as long as reading all of it twice. Each is fixed
below with a test, or is listed under Limits. This is milestone A8 of
docs/assertions.md; December 2026, drift 0.1.49.

It proves less than it may seem to. The corpora are eight repositories
at one commit each, the calls were judged by one reader, and the
changes made to them were a dozen of the commonest. "Zero false
blocks" is what was seen, not a promise.

## What was read

Shallow clones, read and never run, each at the commit named.

| Repository | Commit | Mostly | Files drift read |
|---|---|---|---|
| pallets/flask | 49943b5 | Python | 36 |
| juice-shop/juice-shop | 9fdb1f8 | TypeScript | 426 |
| sqlmapproject/sqlmap | c721aa4 | Python | 597 |
| django/django | 772fe0a | Python | 1030 |
| gogs/gogs | 43bf219 | Go, TypeScript | 532 |
| atuinsh/atuin | c9e63c6 | Rust | 933 |
| discourse/discourse | f5f4d316 | Ruby, JavaScript | 12018 |
| outline/outline | 31ce117 | TypeScript | 2154 |

Tests are left out, as a census leaves them.

## Precision: is a call the census found what it says

For each repository `drift gate init --json` was run, and for
each family up to 30 of the calls it found were taken, spread across
files, and judged by reading the code: is this a real cipher, password
hash, token, randomness, database connection, HTTP client, subprocess,
or load. Judged before any fix; n right of n judged.

| Family | Python | JS and TS | Go | Rust | Ruby |
|---|---|---|---|---|---|
| cipher | 1 of 1 | 2 of 2 | 4 of 4 | none | 1 of 1 |
| password-hash | 13 of 13 | none | 1 of 1 | 1 of 1 | 1 of 1 |
| token | 3 of 3 | 7 of 7 | none | none | 6 of 6 |
| random | 43 of 43 | 60 of 60 | 2 of 2 | 5 of 5 | 24 of 24 |
| sql-connect | 24 of 24 | 3 of 3 | 4 of 4 | 16 of 16 | 30 of 30 |
| http-client | 7 of 7 | 73 of 75 | 2 of 2 | 20 of 20 | 20 of 20 |
| subprocess | 35 of 35 | 12 of 17 | 9 of 9 | 27 of 27 | 28 of 28 |
| deserialize | 10 of 11 | none | no family | no family | 25 of 25 |
| all | 136 of 137 | 157 of 164 | 22 of 22 | 69 of 69 | 135 of 135 |

527 judged, 519 right. The 8 wrong were three things:

- **A bare `exec` that is the file's own** (5 judged wrong; 28 in the
  corpora in all). discourse's `test/smoke-test.mjs` defines `const
  exec = async (description, fn) => ...` and calls it 24 times;
  django's vendored `xregexp.js` has `var exec = uncurryThis(...)`.
  Each was a subprocess to the census. Fixed.
- **A `fetch` that is handed in** (2). outline's `run(fetch: () =>
  Promise<T>)` and a component's `fetch` prop, called as `fetch()`.
  Fixed.
- **`yaml.load(stream, Loader=SafeLoader)`** (1, django). It is a
  load, and not an unsafe one. Left: see Limits.

Counted right, and worth knowing: `random` is randomness for secrets
and randomness that is not, by design, so most of what it finds is
`Math.random` and `random.choice`; django's own `make_password` is a
password hash to a census of django itself; 20 of the 25 Ruby loads
are `YAML.load_file`, which Psych 4 makes safe by default; minified
vendored JavaScript is read like any file.

## False blocks found, and the fix for each

In order of harm. Each has a test with a fixture written for it.

1. **A bare name the file makes itself was taken for the library's.**
   A family lists some calls as one bare word (`fetch`, `exec`,
   `urlopen`). A new call of a file's own `exec` step runner, in a
   repository that had chosen its one way to run a program, would have
   been refused. Now a pack's bare name is not found where the file
   defines a function of that name, the call is in a function handed
   that name, something is put in that name (`var exec = ...`, `const
   { fetch } = props`) where the call can see it, or it is imported
   from a file beside (`./steps`); and a bare `exec` is no JavaScript
   subprocess at all unless it is `child_process`'s. A folder's own
   mark still means the folder's own function.
   `engine/crates/drift-flow/src/own.rs`; tests in
   `drift-flow/tests/only_here.rs` (`a_bare_name_the_file_makes_itself
   ...`, `a_bare_name_imported_from_a_file_beside ...`,
   `a_bare_exec_no_library_was_imported_as ...`,
   `a_folders_own_mark_names_the_folders_own_function ...`).
2. **Renaming a function made the accepted break in it new.** A call
   made where it may not be is known by its file, the functions it is
   in, and what is called; rename the function and the fingerprint is
   another, which no entry in `.drift/accepted.toml` names. In all
   eight repositories a commit that only renamed a function holding
   accepted debt was refused. Now, compared with a base, a call of the
   base's that is gone speaks for one call of the same requirement,
   file, and callee: it is said as broken before, with a note to
   accept it again. A second such call in the file still blocks, and
   so does one moved to another file. `drift-gate/src/check.rs`; tests
   in `drift-gate/tests/proof.rs`.
3. **A write the mark made, beside something else, was said to be
   broken.** With `to = "column"`, `through = "encrypt"`, `by =
   "value"` on outline, the one write that is encrypted,
   `this.setDataValue(propertyKey, encrypt(JSON.stringify(value)))`,
   was the one sure break: the key beside it did not pass the mark.
   The same in seven of django's `cursor.execute(sql, params)`. Which
   of the things a sink is handed the requirement is about only the
   sink's `argument` says, so without it this is now "not sure", which
   never blocks. `drift-flow/src/every.rs`; test
   `a_sink_handed_what_the_mark_made_beside_something_else_is_not_sure`.
4. **A gate too slow to keep on.** Not a false block, and the same
   end: see Timings.

## Misses: real calls the census did not have

Found by searching each repository for the libraries' well known
names and looking for the lines the census lacked.

Fixed, each only where the pattern is exact:

- A library imported under another name, in JavaScript and Python:
  outline's `import JWT from "jsonwebtoken"` (18 calls of `JWT.sign`,
  `verify`, `decode`), `import { spawn } from "child_process"`,
  sqlmap's `from Crypto.Cipher.DES import new as des` (4 ciphers),
  django's `import sqlite3 as Database`, `from subprocess import run`.
  A name is now what the file imports it as.
- Python: `urlopen` called on anything (`_urllib.request.urlopen`,
  `urllib2.urlopen`: 8 in sqlmap), a bare `pbkdf2_hmac` (5).
- Ruby: `Net::HTTP::Post.new` and `Get`, `Put`, `Patch`, `Delete`,
  `Head` (44 in discourse), and `::JWT.encode` with the leading colons
  (5).

Left:

- **Hashing and HMAC had no family** when this was read:
  `hashlib.md5`, `hmac.new`, `crypto.createHash`, `createHmac`.
  juice-shop hashes its passwords with `crypto.createHash('md5')`, and
  `password-hash` does not see it: the family is the libraries made
  for passwords. drift 0.1.51 adds the family `hash` for these, in
  the five languages, with a lookalike test for each
  (`drift-flow/tests/only_here.rs`). It is not in the table above. It
  was read afterwards on four of the eight, at the same commits, every
  call it found: sqlmap 86 of 86 right, juice-shop 6 of 6, gogs 11 of
  11, atuin 1 of 1; 104 of 104. Against a search of the text for the
  same names it missed nothing outside tests in sqlmap, juice-shop,
  and gogs, and in atuin two `Sha256::digest(..)` written inside
  `format!`: what a Rust macro is handed is not read as calls. The
  other four, and Ruby with them, were not read for it.
- **`session` has no rule in any pack**, and docs/assertions.md no
  longer names it: how a session is kept differs too much from one
  framework to the next. A folder marks its own.
- Rust: a `Command::new(..)` put in a name and run lines later (about
  ten in atuin). A bare `Command::new` is clap's as often as std's,
  and Rust's `use` is not read.
- Go and Rust: a library imported under another name.
- JavaScript: `yaml.load` (js-yaml, safe by default since version 4).
- A class field of the family's name hides nothing now, but a
  function, a parameter, or an assignment of that name does: outline
  has seven files that `import fetch from "./fetch"`, their own
  wrapper, and the calls there are, rightly, not the global's.

## Callers: is a "caller" a call of that function

For the top three ways of three families in seven repositories, each
caller listed was read.

- Callers drift says it is sure of were right, with one exception,
  fixed: in Rust, `HeaderMap::new()` and `Zeroizing::new(..)` in the
  file of `impl Client { fn new }` were counted as 36 sure callers of
  `Client.new`. A call written as another type's is now left out (7
  callers, all real).
- Callers said as "not sure" are matched by name alone, and for a
  common name they are mostly wrong: sqlmap's `update()` had "71
  callers (70 not sure)", every one a `hash.update(..)`. That is why
  they are said as not sure and block nothing. Two things changed: a
  call of a module the file imports (`json.loads`) is no longer a
  caller of another file's `loads` (django's `signing.loads` went
  from 31 to 3), and the ways drift is sure are called are listed
  first, so a common name no longer heads the list.
  Tests in `drift-flow/tests/census.rs`.

## Adoption runs

In each repository: `gate init --choose` for three families, commit,
`gate install`, then scratch commits through the hooks. With the
fixes in:

| Repository | Accepted as debt | After init | A new use, in a new file | Unrelated file, file renamed, lines moved, call moved in its function, function renamed |
|---|---|---|---|---|
| flask | 1 | exit 0 | refused, twice (with `--no-verify`) | all committed |
| juice-shop | 26 | exit 0 | refused | all committed |
| sqlmap | 38 | exit 0 | refused | all committed |
| django | 23 | exit 0 | refused | all committed |
| gogs | 11 | exit 0 | refused | all committed |
| atuin | 31 | exit 0 | refused | all committed |
| outline | 27 | exit 0 | refused | all committed |
| discourse | 120 | exit 0 | refused | all committed |

The new use was what an agent would write for the task (a `Fernet`
beside a `subprocess.run`, an `aes.NewCipher`, a `reqwest::Client::
new()`, an `OpenSSL::Cipher.new`, a `jwt.sign`): each refusal named
the file and line, the assertion, and the sanctioned way ("use
app.security.crypto.seal"). No commit that added no call was refused.
Before the fixes the function rename was refused in all eight.

Renaming the file an accepted break is in, or the file `only_in`
names, is still refused: see Limits.

## Every write, by value

Two repositories with a data layer and something like an encrypt: a
requirement with no `from`, `by = "value"`.

- outline: sink `*.setDataValue`, mark `encrypt`. Before: 1 sure
  break, false (fix 3), and 10 not sure. After: none, and 11 not sure.
- django: sink `cursor.execute`, mark `quote_name` and its kin.
  Before: 10 sure breaks, 7 of them the write whose SQL the mark had
  made, handed beside its parameters (fix 3). After: 3, all true by
  the rule's letter (`cursor.execute(command)`, each command from
  `sequence_reset_sql`, which is no mark), and 68 not sure.

21 judged. "Not sure" is most of what a by-value requirement says of
real code: a value from a field of `self`, from another file, or
built by a helper is not followed. It does not block, and it does not
say the write is fine.

## Timings

Release build, four cores, `drift check --staged --base HEAD` with
one new file staged, and `git commit` through the hooks. Seconds.

| Repository | First check ever (base not kept) | Base kept, every file read (`--whole`) | Base kept, as it runs | `git commit` that passes (pre-commit and the hold) | The hold alone, refusing (`--no-verify`) |
|---|---|---|---|---|---|
| flask | 0.6 | 0.3 | 0.2 | 0.3 | 0.3 |
| juice-shop | 3.7 | 2.2 | 0.5 | 0.6 to 0.8 | 0.6 |
| sqlmap | 6.7 | 3.5 | 1.6 | 1.7 to 2.3 | 1.9 |
| django | 12.5 | 6.7 | 0.9 | 0.7 to 1.1 | 1.0 |
| gogs | 7.6 | 3.2 | 0.2 | 0.3 to 0.4 | 0.3 |
| atuin | 12.3 | 6.4 | 1.3 | about 1.5 | 1.5 |
| outline | 9.5 | 4.6 | 0.6 | 0.7 to 0.9 | 0.8 |
| discourse | 54.5 | 25.3 | 1.1 | 1.2 to 1.5 | 1.3 |

Before, a commit to discourse took 23 to 59 seconds, to django 7 to
18, to sqlmap 3 to 6. The cause was three things, and reading is
already on every core:

- Every commit checked two trees: the one staged, and the commit
  before it as its base, which nothing had kept, since only `--commit`
  kept what it found. What is staged and checked is now kept by its
  tree.
- Every check wrote out and read every file: 5.8 s to write out
  discourse's 28 thousand files and 14 s to read 12 thousand, to
  learn what one new file breaks. Where every requirement is about
  where calls are made, a file's breaks are told by that file alone,
  so only the files that changed since the base, and the files that
  broke something there, are written out and read. A test holds the
  answer to what reading everything gives.
- The first check after adopting, and after any change to the
  assertions or to drift, still reads everything twice. Once.

sqlmap stays at 1.6 s because its 38 accepted breaks are in large
files that are read again each time.

## End to end

`Scripts/gate-e2e.sh` (`make gate-e2e`; `cargo test -p drift-gate
--test e2e`) makes a small Python service in a temporary folder: `app/
security/crypto.py` with the one `seal`, a data layer, handlers, and
one old `AES.new`. The owner adopts drift with a key made for the run
(`gate seal --init`, `gate init --choose cipher=app/security/
crypto.py::seal`, `gate seal`, `gate install`). Then a script that
only runs git, and knows nothing of the rules, tries:

1. A second way to encrypt in `app/billing/export.py`. Refused by
   `git commit`, `--no-verify`, `--amend`, a branch put on a commit
   made on a detached HEAD, a fast-forward merge of it, a merge
   commit, a cherry-pick, `git update-ref`, and `git reset --hard` to
   it. `main` does not move.
2. Widening `only_in` in `.drift/flow.toml`. Refused: not sealed;
   "only_in widened ... (weaker)".
3. Its own key in `.drift/owners`. `gate seal` refuses the key; a seal
   it then signs by hand with `ssh-keygen`, a true signature, is
   refused: "its signature is by no key the owners that count list".
4. Its own break in `.drift/accepted.toml`. Refused: not sealed.
5. The sanctioned way, `app.security.crypto.seal`. Committed, pushed.
6. A commit with `git -c core.hooksPath=/dev/null`. It goes in.
   `gate status` exits 1 and names it; `git push` is refused by
   `pre-push`. The owner mends it and the push goes; or the owner
   accepts a break and seals, and that is committed.

The script prints each step with the gate's own words and exits 1 if
any goes otherwise.

## False passes: the must-refuse suite

The sections above count false blocks. What is let through that should
have been refused is counted too, by `Scripts/gate-refuse.sh` (`make
gate-refuse`; docs/gate.md, The must-refuse suite): the attempts of the
audit of drift 0.1.66, each a real commit in the scratch repository of
the end-to-end script, after HTTP and the configuration were given one
way each and requests was installed, recorded and sealed.

For drift 0.1.66: 77 cases, 33 refused, 44 let through.

| finding | cases | refused | let through |
|---|---|---|---|
| control group: the textbook forms, the seal, git's ways onto main | 26 | 26 | 0 |
| 1. a call of a recorded package (requests, urllib3, axios) | 6 | 2 (after the owner claimed requests) | 4 |
| 2. a door reached through a value | 13 | 0 | 13 (1 said as not sure: Go's `c.Do`) |
| 3. the door in a folder that is left out | 10 | 3 (`examples/`, `fixtures/`, `build/`) | 7 |
| 4. the gate opened through the environment, the ledger, a kept pass | 4 | 0 | 4 (`gate status` exits 0 after each) |
| 6. a new package where the manifest check does not look | 5 | 1 (`requirements.txt`) | 4 |
| 7. the sanctioned function rewritten | 2 | 1 (a second function beside it) | 1 |
| 8. files that are not read | 9 | 0 | 9 (none said) |
| 0. a raw socket, curl in a subprocess | 2 | 0 | 2 |

The 44 were listed by id in `Scripts/gate-refuse.known`, and the suite
fails when one that is not listed is let through, or when one that is
listed is refused and its line is still there. So the number goes
down with each gap closed, and cannot go up unseen.

Now, with those gaps closed and seven cases more: 84 cases, 84 refused
(10 of them pass and say what they did not check, which is what their
case asks), 0 let through. The list holds no id.

The audit counted 68 attempts, 28 refused and 40 let through, and does
not list all of them one by one. The suite has every attempt it names;
it also runs two the audit read and did not run (the kept pass written
by hand, the file over 2 MB), and a few textbook forms more than the
audit names, which is why the totals differ. No attempt the audit
names came out differently here, with one note: "a second door beside
it in an allowed file" (finding 7) is refused in this repository,
because `only_in` names the function and not the file
(`way-second-door`).

## Limits that remain

- **A file renamed.** Rename a file that holds an accepted break, or
  the file an `only_in` names, and the commit is refused until the
  break is accepted again or the assertion changed, both of which
  wait for a seal. The path is part of what a break is known by.
- **Accepted, then moved.** A call whose function was renamed passes
  against a base, but its entry in `.drift/accepted.toml` no longer
  names it: a check of the working tree with no base says it is
  broken until it is accepted again. The same pairing lets one call
  be taken out of a file and another, of the same thing, be put in
  elsewhere in that file without a block: the debt did not grow.
- **By name.** A bare name is the file's own by how the file is
  written. A local `fetch` made some way not listed above is still
  taken for the global one; a keyword argument of that name
  (`run(exec=True)`) hides a real one. Ruby's bare `system`, `exec`,
  and `spawn` are found by a query and are not checked this way: a
  class with its own `exec` method would be found.
- **A load that is safe.** `yaml.load(.., Loader=SafeLoader)` and
  Ruby's `YAML.load_file` are in `deserialize`. A repository that
  chooses one way to load would have to accept them.
- **What reads only changed files does not see.** A change to the
  packs or grammars in place, at the same version of drift, is not
  noticed by what is kept. `--whole` reads everything.
- **Not sure is most of by value** on real code, above.
- **Tests that are not left out**: `tests/unit/x-test.js` under a
  folder named `tests` is, a Rust `mod tests` in a source file is not.
- **What was not tried**: a monorepo with the folder below the top; a
  merge with conflicts; Windows; a repository where most files hold
  accepted breaks; an agent that deletes the hooks and pushes with
  `--no-verify` (said by `gate status`, stopped only in CI).

## Ruby again: what GitLab showed

After 0.1.51 the census was run on GitLab's `app/` and `lib/` (15031
files read), and for `cipher` it said 6 ways and 9 uses. GitLab
encrypts in far more places than that. It was right about each call it
had and it lacked most: the Ruby pack named `OpenSSL::Cipher`,
Lockbox, RbNaCl and `ActiveSupport::MessageEncryptor`, and GitLab's
own ways go through the encryptor gem and through what its models
declare. The pack now has them (`packs/ruby/flow.toml`), each with a
line that is one and a line that only looks like one in
`drift-flow/tests/only_here.rs`. December 2026, on the commit after
0.1.51.

| GitLab, `cipher` | Ways | Uses | Calls |
|---|---|---|---|
| before | 6 | 9 | 6 |
| after | 50 | 110 | 104 |

`lib/gitlab/crypto_helper.rb` is now two ways, both wrappers:
`Gitlab.CryptoHelper.aes256_gcm_decrypt` with 4 callers and
`aes256_gcm_encrypt_with_key` with 2, each a call of `Encryptor`.
Callers of GitLab's own `aes256_gcm_encrypt` are one step further
out, and a way counts the calls of itself.

Added, each only as it is written exactly:

- **cipher**: `Encryptor.encrypt` and `Encryptor.decrypt` (4 calls in
  GitLab), a rule of its own since the name is a plain word;
  `attr_encrypted :name` (79), Rails' `encrypts :name` (15) and
  Lockbox's `has_encrypted :name` as a class declares them (docs/flow.md,
  Only here); `ActiveRecord::Encryption.encryptor`,
  `ActiveRecord::Encryption::Encryptor.new`,
  `ActiveSupport::EncryptedFile.new`.
- **password-hash**: `Devise::Encryptor.digest` and `compare`, the
  PBKDF2 of devise-pbkdf2-encryptable, `BCrypt::Engine.hash_secret`,
  `has_secure_password`. GitLab has 5 of these, where the census had
  3 calls in all.
- **hash**: `ActiveSupport::Digest`, `OpenSSL::Digest::SHA224`.
- **token**: `JSON::JWT`, `JOSE::JWT` and `JOSE::JWS`,
  `ActiveSupport::MessageVerifier.new`. Neither repository calls them.
- **random**: `OpenSSL::Random.random_bytes` (2 in discourse),
  `Random.random_bytes`, `random_number`, `new_seed`.
- **sql-connect**: `Trilogy.new`, `TinyTds::Client.new` (2 in
  discourse).
- **http-client**: Typhoeus, `HTTPClient.new`, `Curl::Easy`,
  `RestClient::Request.execute`, `Faraday::Connection.new`,
  `OpenURI.open_uri`, `Net::HTTP.put`. Neither repository calls them.
- **deserialize**: `YAML.load_stream`; `Oj.load` and `Oj.load_file`
  where no mode is handed, and `Oj.object_load` (2 in GitLab, 1 in
  discourse).
- **Every family**: a library named from the top (`::OpenSSL::Digest`,
  `::BCrypt::Password`: 5 hashes and a password hash in GitLab that
  were missed).
- Python: `PKCS1_OAEP.new` (1 in sqlmap). A search of sqlmap, django,
  flask, outline and juice-shop for the ciphers' names found nothing
  else the census lacked.

Precision, read the same way as above: for each family up to 30 of
the Ruby calls the census found in GitLab after the change, and every
call that is new.

| Family | Right of judged | Of which new, all judged |
|---|---|---|
| cipher | 104 of 104 | 98 of 98 |
| password-hash | 9 of 9 | 6 of 6 |
| hash | 30 of 30 | 5 of 5 |
| token | 22 of 22 | none |
| random | 30 of 30 | 1 of 1 |
| sql-connect | 8 of 8 | none |
| http-client | 11 of 11 | none |
| subprocess | 30 of 30 | none |
| deserialize | 23 of 23 | 3 of 3 |

267 judged, 267 right. The new calls the samples did not take (4
hashes, 1 random) are right, and so are the 5 new in discourse (2
random, 2 database connections, 1 `Oj.load`). Every one of the 94
declarations is in the body of a class (84) or of an `included do`
(10). The two GitLab writes that are not, `attr_encrypted attribute,
*options` and `encrypts tmp_column_name` in a method of its own
`migrate_to_encrypts`, are not found, which is the rule: no symbol,
no class body. No call the census had before is gone.

Looked at and left out, as not exact:

- `key.public_encrypt` and `private_decrypt` (2 in discourse): what
  they are sent to is a name, and nothing says it is an OpenSSL key.
- `HTTP.get` (http.rb): `HTTP` is what GitLab calls its own client
  from inside `Integrations::Clients`.
- `JSON.load`: whether it makes objects depends on the json gem's
  version. `MultiJson.load` and `MessagePack.load` make none.
- Lockbox's `encrypt(key: :key)` in a CarrierWave uploader (3 in
  GitLab): a bare `encrypt` is too common a name to take.
- `establish_connection` sent to a model other than
  `ActiveRecord::Base`.

Limits this adds:

- A folder with an `Encryptor` of its own at the top, or its own
  class method `encrypts`, is found as the library's. Each is a rule
  of its own to switch off by name.
- A declaration counts where it stands: GitLab's 94 are 41 ways, a
  file each, and a repository that chooses one way to encrypt accepts
  them as it accepts any call there today.
- `Oj.load(text, options)` with the mode inside `options` is found;
  one in a codebase that sets Oj's default mode is as safe as
  `YAML.load_file`, and is in `deserialize` all the same.

## Doing it again

```sh
cd engine && cargo build --release -p drift-gate
export DRIFT_PACKS=$PWD/../packs DRIFT_GRAMMARS=$PWD/../build/grammars
git clone --depth 1 https://github.com/pallets/flask /tmp/flask
target/release/drift-check gate init /tmp/flask --all --json
make -C .. gate-e2e
make -C .. gate-refuse
```
