import Foundation

/// An update unpacked beside the installed app, checked, and ready for
/// the helper to swap in.
public struct StagedUpdate: Equatable, Sendable {
    /// The scratch folder, beside the installed app: the same volume, so
    /// the swap is a rename.
    public let folder: URL
    /// The new app, unpacked.
    public let bundle: URL
    /// `drift-updater`, copied out of the installed app, whose bundle is
    /// about to move.
    public let helper: URL

    public init(folder: URL, bundle: URL, helper: URL) {
        self.folder = folder
        self.bundle = bundle
        self.helper = helper
    }

    /// Where the old app is kept until the new one has started.
    public var backup: URL { folder.appendingPathComponent("previous.app") }

    /// The file the new app writes its version to when it is up.
    public var health: URL { folder.appendingPathComponent("health") }

    /// What `drift-updater` is started with.
    public func helperArguments(pid: Int32, app: URL, version: SemanticVersion, result: URL) -> [String] {
        [
            "--pid", String(pid), "--current", app.path, "--staged", bundle.path, "--backup", backup.path,
            "--health", health.path, "--expect", version.description, "--result", result.path, "--staging", folder.path,
        ]
    }
}

public enum UpdateStaging {
    /// The start of every scratch folder's name.
    public static let prefix = ".drift-update-"

    /// Unpacks `archive` beside `app` and checks what came out: exactly
    /// one app, its code signature intact, and it is `bundleID` at
    /// `version`. The archive's own signature has been checked by now.
    /// On any refusal the scratch folder is removed.
    public static func stage(
        archive: Data, version: SemanticVersion, over app: URL, bundleID: String
    ) throws(UpdateError) -> StagedUpdate {
        let files = FileManager.default
        let folder = app.deletingLastPathComponent().appendingPathComponent("\(prefix)\(UUID().uuidString)")
        let zip = folder.appendingPathComponent("archive.zip")
        let unpacked = folder.appendingPathComponent("unpacked")
        do {
            try files.createDirectory(at: unpacked, withIntermediateDirectories: true)
            try archive.write(to: zip)
        } catch {
            try? files.removeItem(at: folder)
            throw .cannotStage(error.localizedDescription)
        }
        func refuse(_ error: UpdateError) -> UpdateError {
            try? files.removeItem(at: folder)
            return error
        }

        guard run("/usr/bin/ditto", ["-x", "-k", zip.path, unpacked.path]) == 0 else {
            throw refuse(.badArchive("it does not unpack"))
        }
        try? files.removeItem(at: zip)
        let bundles = ((try? files.contentsOfDirectory(at: unpacked, includingPropertiesForKeys: nil)) ?? [])
            .filter { $0.pathExtension == "app" }
        guard bundles.count == 1, let bundle = bundles.first else {
            throw refuse(.badArchive("it does not hold exactly one app"))
        }
        guard run("/usr/bin/codesign", ["--verify", "--deep", "--strict", bundle.path]) == 0 else {
            throw refuse(.badArchive("the unpacked app's code signature does not verify"))
        }
        let info = NSDictionary(contentsOf: bundle.appendingPathComponent("Contents/Info.plist"))
        guard info?["CFBundleIdentifier"] as? String == bundleID,
              info?["CFBundleShortVersionString"] as? String == version.description
        else { throw refuse(.badArchive("the unpacked app is not drift \(version)")) }

        let helper = folder.appendingPathComponent("drift-updater")
        do {
            try files.copyItem(at: app.appendingPathComponent("Contents/Helpers/drift-updater"), to: helper)
        } catch {
            throw refuse(.cannotStage(error.localizedDescription))
        }
        return StagedUpdate(folder: folder, bundle: bundle, helper: helper)
    }

    private static func run(_ tool: String, _ arguments: [String]) -> Int32 {
        let process = Process()
        process.executableURL = URL(fileURLWithPath: tool)
        process.arguments = arguments
        process.standardOutput = FileHandle.nullDevice
        process.standardError = FileHandle.nullDevice
        do {
            try process.run()
        } catch {
            return -1
        }
        process.waitUntilExit()
        return process.terminationStatus
    }
}

public enum UpdateLeftovers {
    /// How old a scratch folder is before it counts as abandoned. The
    /// helper is done within half a minute of the app quitting.
    public static let age: TimeInterval = 10 * 60

    /// Removes the scratch folders of updates that never finished (a
    /// crash, a power cut, a quit that was called off) from beside
    /// `app`, and returns their names. A folder still young enough to be
    /// in use is left.
    @discardableResult
    public static func clean(beside app: URL, now: Date) -> [String] {
        let files = FileManager.default
        let parent = app.deletingLastPathComponent()
        let entries = (try? files.contentsOfDirectory(
            at: parent, includingPropertiesForKeys: [.contentModificationDateKey], options: []
        )) ?? []
        var removed: [String] = []
        for entry in entries where entry.lastPathComponent.hasPrefix(UpdateStaging.prefix) {
            let modified = (try? entry.resourceValues(forKeys: [.contentModificationDateKey]))?.contentModificationDate
            guard let modified, now.timeIntervalSince(modified) >= age else { continue }
            if (try? files.removeItem(at: entry)) != nil {
                removed.append(entry.lastPathComponent)
            }
        }
        return removed.sorted()
    }
}
