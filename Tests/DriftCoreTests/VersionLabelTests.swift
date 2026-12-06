import Testing
@testable import DriftCore

/// The version a window's status line says is running.
@Suite("The version in the status line")
struct VersionLabelTests {
    @Test("The bundle's version, as the status line shows it")
    func fromTheBundle() {
        #expect(VersionLabel.text(bundleInfo: ["CFBundleShortVersionString": "0.1.15"]) == "v0.1.15")
    }

    @Test("Nothing when the bundle says no version it can read", arguments: [
        nil, [:], ["CFBundleShortVersionString": "not a version"], ["CFBundleShortVersionString": 15],
    ] as [[String: any Sendable]?])
    func nothing(info: [String: any Sendable]?) {
        #expect(VersionLabel.text(bundleInfo: info) == nil)
    }
}
