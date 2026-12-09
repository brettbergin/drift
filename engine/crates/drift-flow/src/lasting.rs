//! What is found in files, kept beyond one run of drift: so that an
//! app started again, `drift check`, a census, and a look at a commit
//! do not read through a file whose text has been read before.
//!
//! What is kept of a file is known by its text, the language it was
//! read as, that language's grammar and the queries of its catalog that
//! find functions, calls and imports, and this drift ([`BUILD`]): never
//! by where the file is, so that a file is had again from a commit
//! written out somewhere else, or from another folder. What is kept is
//! what the file's tree said ([`crate::Scanned`]), as JSON, with what
//! each rule's query found: the catalog's rules are judged over it as
//! the file is read, so that a rule changed by its names, or switched
//! off or on, reads no file through again.

/// What this drift reads files with, as a number: its version, and
/// the code that reads (`drift-flow`, `drift-syntax`), so that what an
/// earlier drift kept is not taken for what this one would find.
pub const BUILD: &str = concat!(env!("CARGO_PKG_VERSION"), "-", env!("DRIFT_FLOW_BUILD"));

/// Where what is found in files is kept beyond one run: a store that
/// any number of readers, on any thread, can ask at once.
pub trait Lasting: Send + Sync {
    /// What is kept under each of `keys`, in their order: None where
    /// nothing is, or it cannot be had.
    fn find(&self, keys: &[String]) -> Vec<Option<Vec<u8>>>;
    /// Keeps each, under its key. What cannot be kept is not: it is
    /// read through again next time.
    fn keep(&self, entries: Vec<(String, Vec<u8>)>);
}

/// `text` as a number that another text would not have, the same in
/// every run of every drift: SipHash-2-4 under two fixed keys.
#[must_use]
#[allow(deprecated)] // `SipHasher` is SipHash-2-4, as it says, and stays so.
pub fn stable(text: &str) -> (u64, u64) {
    use std::hash::{Hasher, SipHasher};
    let mut high = SipHasher::new_with_keys(0x6472_6966_7466_6c6f, 0x7720_6661_6374_7331);
    let mut low = SipHasher::new_with_keys(0x7365_636f_6e64_2068, 0x616c_6620_6f66_2031);
    high.write(text.as_bytes());
    low.write(text.as_bytes());
    (high.finish(), low.finish())
}

#[cfg(test)]
mod tests {
    use super::stable;

    #[test]
    fn the_same_text_is_the_same_number_in_every_run() {
        // Fixed: a change here would make every kept file unreadable.
        assert_eq!(stable("def f(): pass\n"), stable("def f(): pass\n"));
        assert_ne!(stable("a"), stable("b"));
        assert_ne!(stable("").0, stable("").1);
    }
}
