// The C ABI of the drift engine (libdrift.a, built from engine/crates/drift-ffi).
//
// This header and engine/crates/drift-ffi/src/lib.rs change together. Bump
// ABI_VERSION in engine/crates/drift-kernel/src/lib.rs, and Engine.expectedABI
// in Sources/DriftCore/Engine.swift, on any change an older shell could not
// call safely.

#ifndef DRIFT_H
#define DRIFT_H

#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

// The engine's version as a static NUL-terminated UTF-8 string, for example
// "0.0.1". Never NULL. Do not free.
const char *drift_engine_version(void);

// The version of this C ABI. Compare it with the value the shell was built
// against before calling anything else.
uint32_t drift_abi_version(void);

#ifdef __cplusplus
}
#endif

#endif // DRIFT_H
