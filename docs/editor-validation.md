# Editor validation for 0.1.85

[Tracking issue](https://github.com/brettbergin/drift/issues/312).
These checks use generated files and temporary settings. Run in a
disposable checkout with no other editor or benchmark running.

## Daily workflow

1. Build the grammars with `make grammars`. From engine/ run
   `cargo test -p drift-kernel --test search daily_edit_without_servers`.
   The shared engine test passed on macOS and Linux without a language
   server. It opens a temporary folder, finds a Unicode name, opens the
   same document through a symlink, replaces 4,001 matches in two files
   (including a single line with 4,000 emoji), undoes the edit, saves
   through the link, reloads an external change and verifies the link.
2. Run `make check` on Mac and `make linux-check` in the Linux build
   environment. These include native smoke checks and the engine tests.
   Cover unavailable language servers, multi-link refusal, long names
   and selection in the search results. A successful engine test alone
   does not exercise a window.
3. In a temporary home run `make check-update` on Mac and
   `make linux-update-check` on Linux. Use the test updaters only.
   Check the reported version, refusal cases and preservation of test
   settings. The two systems have different installation and rollback
   paths. See [releasing](releasing.md).
4. Run `cargo run --release -p drift-workspace --example long-line`
   in engine/. On the Mac, finding 16,000 matches on one line went
   from 954.49 ms to 2.53 ms after the incremental scan in #254.
   This is a single synthetic input, separate from drawing times.

## Responsiveness

Run `make app` on Mac or `make linux CONFIG=release` on Linux.
Use the following Bash recipe in a disposable checkout. For the tagged
comparison run only the first block in the v0.1.82 checkout, then exit
the subshell. The recorded runs used a temporary driver with the same
two-file input, half-second pause, isolated configuration and benchmark
commands. The recipe below uses the existing commands directly.

```bash
bash
set -euo pipefail
scratch=$(mktemp -d)
trap 'rm -rf "$scratch"' EXIT
export PATH=/usr/bin:/bin:/usr/sbin:/sbin
export HOME="$scratch" GIT_CONFIG_NOSYSTEM=1 LC_ALL=C
export DRIFT_SESSION_FILE="$scratch/session.json" DRIFT_CONFIG_DIR="$scratch/settings"
export XDG_CONFIG_HOME="$scratch/config" XDG_STATE_HOME="$scratch/state"
export DRIFT_PACKS="$PWD/packs" DRIFT_GRAMMARS="$PWD/build/grammars"
if [[ $(uname) == Darwin ]]; then
  bench=(Scripts/bench.sh)
  helper="$PWD/build/drift.app/Contents/Helpers/drift-chat"
else
  bench=(Scripts/linux-bench.sh "$PWD/linux/target/release/drift")
  helper="$PWD/engine/target/release/drift-chat"
fi
"${bench[@]}"
```

Stay in that Bash shell for the candidate's second pass. The helper
previews the plan and receives a stop before any provider dispatch.
A nonzero benchmark exit still fails the run.

```bash
git init -q "$scratch/sample"
(
  cd "$scratch/sample"
  printf 'value = 1\n' >one.py
  cp one.py two.py
  git add one.py two.py
  git -c user.name=Test -c user.email=test@example.invalid commit -qm fixture
)
preview() {
  (
    cd "$scratch/sample"
    printf '%s\n' '{"mode":"plan","provider":"","model":"","path":"one.py,two.py","prompt":"Review both assignments","include_source":false}' stop |
      { "$helper" || test "$?" -eq 2; } | python3 -c 'import sys,json
a,b=map(json.loads,sys.stdin)
assert "plan" in a and "error" in b'
  )
}
preview
"${bench[@]}" &
job=$!
count=0
while kill -0 "$job" 2>/dev/null; do
  preview
  count=$((count+1))
  sleep 0.5
done
wait "$job"
echo "Completed plan previews $count"
exit
```

One pass per row on a 100,001-line generated Python file. Columns give
p99 milliseconds for scroll draw, jump draw and key to draw. The first
triple is unwrapped and the second is wrapped. Smaller is faster.
The Mac was an M5 Max on macOS 27.2.1 at 120 Hz. Linux used Debian 13
arm64 under Xvfb at 60 Hz on that host with five virtual CPUs. Compare
within a platform. The two renderers have different budgets.

| Platform and build | Scroll | Jump | Type | Wrap scroll | Wrap jump | Wrap type |
|---|---:|---:|---:|---:|---:|---:|
| Mac limits | 3 | 14 | 4 | 3 | 14 | 4 |
| Mac v0.1.82 | 2.46 | 6.81 | 2.20 | 2.68 | 3.94 | 2.21 |
| Mac 0.1.85 idle | 2.60 | 4.93 | 2.09 | 2.67 | 4.96 | 2.27 |
| Mac 0.1.85 Plan | 2.48 | 6.53 | 2.08 | 2.69 | 3.84 | 2.25 |
| Linux limits | 16 | 40 | 80 | 16 | 40 | 80 |
| Linux v0.1.82 | 2.63 | 2.86 | 2.52 | 3.32 | 3.96 | 7.80 |
| Linux 0.1.85 idle | 2.24 | 2.14 | 1.92 | 3.59 | 3.66 | 8.74 |
| Linux 0.1.85 Plan | 1.94 | 1.97 | 2.12 | 4.77 | 3.48 | 8.31 |

The Plan pass ran a separate local helper on a two-file fixture, with
a half-second pause between previews. It completed 22 previews on Mac
and 94 on Linux. No prompt was submitted to a provider. This measures
contention from local assistance. It excludes network latency, streamed
rendering in an open chat panel and interactive review time.

All six final passes met their limits. Linux wrapped scroll with Plan
was 1.45 ms slower than baseline. Mac idle wrapped jumps were 1.02 ms
slower. These single runs cannot separate small regressions from noise.

## Failures during measurement

- The first Linux baseline overlapped compilation. Scroll took 23.88
  and 20.03 ms, over 16 ms. The table uses a repeat after compilation.
- Two overlapping Mac builds shared a Rust archive. The debug library
  was staged during release linking. Typing reached 6.25 ms wrapped.
  An intermediate fix still exposed both search paths. After #353,
  each invocation receives just its own path. Both staged archives
  compared equal to the intended inputs and the rebuilt executable
  went from 85 MiB to 36 MiB. The table reports that rebuild.
- No budget was raised. Rerun on physical Linux hardware before drawing
  conclusions about compositor latency or high-refresh displays.
