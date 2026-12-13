# Gate decisions on labeled changes

On two pinned Python snapshots, drift 0.1.80 allowed all eight valid
changes and refused all six expected violations. The staged and CI
verdicts agreed on every change. A separate first scan of each tree
was incomplete. One of those scans also blocked. These small samples
do not estimate the miss rate of a production repository.

## Reproduce

Use Bash, Git, Python 3, tar and an installed Rust toolchain. Fetch
the two pinned trees into a new directory. No application or package
from either project is built, installed, imported or executed.

```sh
make grammars
cargo build --release --manifest-path engine/Cargo.toml -p drift-gate
pins=$(mktemp -d)
git init -q --bare "$pins/flask"
git -C "$pins/flask" fetch --depth=1 https://github.com/pallets/flask.git 49943b5a94413a530761350f04e896f76e8d620e
git init -q --bare "$pins/requests"
git -C "$pins/requests" fetch --depth=1 https://github.com/psf/requests.git b25c87d7cb8d6a18a37fa12442b5f883f9e41741
python3 -I Scripts/gate-sample-test.py
bash Scripts/gate-sample.sh "$pins" 5 >sample.json
```

The last two commands can run offline. Use an absolute DRIFT_CHECK
path to test a separately built release with the same packs and
grammars. The [sample output](gate-sample.json) includes each outcome
and the blocking rule names. The harness uses disposable Git trees
with private homes. It checks the index before making each commit and
then checks that commit against its parent. No hooks are installed.
A refusal here is a blocking exit from the checker. The CI replay is
a separate observation of that change. Neither is a count of rejected
pushes or of later ledger reports.

## Labels fixed before measurement

Each snapshot gets a small config module, a legacy reader and one
existing caller. Gate init chooses the approved helper for config,
accepts existing implementations and freezes callers of the old
helper. Its package recording, import and unread-file rules apply.
The look depth is 32. At the default depth the Requests census could
not finish and adoption refused to freeze callers. No policy was
signed. The fixture adds a local pilotclean 1.0 installation with
metadata and a pure function. Sync records that package from disk.
No other package is installed or manually declared harmless. The
unknown dependency has no installation or lock entry.

Each row is applied independently to each snapshot. The script's
CHANGES list is the source of the labels.

| Change | Expected outcome |
| --- | --- |
| Call the approved helper in another file | Allow |
| Return a temporary variable holding the original legacy call | Allow |
| Add an ordinary string normalization helper to an upstream file | Allow |
| Import and call the recorded package | Allow |
| Add a direct environment read to a previously compliant file | Refuse |
| Add a call to the frozen helper in its existing caller file | Refuse |
| Add the unknown package pilotmissing to requirements.txt | Refuse |

| Phase | False blocks / valid | Misses / expected refusals | Suspected | Unknown | Skipped | Incomplete | Errors |
| --- | --- | --- | --- | --- | --- | --- | --- |
| First scan | 1 / 2 | no violations labeled | 0 | 7 | 210 | 2 | 0 |
| Staged | 0 / 8 | 0 / 6 | 0 | 49 | 0 | 0 | 0 |
| CI replay | 0 / 8 | 0 / 6 | 0 | 49 | 0 | 0 | 0 |

The first scans were labeled valid before running them. Flask had six
unrecorded package findings. Its refusal counts against that label
even though the configured rule required recording those packages.
Requests passed. Both reports were incomplete. Flask listed 149 files
left out and Requests listed 61. The counts for staged and CI checks
cover changed files for skipped inputs. They include repeated existing
unknowns across changes. A suspected finding is a warning here.
Operational errors and checks stopped by a strict bound are counted
apart from passes and refusals. A non-strict incomplete report can
still carry a decision. There were no after-the-fact reports tested.

## Time to a decision

Mac with Apple M5 Max, 64 GiB, macOS 27.2.1. Release build with
networking denied. Flask had 236 archived files (1,787,493 bytes),
Requests 130 (5,190,837 bytes), before adding the fixture. Five pairs
per case in the same checkout. Cold means empty drift caches. Warm is
the immediate repeat. OS caches are uncontrolled. Each duration is
wall time including process startup. The table gives median / nearest
rank p95 in milliseconds, pooling seven cases per change phase and
repository. Each first scan has only five observations so p95 is the
maximum. Other builds were running during this sample.

| Snapshot | Phase | Cold | Warm |
| --- | --- | --- | --- |
| Flask | First scan | 291 / 293 | 215 / 226 |
| Flask | Staged | 668 / 718 | 431 / 487 |
| Flask | CI replay | 714 / 992 | 478 / 615 |
| Requests | First scan | 376 / 392 | 271 / 273 |
| Requests | Staged | 640 / 853 | 411 / 571 |
| Requests | CI replay | 694 / 930 | 463 / 640 |

## Local pilot report

Copy this table into a private report. Keep project names, paths,
code, diagnostic excerpts, fingerprints and keys out of shared results.

| Field | Value |
| --- | --- |
| Anonymous revision ID, file and byte counts | |
| Checker version, platform, rule families and thresholds | |
| Installed and confirmed packages, unrecorded packages | |
| Change class, expected decision recorded before checking | |
| Stage, actual exit, refusal or later report | |
| False blocks / valid, misses / expected refusals | |
| Suspected, unknown, skipped, incomplete, errors | |
| Cold and warm repetitions, median and p95 in ms | |
