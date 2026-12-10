# Gems to read

A folder that uses gems (`app`), with its `Gemfile.lock` and the gems
installed as bundler leaves them (`app/vendor/bundle/ruby/3.3.0`),
for `tests/packages_ruby.rs`. Nothing here is installed, required,
or run: the gems are read as text, as drift reads a real one where it
is installed (docs/flow.md, "Dependencies", Ruby).

- `webby` (1.0.0): an HTTP library. `Webby.get` makes a
  `Webby::Client` and calls its `get` (`Client.new(..).get`);
  `Webby::Client.get` is `new.get(*args)`; both reach `Net::HTTP` by
  calls on the class's own. `Webby::SecureClient` is made from
  `Client`, and has its effects.
- `forward` (0.2.0): `class << self; extend Forwardable;
  def_delegators :session, :fetch, :store`: what is handed on is
  followed by its name, and so not certain.
- `relay` (0.5.0): depends on `webby` and calls
  `Webby::Client.get`; `label` reaches nothing.
- `toolkit` (2.0.0) and `toolkit-extras` (1.1.0): both open
  `Toolkit`. `Toolkit` is `toolkit`'s, which has the file of its name;
  `Toolkit::Extras` is `toolkit-extras`'s.
- `alpha` and `beta` (1.0.0): both open `Shared`, and neither has the
  file of its name: `Shared.run` is of each, and sure of neither.
- `tidy` (0.3.0): pure, with methods named `get` and `post`.
- `quickjson` (1.4.0): a C extension (`ext/quickjson/extconf.rb`, a
  `.so` in `lib` that is a line of text): `QuickJson.dump` is the C
  code's, `native`.
- `ledger` (0.1.0): opens `Ledger`, which the folder opens too
  (`app/lib/ledger.rb`): the folder's own stands.
- `gitty` (0.9.0): from git, under `bundler/gems/gitty-<revision>`.
- `inhouse` (0.1.0): a gem the folder holds (`engines/inhouse`): its
  own code.
- `ghost` (1.0.0): in the lock and not installed: unknown.
- `json` (2.7.0): in the lock, and Ruby's own: `JSON.parse` is no
  gem's.
