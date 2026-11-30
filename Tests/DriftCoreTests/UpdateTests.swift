import CryptoKit
import Foundation
import Testing
@testable import DriftCore

private func version(_ text: String) throws -> SemanticVersion {
    try #require(SemanticVersion(text))
}

@Suite("UpdateManifest")
struct UpdateManifestTests {
    private func parse(_ json: String, allowFileURLs: Bool = false) throws -> UpdateManifest {
        try UpdateManifest.parse(Data(json.utf8), allowFileURLs: allowFileURLs)
    }

    @Test("Parses a complete feed")
    func complete() throws {
        let manifest = try parse("""
        {"version": "0.0.2", "archive": "https://example.com/drift-0.0.2.zip", "signature": "c2ln", "notes": "Fixes."}
        """)
        #expect(manifest.version == SemanticVersion(major: 0, minor: 0, patch: 2))
        #expect(manifest.archive.absoluteString == "https://example.com/drift-0.0.2.zip")
        #expect(manifest.signature == "c2ln")
        #expect(manifest.notes == "Fixes.")
    }

    @Test("Notes are optional")
    func withoutNotes() throws {
        let manifest = try parse(#"{"version": "1.2.3", "archive": "https://example.com/a.zip", "signature": "c2ln"}"#)
        #expect(manifest.notes == "")
    }

    @Test("Rejects a feed that is not the expected JSON", arguments: [
        "", "not json", "[]", "null", "{}",
        #"{"version": "1.2.3", "archive": "https://example.com/a.zip"}"#,
        #"{"version": "1.2.3", "signature": "c2ln"}"#,
        #"{"archive": "https://example.com/a.zip", "signature": "c2ln"}"#,
        #"{"version": 123, "archive": "https://example.com/a.zip", "signature": "c2ln"}"#,
        #"{"version": "1.2.3", "archive": "https://example.com/a.zip", "signature": ""}"#,
    ])
    func malformed(json: String) {
        #expect(throws: UpdateManifest.ParseError.malformed) { try parse(json) }
    }

    @Test("Rejects a version it cannot order", arguments: ["1.2", "v1.2.3", "1.2.3-beta", "latest"])
    func badVersion(text: String) {
        #expect(throws: UpdateManifest.ParseError.badVersion(text)) {
            try parse(#"{"version": "\#(text)", "archive": "https://example.com/a.zip", "signature": "c2ln"}"#)
        }
    }

    @Test("The archive must be an absolute https URL", arguments: [
        "http://example.com/a.zip",
        "ftp://example.com/a.zip",
        "file:///tmp/a.zip",
        "//example.com/a.zip",
        "/tmp/a.zip",
        "a.zip",
        "https://",
        "",
    ])
    func badArchive(url: String) {
        #expect(throws: UpdateManifest.ParseError.badArchiveURL(url)) {
            try parse(#"{"version": "1.2.3", "archive": "\#(url)", "signature": "c2ln"}"#)
        }
    }

    @Test("A file URL is accepted only when tests ask for it")
    func fileURLs() throws {
        let json = #"{"version": "1.2.3", "archive": "file:///tmp/a.zip", "signature": "c2ln"}"#
        #expect(try parse(json, allowFileURLs: true).archive.path == "/tmp/a.zip")
        #expect(throws: UpdateManifest.ParseError.badArchiveURL("file:///tmp/a.zip")) {
            try parse(json, allowFileURLs: false)
        }
        // Still nothing but https and file.
        #expect(throws: UpdateManifest.ParseError.badArchiveURL("http://example.com/a.zip")) {
            try parse(#"{"version": "1.2.3", "archive": "http://example.com/a.zip", "signature": "c2ln"}"#, allowFileURLs: true)
        }
    }
}

@Suite("UpdatePolicy")
struct UpdatePolicyTests {
    @Test("A newer version is installed", arguments: [
        ("0.0.1", "0.0.2"), ("0.0.9", "0.0.10"), ("0.9.9", "1.0.0"), ("1.2.3", "1.3.0"),
    ])
    func newer(installed: String, offered: String) throws {
        #expect(try UpdatePolicy.decide(installed: version(installed), offered: version(offered)) == .install(version(offered)))
    }

    @Test("The same version is not installed again")
    func same() throws {
        #expect(try UpdatePolicy.decide(installed: version("1.2.3"), offered: version("1.2.3")) == .upToDate)
    }

    @Test("An older version is never installed", arguments: [
        ("0.0.2", "0.0.1"), ("0.0.10", "0.0.9"), ("1.0.0", "0.9.9"), ("2.0.0", "1.99.99"),
    ])
    func older(installed: String, offered: String) throws {
        #expect(try UpdatePolicy.decide(installed: version(installed), offered: version(offered)) == .upToDate)
    }
}

@Suite("UpdateSignature")
struct UpdateSignatureTests {
    /// Made with OpenSSL 3.5 (`openssl pkeyutl -sign -rawin`), not with the
    /// code under test, so this checks drift against another implementation.
    private let opensslKey = "QP/dkfd/XW3fndo2p2U1x23KlLTGYa99TH/mCYHlK/A="
    private let opensslMessage = Data("drift update fixture\n".utf8)
    private let opensslSignature =
        "50+k9TTuPCXYR2V0k3LAUMliME8zmj/hjQR8j8A3gxATTa4ZKfZR9BhkPI14nCzglI4+vmoZuYgNcihgspqNAQ=="

    @Test("Accepts a signature made by OpenSSL")
    func crossImplementation() {
        #expect(UpdateSignature.isValid(archive: opensslMessage, signatureBase64: opensslSignature, publicKeyBase64: opensslKey))
    }

    @Test("Rejects the archive if a single bit changed")
    func tamperedArchive() {
        var tampered = opensslMessage
        tampered[0] ^= 0x01
        #expect(!UpdateSignature.isValid(archive: tampered, signatureBase64: opensslSignature, publicKeyBase64: opensslKey))
        #expect(!UpdateSignature.isValid(archive: opensslMessage + Data([0]), signatureBase64: opensslSignature, publicKeyBase64: opensslKey))
        #expect(!UpdateSignature.isValid(archive: Data(), signatureBase64: opensslSignature, publicKeyBase64: opensslKey))
    }

    @Test("Rejects a signature if a single bit changed")
    func tamperedSignature() throws {
        var signature = try #require(Data(base64Encoded: opensslSignature))
        signature[10] ^= 0x01
        #expect(!UpdateSignature.isValid(
            archive: opensslMessage, signatureBase64: signature.base64EncodedString(), publicKeyBase64: opensslKey
        ))
    }

    @Test("Rejects a valid signature from a different key")
    func wrongKey() throws {
        let other = Curve25519.Signing.PrivateKey()
        let signature = try other.signature(for: opensslMessage).base64EncodedString()
        // Valid under its own key...
        #expect(UpdateSignature.isValid(
            archive: opensslMessage, signatureBase64: signature,
            publicKeyBase64: other.publicKey.rawRepresentation.base64EncodedString()
        ))
        // ...and not under drift's.
        #expect(!UpdateSignature.isValid(archive: opensslMessage, signatureBase64: signature, publicKeyBase64: opensslKey))
    }

    @Test("Rejects malformed signatures and keys", arguments: [
        ("", "QP/dkfd/XW3fndo2p2U1x23KlLTGYa99TH/mCYHlK/A="),
        ("not base64!", "QP/dkfd/XW3fndo2p2U1x23KlLTGYa99TH/mCYHlK/A="),
        ("c2hvcnQ=", "QP/dkfd/XW3fndo2p2U1x23KlLTGYa99TH/mCYHlK/A="),
        ("50+k9TTuPCXYR2V0k3LAUMliME8zmj/hjQR8j8A3gxATTa4ZKfZR9BhkPI14nCzglI4+vmoZuYgNcihgspqNAQ==", ""),
        ("50+k9TTuPCXYR2V0k3LAUMliME8zmj/hjQR8j8A3gxATTa4ZKfZR9BhkPI14nCzglI4+vmoZuYgNcihgspqNAQ==", "not base64!"),
        ("50+k9TTuPCXYR2V0k3LAUMliME8zmj/hjQR8j8A3gxATTa4ZKfZR9BhkPI14nCzglI4+vmoZuYgNcihgspqNAQ==", "c2hvcnQ="),
    ])
    func malformed(signature: String, key: String) {
        #expect(!UpdateSignature.isValid(archive: opensslMessage, signatureBase64: signature, publicKeyBase64: key))
    }
}

@Suite("BundleSwap")
struct BundleSwapTests {
    /// A scratch folder with a fake "installed" bundle (v1) and a staged
    /// one (v2); each is a directory holding a marker file.
    private final class Fixture {
        let root: URL
        let swap: BundleSwap

        init() throws {
            root = FileManager.default.temporaryDirectory.appendingPathComponent("drift-swap-\(UUID().uuidString)")
            swap = BundleSwap(
                current: root.appendingPathComponent("drift.app"),
                staged: root.appendingPathComponent("staging/drift.app"),
                backup: root.appendingPathComponent("drift.app.previous")
            )
            try make(swap.current, marker: "v1")
            try make(swap.staged, marker: "v2")
        }

        deinit {
            try? FileManager.default.removeItem(at: root)
        }

        func make(_ bundle: URL, marker: String) throws {
            try FileManager.default.createDirectory(at: bundle, withIntermediateDirectories: true)
            try Data(marker.utf8).write(to: bundle.appendingPathComponent("marker"))
        }

        func marker(_ bundle: URL) -> String? {
            (try? Data(contentsOf: bundle.appendingPathComponent("marker"))).map { String(decoding: $0, as: UTF8.self) }
        }

        func exists(_ url: URL) -> Bool {
            FileManager.default.fileExists(atPath: url.path)
        }
    }

    @Test("Install puts the staged bundle in place and keeps the old one as backup")
    func install() throws {
        let fixture = try Fixture()
        try fixture.swap.install()
        #expect(fixture.marker(fixture.swap.current) == "v2")
        #expect(fixture.marker(fixture.swap.backup) == "v1")
        #expect(!fixture.exists(fixture.swap.staged))
    }

    @Test("Roll back restores the old bundle and removes the new one")
    func rollBack() throws {
        let fixture = try Fixture()
        try fixture.swap.install()
        try fixture.swap.rollBack()
        #expect(fixture.marker(fixture.swap.current) == "v1")
        #expect(!fixture.exists(fixture.swap.backup))
    }

    @Test("Commit deletes the backup and leaves the new bundle")
    func commit() throws {
        let fixture = try Fixture()
        try fixture.swap.install()
        fixture.swap.commit()
        #expect(fixture.marker(fixture.swap.current) == "v2")
        #expect(!fixture.exists(fixture.swap.backup))
    }

    @Test("Without a staged bundle, install refuses and changes nothing")
    func stagedMissing() throws {
        let fixture = try Fixture()
        try FileManager.default.removeItem(at: fixture.swap.staged)
        #expect(throws: BundleSwap.SwapError.stagedMissing) { try fixture.swap.install() }
        #expect(fixture.marker(fixture.swap.current) == "v1")
        #expect(!fixture.exists(fixture.swap.backup))
    }

    @Test("Without an installed bundle, install refuses and changes nothing")
    func currentMissing() throws {
        let fixture = try Fixture()
        try FileManager.default.removeItem(at: fixture.swap.current)
        #expect(throws: BundleSwap.SwapError.currentMissing) { try fixture.swap.install() }
        #expect(fixture.marker(fixture.swap.staged) == "v2")
        #expect(!fixture.exists(fixture.swap.current))
    }

    @Test("A leftover backup is not overwritten")
    func backupInTheWay() throws {
        let fixture = try Fixture()
        try fixture.make(fixture.swap.backup, marker: "v0")
        #expect(throws: BundleSwap.SwapError.backupInTheWay) { try fixture.swap.install() }
        #expect(fixture.marker(fixture.swap.current) == "v1")
        #expect(fixture.marker(fixture.swap.backup) == "v0")
        #expect(fixture.marker(fixture.swap.staged) == "v2")
    }

    @Test("Roll back without a backup refuses and leaves the installed bundle")
    func rollBackWithoutBackup() throws {
        let fixture = try Fixture()
        #expect(throws: BundleSwap.SwapError.nothingToRollBackTo) { try fixture.swap.rollBack() }
        #expect(fixture.marker(fixture.swap.current) == "v1")
    }

    @Test("Roll back still restores the old bundle if the new one has vanished")
    func rollBackAfterNewBundleVanished() throws {
        let fixture = try Fixture()
        try fixture.swap.install()
        try FileManager.default.removeItem(at: fixture.swap.current)
        try fixture.swap.rollBack()
        #expect(fixture.marker(fixture.swap.current) == "v1")
        #expect(!fixture.exists(fixture.swap.backup))
    }
}
