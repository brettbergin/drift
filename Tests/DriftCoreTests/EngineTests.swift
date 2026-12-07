import Foundation
import Testing
@testable import DriftCore

/// The version Cargo declares for the engine, read from the manifest: the
/// independent source the shell's view of the engine is checked against.
private func workspaceVersion(file: String = #filePath) throws -> String {
    let root = URL(fileURLWithPath: file)
        .deletingLastPathComponent() // DriftCoreTests
        .deletingLastPathComponent() // Tests
        .deletingLastPathComponent() // package root
    let manifest = try String(contentsOf: root.appendingPathComponent("engine/Cargo.toml"), encoding: .utf8)
    var inWorkspacePackage = false
    for line in manifest.split(separator: "\n") {
        if line.hasPrefix("[") { inWorkspacePackage = line == "[workspace.package]" }
        if inWorkspacePackage, line.hasPrefix("version = \"") {
            return String(line.dropFirst("version = \"".count).dropLast())
        }
    }
    throw CocoaError(.fileReadCorruptFile)
}

@Suite("Engine")
struct EngineTests {
    @Test("The shell sees the version Cargo declares")
    func versionMatchesTheWorkspace() throws {
        #expect(try Engine.version == workspaceVersion())
    }

    @Test("The engine version is a semantic version")
    func versionIsSemantic() {
        #expect(SemanticVersion(Engine.version) != nil)
    }

    @Test("The linked engine speaks the ABI this shell expects")
    func linkedABIIsExpected() {
        #expect(Engine.linkedABI == Engine.expectedABI)
        // Pinned so a bump is deliberate. 2 added the engine object,
        // drift_send, and drift_viewport (M1); it was 1 before.
        #expect(Engine.expectedABI == 8)
    }

    @Test("A matching ABI passes the launch check")
    func compatibleABIPasses() throws {
        try Engine.requireCompatibleABI(linked: Engine.expectedABI)
    }

    @Test("An engine error, as it is said to a person, is what the engine said, not how Swift prints the case")
    func errorsSaid() {
        let refused: any Error = EngineError.command(code: "no_such_look", message: "There is no look 4")
        #expect("\(refused)" == "There is no look 4")
        #expect("\(EngineError.unavailable)" == "drift's engine did not answer")
        #expect(!"\(EngineError.malformed("x"))".contains("malformed("))
        #expect(!"\(EngineError.abiMismatch(expected: 3, linked: 2))".contains("abiMismatch("))
    }

    @Test("A different ABI fails the launch check and names both versions")
    func mismatchedABIThrows() {
        let newer = Engine.expectedABI + 1
        #expect(throws: EngineError.abiMismatch(expected: Engine.expectedABI, linked: newer)) {
            try Engine.requireCompatibleABI(linked: newer)
        }
        #expect(throws: EngineError.abiMismatch(expected: Engine.expectedABI, linked: 0)) {
            try Engine.requireCompatibleABI(linked: 0)
        }
    }
}
