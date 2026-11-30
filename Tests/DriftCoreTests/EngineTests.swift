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
        #expect(Engine.expectedABI == 1)
    }

    @Test("A matching ABI passes the launch check")
    func compatibleABIPasses() throws {
        try Engine.requireCompatibleABI(linked: Engine.expectedABI)
    }

    @Test("A different ABI fails the launch check and names both versions")
    func mismatchedABIThrows() {
        #expect(throws: EngineError.abiMismatch(expected: Engine.expectedABI, linked: 2)) {
            try Engine.requireCompatibleABI(linked: 2)
        }
        #expect(throws: EngineError.abiMismatch(expected: Engine.expectedABI, linked: 0)) {
            try Engine.requireCompatibleABI(linked: 0)
        }
    }
}
