// M0 spike (docs/spikes/update.md): the app's half of a self-update, run
// from the command line so a script can drive it:
//
//   Drift --update-from <feed URL> --update-key <base64 public key>
//         [--update-result <file>]
//
// It checks the feed, downloads and verifies the archive, unpacks it next
// to the installed app, checks the unpacked bundle, hands over to
// drift-updater, and exits. M2 replaces this with the Update button; the
// decisions it makes live in DriftCore and stay.
//
// Exit 0: handed to the helper. 10: up to date. 2x: refused (see below).

import DriftCore
import Foundation

enum UpdateSpike {
    static func run(feed: URL, publicKey: String, resultFile: String?) -> Never {
        func stop(_ message: String, code: Int32) -> Never {
            print("update: \(message)")
            exit(code)
        }

        let app = Bundle.main.bundleURL
        guard app.pathExtension == "app",
              let installedText = Bundle.main.infoDictionary?["CFBundleShortVersionString"] as? String,
              let installed = SemanticVersion(installedText),
              let bundleID = Bundle.main.bundleIdentifier
        else { stop("not running from an app bundle with a version", code: 25) }

        // 1. The feed. A file feed (tests) may point at a file archive.
        guard let feedData = try? Data(contentsOf: feed) else { stop("cannot read the feed", code: 26) }
        let manifest: UpdateManifest
        do {
            manifest = try UpdateManifest.parse(feedData, allowFileURLs: feed.isFileURL)
        } catch {
            stop("refused, the feed is not valid (\(error))", code: 22)
        }

        // 2. Only ever forward.
        guard case let .install(version) = UpdatePolicy.decide(installed: installed, offered: manifest.version) else {
            stop("up to date (installed \(installed), offered \(manifest.version))", code: 10)
        }

        // 3. The archive, checked before anything in it is touched.
        guard let archive = try? Data(contentsOf: manifest.archive) else { stop("cannot download the archive", code: 26) }
        guard UpdateSignature.isValid(archive: archive, signatureBase64: manifest.signature, publicKeyBase64: publicKey) else {
            stop("refused, the archive's signature is not valid", code: 20)
        }

        // 4. Unpack beside the installed app: same volume, so the swap is a rename.
        let files = FileManager.default
        let staging = app.deletingLastPathComponent().appendingPathComponent(".drift-update-\(UUID().uuidString)")
        let zip = staging.appendingPathComponent("archive.zip")
        let unpacked = staging.appendingPathComponent("unpacked")
        do {
            try files.createDirectory(at: unpacked, withIntermediateDirectories: true)
            try archive.write(to: zip)
        } catch {
            stop("cannot stage the update: \(error.localizedDescription)", code: 26)
        }
        func abandon(_ message: String, code: Int32) -> Never {
            try? files.removeItem(at: staging)
            stop(message, code: code)
        }
        guard launch("/usr/bin/ditto", ["-x", "-k", zip.path, unpacked.path]) == 0 else {
            abandon("refused, the archive does not unpack", code: 21)
        }
        let bundles = ((try? files.contentsOfDirectory(at: unpacked, includingPropertiesForKeys: nil)) ?? [])
            .filter { $0.pathExtension == "app" }
        guard bundles.count == 1, let staged = bundles.first else {
            abandon("refused, the archive does not hold exactly one app", code: 21)
        }

        // 5. The unpacked bundle must be intact and be what the feed said.
        guard launch("/usr/bin/codesign", ["--verify", "--deep", "--strict", staged.path]) == 0 else {
            abandon("refused, the unpacked app's code signature does not verify", code: 21)
        }
        let info = NSDictionary(contentsOf: staged.appendingPathComponent("Contents/Info.plist"))
        guard info?["CFBundleIdentifier"] as? String == bundleID,
              info?["CFBundleShortVersionString"] as? String == version.description
        else { abandon("refused, the unpacked app is not drift \(version)", code: 21) }

        // 6. Hand over. The helper is copied out first: its bundle is about to move.
        let helper = staging.appendingPathComponent("drift-updater")
        do {
            try files.copyItem(at: app.appendingPathComponent("Contents/Helpers/drift-updater"), to: helper)
        } catch {
            abandon("cannot stage the helper: \(error.localizedDescription)", code: 26)
        }
        let process = Process()
        process.executableURL = helper
        process.arguments = [
            "--pid", String(ProcessInfo.processInfo.processIdentifier),
            "--current", app.path,
            "--staged", staged.path,
            "--backup", staging.appendingPathComponent("previous.app").path,
            "--health", staging.appendingPathComponent("health").path,
            "--expect", version.description,
            "--result", resultFile ?? app.deletingLastPathComponent().appendingPathComponent(".drift-update-result").path,
            "--staging", staging.path,
        ]
        do {
            try process.run()
        } catch {
            abandon("cannot start the helper: \(error.localizedDescription)", code: 26)
        }
        stop("installing \(version) over \(installed)", code: 0)
    }

    private static func launch(_ tool: String, _ arguments: [String]) -> Int32 {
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
