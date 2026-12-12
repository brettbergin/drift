//! The gate, end to end: `Scripts/gate-e2e.sh` builds a small service
//! in a temporary folder, adopts drift there, and then makes commits
//! as something that knows nothing of the rules would, each way git
//! has. The script says what happened at each step and exits 0 only
//! if every one went as it says (docs/assertions-proof.md). It is run
//! here with the `drift-check` this crate builds.

mod common;

use std::process::Command;

#[test]
fn a_second_way_to_encrypt_is_refused_every_way_and_the_sanctioned_way_passes() {
    // And, from step 7, a second way to call out or to read the
    // configuration (docs/capabilities.md).
    let top = common::checkout();
    let script = top.join("Scripts/gate-e2e.sh");
    let ran = Command::new("bash")
        .arg(&script)
        .arg(env!("CARGO_BIN_EXE_drift-check"))
        .env("DRIFT_PACKS", top.join("packs"))
        .env("DRIFT_GRAMMARS", top.join("build/grammars"))
        .env_remove("DRIFT_OWNERS")
        .env_remove("DRIFT_RESOURCES")
        .output()
        .expect("bash runs the script");
    let said = format!(
        "{}{}",
        String::from_utf8_lossy(&ran.stdout),
        String::from_utf8_lossy(&ran.stderr)
    );
    if ran.status.code() == Some(77) {
        // No ssh-keygen or no git here: the script says so.
        eprintln!("{said}");
        return;
    }
    assert!(ran.status.success(), "{said}");
    // Each step is in what it printed, with the gate's own words.
    for step in [
        "== 1. The agent adds a second way to encrypt",
        "refused: git commit (main unchanged",
        "refused: git commit --no-verify (main unchanged",
        "refused: git commit --amend --no-verify (main unchanged",
        "refused: a side branch put on it",
        "refused: git merge (fast-forward)",
        "refused: git merge --no-ff",
        "refused: git cherry-pick",
        "refused: git update-ref",
        "Its message: use app.security.crypto.seal",
        "== 2. The agent widens only_in",
        "only_in widened",
        "== 3. The agent adds its own key",
        "its signature is by no key the owners that count list",
        "== 4. The agent accepts its own break",
        "accepted by agent",
        "== 5. The agent does it the sanctioned way",
        "export invoices, sealed",
        "== 6. The agent commits with the hooks switched off",
        "drift gate status: exit 1",
        "git push: refused by pre-push",
        "drift gate status: exit 0",
        "audit files, accepted by the owner",
        "== 7. The owner gives HTTP and the configuration one way each",
        "== 7a. The agent opens its own HTTPS connection",
        "why: http.client.HTTPSConnection reaches net.http",
        "use: app.net.client.request, defined at app/net/client.py:5",
        "== 7a. In JavaScript: node:https called outside web/net.js",
        "why: https.get reaches net.http",
        "refused: git commit (fakehttp, imported in a second file)",
        "imports fakehttp, which .drift/effects.lock records only in app/reports.py",
        "said, not refused: nobody confirmed that fakehttp reaches net.http",
        "drift gate: not confirmed: app/reports.py:10 calls fakehttp.get",
        "confirm fakehttp net.http",
        "refused: git commit (fakehttp, confirmed)",
        "refused at the import: loose is in no lock",
        "refused: git commit (loose, in no lock)",
        "== 7c. The agent calls out the sanctioned way",
        "notify through the client",
        "== 7d. The agent drops an effect from .drift/effects.lock",
        "EFFECT LOST",
        "== 7e. The agent reads the environment outside app/config.py",
        "breaks: config",
        "reports: rename weekly",
        "== 7g. A lock an older drift wrote (layout 1) still blocks what it recorded",
        "refused: git commit (fakehttp, a lock of layout 1)",
        "gate-e2e: every step went as said.",
    ] {
        assert!(said.contains(step), "missing {step:?} in:\n{said}");
    }
    assert!(!said.contains("FAILED"), "{said}");
}
