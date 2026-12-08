//! How the Linux shell reports. As on the Mac (`DriftLog`), a line names
//! what happened and never a document's text or path; what might hold
//! either goes in `detail`, which only standard error sees. Lines go to
//! standard error, which the journal keeps for an app a desktop started.

/// Something went wrong that a person may want to know about.
pub fn problem(what: &str, detail: &str) {
    if detail.is_empty() {
        eprintln!("drift: problem: {what}");
    } else {
        eprintln!("drift: problem: {what}: {detail}");
    }
}

/// Something worth noting.
#[allow(dead_code)]
pub fn note(what: &str) {
    eprintln!("drift: {what}");
}
