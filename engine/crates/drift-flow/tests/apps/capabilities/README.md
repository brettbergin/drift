# capabilities

A small app, in Python and JavaScript, that does a few common things
several ways, for `tests/capabilities.rs` and the kernel's
`tests/flow_capabilities.rs` (docs/flow.md, "Capabilities"). Read,
never run.

- **HTTP, five ways.** `app/net/client.py::request` wraps
  `urllib.request.urlopen` and most of the app calls it (three calls
  by import, and `connection.request(..)` in `legacy.py`, which is a
  method of a value matched by its name alone: counted, not sure);
  `app/net/legacy.py::fetch` wraps `http.client.HTTPSConnection`;
  `app/sync.py` calls `urlopen` at the top of the file;
  `web/server.js::call` wraps Node's `http.get`; and
  `web/api.js::health` calls the global `fetch` where it stands.
- **Other network** (`net` without `net.http`): a socket in
  `app/net/raw.py::probe` and mail in `app/mail.py::send`. No HTTP
  call is one of these.
- **Configuration, three ways:** `app/settings.py::setting` (a
  wrapper), `os.environ` read in `app/billing.py::charge` where it
  stands, and `process.env` in `web/server.js::port`.
- **Files written:** in `app/store.py::save`.
- **Quiet ones:** the clock (`app/reports.py::stamp`), standard
  output (`print`, `console.log`), and files read: surely in
  `app/store.py::load`, which nothing calls, and in
  `app/store.py::put` by a mode nobody wrote out, which is not sure
  however many call it.
- **Money** has no effect to tell it by: `.drift/flow.toml` points at
  `app/money.py::add` and `app/money.py::Money.round`. The same file
  gives HTTP another title and says which way is the sanctioned one.
