//! The drift engine kernel: what every feature builds on.
//!
//! M0 holds only the engine's identity. Buffers, commands, the event bus,
//! jobs, and settings arrive in M1 (docs/PLAN.md, section 6).

/// The engine's version as `MAJOR.MINOR.PATCH`.
///
/// It is the Cargo workspace version, which `Scripts/bundle.sh` also stamps
/// into the app bundle.
#[must_use]
pub fn version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

/// The version of the C ABI between the engine and the Swift shell.
///
/// Bump it on any change to `Sources/CDrift/drift.h` that an older shell
/// could not call safely. The shell refuses to start on a mismatch.
pub const ABI_VERSION: u32 = 1;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_is_the_workspace_version() {
        assert_eq!(version(), env!("CARGO_PKG_VERSION"));
    }

    #[test]
    fn version_is_three_numeric_parts() {
        let parts: Vec<&str> = version().split('.').collect();
        assert_eq!(
            parts.len(),
            3,
            "expected MAJOR.MINOR.PATCH, got {:?}",
            version()
        );
        for part in parts {
            assert!(
                !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit()),
                "non-numeric part {part:?} in {:?}",
                version()
            );
        }
    }

    #[test]
    fn abi_version_is_one() {
        assert_eq!(ABI_VERSION, 1);
    }
}
