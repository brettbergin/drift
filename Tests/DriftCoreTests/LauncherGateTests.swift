import Foundation
import Testing

/// `drift check` and `drift gate`: the launcher hands both to the app's
/// `drift-check` helper (docs/gate.md). `drift gate install` names the
/// launcher as the program the hooks run, since it stays where it is
/// when drift is updated. A stand-in app holds a stand-in helper that
/// prints what it is given, so nothing is checked.
@Suite("drift check and drift gate")
struct LauncherGateTests {
    private final class StandIn {
        let folder: URL
        let app: URL

        init(status: Int32, helper: Bool = true) throws {
            let made = FileManager.default.temporaryDirectory.appendingPathComponent("drift-gate-\(UUID().uuidString)")
            try FileManager.default.createDirectory(at: made, withIntermediateDirectories: true)
            folder = URL(fileURLWithPath: realpath(made.path, nil).map { real in
                defer { free(real) }
                return String(cString: real)
            } ?? made.path)
            app = folder.appendingPathComponent("drift.app")
            let helpers = app.appendingPathComponent("Contents/Helpers")
            try FileManager.default.createDirectory(at: helpers, withIntermediateDirectories: true)
            guard helper else { return }
            let check = helpers.appendingPathComponent("drift-check")
            // Prints each word, then what it was handed on standard input.
            try Data("#!/bin/sh\nfor word in \"$@\"; do printf '<%s>\\n' \"$word\"; done\ncat\nexit \(status)\n".utf8).write(to: check)
            try FileManager.default.setAttributes([.posixPermissions: 0o755], ofItemAtPath: check.path)
        }

        static var launcher: URL {
            URL(fileURLWithPath: #filePath)
                .deletingLastPathComponent().deletingLastPathComponent().deletingLastPathComponent()
                .appendingPathComponent("Scripts/drift")
        }

        func launch(_ words: [String], input: String = "", via launcher: URL = StandIn.launcher) throws -> (status: Int32, said: String) {
            let process = Process()
            process.executableURL = launcher
            process.arguments = words
            process.environment = ["DRIFT_APP": app.path, "PATH": "/usr/bin:/bin"]
            process.currentDirectoryURL = folder
            let inputFile = folder.appendingPathComponent("in-\(UUID().uuidString)")
            try Data(input.utf8).write(to: inputFile)
            process.standardInput = try FileHandle(forReadingFrom: inputFile)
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

    @Test("drift check hands what follows to the helper's check, and ends with its status")
    func check() throws {
        let drift = try StandIn(status: 1)
        let ran = try drift.launch(["check", "--staged", "--base", "HEAD"])
        #expect(ran.status == 1)
        #expect(ran.said == "<check>\n<--staged>\n<--base>\n<HEAD>\n")
    }

    @Test("drift capabilities hands what follows to the helper's capabilities")
    func capabilities() throws {
        let drift = try StandIn(status: 1)
        let ran = try drift.launch(["capabilities", "sync", "--check"])
        #expect(ran.status == 1)
        #expect(ran.said == "<capabilities>\n<sync>\n<--check>\n")
    }

    @Test("drift gate hands what follows to the helper's gate, standard input too")
    func gate() throws {
        let drift = try StandIn(status: 0)
        let status = try drift.launch(["gate", "status", "--json"])
        #expect(status.status == 0)
        #expect(status.said == "<gate>\n<status>\n<--json>\n")
        // How git runs a hook: the refs it is moving come on standard input.
        let hook = try drift.launch(["gate", "hook", "reference-transaction", "prepared"], input: "a b refs/heads/main\n")
        #expect(hook.said == "<gate>\n<hook>\n<reference-transaction>\n<prepared>\na b refs/heads/main\n")
    }

    @Test("drift gate install names the launcher, by its whole path, as the program the hooks run")
    func installNamesTheLauncher() throws {
        let drift = try StandIn(status: 0)
        let alias = drift.folder.appendingPathComponent("Scripts alias")
        try FileManager.default.createSymbolicLink(
            at: alias, withDestinationURL: StandIn.launcher.deletingLastPathComponent()
        )
        for path in [StandIn.launcher, alias.appendingPathComponent("drift")] {
            let ran = try drift.launch(["gate", "install", "--if-missing", "allow"], via: path)
            #expect(ran.status == 0)
            let prefix = "<gate>\n<install>\n<--if-missing>\n<allow>\n<--program>\n<"
            try #require(ran.said.hasPrefix(prefix) && ran.said.hasSuffix(">\n"))
            let program = String(ran.said.dropFirst(prefix.count).dropLast(2))
            try #require(program.hasPrefix("/") && !program.contains("\n"))
            let url = URL(fileURLWithPath: program)
            #expect(url.lastPathComponent == StandIn.launcher.lastPathComponent)
            func parent(_ file: URL) throws -> String {
                let resolved = try #require(realpath(file.deletingLastPathComponent().path, nil))
                defer { free(resolved) }
                return String(cString: resolved)
            }
            #expect(try parent(url) == parent(StandIn.launcher))
        }
        // One asked for is kept.
        let asked = try drift.launch(["gate", "install", "--program", "/opt/drift-check"])
        #expect(asked.said == "<gate>\n<install>\n<--program>\n</opt/drift-check>\n")
    }

    @Test("Without the app, or with one too old for the commit check, nothing runs and the launcher says why")
    func missing() throws {
        let old = try StandIn(status: 0, helper: false)
        let ran = try old.launch(["check"])
        #expect(ran.status == 69)
        #expect(ran.said.contains("too old for check"), "\(ran.said)")
        let gone = try old.launch(["gate", "status"])
        #expect(gone.status == 69)
        try FileManager.default.removeItem(at: old.app)
        let none = try old.launch(["gate", "status"])
        #expect(none.status == 69)
        #expect(none.said.contains("is not installed"), "\(none.said)")
    }
}
