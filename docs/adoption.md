# A first decision from any editor

Use the [standalone installation guide](standalone.md) in a fresh
shell. Set `checker` to the verified binary's absolute path and follow
[the terminal example](../README.md#try-the-checker). In a team
repository, start from a clean checkout and stage only the intended
files. Run the census and preview before writing policy. Stop if the
suggested helper is wrong or the exception list includes a file you
would not knowingly keep.

## Repeatable trial

From a matching source checkout run the following after extracting
the checker. No app, model account or editor plugin is needed.

```sh
bash Scripts/checker-smoke.sh "$checker"
```

The script makes a scratch repository and a temporary signing key.
It checks that the legacy configuration reader is on the baseline,
seals the rule, and uses the action's version selector on committed
policy. It installs hooks in that scratch repository, moves to a
second installation of the same build, reinstalls hooks and removes
the original. It compares the staged file with the signed base and
also checks a temporary commit with the action's
`check --commit REV --base BASE` invocation. Both must exit 1 with
the same location and the approved helper. The hook must refuse
the commit. After replacing the read with `settings.read`, the local
and commit checks must exit 0. The script verifies the policy diff
is empty, removes the hooks and deletes its sandbox.

[The CI workflow](../.github/workflows/drift-check.yml) exercises this
trial through `make gate-e2e` on Linux. It uses the just-built binary
to cover an unreleased change. The selector is real, but this example
does not fetch a candidate from GitHub. For a real pull request use
[the workflow in the README](../README.md#check-pull-requests).
Check its log for the release named in the trusted seal. If an owner
needs to change it, review the findings before signing a new pin.

## Measurements

One automated run per platform with the 0.1.85 candidate on an
Apple M5 Max. Start at invocation with the archive already extracted.
The clock includes temporary installation, baseline, seal and hook
setup. The Linux time includes starting docker exec in a running
Debian 13 arm64 container. Both selectors read 0.1.85. A separate
run transferred the Mac example history as a Git bundle to Linux
and verified the same signed correction there.

| Environment | First refusal on both inputs | Correction passed on both |
|---|---:|---:|
| macOS 27.2.1 | 1.75 s | 3.12 s |
| Linux arm64 | 0.44 s | 0.70 s |

The README shell steps also passed in separate clean Git directories.
The trial required explicit staging before preview and an absolute
checker path after changing directories. The scripts automate these
steps. These timings exclude downloading, human review, key setup for
a real owner and hosted runner queues. No independent team has been
timed here.

## Remove or give feedback

For a real installation follow [hooks and removal](standalone.md#hooks-upgrades-and-removal).
Keep this feedback form locally outside the repository. Nothing sends it.

```text
Platform, release, pack digest and selected rule
Time to first correct decision and time to CI
Expected result, observed result, coverage gaps
Where help was needed and minutes spent
Review work saved, new work introduced
Decision to keep, change or remove the rule and why
```
