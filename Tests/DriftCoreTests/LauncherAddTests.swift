import Foundation
import Testing

/// `drift --add <folder>`: the launcher asks the drift that is running,
/// through its helper, to add each folder to the window in front
/// (`app.add_folder`). A stand-in app holds a stand-in helper, so
/// nothing is started.
@Suite("drift --add")
struct LauncherAddTests {
    /// A stand-in app whose helper prints each word it is given and
    /// ends with `status`, and a place for folders.
    private final class StandIn {
        let folder: URL
        let app: URL

        init(status: Int32) throws {
            let made = FileManager.default.temporaryDirectory.appendingPathComponent("drift-add-\(UUID().uuidString)")
            try FileManager.default.createDirectory(at: made, withIntermediateDirectories: true)
            // As a shell names it, with no links on the way.
            folder = URL(fileURLWithPath: realpath(made.path, nil).map { real in
                defer { free(real) }
                return String(cString: real)
            } ?? made.path)
            app = folder.appendingPathComponent("drift.app")
            let helpers = app.appendingPathComponent("Contents/Helpers")
            try FileManager.default.createDirectory(at: helpers, withIntermediateDirectories: true)
            let helper = helpers.appendingPathComponent("drift-ctl")
            try Data("#!/bin/sh\nfor word in \"$@\"; do printf '<%s>\\n' \"$word\" >&2; done\nexit \(status)\n".utf8).write(to: helper)
            try FileManager.default.setAttributes([.posixPermissions: 0o755], ofItemAtPath: helper.path)
        }

        func launch(_ words: [String], in directory: URL? = nil) throws -> (status: Int32, said: String) {
            let repository = URL(fileURLWithPath: #filePath)
                .deletingLastPathComponent().deletingLastPathComponent().deletingLastPathComponent()
            let process = Process()
            process.executableURL = repository.appendingPathComponent("Scripts/drift")
            process.arguments = words
            process.environment = ["DRIFT_APP": app.path, "PATH": "/usr/bin:/bin"]
            if let directory { process.currentDirectoryURL = directory }
            // Into a file, not a pipe (see SampleFeatureTests.launcher).
            let outputFile = folder.appendingPathComponent("said-\(UUID().uuidString)")
            try Data().write(to: outputFile)
            let output = try FileHandle(forWritingTo: outputFile)
            defer { try? output.close() }
            process.standardOutput = output
            process.standardError = output
            try process.run()
            process.waitUntilExit()
            return (process.terminationStatus, String(decoding: try Data(contentsOf: outputFile), as: UTF8.self))
        }

        deinit {
            try? FileManager.default.removeItem(at: folder)
        }
    }

    @Test("Each folder is handed to app.add_folder by its whole path, written as JSON")
    func adds() throws {
        let drift = try StandIn(status: 0)
        let odd = drift.folder.appendingPathComponent("say \"hi\" \\ there")
        let plain = drift.folder.appendingPathComponent("plain")
        for made in [odd, plain] {
            try FileManager.default.createDirectory(at: made, withIntermediateDirectories: true)
        }
        let ran = try drift.launch(["--add", odd.path, "plain"], in: drift.folder)
        #expect(ran.status == 0, "\(ran.said)")
        let escaped = odd.path.replacingOccurrences(of: "\\", with: "\\\\").replacingOccurrences(of: "\"", with: "\\\"")
        #expect(ran.said == """
        <app.add_folder>
        <{"path": "\(escaped)"}>
        <app.add_folder>
        <{"path": "\(drift.folder.path)/plain"}>

        """)
        // What was printed is JSON that reads back as the path.
        let line = try #require(ran.said.split(separator: "\n").dropFirst().first)
        let json = try JSONSerialization.jsonObject(with: Data(line.dropFirst().dropLast().utf8)) as? [String: String]
        #expect(json?["path"] == odd.path)
    }

    @Test("Only folders are added: a file, or nothing, is refused, and nothing is asked")
    func onlyFolders() throws {
        let drift = try StandIn(status: 0)
        let file = drift.folder.appendingPathComponent("notes.txt")
        try Data("x".utf8).write(to: file)
        let refused = try drift.launch(["--add", file.path])
        #expect(refused.status == 64)
        #expect(refused.said.contains("is not a folder"), "\(refused.said)")
        #expect(!refused.said.contains("<app.add_folder>"))
        let none = try drift.launch(["--add"])
        #expect(none.status == 64)
        let both = try drift.launch(["--add", "--wait", drift.folder.path])
        #expect(both.status == 64)
    }

    @Test("What the helper refuses ends the launcher with the helper's status")
    func refusedByDrift() throws {
        let drift = try StandIn(status: 1)
        let ran = try drift.launch(["--add", drift.folder.path])
        #expect(ran.status == 1)
    }
}
