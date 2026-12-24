# External coding agents

Use the CLI, [MCP](#reading-the-same-evidence-over-mcp) or
[edit hooks](#edit-hooks) to give an agent evidence from a committed
revision. Keep [commit checks](gate.md) independent of the agent.
For the desktop assistant, see [Ask Drift](chat.md).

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
After initialization, `tools/list` offers two
[tools](https://modelcontextprotocol.io/specification/2025-11-25/server/tools): `drift_inspect` and `drift_live` (Live check, below).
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

## Edit hooks

Run `drift-check agent hook` from the repository with a single JSON
object on stdin. In the sample above a provider-neutral adapter can send

```sh
printf '{"schema":1,"event":"proposed","revision":"%s","path":"main.py","content":"print(2)\\n"}\n' "$(git rev-parse HEAD)" | drift-check agent hook
```

For a `completed` event omit content. Drift reads the file from disk and
checks that it hasn't changed during analysis. A `cancelled` event stops
before analysis. Requests are limited to 1 MiB. The response includes
the decision and reason. Successful checks and gate refusals include
the revision, relative path, findings and available repair references.
Exit 0 allows, 1 blocks, 2 means unavailable, denied or unsupported,
and 3 means cancelled. Only zero permits proceeding.

Each event compares one file on top of HEAD with that same commit. A
file HEAD does not have is checked as an addition: a clean new file is
allowed and one that breaks a rule is blocked, as any edit is. Only a
new path that a tracked file stands in the way of is unsupported. It uses the gate's baseline, acceptance and enforcement logic.
It cannot simulate a multi-file transaction or see other unsaved edits.
The adapter cannot stage, write, accept, or override a finding. Proposed
edits need edit and check permission. Completed events need check
permission. Unsupported input and missing approval stop the adapter.

### Claude Code

In a disposable checkout, merge these two entries into the existing
hook arrays of `.claude/settings.local.json`. Keep the other entries
intact. Use the absolute path to your installed checker. Review the
configuration in Claude Code before enabling it.

```json
{
  "hooks": {
    "PreToolUse": [
      {"matcher":"Edit|Write","hooks":[{"type":"command","command":"/absolute/path/to/drift-check agent claude"}]}
    ],
    "PostToolUse": [
      {"matcher":"Edit|Write","hooks":[{"type":"command","command":"/absolute/path/to/drift-check agent claude"}]}
    ]
  }
}
```

The [Claude Code hook contract](https://code.claude.com/docs/en/hooks)
uses exit 2 for a pre-tool refusal. Success emits no permission override.
Post-tool feedback cannot undo an edit. This adapter accepts exact Edit
replacements on existing tracked text files and Write on tracked or new
ones, with an absolute path under the repository. A new Write is
checked as an addition against HEAD. A conflicting file or directory
can prevent that check. The pre-tool hook refuses Edit and Write
paths outside this repository (exit 2), including scratch files under
/tmp. Shell tools, disabled hooks and changes made in other clients
do not pass through this adapter. Use the live check below to review
the working tree. To remove it, delete only
the two added entries and review the resulting hook list. Keep the
independent Git hook and CI check enabled.

## Live check

Run `drift-check agent watch` in the project while an agent works. Each
time a file in the working tree changes, whatever wrote it (an editor,
a shell's `cat > x.py` or `sed -i`, a script, any agent), it checks the
whole working tree, tracked and new files together, against HEAD, as
`drift check --base HEAD` does. Each answer is one line of JSON on
standard output, written only when it changes, and kept in
`.git/drift/live.json` for any agent to read:

```json
{"schema":1,"decision":"broken","reason":"...","revision":"<HEAD>","at":"...",
 "findings":[{"rule":"log","path":"tools/report.py","line":1,"said":"...","confidence":"confirmed"}],
 "not_sure":0,"not_checked":0}
```

`decision` is `clean`, `broken` (a change breaks a rule), or `unknown`
(the check could not say for all of it). `--interval SECONDS` sets how
often the files are looked at (2 by default); `--once` checks once and
exits 0 clean, 1 broken, 2 unknown.

The same check is the MCP tool `drift_live` (`drift-check agent mcp`),
which takes no arguments: an agent calls it after writing files and
before committing.

It reports and never blocks or undoes a write: a write is on disk
before anything can look at it, and undoing one could destroy a
person's work. What holds is still the commit check, the push check
and CI. `.git/drift/live.json` is a report, not proof: whoever writes
the working tree can write it.

## Bounded repair

Run `drift-check agent repair --retries 2` in the project. Send one
schema 1 proposed event per line on stdin. Wait for the corresponding
JSON response before sending the next proposal. Reuse the original
revision and path throughout. The first proposal is free. Zero to ten
corrections can follow it. A retry includes the gate findings, approved
example references where available and the remaining count.

Only a fresh gate pass returns `passed` and exit 0. No proposal writes a
file. A repeated proposal or exhausted budget ends with exit 1, a changed
base, changed scope, revoked permission or unavailable check with exit
2, and a cancellation event or closed input with exit 3. A cancellation
event is handled between proposals. Review unresolved work locally.
Use `--show-diff` to display the last refused proposal against HEAD on
standard error. This can show source text. Keep that stream local and
separate from the agent's JSON channel. Applying a reviewed change
still requires the normal editor, commit and CI checks.
