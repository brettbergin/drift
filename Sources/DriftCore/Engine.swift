import CDrift

/// The Rust engine linked into this process (libdrift.a).
public enum Engine {
    /// The C ABI version this Swift code was written against. Keep in step
    /// with `ABI_VERSION` in engine/crates/drift-kernel.
    public static let expectedABI: UInt32 = 1

    /// The engine's version, for example "0.0.1".
    public static var version: String {
        String(cString: drift_engine_version())
    }

    /// The C ABI version of the engine that is actually linked.
    public static var linkedABI: UInt32 {
        drift_abi_version()
    }

    /// Throws unless the linked engine speaks the ABI this shell expects.
    /// Call it once at launch, before any other engine call.
    public static func requireCompatibleABI(linked: UInt32 = linkedABI) throws(EngineError) {
        guard linked == expectedABI else {
            throw .abiMismatch(expected: expectedABI, linked: linked)
        }
    }
}

public enum EngineError: Error, Equatable {
    /// The shell and the engine were built from different ABI versions.
    case abiMismatch(expected: UInt32, linked: UInt32)
}
