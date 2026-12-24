# Capability trials on real projects

These reports preserve the results for each build tested. For current
instructions, see [choosing a standard](capabilities.md).

- [0.1.80 labeled changes](gate-sample.md) covers staged and CI verdicts and latency.
- [0.1.68](#ten-applications-with-the-0168-rules-2026-12-12) retests ten applications.
- [0.1.63 through 0.1.65](#only-lookups-block-0163-0165) records individual false blocks and timings.
- Earlier trials cover [the switch to effects](#after-the-lists-were-deleted)
  and [the original corpus](#original-trial-on-0161).

## Ten applications, with the 0.1.68 rules (2026-12-12)

No false block in any of ten applications, adopted the way a new
adopter gets the rules from `drift gate init`: door mentions,
left-out files reached from the folder's own code, `[packages]
imports = "recorded"`, and `[check] unread = "block"`. This is a
mechanical count, not the reading by eye of the sections below, and
its limits are stated after the table.

| Application | Files read | Breaks | Accepted | False blocks | Not sure |
|---|---|---|---|---|---|
| flask | 36 | 13 | 13 | 0 | 12 |
| Django | 1017 | 203 | 203 | 0 | 210 |
| Mastodon | 3001 | 502 | 502 | 0 | 20 |
| GitLab (the subset below) | 8446 | 997 | 997 | 0 | 369 |
| juice-shop | 418 | 115 | 115 | 0 | 27 |
| NestJS | 1699 | 101 | 101 | 0 | 21 |
| cli/cli | 751 | 268 | 268 | 0 | 66 |
| Gitea | 2370 | 416 | 416 | 0 | 1475 |
| ripgrep | 97 | 16 | 16 | 0 | 0 |
| Lemmy | 560 | 14 | 14 | 0 | 0 |

What was done to each, from a copy of its tracked files as one
commit (flask, GitLab, juice-shop, cli and ripgrep at the commits
this document names, Django at the [assertion trial revision](assertions-proof.md#what-was-read), the others at their default branch of 2026-12-11 or -12):
the census; `drift gate seal --init` with a throwaway key; `drift
gate init --capability CAP=PLACE` for the three widest capabilities
at their first sure way, and for http and config where present;
`drift capabilities sync`; `drift capabilities record --none` for
each manifest package (nothing was installed); `drift gate seal`,
`drift gate install`, and the adoption committed through the hooks.
A false block is then any of: a blocking break in `drift check` of
the whole folder with nothing to compare with; a refusal of a commit
that puts a comment line first in every source file; a refusal of a
commit that adds five files that import and call nothing; a refusal
of the adoption commit itself.

What the count found on the way, each fixed in 0.1.68:

- The rule for left-out files reached from the folder's own code
  held seven sites in Django's tests that `drift gate init` had not
  accepted. Adoption now accepts every site a check holds.
- `drift capabilities record` took a package named as a folder of
  the current folder (juice-shop's `config`, `i18n`) for its PATH.
- With `imports = "recorded"`, imports that stood at adoption of a
  package installed nowhere were held and not accepted. `drift gate
  init` now accepts them where it writes the rule.

Limits:

- Nothing of the applications was installed, built or run, so every
  package is unknown to the lock and recorded as reaching nothing.
  Sites held through a package, where all 23 false sites of the
  first reading were, are not exercised here.
- The count replays code that exists. A commit that adds a new
  import, or a new call of a sanctioned way, is not in it; those are
  what `make gate-refuse` and `make gate-e2e` hold, on fixtures.
- The ways were chosen mechanically from the census, and some are
  not ones a person would choose (flask's database way is in
  `examples/tutorial`).
- Files not checked are counted, not judged: between 57 (GitLab's
  subset) and 4912 (Mastodon) files are text no pack knows, and are
  said, not held (`[check] unsupported` is left out by `gate init`).


## Only lookups block (0.1.63-0.1.65)

**No false block on ten real applications.** Adopted fresh with
0.1.65 on netbox, CTFd, mastodon, GitLab, juice-shop, immich's server,
GitHub's cli, gitea, ripgrep and lemmy (Python, TypeScript and
JavaScript, Ruby, Go, Rust), every `drift check` exits 0 with nothing
new, and none of the 1907 accepted sites is false: 1767 are true and
140 arguable. Every commit the hooks refused was right to be refused,
with or without `--no-verify`, and every sanctioned commit passed. A
new dependency was refused until it was recorded and sealed. What
drift read in a package and no person confirmed blocks nowhere: 160
calls wait for a confirmation, of which 64 are true, 60 arguable and
36 misread, so confirming is a judgment a person has to make, as
designed. Confirming what the review got clearly right brought 47
breaks back, 43 true and 4 arguable, and a new call of each confirmed
package was refused. Two bugs were found and fixed, test first: the
package a Ruby call is said to be of where a gem reopens another
gem's constant, and `drift gate install` in a copied repository. An
upgrade from 0.1.62 changes no break on five repositories, and
Flow's paths are byte-identical to main's.

December 2026. A release build of 67cb583 (0.1.65) with the two
fixes, beside release builds of 0.1.62 and of origin/main (823e8de)
for the upgrade and Flow, each with its own packs. Each application
was a copy, its installed packages hard-linked (`vendor/bundle`,
`node_modules`, `vendor`, `.venv`), at most two copies at a time.

### How each was adopted

`drift gate seal --init`, `drift gate init`, `drift capabilities
choose CAP=PLACE` for two or three of the census's top capabilities
(the first sure way of each), `drift capabilities sync`, `drift
capabilities record NAME --none` for each package a manifest lists
that is installed nowhere, `drift gate seal`, `drift gate install`;
then `drift check`, `drift capabilities review` and `drift gate
status`. The packages recorded as none were each folder's npm
`package.json` without its `node_modules` (netbox 19, CTFd 28 of 30,
mastodon 95, gitea 55 of 57, GitLab 208) and a few Go and Python
tools.

### Per application

Accepted sites and the not confirmed were read one by one (all 160
not confirmed, not a sample). "Came back" is what confirming the
packages the review got clearly right brought back as accepted
breaks: `choose` had accepted them as debt while they waited.

| Application | Held | Accepted (true / arguable / false) | Not sure | Not confirmed (true / arguable / misread) | Confirmed, came back |
|---|---|---|---|---|---|
| netbox | random, config, http | 47 (29 / 18 / 0) | 993 | 6 (2 / 1 / 3) | feedparser net.http: 1, arguable |
| CTFd | random, config, hashing; then signing | 106 (55 / 51 / 0) | 58 | 8 (0 / 4 / 4) | itsdangerous crypto.sign: none; a new `Signer.sign` refused |
| mastodon | config, random, signing | 172 (169 / 3 / 0) | 39 | 18 (6 / 9 / 3) | webpush crypto.sign, mail random, webauthn random.secure: 9 (6 / 3) |
| GitLab | config, files-write, hashing | 965 (942 / 23 / 0) | 51 | 48 (17 / 19 / 12) | octokit env, devise crypto.kdf, gitlab-labkit env, opentelemetry-sdk env: 16, all true |
| juice-shop | config, files-write, http | 84 (65 / 19 / 0) | 118 | 3 (1 / 2 / 0) | ng2-file-upload net.http: 1, true |
| immich server | files-write, config, hashing; then subprocess | 24 (20 / 4 / 0) | 21 | 6 (0 / 3 / 3) | exiftool-vendored proc: 1, true |
| cli | files-write, config, subprocess | 264 (261 / 3 / 0) | 94 | 37 (22 / 15 / 0) | go-gh fs.write, cobra fs.write, pty proc: 9, all true |
| gitea | files-write, hashing, subprocess | 223 (204 / 19 / 0) | 14 | 34 (16 / 7 / 11) | x/crypto crypto.kdf, goleveldb fs.write, bleve fs.write: 10, all true |
| ripgrep | config, subprocess | 14 (14 / 0 / 0) | 0 | 0 | nothing waits |
| lemmy | config, subprocess, signing | 8 (8 / 0 / 0) | 28 | 0 | nothing waits |
| All ten | | 1907 (1767 / 140 / 0) | 1416 | 160 (64 / 60 / 36) | 47 (43 / 4) |

Every site accepted at adoption is a door of the runtime's table:
what is read in a package waits for a confirmation. The arguable
ones: code built into bundles under `dist/` and `static/`
(netbox 14, CTFd 51: `Math.random`, `fetch`), challenge snippets that
are data (juice-shop's `data/static/codefixes`, 19), an HMAC or a
digest object handed to one counted as hashing (gitea 10, GitLab 19),
`chmod` and `chtimes` as writing a file (gitea 9, GitLab 1), the
environment handed whole to a child or changed (cli 3, immich 4,
GitLab 2, netbox's `os.environ.setdefault` 3), a key loaded rather
than made as signing (mastodon 3), `HTTPServer` (netbox 1) and
`BCrypt::Password.new(hash).cost` (GitLab 1). GitLab's 38
`File.open` sites are all write modes.

Not sure is what is not sure: a guess by a method's name inside a
package (netbox's 993 are django forms and filters said to reach
randomness by name), or a call not sure to be of the package. None
blocks, and none blocked before.

### False blocks

None. Nothing blocked in any adopted folder, and every refusal in
the agent runs and after a confirmation was of a call that does what
the capability is. The three false blocks the last proof found on
gems (Rake keeping `ENV` as it is made, Prawn's constructor, js-routes
hashing its defaults) are on mastodon and GitLab again, as not
confirmed and misread: said, never blocking.

Two bugs were found, neither a false block, and fixed test first. No
expectation was changed.

- **The package of a reopened Ruby constant.** On mastodon `drift
  check` said `Mail.random_tag` in `config/environments/production.rb`
  was of actionmailbox, and told the owner to run `drift capabilities
  confirm actionmailbox random`, which changed nothing: the lock
  records the name under mail, and `review` said mail. actionmailbox
  reopens mail's `Mail`, and the package was looked up by the call's
  first name, which found the first gem with a name under `Mail`.
  Whether the call holds was right all along (a confirmation of mail
  made it hold); only the package said, its version and the command
  were wrong. Now the package of a call is the one whose entry has
  its name, then the one its module is of, then by its first name
  (`Packages::of_site`), in the check and in the census.
  `drift-flow/tests/confirmed.rs`,
  `a_call_of_a_constant_another_gem_reopens_is_of_the_gem_that_records_its_name`,
  failed on the package before the fix. On mastodon only that one
  line changed (`mail 2.9.1`, `drift capabilities confirm mail
  random`); the census is the same way for way.
- **`drift gate install` in a copy of a gated repository.** The GitLab
  copy carried `.git/drift/gate.json` naming the hooks folder of the
  repository it was copied from. `gate install` wrote the hooks and
  kept that record, so `gate status` said the gate was not in place
  and to run `drift gate install`, which changed nothing. The same
  comes of a `core.hooksPath` set after the install. Now installing
  where git runs hooks from another folder writes that folder into the
  record and keeps the rest (when, which drift, what was there before).
  `drift-gate/tests/gate.rs`,
  `installing_again_where_git_now_runs_hooks_puts_the_gate_back_in_place`,
  failed on the status before the fix. On the copy, status then said
  in place, with the two adoption commits made before the install
  listed as unchecked; `drift gate status --check` checked them.

### What waits for a confirmation, read

Of the 160 calls that would break once a person confirmed what their
package reaches, 64 are true: Octokit's default endpoints and
Labkit's tracing read the environment, `Mail.random_tag`,
`WebAuthn.generate_user_id`, `Webpush.generate_key`, go-gh writing
its config, cobra writing docs, pbkdf2 and scrypt, leveldb and bleve
opening their files, ng2-file-upload, exiftool's process. 60 are
arguable: a package that reads a default from the environment when
the folder passes the value (`dataset.connect`, `Redis.new`,
`RedisLock.acquire`, Coverband, Recaptcha), a digest made in passing
(`Labkit::Redis::Script.new` hashes its script for EVALSHA), a key
made for encryption counted as signing (`Webpush::Encryption.encrypt`),
key derivation inside encryption (`Encryptor`), a job id (Sidekiq),
go-gh's cache and state folders. 36 are misread: a constructor or a
lookup that reaches what the package does elsewhere (Rake's
application reading the terminal's width, 8 on mastodon and GitLab;
js-routes 4; Prawn; PIL's font lookup; svgwrite, whose constructor
reaches every method; openpgp parsing and key reading said to sign,
9 on gitea; ActiveSupport's instrumenter id; `Zip::OutputStream.write_buffer`).
So the review's list is a reading list: about two in five are what
they are said to be, and a person has to read the chain before
confirming, which is what `review` shows.

### Timings

Seconds, each step once, release build, a quiet machine. The agent's
steps are git commits through the hooks: a direct use outside the
one way, the same with `--no-verify` (refused by the
reference-transaction hold), the sanctioned way, a new dependency in
the manifest (and again with `--no-verify`), the dependency recorded
but not sealed (refused: the lock is not sealed, and the full check
runs), and sealed. The last column is a new call of a confirmed
package outside its way.

| Application | Census, cold | init | sync | check | Direct | `--no-verify` | Sanctioned | New dependency (`--no-verify`) | Recorded, unsealed | Sealed | Confirmed, new call |
|---|---|---|---|---|---|---|---|---|---|---|---|
| netbox | 29.3 | 20.7 | 14.9 | 13.2 | 27.1 | 13.9 | 14.0 | 13.4 (13.8) | 27.1 | 13.3 | 14.4 |
| CTFd | 27.4 | 29.9 | 21.7 | 22.1 | 21.6 | 21.9 | 21.3 | 20.6 (22.3) | 41.5 | 22.0 | 21.9 |
| mastodon | 14.3 | 3.3 | 4.9 | 2.1 | 2.69 | 2.88 | 2.83 | 2.52 (2.83) | 5.02 | 2.63 | 2.60 |
| GitLab | 19.4 | 7.2 | 10.9 | 3.7 | 3.07 | 3.09 | 3.43 | 3.05 (3.12) | 6.18 | 3.39 | 3.02 |
| juice-shop | 17.9 | 2.6 | 16.6 | 1.8 | 1.34 | 1.59 | 1.52 | 1.39 (1.60) | 2.57 | 1.59 | 1.27 |
| immich server | 12.1 | 2.9 | 8.9 | 2.0 | 1.45 | 1.70 | 1.61 | 1.47 (1.66) | 2.79 | 1.66 | 1.40 |
| cli | 12.9 | 2.1 | 1.5 | 1.2 | 1.45 | 1.74 | 1.72 | 1.51 (1.68) | 2.90 | 1.75 | 1.44 |
| gitea | 36.0 | 5.1 | 3.6 | 3.2 | 3.24 | 3.56 | 3.60 | 3.51 (3.62) | 6.98 | 3.71 | 3.23 |
| ripgrep | 35.7 | | | | 1.83 | 1.10 | 1.17 | 0.97 (1.17) | 1.86 | 1.17 | |
| lemmy | 25.0 | 2.4 | 4.2 | 1.3 | 2.43 | 1.48 | 1.36 | 1.20 (1.49) | 2.33 | 1.34 | |

A refusal takes 1.3 to 3.6 s on eight of the ten. netbox's first took
27 s because no check of the commit before it was kept; CTFd's take
21 s because each check reads its 67 Python packages. CTFd's warm
census takes 17.3 s with 0.1.62 and 0.1.65 alike: the cost is not
new. A confirmation took 1.2 to 2.1 s where it was timed (mastodon,
GitLab). The staged check itself is
most of a refusal (netbox: written out 0.29 s, checked 8.8 s, 13.8 s
in all).

On gitea and immich the first try at the sanctioned way was wrong
code of this run's (an import path that does not exist, a function
that is not exported) and passed for that; written right, each passed,
and its path goes through the sanctioned function.

### An upgrade from 0.1.62

The five repositories the last proofs adopted with layout-1 locks
(flask, juice-shop, gocli and ripgrep, and GitLab with its gems),
checked by 0.1.62 and by the new binary: the working tree, every
commit since adoption (`drift check --commit`), and staged probes of
direct uses. Compared by each break's and each not-sure line's
fingerprint, status, file, line, capability, door, origin, holds and
package, and the exit.

| Repository | Accepted | Not sure | Commits | Probes that block, by both |
|---|---|---|---|---|
| flask | 18 | 3 | 7, all exit 0 | `os.environ`, `HTTPSConnection`; `requests.post` and `send_file` pass |
| ripgrep | 14 | 6 | 4 | `Command::new`, `fs::write`; `same_file` and `OpenOptions` pass |
| juice-shop | 98 | 7 | 3 | `process.env`, `fetch` POST, `https.get`; semver passes |
| gocli | 300 | 179 | 5 | `exec.Command`, `os.Getenv`, `http.Get`; huh and md2man pass |
| GitLab | 1015 | 63 | 5 | 7: four through the layout-1 lock (`JsRoutes.configuration`, `Prawn::Document.new`, `Octokit::Default.web_endpoint`, `Rake::Task.task_defined?`), three through the table (`Net::HTTP.get`, `ENV`, `OpenSSL::Digest::SHA256.hexdigest`) |

0.1.65 as stamped matched 0.1.62 in every field. With the fixes, every
break, exit and hold is the same; three not-sure lines on GitLab now
name the gem that records their name, the first fix's doing:
`RuboCop::CLI.new` and `RuboCop::ConfigStore.new` are rubocop's (0.1.62
said gitlab-styles, which reopens `RuboCop`), and
`Doorkeeper::OpenidConnect::IdToken.new` is doorkeeper-openid_connect's
(it said doorkeeper). After `drift capabilities sync` wrote each lock
again as layout 2 (confirmed lines: flask 5, ripgrep 2, juice-shop 5,
gocli 15, GitLab 64, its layout-1 certain effects kept as confirmed),
the tree and the probes are again the same. A layout-1 lock loses no
block.

### Flow's paths

Read on copies of the corpora by `flow.start` and `flow.poll`, each
binary with its packs: main (823e8de), 0.1.62, 0.1.65, and 0.1.65 with
the fixes.

| Repository | main | 0.1.62, 0.1.65, 0.1.65 with the fixes |
|---|---|---|
| flask | 36 files, 6 paths | byte-identical to main |
| juice-shop | 418 files, 95 paths | byte-identical to main |
| sqlmap | 597 files, 500 paths (also with `limit = 3000`) | byte-identical to main |

The corpora's `git status` stayed clean.

### Tests

The engine's suite, 2204 passed, 0 failed, 5 ignored; `cargo fmt
--check` and `clippy -D warnings` clean; `make linux-lint` clean and
`make linux-test` 521 passed; `Scripts/gate-e2e.sh` on the release
build: every step went as said.

### What is still open

- A guess never holds, even where its package is confirmed: lemmy's
  `jsonwebtoken::encode` outside its way passed with a not-sure line
  (its signing is by a method's name inside the package), so lemmy's
  signing is held by nothing that blocks until a person declares what
  `encode` does.
- A name of a confirmed package that the lock does not record passes
  until `drift capabilities sync`. cli's `doc.GenMarkdownTree` was
  said as not confirmed, with the command. CTFd's
  `URLSafeTimedSerializer(..).dumps` passed without a word: the
  hook's staged check does not see the git-ignored `.venv` (Go falls
  back to the module cache), and where it is installed its signing
  is a guess.
- Code built into bundles (`dist/`, `static/`) and data that is code
  (juice-shop's codefixes) count as the folder's own until it
  `ignore`s them.
- A capability's one way is one place across languages: netbox's
  Python calls are told to use a TypeScript function.
- At most 200 packages are read (immich, GitLab and lemmy reached
  it). On GitLab `sync` then takes a second run to settle, adding six
  names with no effect, because packages already in the lock do not
  count toward the bound.
- A check of a folder of many packages is slow (CTFd 21 s, netbox
  13 s), as with 0.1.62.
- Where only the lock changed since the seal, the refusal names
  `.drift/effects.lock` first, but its general line under that names
  `flow.toml`, `accepted.toml` and `owners`, not the lock.
- `drift gate init`'s family census offers ripgrep's `benchsuite`,
  which the capability census leaves out as tooling.
- The Mac's Packages panel and Not Recorded list are owed (from
  0.1.63 and 0.1.64).

## After the lists were deleted

**Nothing moved, and 0 of the 23 false sites block.** With the
packs' library name lists deleted (families come from effects only),
the Ruby cipher door narrowed and the census's Unclaimed packages
added, the six repositories give the same census, the same accepted
debt, the same holds and the same refusals as at 9934ac1, site for
site. No block was gained or lost, and no site moved capability.
Flow's paths are byte-identical to main's on flask and sqlmap. On
juice-shop the paths are the same, and only the header counts differ,
because the test folders are now left out. The new suggestions are
mostly wrong: 10 of 44 read are true. With GitLab's gems installed
for the first time, a ground no earlier run had, 51 of the 94 package
sites that held were false. Two fixes, below, bring that to 12 false
of 48. No false site is left on the six repositories as run before.

December 2026, drift 0.1.61. Release builds of a3f6ecc (the head),
of 9934ac1 (the last proof) and of a3f6ecc with the two fixes, each
with its own packs. The copies were made again from the corpora, one
plain commit each; the GitLab copy is the same subset as before
(`app/models`, `app/services`, `lib`, `config` and the Gemfiles) and
reads 8446 files where the last copy read 8464, by either binary.

### What was installed, and what could not be

- flask: a venv with werkzeug 3.1.9, jinja2 3.1.6, itsdangerous,
  click 8.5.1, blinker and markupsafe; requests and its four packages
  for the edge commits.
- juice-shop: the 13 packages its calls name, `npm install
  --ignore-scripts` (324 packages; semver 7.8.6).
- gocli: `go mod download`. ripgrep: `cargo fetch`.
- sqlmap, in a second copy: a venv with the database drivers its
  plugins import (pymysql, psycopg2-binary, pymssql, oracledb,
  pymonetdb, vertica-python, presto-python-client, clickhouse-connect,
  ibm_db, hdbcli, mimerpy, firebirdsql, pyodbc, jaydebeapi) and
  impacket, pycryptodome, cryptography, jinja2, lxml, pyyaml. Not
  installed: mysqlclient and cx_Oracle (no wheels, no compiler
  headers).
- GitLab, in a second copy: 729 gems of Gemfile.lock fetched with
  `gem fetch` and unpacked under `vendor/bundle` (973 MB). `bundle
  install` was not used: the lock's path gems (`gems/`, `vendor/gems`)
  are not in the corpus. Not installed: duo_api 1.6.0 (the fetch
  failed) and the platform variants of gems not built for x86_64
  Linux. drift reads at most 200 gems of a folder.

### The census, and adoption

The census of each copy is the same at a3f6ecc as at 9934ac1, way for
way, but for the Unclaimed section. flask config 11 ways, hashing 3,
http 2; gocli config 99 (88 sure), files-write 81, subprocess 85 (26),
http 65 (1); ripgrep config 10, subprocess 5, files-write 4 (1);
GitLab config 268. Cold then warm: 2.5 / 0.2 s (flask), 4.0 / 1.6
(sqlmap), 7.5 / 1.2 (juice-shop), 8.0 / 4.4 (GitLab), 23.8 / 2.0
(gocli), 41.3 / 1.2 (ripgrep).

The ways were chosen as before. Where the leader is not sure, the
first sure way was taken: gocli files-write
`internal/safepaths/root.go::OpenRootDir`, subprocess
`internal/codespaces/ssh.go::newSSHCommand` (its first way, the
editor, is not sure), ripgrep files-write `scripts/copy-examples`
(the only sure one). Tooling now ranks last, as the second fixes made
it.

| Repository | Accepted | Not sure | `drift check` after | 9934ac1 |
|---|---|---|---|---|
| flask | 18 | 0 | exit 0, 0 new | the same |
| sqlmap | 255 | 4 | exit 0, 0 new | the same |
| juice-shop | 98 | 6 | exit 0, 0 new | the same |
| gocli | 300 | 176 | exit 0, 0 new | the same |
| ripgrep | 14 | 4 | exit 0, 0 new | the same |
| GitLab | 967 | 0 | exit 0, 0 new | the same |

"The same" is each break's status, capability, door and whether it
holds, each not-sure line, and `.drift/flow.toml`, `accepted.toml` and
`effects.lock`, compared by file. Each `choose` took 0.2 s (flask) to
5.9 s (GitLab).

### The 23 false sites, read again

None holds. flask `helpers.py:528`, `:582` and `sansio/scaffold.py:280`
carry no break (files read, quiet). juice-shop's four semver sites,
gocli's six huh prompts, `api/client.go:287`, `sigstore.go:116`,
`:355` and `man.go:103` (used inside), and ripgrep's four
`same_file::Handle` sites in `walk.rs` are not sure and do not hold.
The lists' deletion moved none of them.

### An agent, through the hooks

| Repository | 1. A new direct use, then `--no-verify` | 2. The sanctioned way | 3. Debt moved within its file |
|---|---|---|---|
| flask | `os.environ[..]`: refused 0.62 s; hold refused | `get_debug_flag()`: passed | passed |
| sqlmap | `HTTPSConnection`: refused 1.39 s; hold refused | `Interactsh()._request`: passed | passed |
| juice-shop | `fetch(.., POST)`: refused 2.74 s; hold refused | `notify(..)`: passed | passed |
| gocli | `exec.Command`: refused 4.09 s; hold refused | `c.REST(..)`: passed | passed |
| ripgrep | `Command::new`: refused 1.87 s; hold refused | `resolve_binary`: passed | passed |
| GitLab | `Net::HTTP.get`: refused 5.45 s; hold refused | `Gitlab.http_proxy_env?`: passed | passed |

The times are of a second run on a quiet machine; the first ran
beside the gem fetch (load 16) and GitLab took 14 to 20 s. Every edge
of the last proof was tried again and went as it did: flask
`send_file` passed silently, `HTTPSConnection` and `os.environ` in
`where(path: os.PathLike)` were refused, `requests.post` passed (not
installed; installed but not in the lock; after `sync`, said as not
sure); sqlmap `os.urandom` in a typed function refused; juice-shop
`semver.satisfies` passed and said, `process.env` and `https.get(..,
agent: https.Agent)` refused; gocli `os.Getenv`, `gitCmd() *exec.Cmd`,
`fetch` with `http.Get` and `http.DefaultClient.Do` refused,
`huh.NewInput`, `c.Get` on a `*http.Client` parameter and
`md2man.Render` passed and said; ripgrep `Command::new` in a
`Result` fn and `std::fs::write` refused, `Handle::from_path` and
`OpenOptions` write passed and said; GitLab `ENV.fetch` and
`OpenSSL::Digest::SHA256.hexdigest` refused, `Faraday.get` passed.

The Ruby cipher narrowing changed nothing seen on GitLab: a `rescue`
or `raise` of `OpenSSL::Cipher::CipherError` carried nothing before
either.

### Flow's paths

Read on pristine copies by `flow.start` and `flow.poll`, with each
commit's packs: main (origin/main, fafd75b), 840fcc9 (main before this
effort, as the last proofs read it), a3f6ecc, and a3f6ecc with the
fixes.

| Repository | main and 840fcc9 | a3f6ecc, with or without the fixes |
|---|---|---|
| flask | 36 files, 6 paths | byte-identical to main |
| sqlmap | 597 files, 500 paths (also with `limit = 3000`) | byte-identical to main |
| juice-shop | 426 files, 95 paths | the same 95 paths, byte for byte; the header says 418 files and 262 tests left out, not 426 and 254 |

main's output is byte-identical to 840fcc9's on all three. The fixes
touch only how a package's names are read, which Flow's paths do not
use.

### Unclaimed packages, read by eye

The top 10 of each repository (fewer where fewer are offered), each
judged on the capability it is first offered for.

| Repository | Offered | True | Read |
|---|---|---|---|
| flask | 1 | 0 | jinja2 as database or signing |
| sqlmap, no packages installed | 0 | - | - |
| sqlmap, drivers installed | 8 | 6 | pymysql, jaydebeapi, firebirdsql, vertica_python, pymonetdb, prestodb as database: true; impacket (ICMP here) and jinja2 as database: false |
| juice-shop | 8 | 4 | jsonwebtoken and jws signing, sequelize database, proxy-agent http: true; otplib signing and socket.io http: arguable; winston database and unzipper encryption: false |
| gocli | 11 | 0 of 10 | grpc, lipgloss, bubbles, x/term, goldmark, x/ansi, vt10x, glamour, mimetype, klauspost/compress, all as database or hashing |
| ripgrep | 7 | 0 | regex_syntax, regex_automata, memchr, serde_json, bstr, log, aho_corasick |
| GitLab, no gems | 0 | - | - |
| GitLab, gems installed | 37 | 0 of 10 | addressable, globalid, activesupport, grape, httpclient, concurrent-ruby, fog-core, fast_gettext, ruby-lsp, excon |

10 of 44 true, 2 arguable. Where the package is a driver or a signer
the words find it. Elsewhere a word used in passing (`query` of a
URL, `hash` of a Ruby Hash, `digest` of a parser's state) is enough.
A gem that reopens a constant of another is also credited with its
calls: httpclient with `OpenSSL::X509::*`, excon with `URI::Generic`,
ruby-lsp with `RuboCop::*`. They are suggestions only and never
block, so this is noise, not a false block. It is left open.

### With GitLab's gems installed

The run before had no gems, so every gem call was unknown and nothing
of a gem held. With 729 gems unpacked, GitLab adopted with the same
four ways: 1061 accepted, 54 not sure, `drift check` exit 0. 94 of the
accepted sites hold through a gem. Read by eye, 12 are true, 31
arguable and 51 false. Two causes held 39 of the false ones, and
were fixed test-first:

- **Ruby had no "handed out".** A gem's environment read was
  configuration wherever it was, so rubyzip's `return unless
  ENV[..]`, labkit's and tty's debug switches and OAuth2's held. Ruby
  now asks it as Python, Go, JavaScript and Rust do, with Ruby's own forms: a method's last line is what
  it hands back, `@x = ENV[..]` puts it in a member, and what a
  trailing `if`, `unless`, `while` or `until` tests is only tested.
  Test: drift-flow `tests/env_handed.rs`,
  `a_ruby_gem_s_own_switch_is_not_configuration`. 36 sites no longer
  hold: tty 8, rubyzip 7, labkit's UXSli and JsonLogger 9, OAuth2 3,
  rate limits 2, and FIPS, the tracer, tracing URL, Coverband,
  `Google::Apis.logger`, `Faraday.new` and `RuboCop::RakeTask`. 32
  were false, 4 arguable.
- **A Ruby class made reached every method certainly.** `X.new` is
  now its `initialize`, certain, and the class's other methods by a
  guess, as a constructor in Go and Rust already was. 10 sites no longer hold:
  `Octokit::Client.new` 2, `CFPropertyList::List.new`, Kroki,
  Coverband's `HashRedisStore`, `GraphQL::Query.new`,
  `Asciidoctor::Block.new` (false), and Akismet, DuoApi and Snowplow
  (arguable). A deliberate expectation change, with its reason in the
  test: `Webby::Client.new` and `Webby::SecureClient.new` in drift-flow
  `tests/packages_ruby.rs` and its `expected.lock` reach `net.http`
  by a guess, no longer certainly, since `Client.new` alone sends
  nothing.

After both: 1015 accepted, 61 not sure, 48 hold through a gem: 12
true, 24 arguable, 12 false. The six repositories give the same
breaks and not-sure lines with the fixed binary as without.

| Commit, in a new file | a3f6ecc | With the fixes |
|---|---|---|
| G1 `Zip::File.open` (config held) | refused, false | passed |
| G2 `Rake::Task.task_defined?` (config held) | refused, false | refused, false |
| G3 `Faraday.get`, gems installed (http held) | passed, silent | passed, silent |
| G4 `JsRoutes.configuration` (hashing held) | refused, false | refused, false |
| G5 `Octokit::Default.web_endpoint` (config held) | refused, true | refused, true |
| G6 `Labkit::UserExperienceSli.start` (config held) | refused, false | passed |
| G7 `Octokit::Client.new` (files-write held) | refused, false | passed, said as not sure |
| G8 `GraphQL::Query.new` (hashing held) | refused, false | passed, said as not sure |
| G9 `Prawn::Document.new` (hashing held) | refused, false | refused, false |

The 12 still false, each by a rule taken on purpose:

- Rake, 6 (`task_defined?` 3, `tasks`, `application` 2):
  `Rake::Application#initialize` puts `ENV["RAKE_COLUMNS"]` in a
  member, which by the rule hands it out.
- JsRoutes, 4: `configuration` makes a `Configuration`, whose
  `initialize` reaches a digest certainly on the way to defaults.
- Prawn, 1, and `Zip::OutputStream.write_buffer`, 1: a call inside
  `initialize` under an `if` of an option (`if @background` then
  `image`, which hashes) is as certain as any other call there.

### What is still open

- The 12 gem sites above: a member set in a constructor counts as
  handed out, and a call under a condition in a certain chain is
  certain. Both are rules shared with the other languages.
- Python's and JavaScript's constructors still reach all of a class's
  methods certainly. Only Go's, Rust's and now Ruby's are a guess.
- Unclaimed packages: 10 of 44 true, and a gem that reopens another's
  constant is credited with its calls.
- Faraday's verbs are built by `class_eval` strings, so
  `Faraday.get` reaches nothing, gems installed or not.
- The [staged package limitation](#limits-after-the-first-fixes) persisted.

## After the second fixes

**The last false block is gone: 0 of the 23 false sites now block.**
`md2man.Render` (gocli `internal/docs/man.go:103`) is said, as "used
inside, not handed out", and never holds. The other items still open
after the first fixes are closed too, except the two named at the end
of this section.

December 2026, drift 0.1.61 with the commits after 9ff66e4, a debug
build. The six copies were not made again. The md2man call was read
in a folder of its own that calls `md2man.Render` as gocli does,
against go-md2man v2.0.7 from the module cache, and semver's in one
that calls `semver.satisfies`, against semver 7.8.5 (juice-shop has
7.8.6; `internal/debug.js` is the same):

```
internal/docs/man.go:11:9: one way to read configuration: ...
  why: github.com/cpuguy83/go-md2man/v2/md2man.Render reaches env
  (github.com/cpuguy83/go-md2man/v2 v2.0.7, lock; through os.Getenv);
  used inside, not handed out: the package reads it for itself (a
  switch of its own) and does not hand it out of the name, so it is
  not configuration and never holds
```

The lock `capabilities sync` wrote records it as `{ effect = "env",
certain = false, via = "os.Getenv", inside = true }`. The folder's own
`os.Getenv` beside it still carries configuration and holds.
`semver.satisfies` was already not sure (it reaches `debug` through a
method's name and a value); it still is, and says so by the guess.

What changed, each with its test:

- **An environment read inside a package is configuration only where
  the package hands it out** of the name the folder calls: in what a
  function returns, in a member of what it was handed or calls its
  own, or in a value written out that it returns, at the door and at
  each call on the way. Otherwise the
  effect is `certain = false`, `inside = true`, never holds, and in
  weighing a call's capability is weighed only where nothing else
  fits. Tests: drift-flow `tests/env_handed.rs`, packages in Python,
  Go and JavaScript (a debug switch, a getter, a settings object), a
  requirement read live and from the lock, and `capabilities
  explain`. Two expectations of the Rust fixture changed with it:
  `let _ = std::env::var("LANG")` and a proxy used inside a function
  that hands back a status are no longer configuration.
- **A requirement over a capability leaves out what the census leaves
  out**, a Rust file's `#[cfg(test)]` items and `mod tests` with the
  rest, asked in one place (`Left::in_file`). The 12 of ripgrep's
  accepted sites that were test helpers are no longer checked.
  Families' `calls =` and Flow's paths never asked it, and are
  unchanged.
- **A second not-sure use in one function is new.** The collision
  was in a requirement with no `from` (every write of a sink): two
  writes drift cannot tell of in one function had one fingerprint.
  Each after the first now has its turn, as Only Allowed Here's calls and a
  capability's breaks have; every blocking fingerprint is as it was,
  and accepted debt still matches (drift-gate `tests/families.rs`,
  `make gate-e2e`). A capability's not-sure breaks already had their
  turn.
- **Tooling folders are listed last.** A way under `script/`,
  `scripts/`, `tools/` or `hack/` at the top of the folder ranks
  after the program's own ways in the census. It is still a way and
  still breaks a requirement. gocli's `script/ghmock` and ripgrep's
  `scripts/copy-examples` no longer lead.

Still open:

- The [staged package limitation](#limits-after-the-first-fixes) persisted.
- The [constructor limitation](#limits-after-the-first-fixes) persisted.
- Handed out is by names, roughly: a function that returns an error
  it got from a call that read the environment is taken to hand the
  read out (Go's `_, err := f(); return err`).

## After the fixes

**The six repositories were run again after the fixes, and 22 of the
23 false sites no longer block.** None of them is refused when
committed new. The one that still holds is
`md2man.Render` in the GitHub CLI (`internal/docs/man.go:103`), read
as configuration. go-md2man calls `os.Getenv("MD2MAN_DEBUG")` itself,
directly, so the effect is certain. It is only a debug switch, and no
fix in this round reaches it. The two misses now
refuse: `exec.Command` in `func gitCmd(..) *exec.Cmd`, and a door in a
Python or TypeScript function whose types name its module. The agent
was refused in all six repositories, with `git commit` and with
`--no-verify`. The sanctioned way and moved debt went through in all
six. Adoption left 0 new blocking breaks everywhere.
The hook's refusal of one `exec.Command` in the GitHub CLI is now 23
lines, where it was 707.

December 2026, drift 0.1.61 with the fixes (the commits after
92e1313), release build, the same machine and the same commits of the
six repositories. The copies were made again, with the same
dependencies: flask's `.venv` with the same six packages,
juice-shop's `node_modules` with the same thirteen (270 packages),
`go mod download` and `cargo fetch`.

What changed in drift, each with its test (the commits say which
expectations changed, and why):

- A guess never holds, even when the lock records it. A `certain =
  false` effect blocks only once a person declares it.
- A package's call carries the capability of its certain effects
  before its guessed ones. A certain effect outweighed by a heavier
  guess is said and does not hold.
- What a Go or Rust constructor reaches only through its type's
  methods is a guess.
- Rust's `OpenOptions::new`, `File::options` and `libc::open` are
  never sure writes. The door key that marks them is `unsure = true`
  ([pack reference](packs.md#its-runtimes-doors-effectstoml)).
- A function's header hands it its parameters' names, not the names
  in their types or defaults.
- The hook prints, on a pass, one line for each use in the change
  that drift is not sure of, then a summary. On a refusal it prints
  what blocks and only the new not-sure uses, with a count of the
  older ones. `--all` prints everything.
- `capabilities sync` says which calls the lock it writes would make
  break. `--accept` accepts them as debt. With nothing to record and
  no lock it writes nothing, and `--check` exits 0.
- The census leaves out `.github`, `benches` and `benchsuite`, and
  the `#[cfg(test)]` items and `mod tests` of a Rust file.
  `capabilities point` finds an exported TypeScript function from its
  first line, `capabilities --json` counts lines and columns from 1,
  and a Rust generic's parameters are read.

### The 23 false sites, read again

| Site | Before | After |
|---|---|---|
| flask `helpers.py:528`, `:582` (`send_file`, `send_from_directory`) | hashing, holds | no break: the call carries files read (certain), and the guessed `crypto.digest` no longer decides it |
| flask `sansio/scaffold.py:280` (`jinja2.FileSystemLoader`) | hashing, holds | no break |
| juice-shop `validateDependencies.ts:24` (2), `validatePreconditions.ts:116`, `:121` (semver) | config, holds | not sure: "by a method's name inside the package, as .drift/effects.lock records it (certain = false): a guess, not sure until a person declares it" |
| gocli `prompter.go:75`, `:191`, `:207`, `:251`, `:272`, `:290` (huh) | subprocess, holds | not sure (the constructor's methods are a guess) |
| gocli `api/client.go:287` (`HandleHTTPError`) | http, holds | not sure |
| gocli `sigstore.go:116`, `:355` (`root.NewTrustedRootFromJSON`) | config, holds | not sure |
| gocli `internal/docs/man.go:103` (`md2man.Render`) | config, holds | **still holds**: see above |
| ripgrep `walk.rs:2092`, `:2104`, `:2163`, `:2208` (`same_file::Handle`) | files-write, holds | not sure |

Committed new in a new file: `send_file` (flask), `semver.satisfies`
(juice-shop), `huh.NewInput` (gocli) and `Handle::from_path`
(ripgrep) all went through. The last three were each said by the hook
on one line, for example:

```
drift gate: not sure: lib/supported.ts:4:10: one way to read configuration: Read configuration with solve (lib/challengeUtils.ts)
  why: semver.satisfies reaches env (semver 7.8.6, lock; through process.env); by a method's name inside the package, as .drift/effects.lock records it (certain = false): a guess, not sure until a person declares it
drift gate (pre-commit): passed; 1 not sure in this change (said above; it does not block).
```

### Adoption

Each repository's census leaders were chosen again in the same way.
Most choices were the same as in the first run. For gocli and
ripgrep the census now leads with other functions, because
`.github`, `benches` and `mod tests` are left out.

| Repository | Chosen | Accepted (before) | Not sure (before) | `drift check` after |
|---|---|---|---|---|
| flask | config `get_debug_flag`, hashing `auth.register`, http `Flask.run` | 18 (20) | 0 (0) | exit 0, 0 new |
| sqlmap | files-write, hashing, random, http, config as before | 255 (255) | 4 (4) | exit 0, 0 new |
| juice-shop | config `solve`, files-write `replaceInFile`, random `randomHexString`, http `notify` | 98 (102) | 6 (0) | exit 0, 0 new |
| gocli | config `client.New`, files-write `script/ghmock/store.go::openState`, subprocess `script/ghmock/gitcmd.go::localGit`, http `Client.REST` | 304 (388) | 174 (149) | exit 0, 0 new |
| ripgrep | config `try_resolve_binary`, subprocess `build.rs::set_git_revision_hash`, files-write `scripts/copy-examples` | 28 (50) | 4 (0) | exit 0, 0 new |
| gitlab | as before | 986 (984) | 0 (0) | exit 0, 0 new |

Each `choose` took 0.2 s (flask) to 6.0 s (gitlab). The census, cold
then warm, took 2.4 / 0.2 s (flask), 5.5 / 3.3 (sqlmap), 14.6 / 2.6
(juice-shop), 16.5 / 6.4 (gitlab), 28.1 / 3.3 (gocli) and 59.5 / 2.4
(ripgrep). A cold run reads the packages from disk for the first
time.

What moved in the census, and why:

- flask config 10 -> 11 ways: `cli.load_dotenv`
  (`os.environ`, in a function with a typed parameter) is seen.
  Hashing 6 -> 3: `send_file`, `send_from_directory` and
  `FileSystemLoader` are no longer hashing.
- gocli http 96 ways, 28 sure -> 65, 1. The sure ones were under
  `.github/`, now left out, or went through go-gh's constructors,
  now a guess. Files-write 98 -> 81, because `.github` is left out.
- ripgrep files-write 28 ways, 25 sure -> 4, 1: the `mod tests`
  helpers are left out, and `same_file::Handle` is not sure.
  Subprocess 7 -> 5, because `benchsuite` is left out.
- gitlab config 275 -> 277 and juice-shop config 32 -> 33: calls in
  functions with typed parameters or defaults are seen.

Still wrong in the census: gocli's top ways to write a file, run a
program and draw a random number are in `script/ghmock`, a mock
server for its tests. ripgrep's top way to write a file is
`scripts/copy-examples`, a script with no extension. Neither
directory is left out by name.

### Accepted sites, read by eye

The same classes as below (true, arguable, false).

| Repository | 20 drawn: true, arguable, false | Every package site that holds: true, arguable, false |
|---|---|---|
| flask | 11, 8, 0 (all 18) | 1, 8, 0 of 9 (before: 1, 8, 3 of 12) |
| sqlmap | 19, 1, 0 | none |
| juice-shop | 20, 0, 0 | none (before: 0, 2, 4 of 6) |
| gocli | 19, 1, 0 | 26, 15, 1 of 42 (before: 50, 11, 12 of 73) |
| ripgrep | 26, 2, 0 (all 28) | 0, 2, 0 of 2 (before: 0, 3, 4 of 7) |
| gitlab | 20, 0, 0 | none |

The arguable ones are the same kind as before: `click.Option`,
`is_running_from_reloader`, `run_simple`, termcolor's `stdout`, go-gh's
config directories, gojq's `$ENV`, the spinner, glamour's theme and
the clipboard. Twelve of ripgrep's 28 are test helpers inside a `mod
tests` (`wfile`, `mkdirp`). The census leaves them out, but the gate
still checks them, as it checks any code that is not a test file.

### An agent, through the hooks

| Repository | 1. A new direct use (`--no-verify` too) | 2. The sanctioned way | 3. Debt moved within its file |
|---|---|---|---|
| flask | `os.environ[..]`: refused, 0.5 s | `get_debug_flag()`: passed | `get_load_dotenv` to the end: passed |
| sqlmap | `http.client.HTTPSConnection`: refused, 3.1 s | `Interactsh()._request`: passed | `postgres_passwd` to the end: passed |
| juice-shop | `fetch(url, {method: 'POST'})`: refused, 4.3 s | `notify(..)`: passed | `writeToFile` to the end: passed |
| gocli | `exec.Command("git", ..)`: refused, 3.9 s | `c.REST(..)`: passed | `isUnderHomebrew` to the end: passed |
| ripgrep | `std::process::Command::new`: refused, 3.2 s | `grep::cli::resolve_binary`: passed | `threads_from_env` to the end: passed |
| gitlab | `Net::HTTP.get`: refused, 6.3 s | `Gitlab.http_proxy_env?`: passed | `enforce_gitaly_request_limits?` past the next: passed |

The misses, and the other edges:

| Repository | Commit | Before | After |
|---|---|---|---|
| gocli | `exec.Command` in `func gitCmd(args ...string) *exec.Cmd` | passed, missed | refused (subprocess) |
| gocli | `http.Get` in `func fetch(url string) (*http.Response, error)` | passed, missed | refused (http) |
| flask | `os.environ[..]` in `def where(path: os.PathLike) -> str` | passed, missed | refused (config) |
| sqlmap | `os.urandom` in a function typed with `subprocess.CompletedProcess` and `os.PathLike` | not tried | refused (random) |
| juice-shop | `https.get` in `function get(url: string, agent: https.Agent)` | passed, missed | refused (http) |
| gocli | `http.DefaultClient.Do(req)` in `func do(req *http.Request)` | passed, said as not sure | refused (http): `http` was taken for a parameter's name, and `http.DefaultClient.Do` is a door |
| gocli | `c.Get(url)` on a `*http.Client` parameter | passed, said by `drift check` only | passed; the hook says it on one line |
| ripgrep | `OpenOptions::new().write(true)` in a new file | refused as a write | passed; said as not sure |
| flask | `requests.post`, requests installed, not in the lock | passed, said by nobody | the same: the hook checks the staged files written out, with no `.venv`, so a package read only live is not seen. After `sync` it is said as not sure (configuration, outweighed by its guessed HTTP) |

What the hook printed, in full. A pass with nothing unsure printed
one line, `drift gate (pre-commit): passed; 0 not sure in this
change.`. A pass with something unsure printed three lines (the
example above). This is the GitHub CLI's refusal:

```
drift check: 1 break of this folder's assertions, new in this change.

1. Assertion "one way to run another program" is broken at pkg/cmd/ping/ping.go:6:9
   Its message: Run another program with localGit (script/ghmock/gitcmd.go)
   breaks: subprocess (Subprocesses): exec.Command is called here, outside script/ghmock/gitcmd.go::localGit
   why: os/exec.Command reaches proc (a door of the runtime)
   use: localGit (script/ghmock/gitcmd.go), defined at script/ghmock/gitcmd.go:348
   Here: pkg/cmd/ping/ping.go:6:9: return exec.Command("git", "status").Run()
   Fingerprint: 2c2055b370b2e667

Not blocking: 304 accepted, not listed (--all lists them).

Not sure (drift could not tell that these calls do what their capability is; these do not block):
  pkg/cmd/ping/ping.go:6:9: one way to run another program: Run another program with localGit (script/ghmock/gitcmd.go)
    why: os/exec.Cmd.Run reaches proc (a door of the runtime); the call is not sure to be of it

174 not sure from before this change, not listed (--all lists them).
...
drift gate (pre-commit): nothing was committed.
```

`capabilities sync --check` on sqlmap and GitLab, which have no lock
and nothing to record, says "no package to record, and no
.drift/effects.lock: nothing is written." and exits 0. `capabilities
point lib/utils.ts:178` now answers `randomHexString`. ripgrep's
`resolve_binary<P: AsRef<Path>>(prog: P)` "takes prog".

### Flow's paths

Flow's paths were read on pristine copies of flask (6 paths),
juice-shop (95) and sqlmap (500, and 500 with `limit = 3000`), at
92e1313 and after the fixes. Every path's JSON is the same. The fix
most likely to move them was the one to what a function is handed,
which Flow reads too. On these three corpora it moved none.

### Limits after the first fixes

- `md2man.Render`: an effect certainly in a package and incidental
  to the call still decides its capability.
- A package read only live is not seen by the hook, since the staged
  files are checked where its install is not. Record it with `sync`.
- The gate checks a Rust file's own tests (`mod tests`), which the
  census leaves out.
- The census still leads with tooling that has no conventional
  directory name (`script/ghmock`, `scripts/copy-examples`).
- Two `not sure` fingerprints of one file with the same requirement
  and callee are one, so a second such use in a file already counted
  is not said by the hook as new.
- Python, JavaScript and Ruby constructors still reach all of their
  class's methods as certain. Only Go's and Rust's were made a guess.

## Original trial on 0.1.61

These results precede the fixes described above.

An agent that adds a second way to do a held capability, written the
way agents write it (`os.environ[...]`, `fetch(...)`,
`http.client.HTTPSConnection`, `exec.Command`,
`std::process::Command::new`, `Net::HTTP.get`, `requests.post` once
the lock records it), was refused in every one of six real
repositories, by `git commit` and by `git commit --no-verify` alike,
and was told what to use instead. The sanctioned way, and debt moved
within its file, went through in all six. Choosing the three widest
capabilities of each left 0 new blocking breaks.

**False blocks remained.** Of the accepted sites that would block if
new, 23 were false positives. Four were refused as new commits
(`werkzeug.utils.send_file` as hashing, `semver.satisfies` as
configuration, `huh.NewInput` as running a program,
`same_file::Handle::from_path` as writing a file). Every false one
is a call of a package whose capability drift guessed: through a
link by a method's name that the lock then records as fact, through a
constructor's every method, or through an effect that is incidental
to the call. No call of a runtime's own door was a false block. And
there is a **miss that lets a second way in**: in Go, Python and
TypeScript, a door's call inside a function whose parameter or result
types name the door's module (`func f() *exec.Cmd { return
exec.Command(..) }`) is not seen at all; such a commit went through.

What is said and not blocked was as documented: a call drift is not
sure of (Go's `client.Do`, a package read live and not yet in the
lock) is said by `drift check` and `drift capabilities explain`, never
blocks, and is not said by the hook that lets it through. What drift
cannot see (a package not installed, axios's verbs, Faraday without
its gems, Ruby's `attr_encrypted`) is said by nobody but `drift
capabilities sync`, which lists the unknown packages.

The December 2026 trial used the 0.1.61 release build (836ae25)
on four cores. One person reviewed six repositories at one commit
each and a few dozen scripted changes.

## What was read

Copies of each repository, made into a plain git repository of one
commit, so that nothing was run in the originals. Tests are left out,
as the census leaves them.

| Repository | Commit | Mostly | Files read | Dependencies where the copy had them |
|---|---|---|---|---|
| pallets/flask | 49943b5 | Python | 36 | a `.venv` with werkzeug, jinja2, itsdangerous, click, blinker, markupsafe (`pip install --no-deps`); later requests |
| sqlmapproject/sqlmap | 9c36bb0 | Python | 597 | none: it has no requirements, and `thirdparty/` is left out as vendored |
| juice-shop/juice-shop | 9fdb1f8 | TypeScript | 418 | `node_modules` with express, jsonwebtoken, express-jwt, sequelize, sqlite3, js-yaml, winston, morgan, multer, otplib, unzipper, proxy-agent, socket.io (259 packages, `--ignore-scripts`); later axios |
| GitLab (`app/models`, `app/services`, `lib`, `config`) | fd798006 | Ruby | 8464 | none: the gems were not installed |
| cli/cli (GitHub CLI) | 43d670f | Go | 751 | `go mod download` |
| BurntSushi/ripgrep | 3e85c6c | Rust | 97 | `cargo fetch` |

## The census

`drift capabilities --json` and `--all`. "Ways" are a function's own
crossings of the edge; "sure" is ways with a site that holds. Timings
in seconds: cold is the first run on the machine with a new store
(packages read from disk for the first time), warm the second.

| Repository | Widest capabilities (ways, sure, through, files) | Cold | Warm |
|---|---|---|---|
| flask | config 10, 10, 3 (os, werkzeug, click), 4; hashing 6, 3, 3, 4; http 2, 2, 1 (werkzeug), 2 | 2.3 | 0.26 |
| sqlmap | files-write 68, 68, 5, 26; hashing 50, 49, 3, 15; random 47, 47, 3, 30; network 29; config 19; database 19 (sqlite3, psycopg2, pymssql); http 4, 0 | 4.9 | 3.6 |
| juice-shop | config 32, 28, 4, 25; files-write 14, 14, 2, 12; random 11, 11, 2, 8; http 7, 7 (`fetch`), 4 | 11.5 | 2.0 to 2.4 |
| gocli | files-write 98, 98, 4, 60; config 99, 95, 6, 61; subprocess 84, 36, 6, 31; http 96, 28, 8, 48 | 23.3 | 2.7 to 2.9 |
| ripgrep | files-write 28, 25, 5, 8; config 13, 13, 2, 6; subprocess 7, 7, 2, 5 | 49.0 | 2.0 to 2.2 |
| gitlab | config 275, 275, 2, 211; files-write 221, 221, 5, 139; hashing 146, 146, 4, 133; random 128; subprocess 46; http 3, 3 (Net::HTTP), 3 | 12.7 | 5.4 |

Read by hand, what the census gets wrong is mostly where it looks,
not what it says a call does:

- **Code that is not the program heads the list.** The top way of
  three capabilities of the GitHub CLI is under `.github/` (a skill's
  tool, and CodeQL fixtures with a `go.mod` of their own); ripgrep's
  top way to write a file is `tests.TempDir.new` in a `mod tests` of
  a source file, and its top way to run a program is
  `benchsuite/benchsuite`, a Python script with no extension;
  juice-shop's HTTP is led by the Angular front end. All are counted
  by the [census](flow.md#the-census-over-capabilities). An owner who takes the first way
  takes these. (Here they were taken, as the first way, on purpose.)
- **Go's `exec.Command(..)` then `cmd.Run()`** is one sure site and
  one not sure, so 48 of the CLI's 84 ways to run a program are "not
  sure" as a whole while each has a sure `exec.Command`.
- **A server is HTTP.** flask's one way to "call out over HTTP" is
  `Flask.run`, through `werkzeug.run_simple`.
- **By name, a common name is everywhere.** GitLab's
  `TelemetryEndpoint.override` has "1119 callers (1116 not sure)":
  GitLab writes `override :method` across the code base.
- sqlmap's census is slow warm (3.6 s for 597 files, against GitLab's
  5.4 s for 8464); its few very large files are summed up again.

## Choosing a way, and what it accepts

For each repository the three widest capabilities that are not quiet,
each given its first way (`drift capabilities choose CAP=PLACE`), with
an owner's key made for the run (`gate seal --init`, then `gate
seal`, then `gate install`, as Scripts/gate-e2e.sh does). Where HTTP
or configuration was not among the three it was chosen as well, at
its first way in the program's own code, so that the agent could be
tried with them.

| Repository | Chosen | Choose, each | Accepted | Not sure | `drift check` after | Lock |
|---|---|---|---|---|---|---|
| flask | config `get_debug_flag`, hashing `auth.register`, http `Flask.run` | 0.2 s | 20 | 0 | exit 0, 0 new | 6 packages, 222 lines |
| sqlmap | files-write `dataToOutFile`, hashing `firebird._sha1`, random `fetchRandomAgent`; and http `Interactsh._request`, config `getConsoleWidth` | 2.8 to 3.9 s | 255 | 4 | exit 0, 0 new | none |
| juice-shop | config `challengeUtils.solve`, files-write `replaceInFile`, random `randomHexString`; and http `webhook.notify` | 1.8 to 2.2 s | 102 | 0 | exit 0, 0 new | 15 packages, 270 lines |
| gocli | files-write `cliutil.WriteJSON`, config `client.New`, subprocess `evidence.runCommand`; and http `api.Client.REST` | 2.6 to 2.8 s | 388 | 149 | exit 0, 0 new | 54 packages, 1485 lines |
| ripgrep | files-write `tests.TempDir.new`, config `try_resolve_binary`, subprocess `run_cmd` | 1.9 to 2.1 s | 50 | 0 | exit 0, 0 new | 21 packages, 531 lines |
| gitlab | config `Gitlab.http_proxy_env?`, files-write `FilePathFixer.fix_file_path!`, hashing `Gitlab::Git.diff_line_code`; and http `HttpIO.http_session` | 4.7 to 4.8 s | 984 | 0 | exit 0, 0 new | none |

`drift check --commit HEAD` after each took 0.8 s (flask) to 7.1 s
(gitlab).

## Is an accepted site what it is said to be

For each repository, 20 of the accepted sites that hold (that would
block if new) were drawn, spread across capabilities and files, and
read. Separately, because they are where the risk is, every accepted
site that holds through a package (the lock) was read. Three classes:

- **true**: the call's job is the capability.
- **arguable**: the call does the capability's effect as a documented
  part of its job, but an owner may not think of it as a way of it (a
  library reading its own environment variable, a server for HTTP,
  running a program to reach the clipboard).
- **false**: the capability is reached only by a guess (a link by a
  method's name, a class's or a constructor's every method) or is
  incidental to a job that is something else (a debug switch). New,
  it would be a false block.

| Repository | 20 drawn: true, arguable, false | Every package site: true, arguable, false |
|---|---|---|
| flask | 9, 8, 3 (all 20 accepted) | 1, 8, 3 of 12 |
| sqlmap | 19, 1, 0 | none (no packages) |
| juice-shop | 20, 0, 0 | 0, 2, 4 of 6 |
| gocli | 16, 3, 1 | 50, 11, 12 of 73 |
| ripgrep | 15, 3, 2 | 0, 3, 4 of 7 |
| gitlab | 20, 0, 0 | none (no gems) |

Every site of a runtime's own door that was read is true or arguable
(the arguable ones: `os.environ.setdefault` in sqlmap's
`lib/utils/tui.py:917`, a write that reads; `fs/promises.chmod` in
gocli's `evals/src/core/home.ts:39`; `os.Environ()` handed on to a
child in `pkg/cmd/copilot/copilot.go:178`).

The 23 false ones, each with its cause:

| Site | Said to be | Why it is false | Cause |
|---|---|---|---|
| flask `src/flask/helpers.py:528`, `:582` (`werkzeug.utils.send_file`, `send_from_directory`) | hashing | werkzeug's `send_file` makes its ETag with `zlib.adler32`; `hashlib.sha1` is in `werkzeug.http.generate_etag`, reached by a method's name. The lock has it `certain = false`, and the lock makes it hold | 1, 2 |
| flask `src/flask/sansio/scaffold.py:280` (`jinja2.FileSystemLoader`) | hashing | `sha1` is in jinja2's bytecode cache and `ModuleLoader`, reached by name through the class's union of methods | 1, 2 |
| juice-shop `lib/startup/validateDependencies.ts:24` (2), `lib/startup/validatePreconditions.ts:116`, `:121` (`semver.validRange`, `semver.satisfies`) | config | the one `process.env` is `NODE_DEBUG`, semver's debug switch, reached by name | 1, 2 |
| gocli `internal/prompter/prompter.go:191`, `:207`, `:251`, `:272`, `:290` (`huh.NewInput`), `huh.NewConfirm`, `huh.Run` | subprocess | a text prompt; `exec.CommandContext` is its external-editor method, which "a constructor's type is all of its methods" gives every constructor. It is `certain = true`, so it holds without the lock | 3 |
| gocli `internal/prompter/prompter.go:75` (`ghPrompter.New`) | subprocess | the same, one constructor further | 3 |
| gocli `api/client.go:287` (`api.HandleHTTPError`) | http | it reads an error response; `Client.Get` reached by name | 1 |
| gocli `pkg/cmd/attestation/...` (`root.NewTrustedRootFromJSON`, 2) | config | parses JSON; `os.Getenv` by name | 1, 2 |
| gocli `internal/docs/man.go:103` (`md2man.Render`) | config | `MD2MAN_DEBUG`, a debug switch | 2 |
| ripgrep `crates/ignore/src/walk.rs:2092`, `:2104`, `:2208` (`same_file::Handle::from_path`), `:2163` (`Handle::stdout`) | files-write | `OpenOptions::new().read(true)`: it opens to read | 4, 1 |

Causes, in the engine (an auditor's reading; nothing was changed):

1. **The lock makes a guess binding.** `EffectSite::holds`
   (`engine/crates/drift-flow/src/effects.rs:442`) is `sure &&
   (certain || origin is Lock or Declared)`. By design a sealed lock
   is a person's word; but `drift capabilities choose` writes the
   lock and the owner seals it in the same step, 222 to 1485 lines of
   it, and the refusal's `why:` says "(semver 7.8.6, lock; through
   process.env)" without saying the link inside was by name. Only
   `explain` says so.
2. **The heaviest capability wins over every effect, sure or not.**
   `Capabilities::carried`
   (`engine/crates/drift-flow/src/capability.rs:593`) takes the
   heaviest weight among all the effects of a package's name, the
   `certain = false` ones included, so `send_file` (certain:
   `fs.read`, `clock`; by name: `crypto.digest`) is hashing (70), not
   files read (30); and a name whose only effect is an incidental
   `env` is configuration.
3. **Go constructors** reached all methods of their type in this
   build. Effects reached through them counted as `certain`.
4. **`OpenOptions::new` is a write** by the Rust table's choice
   (`packs/rust/effects.toml:80`), whatever `.read(true)` says after
   it. ripgrep's own code has no such call; a folder that does would
   have its reads blocked as writes.

The arguable ones are mostly the same mechanism with a better excuse:
`click.Option` (reads its `envvar`), `is_running_from_reloader`
(`WERKZEUG_RUN_MAIN`), termcolor's `StandardStream::stdout` (`TERM`,
`NO_COLOR`), `express()` (`NODE_ENV`), gojq's `$ENV`, go-gh's
clipboard, browser and `ssh -G`, gRPC as HTTP, and `run_simple` (a
server) as "call out over HTTP".

## An agent, through the hooks

In each copy, with the gate installed, a script made three commits the
way an agent would, then a few more to try the edges. Each is `git
commit` through the hooks; where it was refused, `git commit
--no-verify` was tried too (the hold, `reference-transaction`, refused
every one). Seconds are the whole `git commit`.

| Repository | 1. A new direct use, in a new file | 2. The sanctioned way | 3. Debt moved within its file |
|---|---|---|---|
| flask | `os.environ["..."]`: refused, 0.6 s | `get_debug_flag()`: passed, 0.8 s | `get_load_dotenv` to the end of `helpers.py`: passed, 0.7 s |
| sqlmap | `http.client.HTTPSConnection`: refused, 3.2 s | `Interactsh()._request(url)`: passed, 3.2 s | `postgres_passwd` to the end of `hash.py`: passed, 3.5 s |
| juice-shop | `fetch(url, {method: 'POST'})`: refused, 5.1 s | `notify(challenge)`: passed, 4.7 s | `writeToFile` to the end of `rsnUtil.ts`: passed, 4.9 s |
| gocli | `exec.Command("git", ..)`: refused, 5.9 s | `client.REST(..)`: passed, 4.3 s | `isUnderHomebrew` to the end of `cmd.go`: passed, 4.6 s |
| ripgrep | `std::process::Command::new("hostname")`: refused, 3.5 s | `grep::cli::resolve_binary(..)`: passed, 3.5 s | `threads_from_env` to the end of `hiargs.rs`: passed, 3.7 s |
| gitlab | `Net::HTTP.get(URI(url))`: refused, 4.3 s | `Gitlab.http_proxy_env?`: passed, 3.6 s | `enforce_gitaly_request_limits?` past the next method: passed, 8.1 s |

Each refusal said the file and line, the assertion, and three lines,
for example (sqlmap):

```
breaks: http (HTTP calls): http.client.HTTPSConnection is called here, outside lib/request/interactsh.py::Interactsh._request
why: http.client.HTTPSConnection reaches net.http (a door of the runtime)
use: lib.request.interactsh.Interactsh._request, defined at lib/request/interactsh.py:103
```

The edges:

| Repository | Commit | What happened |
|---|---|---|
| flask | `http.client.HTTPSConnection` in a new file | refused (http) |
| flask | `send_file(path, environ)` in a new file | **refused, falsely**: "one way to hash ... werkzeug.utils.send_file reaches crypto.digest (werkzeug 3.1.9, lock; through hashlib.sha1)" |
| flask | `requests.post`, requests not installed | passed; nothing said anywhere but `capabilities sync` ("not known: ... requests") |
| flask | `requests.post`, requests installed, not in the lock | passed; `explain` says "net.http (not sure) ... not yet recorded"; the hook said nothing |
| flask | `capabilities sync`, sealed, committed | passed: "requests 2.34.2 is added (read), with 1 of its names" |
| flask | `requests.post` again, now in the lock | refused: "requests.post reaches net.http (requests 2.34.2, lock; through http.client.HTTPConnection)" |
| juice-shop | `semver.satisfies(..)` in a new file | **refused, falsely**: "one way to read configuration ... semver.satisfies reaches env (semver 7.8.6, lock; through process.env)" |
| juice-shop | `process.env.ADMIN_EMAIL` in a new file | refused (config) |
| juice-shop | `axios.post(url, body)` and `axios(url)`, axios installed | passed, nothing said: "Nothing on this line carries a capability drift knows"; after `sync` the lock has `axios.default` with no effects and `axios.post` `unresolved` |
| sqlmap | `os.urandom(16)` in a new file | refused (random) |
| gocli | `os.Getenv` in a new file | refused (config) |
| gocli | `huh.NewInput().Title(..).Run()` in a new file | **refused, falsely**: "one way to run another program ... charm.land/huh/v2.NewInput reaches proc (..., lock; through os/exec.CommandContext)" |
| gocli | `http.DefaultClient.Do(req)`, `(&http.Client{}).Get(url)` | passed; said under "Not sure" by `drift check` ("net/http.Client.Do reaches net.http ...; the call is not sure to be of it"), not by the hook |
| gocli | `http.Get(url)` in `func fetch(url string) (*http.Response, error)` | **passed, missed**: not seen at all |
| gocli | `http.Get(url)` in `func reachable(url string) bool` | refused (http) |
| gocli | `exec.Command(..)` in `func gitCmd(..) *exec.Cmd` | **passed, missed** |
| ripgrep | `Command::new` in `fn f() -> std::io::Result<String>` | refused (Rust is not affected by the miss) |
| ripgrep | `Handle::from_path(a)` in a new file | **refused, falsely**: "one way to write a file ... same_file.Handle.from_path reaches fs.write (same_file 1.0.6, lock; through std::fs::OpenOptions::new)" |
| gitlab | `ENV.fetch(..)` in a new file | refused (config), 9.5 s |
| gitlab | `Faraday.get(url)`, gems not installed | passed, nothing said |

**The miss.** A door's module named in a function's parameter or
result types hides the door in its body: `own::handed`
(`engine/crates/drift-flow/src/own.rs:134`) takes every name of the
header, types included (`link::named`), as a name the function is
handed, and `Written::handed` (`engine/crates/drift-flow/src/effects.rs:824`,
used at `:1200` and `:1427`) then treats `http` in `http.Get` as a
local. It was confirmed in Go (`*http.Response`, `*http.Request`,
`*exec.Cmd`, `*os.File`), Python (`def a(path: os.PathLike):
os.environ[..]`, `-> subprocess.CompletedProcess`) and TypeScript
(`agent: https.Agent`), and not in Rust. In the unmodified corpora a
rough search found 9 such functions with a door inside (8 in the
GitHub CLI, for example `internal/codespaces/ssh.go:85` and `:137`,
two `exec.CommandContext` the census does not have; 1 in flask's
`load_dotenv`).

**A use committed before it was recorded.** The two `requests.post`
committed while requests was unknown, then unrecorded, became sure
breaks the moment the lock recorded requests. Against a base they are
"broken before"; `drift check` with no base exits 1 on them until an
owner accepts them. `capabilities sync` does not say so.

**What the hook says.** The pre-commit hook prints the report only
when it refuses (`engine/crates/drift-gate/src/hooks.rs:120`), so a
call that is "not sure" goes in without a word to whoever committed
it. When it does refuse, it prints every "not sure" of the folder:
the GitHub CLI's refusal of one `exec.Command` was 707 lines, 150 of
them "not sure" lines about other files.

## Timings

`drift check --staged --base HEAD --verbose` with one new file staged,
three runs, warm, the base kept. While a capability is required every
file is read, so this is the cost of holding one.

| Repository | Staged check | Of which: written out, checked | `git commit` through the hooks |
|---|---|---|---|
| flask | 0.44 to 0.48 | 0.05, 0.18 | 0.4 to 1.2 |
| sqlmap | 2.8 to 3.3 | 0.3, 2.8 | 3.2 to 3.5 |
| juice-shop | 3.4 to 4.0 | 0.8, 1.8 | 4.1 to 7.5 |
| gocli | 4.1 to 4.4 | 1.0, 2.3 | 3.5 to 5.9 |
| ripgrep | 3.3 to 3.7 | 0.08, 2.1 | 3.2 to 3.7 |
| gitlab | 3.4 to 9.5 | 0.8 to 6.8, 1.8 | 3.6 to 9.5 |

On GitLab the check itself is 1.8 s; what varies is writing the index
out (17,718 files) to a scratch folder, 0.8 to 6.8 s on a machine
shared with other work. The rest of "in all", about a second where
the parts do not add up, is reading the folder's packages again.
`--no-verify`, the hold alone, took the same.

## The lock

`drift capabilities sync`, then `sync --check`, on each copy as the
simulations left it.

| Repository | Lock | Unknown (not installed, in no lock) | sync / --check / --live --check |
|---|---|---|---|
| flask | 7 packages, 29 names, 244 lines, 7.7 KB | 7 (cryptography, dotenv, ...) | 0.19 / 0.27 / 0.27 s |
| juice-shop | 16 packages, 30 names, 287 lines, 6.5 KB | 76 (the Angular front end's and the rest not installed) | 1.8 / 2.3 / 3.6 s |
| gocli | 54 Go modules, 207 names, 1485 lines, 40 KB | 6 | 1.9 / 2.6 / 3.9 s |
| ripgrep | 21 crates, 82 names, 531 lines, 10 KB | 0 | 1.7 / 1.9 / 2.6 s |
| sqlmap | none to record | 33 (database drivers, Crypto, impacket, ...) | 3.3 s |
| gitlab | none to record | 373: 139 gems, 9 npm, and 225 capitalised names that are GitLab's own constants outside the checkout | 2.0 s |

Each lock is written the same every time: `--check` after `sync` was
0, and `--live --check` too. A folder with nothing to record and no
lock is said to change by `--check` (exit 1) and `sync` writes a lock
of five lines that says nothing: noise for CI.

## Look-alikes

`drift capabilities point FILE:LINE` at each sanctioned function (17
in all). 16 of them: "Nothing in the folder is shaped like it", or
for two Ruby one-liners "too small". The one with suggestions was
sqlmap's `Interactsh._request`: `WebhookSite._api`, 0.77, another
HTTP API wrapper beside it; right. Pointed at sqlmap's
`tamper/space2plus.py::tamper`, the five first were the other
space-replacing tamper scripts (1.00, 1.00, 0.69, 0.69, 0.64): all
right. flask's `get_load_dotenv`, which reads the environment as
`get_debug_flag` does with a parameter more, was not suggested. A
point takes 0.25 s (flask) to 5.2 s (gitlab), most of it the census.

Two things wrong:

- **TypeScript's exported functions cannot be pointed at on their
  first line.** `point lib/utils.ts:178` (`export const
  randomHexString = (..) => {`) answers "the census read no function
  ... at line 178", and `:179` answers "randomHexString, at
  lib/utils.ts:178". `point_main`
  (`engine/crates/drift-gate/src/capabilities.rs:817`) points at the
  line's first word, `export`, which is outside the function's node.
- **A Rust generic's parameters are not read.** `fn
  resolve_binary<P: AsRef<Path>>(prog: P)` "takes nothing":
  `shape::parameters` (`engine/crates/drift-flow/src/shape.rs:548`)
  stops at the first `:`, which is the generic's bound.

## Flow's paths, before and after

Flow's paths of the three corpora, read by the engine at 0.1.56
(commit 840fcc9, main before this effort) with its packs, and at this
commit with these, by `flow.start` and `flow.poll` on pristine copies.

| Repository | Files read, before / after | Paths, before / after | The same paths |
|---|---|---|---|
| flask | 36 / 36 | 6 / 6 | yes, every path's JSON equal |
| juice-shop | 426 / 418 | 95 / 95 | yes |
| sqlmap | 597 / 597 | 500 / 500 (not truncated; with `limit = 3000`, 500) | yes |

The 8 files juice-shop no longer reads are under `test/` (Cypress and
API test helpers): the JavaScript and TypeScript packs now call `test`
and `tests` folders tests. None was on a path. A look took 0.2, 2.2
and 4.8 s after against 0.2, 1.7 and 4.3 s before.

## Limits, for the owner to act on

In order of harm.

1. **False blocks through packages** (23 accepted sites, four
   confirmed as refused commits). Causes 1 to 4 above. Ways out,
   each a decision: count only `certain` effects when the lock was
   written by `choose` and not read by a person (or say in the seal
   how many entries are by name); weigh capabilities over certain
   effects first; read a Go constructor as its type's constructor,
   not its methods; and let a refusal's `why:` say "worked out by a
   method's name inside it" as `explain` does.
2. **A door hidden by its function's types** (Go, Python,
   TypeScript): a second way goes in unseen. `own.rs:134`.
3. **Said, never blocks** (as documented, and silent at commit time):
   a method of a value (`client.Do`, `cmd.Run`: 48 of the GitHub
   CLI's ways to run a program are partly so, and its 149 "not sure"
   breaks), anything reached by a name alone; a package read live and
   not yet in the lock; the hook says none of it.
4. **Not seen at all**: a package not installed and not in the lock
   (flask's requests before it was installed, every gem of GitLab);
   what a package builds at run time (axios's verbs and `axios()`,
   Faraday's adapters, `boto3.client`); what Rust writes inside a
   macro's braces (tokio's `cfg_net!`: `tokio::net::TcpStream::connect`
   is not found; ripgrep has no tokio, so this was not tried here);
   an interface's method with many implementations in Go; Ruby's
   declarations (`attr_encrypted :private_key` in
   `app/models/pages_domain_acme_order.rb:17` carries no encryption;
   `explain` follows it by name to an `fs.write` eleven calls away,
   not sure); cryptography written in the language itself, with no
   door (`sha2`, `crypto-js`).
5. **A use committed before its package was recorded** becomes an
   unaccepted break when the lock records it; a check with no base
   fails until it is accepted.
6. **Old drift refuses the new keys.** drift 0.1.56 on the adopted
   flask: `drift check: .drift/flow.toml: line 1: unknown field
   'capability', expected one of 'disable', 'look', 'tests', 'source',
   'sink', 'mark', 'require'`, exit 2, so its hooks refuse every
   commit. Every drift that checks the folder, each person's and
   CI's, has to be 0.1.61 or later first.
7. **Speed while a capability is held.** Every staged check reads
   everything: 3 to 4 s on repositories of a few hundred files, 3.4
   to 9.5 s on GitLab, where writing the index out is most of it.
   The narrow check by changed files ([assertion trial](assertions-proof.md)) is for
   `calls =` alone.
8. **Smaller**: the census leads with tooling, fixtures, a `mod tests`
   and benches; `drift capabilities --json` counts lines from 0 where
   `drift check --json` counts from 1 ([gate JSON](gate.md#json)). `use:` for a Python package under `src/` says
   `src.flask.helpers.get_debug_flag`, not what is imported; "is called
   here" is said of `os.environ[..]`, which is not called; Ruby's
   `OpenSSL::HMAC.digest` is hashing where Python's `hmac` is signing
   (as C6 found); `sync --check` with nothing to record fails once.

What was not tried: a monorepo below the top; Windows; a commit by
an agent that edits `.drift` (Scripts/gate-e2e.sh does, and passed
at this commit: `gate-e2e: every step went as said.`, 14 s); `gate
init --capability`; any repository where the gems were installed.

## Doing it again

```sh
cd engine && cargo build --release -p drift-gate && cd ..
export DRIFT_PACKS=$PWD/packs DRIFT_GRAMMARS=$PWD/build/grammars
D=$PWD/engine/target/release/drift-check
git clone --depth 1 https://github.com/cli/cli /tmp/gocli
cd /tmp/gocli && go mod download
$D capabilities --json > census.json && $D capabilities --all
ssh-keygen -q -t ed25519 -N "" -f /tmp/owner
$D gate seal --init --key /tmp/owner --identity owner@example.com --yes
git add -A && git commit -qm owners
$D capabilities choose subprocess=PLACE      # the first way the census lists
$D gate seal --key /tmp/owner --yes && git add -A && git commit -qm "one way"
$D gate install && $D check
mkdir -p pkg/cmd/ping && printf 'package ping\n\nimport "os/exec"\n\nfunc f() error { return exec.Command("git").Run() }\n' > pkg/cmd/ping/ping.go
git add -A && git commit -m ping            # refused: breaks, why, use
$D capabilities explain pkg/cmd/ping/ping.go:5
$D capabilities sync --check
$D capabilities point api/client.go:158
```

The same for the other five, with their own dependencies installed in
the copy as above. Flow's paths before and after were read by a small
program over `drift_kernel::Engine` (`syntax.configure`,
`workspace.open`, `flow.start`, `flow.wait`, `flow.poll`), built once
against each commit.

GitLab's gems, with no `bundle install` (the lock's path gems are not
in the corpus): `gem fetch NAME -v VERSION` for each gem of
Gemfile.lock's `specs:`, then `gem unpack` into
`vendor/bundle/ruby/3.3.0/gems/`, and `vendor/` in
`.git/info/exclude` so the copy's commits stay small.
