# Reproduce the adoption trial

For a hands-on walkthrough, use the [terminal example](demo/README.md#run-the-trial-by-hand).
To measure the same refusal and correction automatically, start with
a [verified standalone checker](standalone.md) and a matching checkout.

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

These timings exclude downloading, human review, key setup for
a real owner and hosted runner queues. No independent team has been
timed here.

See the [pilot protocol and feedback form](pilot.md) for team trials
and the [removal instructions](standalone.md#hooks-upgrades-and-removal)
for real installations.
