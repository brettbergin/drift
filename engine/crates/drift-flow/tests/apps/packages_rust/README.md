# packages_rust

A Rust program (`app`) and the crates it uses, laid out as cargo lays
them out: `cargo` is a `$CARGO_HOME` whose registry holds each crate
as `<package>-<version>`, and `local` is a crate a path dependency
points at, outside the folder. `app/helper` is a path dependency
inside the folder: the folder's own. Read by `tests/packages_rust.rs`,
never built or run: the crates are not real, and nothing is fetched.

- `fakehttp`: an HTTP client over `std::net::TcpStream` through a type
  with methods and a constructor (`Client::new`), a function that uses
  its own client (`get`), a module that hands it on (`blocking`), a
  re-export (`pub use client::Client`), a call through a trait object
  (`notify`), a pure module (`helpers`), a module whose file a
  `#[cfg_attr(unix, path = ..)]` names (`sys`), and code built for
  another system or for tests only, which must not be read.
- `wrap`: a crate that uses `fakehttp`, and the later `dual`.
- `native-thing` (`native_thing`): `links`, compiled.
- `ffi`: a function declared in `extern "C"`, and a `syscall!` macro
  that calls `libc::$fn`, as mio and socket2 write it.
- `dual`: two versions; the app's lock says it uses the earlier.
- `renamed`: the package `upper-case`, written `renamed`.
- `absent`: in the lock, and in no registry. `gitdep`: from git.
