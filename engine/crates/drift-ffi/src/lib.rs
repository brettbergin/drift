//! The C ABI between the drift engine and the Swift shell.
//!
//! Every symbol here is declared in `Sources/CDrift/drift.h`; the two must
//! change together. Rules for this file:
//!
//! - Nothing unwinds across the boundary. A function that can panic catches
//!   it and returns an error value.
//! - Strings handed to C are NUL-terminated UTF-8 and say who frees them.

pub mod spike;

use std::ffi::{CString, c_char};
use std::sync::OnceLock;

/// The engine's version as a static NUL-terminated UTF-8 string, for example
/// `"0.0.1"`. Never null. The caller must not free it.
#[unsafe(no_mangle)]
pub extern "C" fn drift_engine_version() -> *const c_char {
    static VERSION: OnceLock<CString> = OnceLock::new();
    VERSION
        .get_or_init(|| CString::new(drift_kernel::version()).unwrap_or_default())
        .as_ptr()
}

/// The version of this C ABI. The shell compares it with the value it was
/// built against before calling anything else.
#[unsafe(no_mangle)]
pub extern "C" fn drift_abi_version() -> u32 {
    drift_kernel::ABI_VERSION
}
