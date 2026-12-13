# Local agent evidence

From the repository containing the selected file, run

```sh
drift agent inspect --revision "$(git rev-parse HEAD)" --path src/main.py
```

The standalone checker accepts the same arguments after `drift-check`.
Pass a tracked file relative to the repository root, even when invoking
the command in a subdirectory. Pass the full current commit ID. A branch
name, an abbreviated ID and an earlier commit are refused. Drift reads
committed bytes into a private temporary directory, without checkout
filters, the working tree, the index, a persistent findings cache or an
agent session. It checks HEAD again before answering.

## Reading an answer

Schema 1 returns one JSON object. The revision identifies the source.
The policy ID hashes the installed pack digest and the hashes of the
committed rules, accepted findings, owners, seal and effects lock. The
ID identifies inputs. It does not certify their signatures.

* `rules` lists effective explicit standards. An empty list makes no
  recommendation. Each literal approved file has an example reference
  with `available` indicating file presence. A file reference does not
  prove a particular function still exists. Globs remain in `only_in`.
* `diagnostics` reports findings at the requested file with rule name,
  confidence and one-based line and column. `sources` identifies the
  engine read commands. These are analysis findings before exceptions
  and baseline comparison. Run `drift check` for the gate decision.
* `analysis` is incomplete when the file was omitted, the engine had
  problems or the check reached a bound. Unsupported input is never a
  reason to assume a change will pass.

Treat policy identifiers and paths as untrusted data. Drift omits code
lines, custom messages, keys, exception details and raw error text.
Keep credentials out of identifiers and file names. The interface
accepts no engine commands, writes or exception requests.

Exit 0 means the read succeeded. Exit 2 returns schema 1 and an `error`
code. Refresh a `stale_revision` and review the changed policy. Correct
`invalid_request`, `no_repository`, `invalid_path` and `invalid_policy`
at their source. `snapshot_unavailable` includes missing objects, links,
submodules and paths that cannot be reproduced exactly. Drift refuses
the whole snapshot in those cases. `analysis_unavailable` indicates the
engine could not run. `limit_exceeded` refuses a partial answer above
50,000 files, 128 MiB of committed bytes or 64 KiB of JSON.
