# One configuration reader

[Download the terminal recording](config.cast) and run
`asciinema play config.cast`, or read the transcript below.

I used Codex to make a change in a disposable Python repository with
this task prompt.

> Add a REGION setting in feature.py. Use the gate feedback to fix any violation.

The first implementation was deliberately seeded with a direct read.
Codex then applied the recommendation from the checker. The recording
presents actual command output with captions and edited pauses. Setup,
file writes and a final assertion that the policy was unchanged are
omitted. No private project, model account or network call is needed
to reproduce it. Every contributor faces the same check.

## Reproduce

Use the [terminal trial](../../README.md#try-the-checker). The recording
uses the 0.1.85 candidate checker. The standalone installation guide
starts at 0.1.86. The example files, both edits and the checks are
in the trial. For this recording only, immediately before staging
`.drift`, I added a disposable owner to the example repository.
Only run these commands inside the new example repository.

```sh
(
  set -eu
  keys=$(mktemp -d)
  trap 'rm -rf "$keys"' EXIT
  ssh-keygen -q -t ed25519 -N '' -C demo -f "$keys/owner"
  "$checker" gate seal --init --key "$keys/owner" --identity example@example.invalid --yes
)
```

After the first check exits 1, replace the direct read as shown in
the trial. Before staging again, use `git diff -- feature.py` to
see the correction. The second check exits 0. Confirm the policy
stayed intact with `git diff --exit-code HEAD -- .drift`. Commit
identifiers, seal times and keys vary on each run.

## Transcript

```text
$ "$checker" --version
drift check 0.1.85
$ cat settings.py
import os

def read(key):
    return os.getenv(key)
$ git add feature.py && cat feature.py
import os
region = os.getenv("REGION")
$ "$checker" check --staged --base HEAD
drift check: 1 break of this folder's assertions, new in this change.

1. Assertion "one way to read configuration" is broken at feature.py:2:10
   Its message: Read configuration with settings.read
   breaks: config (Configuration and secrets): os.getenv is called here, outside settings.py::read
   why: os.getenv reaches env (a door of the runtime)
   use: settings.read, defined at settings.py:3
   Here: feature.py:2:10: region = os.getenv("REGION")
   Fingerprint: 5c15edd44cbb9dcd

Not blocking: 1 accepted, not listed (--all lists them).

Compared with HEAD (ed241b144242): only what is new blocks.
The assertions are sealed by example@example.invalid (2026-12-13T15:46:26Z).
  feature.py:2:10  one way to read configuration  [repository, config, confirmed]  use settings.py::read
drift check: 1 break blocks (3 assertions); 1 accepted.
Fix these before committing. The assertions in .drift/flow.toml, and what is accepted in .drift/accepted.toml, are the owner's to change: change the code, not them.
$ git diff -- feature.py
diff --git a/feature.py b/feature.py
index 7ec1912..20c2b2f 100644
--- a/feature.py
+++ b/feature.py
@@ -1,2 +1,2 @@
-import os
-region = os.getenv("REGION")
+from settings import read
+region = read("REGION")
$ git add feature.py
$ "$checker" check --staged --base HEAD
Not blocking: 1 accepted, not listed (--all lists them).

Compared with HEAD (ed241b144242): only what is new blocks.
The assertions are sealed by example@example.invalid (2026-12-13T15:46:26Z).
drift check: nothing new is broken (3 assertions); 1 accepted.
```
