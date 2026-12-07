import CDrift

/// The Rust engine linked into this process (libdrift.a).
public enum Engine {
    /// The C ABI version this Swift code was written against. Keep in step
    /// with `ABI_VERSION` in engine/crates/drift-kernel.
    public static let expectedABI: UInt32 = 8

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
    /// The engine could not be created, or did not answer.
    case unavailable
    /// The engine refused a command. `code` is a stable word such as
    /// "no_such_document"; `message` is for a person.
    case command(code: String, message: String)
    /// A request could not be encoded or an answer could not be decoded:
    /// the shell and the engine disagree about a command's shape.
    case malformed(String)
}

/// What went wrong, as a person is told it: what the engine said, and
/// not how Swift prints the case.
extension EngineError: CustomStringConvertible {
    public var description: String {
        switch self {
        case let .abiMismatch(expected, linked):
            "drift's window and its engine are from different builds (\(expected) and \(linked))"
        case .unavailable:
            "drift's engine did not answer"
        case let .command(_, message):
            message
        case let .malformed(what):
            "drift's window and its engine did not understand each other: \(what)"
        }
    }
}
