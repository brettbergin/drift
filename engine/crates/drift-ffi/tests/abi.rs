//! Calls the exported C symbols the way the Swift shell does.

use std::ffi::CStr;

use drift::{drift_abi_version, drift_engine_version};

#[test]
fn engine_version_is_a_c_string_equal_to_the_kernel_version() {
    let ptr = drift_engine_version();
    assert!(!ptr.is_null());
    // SAFETY: the contract is a static NUL-terminated string.
    let text = unsafe { CStr::from_ptr(ptr) }
        .to_str()
        .expect("the version is UTF-8");
    assert_eq!(text, env!("CARGO_PKG_VERSION"));
    assert_eq!(text, drift_kernel::version());
}

#[test]
fn engine_version_pointer_is_stable_across_calls() {
    assert_eq!(drift_engine_version(), drift_engine_version());
}

#[test]
fn abi_version_matches_the_kernel() {
    assert_eq!(drift_abi_version(), drift_kernel::ABI_VERSION);
    assert_eq!(drift_abi_version(), 1);
}
