import Foundation
import Testing
@testable import DriftCore

/// Unpacking a downloaded release beside the installed app, and checking
/// it before anything is swapped. These build a small signed app the way
/// a release is built (`codesign`, `ditto`) and run the real tools on it.
@Suite("Staging an update")
struct UpdateStagingTests {
    private let files = FileManager.default

    /// An empty folder standing in for /Applications, with drift 0.1.0
    /// installed in it.
    private func installation() throws -> (folder: URL, app: URL) {
        let folder = files.temporaryDirectory.appendingPathComponent("drift-staging-\(UUID().uuidString)")
        let app = folder.appendingPathComponent("drift.app")
        try makeApp(at: app, version: "0.1.0")
        return (folder, app)
    }

    /// A signed app bundle with drift's layout: an executable, the
    /// updater helper, and an Info.plist.
    private func makeApp(at app: URL, version: String, identifier: String = "com.brettbergin.drift") throws {
        try files.createDirectory(at: app.appendingPathComponent("Contents/MacOS"), withIntermediateDirectories: true)
        try files.createDirectory(at: app.appendingPathComponent("Contents/Helpers"), withIntermediateDirectories: true)
        try files.copyItem(atPath: "/usr/bin/true", toPath: app.appendingPathComponent("Contents/MacOS/Drift").path)
        try files.copyItem(atPath: "/usr/bin/true", toPath: app.appendingPathComponent("Contents/Helpers/drift-updater").path)
        let info: [String: Any] = [
            "CFBundleIdentifier": identifier, "CFBundleExecutable": "Drift", "CFBundlePackageType": "APPL",
            "CFBundleShortVersionString": version, "CFBundleVersion": "1",
        ]
        try PropertyListSerialization.data(fromPropertyList: info, format: .xml, options: 0)
            .write(to: app.appendingPathComponent("Contents/Info.plist"))
        try run("/usr/bin/codesign", "--force", "--sign", "-", app.appendingPathComponent("Contents/Helpers/drift-updater").path)
        try run("/usr/bin/codesign", "--force", "--sign", "-", app.path)
    }

    private func run(_ tool: String, _ arguments: String...) throws {
        let process = Process()
        process.executableURL = URL(fileURLWithPath: tool)
        process.arguments = arguments
        process.standardOutput = FileHandle.nullDevice
        process.standardError = FileHandle.nullDevice
        try process.run()
        process.waitUntilExit()
        try #require(process.terminationStatus == 0, "\(tool) \(arguments) failed")
    }

    /// The bytes of a release archive holding `app`.
    private func archive(of app: URL) throws -> Data {
        let zip = app.deletingLastPathComponent().appendingPathComponent("\(UUID().uuidString).zip")
        try run("/usr/bin/ditto", "-c", "-k", "--keepParent", app.path, zip.path)
        defer { try? files.removeItem(at: zip) }
        return try Data(contentsOf: zip)
    }

    /// A release of `version`, built in a scratch folder of its own and
    /// changed by `change` after it was signed.
    private func release(
        _ version: String, identifier: String = "com.brettbergin.drift", then change: (URL) throws -> Void = { _ in }
    ) throws -> Data {
        let scratch = files.temporaryDirectory.appendingPathComponent("drift-release-\(UUID().uuidString)")
        defer { try? files.removeItem(at: scratch) }
        let app = scratch.appendingPathComponent("drift.app")
        try makeApp(at: app, version: version, identifier: identifier)
        try change(app)
        return try archive(of: app)
    }

    private func scratchFolders(in folder: URL) throws -> [String] {
        try files.contentsOfDirectory(atPath: folder.path).filter { $0.hasPrefix(".drift-update-") }
    }

    @Test("A good release is unpacked beside the installed app, with the helper copied out")
    func stages() throws {
        let (folder, app) = try installation()
        defer { try? files.removeItem(at: folder) }
        let staged = try UpdateStaging.stage(
            archive: try release("0.2.0"), version: SemanticVersion("0.2.0")!, over: app, bundleID: "com.brettbergin.drift"
        )
        #expect(staged.folder.deletingLastPathComponent().standardizedFileURL == folder.standardizedFileURL, "same volume as the app")
        #expect(staged.folder.lastPathComponent.hasPrefix(".drift-update-"))
        #expect(staged.bundle.pathExtension == "app")
        let info = NSDictionary(contentsOf: staged.bundle.appendingPathComponent("Contents/Info.plist"))
        #expect(info?["CFBundleShortVersionString"] as? String == "0.2.0")
        // The helper comes from the installed app, which is about to move.
        let installedHelper = app.appendingPathComponent("Contents/Helpers/drift-updater").path
        #expect(files.contentsEqual(atPath: staged.helper.path, andPath: installedHelper))
        #expect(files.isExecutableFile(atPath: staged.helper.path))
        #expect(staged.helper.deletingLastPathComponent().path == staged.folder.path)
        #expect(staged.backup.deletingLastPathComponent().path == staged.folder.path)
        #expect(staged.health.deletingLastPathComponent().path == staged.folder.path)
        // The installed app is untouched.
        let installed = NSDictionary(contentsOf: app.appendingPathComponent("Contents/Info.plist"))
        #expect(installed?["CFBundleShortVersionString"] as? String == "0.1.0")
    }

    @Test("What is not an archive is refused, and nothing is left behind")
    func notAnArchive() throws {
        let (folder, app) = try installation()
        defer { try? files.removeItem(at: folder) }
        #expect(throws: UpdateError.badArchive("it does not unpack")) {
            try UpdateStaging.stage(
                archive: Data("not a zip".utf8), version: SemanticVersion("0.2.0")!, over: app, bundleID: "com.brettbergin.drift"
            )
        }
        #expect(try scratchFolders(in: folder).isEmpty)
    }

    @Test("A release that is not the version the feed said is refused")
    func mislabeled() throws {
        let (folder, app) = try installation()
        defer { try? files.removeItem(at: folder) }
        let archive = try release("0.2.0")
        #expect(throws: UpdateError.badArchive("the unpacked app is not drift 0.9.0")) {
            try UpdateStaging.stage(archive: archive, version: SemanticVersion("0.9.0")!, over: app, bundleID: "com.brettbergin.drift")
        }
        #expect(try scratchFolders(in: folder).isEmpty)
    }

    @Test("Another app with the right version is refused")
    func notDrift() throws {
        let (folder, app) = try installation()
        defer { try? files.removeItem(at: folder) }
        let archive = try release("0.2.0", identifier: "com.example.other")
        #expect(throws: UpdateError.badArchive("the unpacked app is not drift 0.2.0")) {
            try UpdateStaging.stage(archive: archive, version: SemanticVersion("0.2.0")!, over: app, bundleID: "com.brettbergin.drift")
        }
        #expect(try scratchFolders(in: folder).isEmpty)
    }

    @Test("A release changed after it was signed is refused")
    func brokenSeal() throws {
        let (folder, app) = try installation()
        defer { try? files.removeItem(at: folder) }
        let changed = try release("0.2.0") { app in
            try Data("something else".utf8).write(to: app.appendingPathComponent("Contents/Helpers/drift-updater"))
        }
        #expect(throws: UpdateError.badArchive("the unpacked app's code signature does not verify")) {
            try UpdateStaging.stage(archive: changed, version: SemanticVersion("0.2.0")!, over: app, bundleID: "com.brettbergin.drift")
        }
        #expect(try scratchFolders(in: folder).isEmpty)
    }

    @Test("An archive must hold exactly one app")
    func twoApps() throws {
        let (folder, app) = try installation()
        defer { try? files.removeItem(at: folder) }
        let scratch = files.temporaryDirectory.appendingPathComponent("drift-release-\(UUID().uuidString)")
        defer { try? files.removeItem(at: scratch) }
        let pair = scratch.appendingPathComponent("pair")
        try makeApp(at: pair.appendingPathComponent("drift.app"), version: "0.2.0")
        try makeApp(at: pair.appendingPathComponent("other.app"), version: "0.2.0")
        let zip = scratch.appendingPathComponent("pair.zip")
        try run("/usr/bin/ditto", "-c", "-k", pair.path, zip.path)
        let archive = try Data(contentsOf: zip)
        #expect(throws: UpdateError.badArchive("it does not hold exactly one app")) {
            try UpdateStaging.stage(archive: archive, version: SemanticVersion("0.2.0")!, over: app, bundleID: "com.brettbergin.drift")
        }
        #expect(try scratchFolders(in: folder).isEmpty)
    }

    @Test("The helper is told everything it needs to swap, confirm, and clean up")
    func helperArguments() throws {
        let staged = StagedUpdate(
            folder: URL(fileURLWithPath: "/Applications/.drift-update-X"),
            bundle: URL(fileURLWithPath: "/Applications/.drift-update-X/unpacked/drift.app"),
            helper: URL(fileURLWithPath: "/Applications/.drift-update-X/drift-updater")
        )
        let arguments = staged.helperArguments(
            pid: 42, app: URL(fileURLWithPath: "/Applications/drift.app"), version: SemanticVersion("0.2.0")!,
            result: URL(fileURLWithPath: "/tmp/result")
        )
        #expect(arguments == [
            "--pid", "42", "--current", "/Applications/drift.app",
            "--staged", "/Applications/.drift-update-X/unpacked/drift.app",
            "--backup", "/Applications/.drift-update-X/previous.app",
            "--health", "/Applications/.drift-update-X/health",
            "--expect", "0.2.0", "--result", "/tmp/result", "--staging", "/Applications/.drift-update-X",
        ])
    }
}
