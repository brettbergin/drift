import Foundation
import Testing
@testable import DriftCore

/// What M10 is for: a feature written outside the repository adds a
/// command and a panel to a running drift, without drift being
/// rebuilt. The feature is the one `make feature` makes, run as the
/// program it is; drift is its listening end, with an engine behind it
/// and a shell that writes down what it is asked. And `drift ctl`
/// drives the same drift from a command line.
///
/// These need Python 3, which the feature is written in.
@Suite("A feature written outside drift")
struct SampleFeatureTests {
    private static let repository = URL(fileURLWithPath: #filePath)
        .deletingLastPathComponent().deletingLastPathComponent().deletingLastPathComponent()

    /// Runs a program and gives what it printed and how it ended.
    @discardableResult
    private func run(_ program: String, _ arguments: [String], in folder: URL? = nil) throws -> (status: Int32, said: String) {
        let process = Process()
        process.executableURL = URL(fileURLWithPath: "/usr/bin/env")
        process.arguments = [program] + arguments
        process.currentDirectoryURL = folder ?? Self.repository
        let (output, complaint) = (Pipe(), Pipe())
        process.standardOutput = output
        process.standardError = complaint
        try process.run()
        let said = output.fileHandleForReading.readDataToEndOfFile() + complaint.fileHandleForReading.readDataToEndOfFile()
        process.waitUntilExit()
        return (process.terminationStatus, String(decoding: said, as: UTF8.self))
    }

    /// A folder outside the repository, gone when the test is over.
    private final class Outside {
        let url = FileManager.default.temporaryDirectory.appendingPathComponent("drift-features-\(UUID().uuidString)")
        init() throws { try FileManager.default.createDirectory(at: url, withIntermediateDirectories: true) }
        deinit { try? FileManager.default.removeItem(at: url) }
    }

    @Test("The scaffolder makes a feature in a folder of its own, anywhere, and the feature passes its own tests")
    func scaffolding() throws {
        let outside = try Outside()
        let made = try run("bash", ["Scripts/feature.sh", "todo-list", outside.url.path])
        #expect(made.status == 0, "\(made.said)")
        let folder = outside.url.appendingPathComponent("todo-list")
        let files = try FileManager.default.contentsOfDirectory(atPath: folder.path).sorted()
        #expect(files == ["README.md", "feature.toml", "test_todo_list.py", "todo-list.py"])
        for file in files {
            let text = try String(contentsOf: folder.appendingPathComponent(file), encoding: .utf8)
            for blank in ["__NAME__", "__TITLE__", "__MODULE__"] {
                #expect(!text.contains(blank), "\(file) still has \(blank) to fill in")
            }
            #expect(text.contains("todo-list") || text.contains("todo_list"), "\(file) is about this feature")
        }
        #expect(FileManager.default.isExecutableFile(atPath: folder.appendingPathComponent("todo-list.py").path), "it can be run as it is")
        let tested = try run("python3", ["-m", "unittest", "test_todo_list.py"], in: folder)
        #expect(tested.status == 0, "\(tested.said)")
        #expect(tested.said.contains("Ran 14 tests"), "\(tested.said)")
    }

    @Test("make feature makes one where it is told to, and says how to ask when it is given no name")
    func makeTarget() throws {
        let outside = try Outside()
        let made = try run("make", ["-s", "feature", "NAME=todo", "DIR=\(outside.url.path)"])
        #expect(made.status == 0, "\(made.said)")
        #expect(FileManager.default.fileExists(atPath: outside.url.appendingPathComponent("todo/todo.py").path))
        let unnamed = try run("make", ["-s", "feature"])
        #expect(unnamed.status != 0)
        #expect(unnamed.said.contains("make feature NAME=todo"), "\(unnamed.said)")
    }

    @Test("A name that is not a feature's is refused, and a folder that is there is left as it is")
    func refusing() throws {
        let outside = try Outside()
        #expect(try run("bash", ["Scripts/feature.sh", "Bad Name", outside.url.path]).status == 64)
        #expect(try run("bash", ["Scripts/feature.sh"]).status == 64)
        #expect(try run("bash", ["Scripts/feature.sh", "todo", outside.url.path]).status == 0)
        let file = outside.url.appendingPathComponent("todo/todo.py")
        try Data("mine now\n".utf8).write(to: file)
        let again = try run("bash", ["Scripts/feature.sh", "todo", outside.url.path])
        #expect(again.status == 73)
        #expect(again.said.contains("is there already"))
        #expect(try String(contentsOf: file, encoding: .utf8) == "mine now\n")
    }

    @Test("The feature it makes adds a command and a panel to a running drift, is told when they are used, and goes when it stops")
    func running() throws {
        let outside = try Outside()
        #expect(try run("bash", ["Scripts/feature.sh", "todo-list", outside.url.path]).status == 0)
        let drift = try ListeningDrift()
        let feature = Process()
        feature.executableURL = URL(fileURLWithPath: "/usr/bin/env")
        feature.arguments = ["python3", "todo-list.py"]
        feature.currentDirectoryURL = outside.url.appendingPathComponent("todo-list")
        feature.environment = ProcessInfo.processInfo.environment.merging(["DRIFT_SOCKET": drift.path]) { _, ours in ours }
        feature.standardOutput = FileHandle.nullDevice
        try feature.run()
        defer { if feature.isRunning { feature.terminate() } }

        // It adds a command and a panel.
        drift.wait("its command") { drift.server.features.commands.map(\.id) == ["todo-list.add"] }
        #expect(drift.onQueue { drift.server.features.commands.map(\.title) } == ["Add to Todo list"])
        let panel = try #require(drift.onQueue { drift.server.features.panel("todo-list.list") })
        #expect(panel.title == "Todo list")
        #expect(panel.kind == .list)
        #expect(panel.items.isEmpty)

        // Its command is run: it is told, and its panel has an item.
        #expect(drift.onQueue { drift.server.invoke("todo-list.add") })
        drift.wait("an item") { drift.server.features.panel("todo-list.list")?.items.map(\.title) == ["Item 1"] }
        drift.wait("it to say so") { drift.said == ["Todo list has 1 item"] }
        #expect(drift.onQueue { drift.shown } == ["todo-list.list"], "it asked for its panel to be shown")

        // An item is chosen: it is told which, and marks it done.
        #expect(drift.onQueue { drift.server.choose("0", in: "todo-list.list") })
        drift.wait("the item marked") { drift.server.features.panel("todo-list.list")?.items.map(\.detail) == ["done"] }

        // And from a command line, the same drift is driven.
        let listed = ControlCommandLine.run(["app.commands"], environment: ["DRIFT_SOCKET": drift.path])
        #expect(listed.status == 0)
        #expect(listed.output.contains("\"todo-list.add\""), "\(listed.output)")
        #expect(ControlCommandLine.run(["app.run", "{\"command\": \"todo-list.add\"}"], environment: ["DRIFT_SOCKET": drift.path]).status == 0)
        #expect(
            drift.onQueue { drift.server.features.panel("todo-list.list")?.items.count } == 2,
            "app.run is answered when the feature has done what its command does"
        )

        // It is told when a file is saved, and adds an item for it.
        drift.onQueue { drift.server.documentSaved(12, path: "/code/app/app.py") }
        drift.wait("an item for the file") {
            drift.server.features.panel("todo-list.list")?.items.map(\.title).last == "Look over app.py"
        }

        // It stops: what it added goes.
        feature.terminate()
        feature.waitUntilExit()
        drift.wait("its command going") { drift.server.features.commands.isEmpty && drift.server.features.panels.isEmpty }
    }

    @Test("Put in the features folder, the feature it makes is started by drift, adds what it adds, and is stopped with drift")
    func startedByDrift() throws {
        let outside = try Outside()
        #expect(try run("bash", ["Scripts/feature.sh", "todo-list", outside.url.path]).status == 0)
        let drift = try ListeningDrift()
        let found = FeatureFolder(directory: outside.url).programs()
        #expect(found.problems.isEmpty, "\(found.problems)")
        #expect(found.programs.map(\.name) == ["todo-list"])
        let runner = FeatureRunner(
            programs: found.programs, socket: drift.path, environment: ProcessInfo.processInfo.environment, queue: DispatchQueue(label: "features")
        )
        runner.start()
        defer { runner.stop() }
        drift.wait("its command") { drift.server.features.commands.map(\.id) == ["todo-list.add"] }
        runner.stop()
        drift.wait("its command going") { drift.server.features.commands.isEmpty }
    }
}

/// `drift ctl`: one command, run in a running drift, and its answer.
@Suite("drift ctl")
struct ControlCommandLineTests {
    @Test("A command is run in the drift that is listening, and its result is printed as JSON")
    func running() throws {
        let drift = try ListeningDrift()
        let environment = ["DRIFT_SOCKET": drift.path]
        let made = ControlCommandLine.run(["doc.new", "{\"text\": \"hello\"}"], environment: environment)
        #expect(made.status == 0)
        #expect(made.complaint.isEmpty)
        let result = try #require(try JSONSerialization.jsonObject(with: Data(made.output.utf8)) as? [String: Any])
        #expect(result["lines"] as? Int == 1)
        #expect(made.output.hasSuffix("\n"))
        #expect(made.output.contains("\n  \""), "laid out to be read: \(made.output)")
        // With no arguments, none are sent.
        let said = ControlCommandLine.run(["app.say", "{\"text\": \"from a terminal\"}"], environment: environment)
        #expect(said.status == 0)
        #expect(said.output == "{}\n", "an answer with nothing in it is not spread over lines: \(said.output)")
        #expect(drift.onQueue { drift.said } == ["from a terminal"])
        #expect(ControlCommandLine.run(["app.commands"], environment: environment).output.contains("\"file.save\""))
        // Where the socket is can be said outright.
        #expect(ControlCommandLine.run(["--socket", drift.path, "doc.new"], environment: [:]).status == 0)
    }

    @Test("The launcher hands `drift ctl` and its words to the app's helper as they are, and ends as it ends")
    func launcher() throws {
        let repository = URL(fileURLWithPath: #filePath)
            .deletingLastPathComponent().deletingLastPathComponent().deletingLastPathComponent()
        let folder = FileManager.default.temporaryDirectory.appendingPathComponent("drift-app-\(UUID().uuidString)")
        defer { try? FileManager.default.removeItem(at: folder) }
        let app = folder.appendingPathComponent("drift.app")
        let helpers = app.appendingPathComponent("Contents/Helpers")
        try FileManager.default.createDirectory(at: helpers, withIntermediateDirectories: true)
        func launch(_ words: [String]) throws -> (status: Int32, said: String) {
            let process = Process()
            process.executableURL = repository.appendingPathComponent("Scripts/drift")
            process.arguments = words
            process.environment = ["DRIFT_APP": app.path, "PATH": "/usr/bin:/bin"]
            // Into files, not pipes: a pipe is only at its end once
            // every program holding it has let go, and a program that
            // another test started meanwhile (a language server, say)
            // can have been handed it and keep it for as long as it
            // runs, which left this waiting for good.
            let outputFile = folder.appendingPathComponent("said-\(UUID().uuidString)")
            let complaintFile = folder.appendingPathComponent("complained-\(UUID().uuidString)")
            for file in [outputFile, complaintFile] { try Data().write(to: file) }
            let (output, complaint) = (
                try FileHandle(forWritingTo: outputFile), try FileHandle(forWritingTo: complaintFile)
            )
            defer {
                try? output.close()
                try? complaint.close()
            }
            process.standardOutput = output
            process.standardError = complaint
            try process.run()
            process.waitUntilExit()
            let said = try Data(contentsOf: outputFile) + Data(contentsOf: complaintFile)
            return (process.terminationStatus, String(decoding: said, as: UTF8.self))
        }

        // An app from before there was a helper says so.
        let old = try launch(["ctl", "app.commands"])
        #expect(old.status == 69)
        #expect(old.said.contains("too old for ctl"), "\(old.said)")

        // A stand-in for the helper: it prints each word it is given
        // and ends with a status of its own.
        let helper = helpers.appendingPathComponent("drift-ctl")
        try Data("#!/bin/sh\nfor word in \"$@\"; do printf '<%s>\\n' \"$word\"; done\nexit 7\n".utf8).write(to: helper)
        try FileManager.default.setAttributes([.posixPermissions: 0o755], ofItemAtPath: helper.path)
        let ran = try launch(["ctl", "--socket", "/tmp/a b.sock", "doc.new", "{\"text\": \"it's\"}"])
        #expect(ran.status == 7)
        #expect(ran.said == "<--socket>\n</tmp/a b.sock>\n<doc.new>\n<{\"text\": \"it's\"}>\n")
        // Alone, it is still the helper's to answer: it says how to ask.
        let alone = try launch(["ctl"])
        #expect(alone.status == 7)
        #expect(alone.said.isEmpty)
        // And the launcher says it can do this.
        let help = try launch(["--help"])
        #expect(help.status == 0)
        #expect(help.said.contains("drift ctl <command>"), "\(help.said)")
    }

    @Test("What drift refuses is said with its code, and the status says so")
    func refused() throws {
        let drift = try ListeningDrift()
        let refused = ControlCommandLine.run(["no.such.command"], environment: ["DRIFT_SOCKET": drift.path])
        #expect(refused.status == 1)
        #expect(refused.output.isEmpty)
        #expect(refused.complaint.hasPrefix("drift: unknown_command: "), "\(refused.complaint)")
    }

    @Test("With no drift listening it says so; asked wrongly, it says how to ask")
    func notRunning() {
        let nobody = ControlCommandLine.run(["doc.new"], environment: ["DRIFT_SOCKET": "/tmp/drift-nobody-\(UUID().uuidString.prefix(8)).sock"])
        #expect(nobody.status == 69)
        #expect(nobody.complaint.contains("no drift is listening") && nobody.complaint.contains("is drift running?"), "\(nobody.complaint)")
        for words in [[], ["--bogus"], ["doc.new", "not json"], ["doc.new", "[1]"], ["doc.new", "{}", "more"], ["--socket"]] {
            let wrong = ControlCommandLine.run(words, environment: ["DRIFT_SOCKET": "/tmp/nowhere.sock"])
            #expect(wrong.status == 64, "\(words)")
            #expect(wrong.complaint.contains("usage: drift ctl"), "\(words)")
        }
    }
}

extension SampleFeatureTests {
    @Test("The feature it makes shows its items as a tree and a table, adds one from its form, says how many are left, marks a saved file, and goes by its settings")
    func everythingElse() throws {
        let outside = try Outside()
        #expect(try run("bash", ["Scripts/feature.sh", "todo-list", outside.url.path]).status == 0)
        let drift = try ListeningDrift()
        // Its settings: what its feature.toml declares, with what a
        // settings file gives in their place.
        let found = FeatureFolder(directory: outside.url).programs()
        #expect(found.problems.isEmpty, "\(found.problems)")
        #expect(found.programs.map(\.id) == ["todo-list"])
        let file = TOMLDocument.parse("[features.todo-list]\nitem = \"Task\"\n")
        let resolved = FeatureSettings.resolve(programs: found.programs, file: file)
        #expect(resolved.problems.isEmpty, "\(resolved.problems)")
        #expect(resolved.settings == ["todo-list": ["item": .string("Task"), "mark_saved": .bool(true)]])
        drift.onQueue { drift.server.setFeatureSettings(resolved.settings) }

        let runner = FeatureRunner(
            programs: found.programs, socket: drift.path, environment: ProcessInfo.processInfo.environment, queue: DispatchQueue(label: "features")
        )
        runner.start()
        defer { runner.stop() }
        let features = drift.server.features
        drift.wait("its panels") { features.panels.map(\.id) == ["todo-list.list", "todo-list.new", "todo-list.table", "todo-list.tree"] }
        #expect(drift.onQueue { features.panels.map(\.kind) } == [.list, .form, .table, .tree])
        drift.wait("its form") { features.panel("todo-list.new")?.fields.map(\.id) == ["title", "done"] }
        #expect(drift.onQueue { features.panel("todo-list.new")?.submit } == "Add")

        // Its command names the item as its settings say, and the
        // status item counts it.
        #expect(drift.onQueue { drift.server.invoke("todo-list.add") })
        drift.wait("an item, named as the settings say") { features.panel("todo-list.list")?.items.map(\.title) == ["Task 1"] }
        drift.wait("its status item") { features.statuses.map(\.text) == ["1 to do"] }

        // Its form is submitted: an item with what was typed, done.
        #expect(drift.onQueue { drift.server.submit(["title": .string("Write it down"), "done": .bool(true)], in: "todo-list.new") })
        drift.wait("the form's item") { features.panel("todo-list.list")?.items.map(\.title) == ["Task 1", "Write it down"] }
        drift.wait("the table") {
            features.panel("todo-list.table")?.items.map(\.cells) == [["Task 1", "to do"], ["Write it down", "done"]]
        }
        #expect(drift.onQueue { features.panel("todo-list.table")?.columns } == ["Item", "State"])
        drift.wait("the tree") {
            let tree = features.panel("todo-list.tree")?.items ?? []
            return tree.map(\.title) == ["To do", "Done"] && tree.map { $0.children.map(\.title) } == [["Task 1"], ["Write it down"]]
        }
        #expect(drift.onQueue { features.statuses.map(\.text) } == ["1 to do"])

        // A file is saved: its first line is marked, until its item is
        // chosen, which marks it done.
        let client = try drift.client()
        let made = try client.ask("doc.new", ["text": "one\ntwo\n"])
        let doc = try #require((made["result"] as? [String: Any])?["id"] as? Int)
        func marks() throws -> [[String: Any]] {
            (try client.ask("marks.list", ["doc": doc])["result"] as? [String: Any])?["marks"] as? [[String: Any]] ?? []
        }
        func waitForMarks(_ count: Int, _ what: String) throws {
            let deadline = Date().addingTimeInterval(30)
            while try marks().count != count, Date() < deadline { Thread.sleep(forTimeInterval: 0.01) }
            #expect(try marks().count == count, "\(what)")
        }
        drift.onQueue { drift.server.documentSaved(UInt64(doc), path: "/code/app/app.py") }
        try waitForMarks(1, "the saved file's mark")
        let mark = try #require(try marks().first)
        #expect(mark["owner"] as? String == "todo-list")
        #expect(mark["line"] as? Int == 0)
        #expect(mark["color"] as? String == "yellow")
        #expect((mark["note"] as? String)?.contains("look this over") == true)
        #expect(drift.onQueue { drift.server.choose("2", in: "todo-list.table") })
        try waitForMarks(0, "the mark going when its item is done")

        // Its settings change while it runs: it is told, and goes by them.
        drift.onQueue { drift.server.setFeatureSettings(["todo-list": ["item": .string("Chore"), "mark_saved": .bool(false)]]) }
        #expect(drift.onQueue { drift.server.invoke("todo-list.add") })
        drift.wait("an item, named as the settings say now") { features.panel("todo-list.list")?.items.last?.title == "Chore 4" }

        // It stops: its status item goes with the rest.
        runner.stop()
        drift.wait("what it added going") { features.panels.isEmpty && features.statuses.isEmpty }
    }
}
