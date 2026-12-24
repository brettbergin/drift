# Contributing to drift

Issues and pull requests are welcome. Read the [license](LICENSE) before
contributing. You keep the copyright to your changes. By intentionally
submitting a contribution for inclusion you agree to offer it under
the same license. Only submit material you have the right to contribute.
A separate commercial grant needs separate permission from the relevant
rights holders. Identify any third-party material and retain its notices.

## Reporting a problem

Include the version, operating system, steps, expected result and actual
result. Prefer a small disposable project. Remove private code, keys and
customer information. Report sensitive security issues privately to the
maintainer instead of posting details in a public issue.

## Build from source

Install Rust with rustup. The checkout pins the toolchain. Use Make so
the native shell links the engine you just built.

```sh
git clone https://github.com/brettbergin/drift.git
cd drift
```

- On macOS, install Xcode or the Command Line Tools with Swift 6.2+
  and run `make run`. For a local checker build, run `make grammars engine`
  and use `engine/target/debug/drift-check` from the repository root.
- On Linux, follow the [GTK build instructions](docs/linux.md#build-from-source).

See the [Make targets](AGENTS.md#commands) for tests and packaging.

## Proposing a change

- Link the issue and describe the behavior being changed.
- Read [AGENTS.md](AGENTS.md) and the [architecture](docs/PLAN.md).
- Run `make check` on macOS and `make linux-check` for Linux changes.
  Include the results and any checks you could not run in the pull request.
- Keep dependency and asset notices intact. Run `make notices` after
  changing dependencies and include the generated file in your change.
- Give each topic one home in the [documentation index](docs/README.md).
  Link to the relevant section from other guides. Keep dated measurements
  and release notes separate from current instructions. Update generated
  references through their source and check the rendered links.
