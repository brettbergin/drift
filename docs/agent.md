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

## Refreshing local guidance

Choose one committed source path for the team guidance. The nested rules
for that path can differ from the rest of the project. Preview the whole
result in the terminal before writing it.

```sh
rev=$(git rev-parse HEAD)
drift agent guide --revision "$rev" --path src/main.py --target AGENTS.md
drift agent guide --revision "$rev" --path src/main.py --target AGENTS.md --write
drift agent guide --revision "$rev" --path src/main.py --target AGENTS.md --check
```

Use `--target CLAUDE.md` separately for that file. Both targets live
at the repository root. Check mode exits 1 for missing or stale guidance,
0 for current guidance and 2 for errors. The generated policy revision
is the policy ID, so committing the instructions does not invalidate them.
Example availability is checked again on refresh.

Keep hand-written instructions outside the marked section. The checksum
detects edits inside the section. It isn't an author signature. If markers
conflict, review the text and move any deliberate edits outside, remove
the entire old section and preview again. Drift refuses linked targets
and checks the prior text again before replacing an existing file.

## Reading the same evidence over MCP

Try this from a disposable folder with the checker installed.

```sh
mkdir -p sample/.drift && cd sample
git init -q
printf 'print(1)\n' > main.py
printf 'def write(x):\n    print(x)\n' > lib.py
printf '[[require]]\nname="log"\ncapability="logging"\nonly_in=["lib.py"]\n' > .drift/flow.toml
git add .
git -c user.name=Example -c user.email=test@example.invalid -c commit.gpgsign=false commit -qm example
git rev-parse HEAD
```

Configure the client to launch `drift-check` with arguments
`["agent","mcp"]` in that folder. No network listener is opened.
Use the [2025-11-25 initialization sequence](https://modelcontextprotocol.io/specification/2025-11-25/basic/lifecycle)
over [stdio](https://modelcontextprotocol.io/specification/2025-11-25/basic/transports).
After initialization, `tools/list` offers one
[tool](https://modelcontextprotocol.io/specification/2025-11-25/server/tools).
Replace COMMIT with the full hash printed above and send this single line.

```json
{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"drift_inspect","arguments":{"path":"main.py","revision":"COMMIT"}}}
```

The structured result and its text representation are the same schema 1
object as `agent inspect`. Inspection errors set `isError`. Invalid
requests return protocol errors. The input limit is 64 KiB per line,
including its newline. Run one inspection at a time. Another concurrent
read returns -32001. A [cancellation](https://modelcontextprotocol.io/specification/2025-11-25/basic/utilities/cancellation)
names the request ID, suppresses its reply and interrupts snapshot
preparation between files. Already running Git or engine work can finish
before the slot is available again. Closing stdin drains the active job.

## Team permissions and personal profiles

A team can add the following to the root `.drift/flow.toml`. Commit
and seal changes through the usual policy review process.

```toml
[agent]
edit = "allow"
check = "allow"
destructive = "ask"
external = "ask"
exception = "ask"
```

These are the defaults. Use `deny` to turn an operation off. A personal
profile at `$XDG_CONFIG_HOME/drift/agent.toml` (by default
`~/.config/drift/agent.toml`) takes the same fields without the table
header. Drift takes the stricter value. Destructive actions, external
access and exception requests always need at least `ask`. Requesting an
exception cannot grant one. Unclassified commands are denied.

The trusted host classifies an operation, shows the target and payload,
and can confirm one review in memory. Cancellation drops the review.
Before execution Drift checks the committed team settings, applicable
seal, personal profile, repository, HEAD, action, path and payload
again. The host must include any prior content and arguments in its
payload and verify the disk or editor buffer before writing. No JSON
input, tool argument or text from an agent counts as approval.

Guidance writes use the edit permission. Noninteractive integrations
without an approval surface refuse `ask`. Inspection, preview, MCP and
check-only guidance are read-only. An editor integrating the host API
must call `permissions::execute` at the point of action. Ordinary manual
editor commands and programs run outside Drift remain outside this
boundary. The commit gate and CI are independent.
