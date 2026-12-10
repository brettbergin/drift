# packages_go

A Go program (`app`) and the modules it uses, laid out as Go lays them
out: `gomod` is a module cache (`<path>@<version>`, a capital written
`!` and the small letter), and `local` is a module a `replace` points
at. Read by `tests/packages_go.rs`, never built or run: the modules
are not real, and nothing here is fetched.

- `fake.example/fakehttp`: an HTTP client wrapping `http.Client.Do`
  through a type with methods and a constructor (`New`), a function
  that uses its own client (`Get`), a call by an interface's method
  (`Notify`), a pure package beside it (`helpers`), files built for
  another system, and a test file that must not be read.
- `fake.example/wrap`: a module that uses `fakehttp`.
- `fake.example/native`: cgo.
- `fake.example/dual`: two versions; `app/go.mod` requires the later.
- `fake.example/!upper` (`fake.example/Upper`): a path with a capital.
- `fake.example/absent`: required, and not in the cache.
