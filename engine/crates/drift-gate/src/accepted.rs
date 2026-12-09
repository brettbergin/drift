//! The breaks a person has accepted: `.drift/accepted.toml`, kept with
//! the code. The reader and the one writer of it are the engine's
//! ([`drift_flow::accepted`]), so that the gate and the editors read
//! and write the same file the same way.

pub use drift_flow::accepted::{ACCEPTED, Accepted, AcceptedFile, append, now, rfc3339};
