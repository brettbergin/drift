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

## Proposing a change

- Link the issue and describe the behavior being changed.
- Read [AGENTS.md](AGENTS.md) and the [engineering plan](docs/PLAN.md).
  Start a fix with a regression test that demonstrates the failure.
- Run `make check` on macOS and `make linux-check` for Linux changes.
  Include the results and any checks you could not run in the pull request.
- Keep dependency and asset notices intact. Run `make notices` after
  changing dependencies and include the generated file in your change.
