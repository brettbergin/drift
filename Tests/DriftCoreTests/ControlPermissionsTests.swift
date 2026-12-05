import Foundation
import Testing
@testable import DriftCore

/// The code a request was refused with, or "ok".
private func outcome(_ answer: [String: Any]) -> String {
    if answer["ok"] as? Bool == true { return "ok" }
    return (answer["error"] as? [String: Any])?["code"] as? String ?? "no code"
}

private func message(_ answer: [String: Any]) -> String {
    (answer["error"] as? [String: Any])?["message"] as? String ?? ""
}

private func result(_ answer: [String: Any]) -> [String: Any] {
    answer["result"] as? [String: Any] ?? [:]
}

/// What the control channel says of itself, what it lets a feature do,
/// what it has the windows take in, and how long it waits on a feature.
@Suite("The control channel: descriptions, permissions, and waiting")
struct ControlPermissionsTests {
    private static var todo: [String: Any] { [
        "id": "todo", "title": "Todo",
        "commands": [["id": "todo.add", "title": "Add to Todo"]],
        "panels": [["id": "todo.list", "title": "Todo", "kind": "list"]],
    ] }

    private func line(_ client: ControlClient, timeout: TimeInterval = 30) throws -> [String: Any] {
        (try JSONSerialization.jsonObject(with: try client.receive(timeout: timeout)) as? [String: Any]) ?? [:]
    }

    private func send(_ client: ControlClient, _ cmd: String, _ args: [String: Any], id: Int) throws {
        try client.send(JSONSerialization.data(withJSONObject: ["id": id, "cmd": cmd, "args": args]))
    }

    /// Whether nothing comes to `client` for a while.
    private func nothingComes(_ client: ControlClient, for time: TimeInterval = 0.3) -> Bool {
        do {
            _ = try client.receive(timeout: time)
            return false
        } catch ControlSocketError.timedOut {
            return true
        } catch {
            return false
        }
    }

    // MARK: Descriptions

    @Test("commands.describe says what every command takes and gives: the engine's and the shell's, or the one named")
    func describing() throws {
        let drift = try ListeningDrift()
        let client = try drift.client()
        let all = try #require(result(try client.ask("commands.describe"))["commands"] as? [[String: Any]])
        let names = all.compactMap { $0["name"] as? String }
        #expect(names == names.sorted(), "in order of name")
        for name in ["edit.insert", "git.status", "app.run", "app.windows", "feature.register", "panel.set", "command.done", "events.subscribe", "connection.identify", "commands.describe"] {
            #expect(names.contains(name), "\(name) is described")
        }
        #expect(Set(names).count == names.count, "each once")
        for described in all {
            let name = described["name"] as? String ?? "?"
            #expect((described["about"] as? String)?.isEmpty == false, "\(name) says what it does")
            #expect((described["result"] as? String)?.isEmpty == false, "\(name) says what it gives")
            #expect(["always", "read", "edit", "files", "git", "run"].contains(described["access"] as? String ?? ""), "\(name) says what it needs")
            #expect(described["params"] is [[String: Any]], "\(name) lists what it takes")
        }

        let one = try #require(result(try client.ask("commands.describe", ["command": "app.open"]))["commands"] as? [[String: Any]])
        #expect(one.count == 1)
        #expect(one.first?["name"] as? String == "app.open")
        #expect(one.first?["access"] as? String == "files")
        let params = try #require(one.first?["params"] as? [[String: Any]])
        #expect(params.map { $0["name"] as? String } == ["path"])
        #expect(params.first?["type"] as? String == "string")
        #expect(params.first?["required"] as? Bool == true)

        let run = try #require((result(try client.ask("commands.describe", ["command": "app.run"]))["commands"] as? [[String: Any]])?.first)
        #expect((run["params"] as? [[String: Any]])?.map { $0["name"] as? String } == ["command", "wait", "timeout"])
        #expect(outcome(try client.ask("commands.describe", ["command": "app.nothing"])) == "unknown_command")
        #expect(outcome(try client.ask("commands.describe", ["command": 7])) == "bad_arguments")
    }

    @Test("Every command the shell answers itself is described, and has its row in docs/extending.md")
    func shellCommandsAreDescribed() throws {
        let root = URL(fileURLWithPath: #filePath).deletingLastPathComponent().deletingLastPathComponent().deletingLastPathComponent()
        let source = try String(contentsOf: root.appendingPathComponent("Sources/DriftCore/Control.swift"), encoding: .utf8)
        // The commands the server has a case for, as its source names them.
        var answered: Set<String> = []
        for pattern in [#"case "([a-z_]+\.[a-z_.]+)""#, #"cmd == "([a-z_]+\.[a-z_.]+)""#] {
            let regex = try NSRegularExpression(pattern: pattern)
            for match in regex.matches(in: source, range: NSRange(source.startIndex..., in: source)) {
                if let range = Range(match.range(at: 1), in: source) { answered.insert(String(source[range])) }
            }
        }
        let events = Control.happenings
        answered.subtract(events)
        #expect(answered.contains("app.run") && answered.contains("feature.register"), "the server's cases were read: \(answered.sorted())")
        let described = Set(Control.shellCommands.map(\.name))
        for name in answered.sorted() {
            #expect(described.contains(name), "\(name) is a command of the shell's and has no description: add one to Control.shellCommands")
        }
        for name in described.sorted() {
            #expect(answered.contains(name), "\(name) is described and the server has no case for it")
        }
        let document = try String(contentsOf: root.appendingPathComponent("docs/extending.md"), encoding: .utf8)
        for name in described.sorted() {
            #expect(document.contains("| `\(name)`"), "\(name) has no row in docs/extending.md")
        }
    }

    @Test("drift ctl commands.describe prints the descriptions")
    func describingFromATerminal() throws {
        let drift = try ListeningDrift()
        let outcome = ControlCommandLine.run(["--socket", drift.path, "commands.describe", #"{"command": "doc.text"}"#], environment: [:])
        #expect(outcome.status == 0, "\(outcome.complaint)")
        #expect(outcome.output.contains(#""name" : "doc.text""#))
        #expect(outcome.output.contains(#""access" : "read""#))
    }

    // MARK: What the windows take in

    @Test("A command that only reads has no window take anything in; one that names a document has that document's windows do; the rest, every window")
    func refreshingOnlyWhatChanged() throws {
        let drift = try ListeningDrift()
        let client = try drift.client()
        let made = result(try client.ask("doc.new", ["text": "zero"]))
        let id = try #require(made["id"] as? Int)
        let view = try #require(made["view"] as? Int)
        let before = drift.onQueue { drift.changed.count }

        for (cmd, args) in [
            ("doc.info", ["doc": id]), ("doc.text", ["doc": id, "start": 0, "end": 2]), ("cursor.list", ["doc": id]),
            ("commands.list", [:]), ("commands.describe", [:]), ("syntax.languages", [:]), ("highlight.list", [:]),
        ] as [(String, [String: Any])] {
            #expect(outcome(try client.ask(cmd, args)) == "ok", "\(cmd)")
        }
        #expect(drift.onQueue { drift.changed.count } == before, "reading changes nothing: \(drift.onQueue { drift.changed })")

        #expect(outcome(try client.ask("edit.insert", ["doc": id, "text": " one"])) == "ok")
        #expect(drift.onQueue { drift.changed.last } == .document(UInt64(id)))
        #expect(outcome(try client.ask("cursor.select_all", ["view": view])) == "ok")
        #expect(drift.onQueue { drift.changed.last } == .view(UInt64(view)))
        let picked = try client.ask("highlight.set", ["slot": 1, "pattern": "one"])
        #expect(outcome(picked) == "ok", "\(picked)")
        #expect(drift.onQueue { drift.changed.last } == .everything)
        #expect(drift.onQueue { drift.changed.count } == before + 3)

        // What was refused changed nothing.
        #expect(outcome(try client.ask("edit.insert", ["doc": 9999, "text": "x"])) != "ok")
        #expect(drift.onQueue { drift.changed.count } == before + 3)
    }

    @Test("A command with nothing to say is answered null, and is not said to have been refused")
    func nothingToSay() throws {
        let drift = try ListeningDrift()
        let client = try drift.client()
        let id = try #require(result(try client.ask("doc.new", ["text": "zero"]))["id"] as? Int)
        let closed = try client.ask("doc.close", ["doc": id])
        #expect(outcome(closed) == "ok", "\(closed)")
        #expect(closed["result"] is NSNull)
        #expect(drift.onQueue { drift.changed.last } == .everything, "and the windows are told")
        #expect(outcome(try client.ask("doc.info", ["doc": id])) == "no_such_document", "it was done")
    }

    // MARK: Permissions

    @Test("A feature drift started is known by its token, and is refused what its feature.toml does not allow, with the reason; what is its own it is never refused")
    func permissions() throws {
        let drift = try ListeningDrift()
        drift.onQueue { drift.server.admit(token: "token-of-todo", as: Control.Identity(name: "todo", permissions: [.read])) }
        let (feature, other) = (try drift.client(), try drift.client())
        let id = try #require(result(try other.ask("doc.new", ["text": "zero"]))["id"] as? Int)

        let wrong = try feature.ask("connection.identify", ["token": "not-a-token"])
        #expect(outcome(wrong) == "bad_token")
        #expect(outcome(try feature.ask("connection.identify")) == "bad_arguments")
        let known = try feature.ask("connection.identify", ["token": "token-of-todo"])
        #expect(outcome(known) == "ok")
        #expect(result(known)["name"] as? String == "todo")
        #expect(result(known)["permissions"] as? [String] == ["read"])

        // What reading allows.
        #expect(try feature.ask("doc.text", ["doc": id, "start": 0, "end": 4])["result"] as? String == "zero")
        #expect(outcome(try feature.ask("app.windows")) == "ok")
        #expect(outcome(try feature.ask("events.subscribe", ["events": ["doc.saved"]])) == "ok")
        // What is a feature's own.
        #expect(outcome(try feature.ask("feature.register", Self.todo)) == "ok")
        #expect(outcome(try feature.ask("panel.set", ["panel": "todo.list", "items": [["title": "one"]]])) == "ok")
        #expect(outcome(try feature.ask("panel.show", ["panel": "todo.list"])) == "ok")
        #expect(outcome(try feature.ask("commands.describe", ["command": "edit.insert"])) == "ok")
        #expect(outcome(try feature.ask("app.say", ["text": "hello"])) == "ok")

        // What it is not allowed.
        let told = drift.onQueue { drift.told }
        let refused = try feature.ask("edit.insert", ["doc": id, "text": " one"])
        #expect(outcome(refused) == "not_allowed")
        #expect(message(refused).contains("todo") && message(refused).contains("edit.insert"), "\(message(refused))")
        #expect(message(refused).contains("\"edit\""), "it says what it would need: \(message(refused))")
        #expect(message(refused).contains("read"), "and what it has: \(message(refused))")
        #expect(try other.ask("doc.text", ["doc": id, "start": 0, "end": 99])["result"] as? String == "zero", "nothing was done")
        #expect(drift.onQueue { drift.told } == told)
        for (cmd, args) in [
            ("doc.save", ["doc": id, "path": drift.folder.appendingPathComponent("out.txt").path]),
            ("app.open", ["path": drift.folder.path]), ("git.stage_all", ["workspace": 1]), ("lsp.open", ["doc": id]),
            ("app.run", ["command": "file.save"]),
        ] as [(String, [String: Any])] {
            #expect(outcome(try feature.ask(cmd, args)) == "not_allowed", "\(cmd)")
        }
        #expect(outcome(try feature.ask("no.such.command")) == "unknown_command")
        #expect(drift.onQueue { drift.ran.isEmpty && drift.opened.isEmpty })
        #expect(!FileManager.default.fileExists(atPath: drift.folder.appendingPathComponent("out.txt").path))

        // A program that gave no token does as it always could.
        #expect(outcome(try other.ask("edit.insert", ["doc": id, "text": " one"])) == "ok")
        #expect(outcome(try other.ask("app.run", ["command": "file.save"])) == "ok")
    }

    @Test("A feature allowed something may do it, one allowed nothing has only its own, and one whose file says nothing of it is allowed everything")
    func eachPermission() throws {
        let drift = try ListeningDrift()
        drift.onQueue {
            drift.server.admit(token: "editor", as: Control.Identity(name: "editor", permissions: [.read, .edit]))
            drift.server.admit(token: "nothing", as: Control.Identity(name: "nothing", permissions: []))
            drift.server.admit(token: "unsaid", as: Control.Identity(name: "unsaid", permissions: nil))
            drift.server.admit(token: "runner", as: Control.Identity(name: "runner", permissions: [.run, .files]))
        }
        let (editor, nothing, unsaid, runner) = (try drift.client(), try drift.client(), try drift.client(), try drift.client())
        #expect(result(try editor.ask("connection.identify", ["token": "editor"]))["permissions"] as? [String] == ["read", "edit"])
        #expect(result(try nothing.ask("connection.identify", ["token": "nothing"]))["permissions"] as? [String] == [])
        #expect(result(try unsaid.ask("connection.identify", ["token": "unsaid"]))["permissions"] as? [String] == ["read", "edit", "files", "git", "run"])
        #expect(outcome(try runner.ask("connection.identify", ["token": "runner"])) == "ok")

        let id = try #require(result(try editor.ask("doc.new", ["text": "zero"]))["id"] as? Int)
        #expect(outcome(try editor.ask("edit.insert", ["doc": id, "text": "x"])) == "ok")
        #expect(outcome(try editor.ask("doc.save", ["doc": id, "path": drift.folder.appendingPathComponent("a.txt").path])) == "not_allowed")
        #expect(outcome(try nothing.ask("doc.info", ["doc": id])) == "not_allowed")
        #expect(outcome(try nothing.ask("commands.list")) == "not_allowed")
        #expect(outcome(try nothing.ask("feature.register", Self.todo)) == "ok")
        #expect(outcome(try unsaid.ask("doc.save", ["doc": id, "path": drift.folder.appendingPathComponent("b.txt").path])) == "ok")
        #expect(outcome(try unsaid.ask("app.run", ["command": "file.save"])) == "ok")
        #expect(outcome(try runner.ask("app.run", ["command": "file.save"])) == "ok")
        #expect(outcome(try runner.ask("doc.info", ["doc": id])) == "not_allowed")

        // A token that is no longer one: its feature was stopped.
        drift.onQueue { drift.server.forget(token: "editor") }
        let late = try drift.client()
        #expect(outcome(try late.ask("connection.identify", ["token": "editor"])) == "bad_token")
    }

    @Test("With tokens required, a program that gives none is refused everything, and the token drift leaves beside its socket, for the user alone, is allowed everything")
    func requiringAToken() throws {
        let drift = try ListeningDrift()
        let file = Control.tokenPath(socket: drift.path)
        let token = try String(contentsOfFile: file, encoding: .utf8).trimmingCharacters(in: .whitespacesAndNewlines)
        #expect(token.count >= 32, "long enough not to be guessed")
        let mode = try #require(try FileManager.default.attributesOfItem(atPath: file)[.posixPermissions] as? NSNumber)
        #expect(mode.intValue & 0o777 == 0o600, "the user's alone")

        // Not required: as it always was.
        let before = try drift.client()
        #expect(outcome(try before.ask("doc.new")) == "ok")

        drift.onQueue { drift.server.requiresToken = true }
        let client = try drift.client()
        for cmd in ["doc.new", "app.windows", "commands.list", "feature.register", "app.run"] {
            let refused = try client.ask(cmd, cmd == "feature.register" ? Self.todo : [:])
            #expect(outcome(refused) == "token_needed", "\(cmd)")
            #expect(message(refused).contains("connection.identify"), "it says how: \(message(refused))")
        }
        #expect(outcome(try before.ask("doc.new")) == "token_needed", "one that was connected before as well")
        #expect(outcome(try client.ask("connection.identify", ["token": "guess"])) == "bad_token")
        #expect(outcome(try client.ask("connection.identify", ["token": token])) == "ok")
        #expect(outcome(try client.ask("doc.new")) == "ok")
        #expect(outcome(try client.ask("app.run", ["command": "file.save"])) == "ok")

        // drift ctl gives the token it finds beside the socket, or the
        // one it is told of.
        #expect(ControlCommandLine.run(["--socket", drift.path, "app.windows"], environment: [:]).status == 0)
        let wrong = ControlCommandLine.run(["--socket", drift.path, "app.windows"], environment: ["DRIFT_TOKEN": "guess"])
        #expect(wrong.status == 1)
        #expect(wrong.complaint.contains("token_needed") || wrong.complaint.contains("bad_token"), "\(wrong.complaint)")

        drift.onQueue { drift.server.stop() }
        #expect(!FileManager.default.fileExists(atPath: file), "the token goes with the socket")
    }

    @Test("drift ctl run by a feature has that feature's permissions")
    func ctlAsAFeature() throws {
        let drift = try ListeningDrift()
        drift.onQueue { drift.server.admit(token: "token-of-todo", as: Control.Identity(name: "todo", permissions: [.read])) }
        let environment = ["DRIFT_TOKEN": "token-of-todo"]
        #expect(ControlCommandLine.run(["--socket", drift.path, "app.windows"], environment: environment).status == 0)
        let refused = ControlCommandLine.run(["--socket", drift.path, "doc.new"], environment: environment)
        #expect(refused.status == 1)
        #expect(refused.complaint.contains("not_allowed"), "\(refused.complaint)")
    }

    // MARK: Waiting on a feature

    @Test("app.run stops waiting on a feature that never says it is done: after the time the call gives, or drift's own, with the reason")
    func timingOut() throws {
        let drift = try ListeningDrift()
        let (feature, asker) = (try drift.client(), try drift.client())
        #expect(outcome(try feature.ask("feature.register", Self.todo)) == "ok")

        try send(asker, "app.run", ["command": "todo.add", "timeout": 0.3], id: 4)
        let run = try #require(try feature.event()["run"] as? Int)
        let started = Date()
        let answer = try line(asker)
        #expect(answer["id"] as? Int == 4)
        #expect(outcome(answer) == "timed_out")
        #expect(message(answer).contains("todo.add") && message(answer).contains("command.done"), "\(message(answer))")
        #expect(Date().timeIntervalSince(started) >= 0.2, "not before its time")
        // Said done afterwards, it is done, and nobody is answered twice.
        #expect(outcome(try feature.ask("command.done", ["run": run])) == "ok")
        #expect(nothingComes(asker))

        // drift's own patience, when the call gives none.
        drift.onQueue { drift.server.runPatience = 0.3 }
        try send(asker, "app.run", ["command": "todo.add"], id: 5)
        _ = try feature.event()
        let second = try line(asker)
        #expect(second["id"] as? Int == 5)
        #expect(outcome(second) == "timed_out")

        // One that is done in time is answered once, with what it gave.
        try send(asker, "app.run", ["command": "todo.add", "timeout": 0.5], id: 6)
        let third = try #require(try feature.event()["run"] as? Int)
        #expect(outcome(try feature.ask("command.done", ["run": third, "result": ["added": 1]])) == "ok")
        let done = try line(asker)
        #expect(done["id"] as? Int == 6)
        #expect(outcome(done) == "ok")
        #expect(nothingComes(asker, for: 0.8), "its time passing afterwards says nothing")

        for bad in ["soon", 0, -1, true] as [Any] {
            #expect(outcome(try asker.ask("app.run", ["command": "todo.add", "timeout": bad])) == "bad_arguments", "\(bad)")
        }
        #expect(drift.onQueue { Control.runPatience } == 30, "half a minute, unless a call says")
    }

    // MARK: feature.toml

    @Test("feature.toml says what a feature is allowed: any of read, edit, files, git, and run; a word that is none of them is a reason not to start it")
    func declaring() throws {
        let url = URL(fileURLWithPath: "/tmp/drift-features-\(UUID().uuidString.prefix(8))")
        defer { try? FileManager.default.removeItem(at: url) }
        func feature(_ name: String, _ toml: String) throws {
            let folder = url.appendingPathComponent(name)
            try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
            try Data(toml.utf8).write(to: folder.appendingPathComponent("feature.toml"))
        }
        try feature("a-some", "run = [\"true\"]\npermissions = [\"read\", \"edit\"]\n")
        try feature("b-none", "run = [\"true\"]\npermissions = []\n")
        try feature("c-unsaid", "run = [\"true\"]\n")
        try feature("d-all", "run = [\"true\"]\npermissions = [\"read\", \"edit\", \"files\", \"git\", \"run\"]\n")
        try feature("e-wrong", "run = [\"true\"]\npermissions = [\"read\", \"root\"]\n")
        try feature("f-shape", "run = [\"true\"]\npermissions = \"read\"\n")
        let found = FeatureFolder(directory: url).programs()
        #expect(found.programs.map(\.name) == ["a-some", "b-none", "c-unsaid", "d-all"])
        #expect(found.programs.map(\.permissions) == [[.read, .edit], [], nil, Set(Control.Permission.allCases)])
        #expect(found.problems.map(\.name) == ["e-wrong", "f-shape"])
        let wrong = try #require(found.problems.first?.message)
        #expect(wrong.contains("root") && wrong.contains("read, edit, files, git, run"), "\(wrong)")
        #expect(found.problems.last?.message.contains("permissions = [") == true)
    }

    @Test("A feature drift starts is given its token, and no other feature's")
    func givingTheToken() throws {
        let url = URL(fileURLWithPath: "/tmp/drift-features-\(UUID().uuidString.prefix(8))")
        defer { try? FileManager.default.removeItem(at: url) }
        let script = "echo \"token:$DRIFT_TOKEN\" > ../$1.said; exec sleep 30\n"
        for name in ["one", "two"] {
            let folder = url.appendingPathComponent(name)
            try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
            try Data("run = [\"/bin/sh\", \"start.sh\", \"\(name)\"]\n".utf8).write(to: folder.appendingPathComponent("feature.toml"))
            try Data(script.utf8).write(to: folder.appendingPathComponent("start.sh"))
        }
        var programs = FeatureFolder(directory: url).programs().programs
        #expect(programs.map(\.token) == [nil, nil])
        programs[0].token = "first-token"
        let runner = FeatureRunner(
            programs: programs, socket: "/tmp/drift-x/ctl.sock", environment: ["PATH": "/usr/bin:/bin", "DRIFT_TOKEN": "the-user's"],
            queue: DispatchQueue(label: "features")
        )
        runner.start()
        defer { runner.stop() }
        func said(_ name: String) -> String? {
            (try? String(contentsOf: url.appendingPathComponent("\(name).said"), encoding: .utf8))?.trimmingCharacters(in: .whitespacesAndNewlines)
        }
        let deadline = Date().addingTimeInterval(30)
        while Date() < deadline, said("one")?.isEmpty != false || said("two")?.isEmpty != false { Thread.sleep(forTimeInterval: 0.02) }
        #expect(said("one") == "token:first-token")
        #expect(said("two") == "token:", "one with no token is not handed whatever drift itself was started with")
    }

    @Test("The feature make feature makes says what it needs, gives the token drift started it with, and works with tokens required")
    func theSampleFeature() throws {
        let root = URL(fileURLWithPath: #filePath).deletingLastPathComponent().deletingLastPathComponent().deletingLastPathComponent()
        let url = URL(fileURLWithPath: "/tmp/drift-features-\(UUID().uuidString.prefix(8))")
        try FileManager.default.createDirectory(at: url, withIntermediateDirectories: true)
        defer { try? FileManager.default.removeItem(at: url) }
        let make = Process()
        make.executableURL = URL(fileURLWithPath: "/bin/bash")
        make.arguments = ["Scripts/feature.sh", "todo", url.path]
        make.currentDirectoryURL = root
        make.standardOutput = FileHandle.nullDevice
        try make.run()
        make.waitUntilExit()
        try #require(make.terminationStatus == 0)

        var programs = FeatureFolder(directory: url).programs().programs
        #expect(programs.map(\.permissions) == [[.read]], "it asks for what it uses and no more")
        let drift = try ListeningDrift()
        let token = Control.newToken()
        programs[0].token = token
        drift.onQueue {
            drift.server.requiresToken = true
            drift.server.admit(token: token, as: Control.Identity(name: "todo", permissions: programs[0].permissions))
        }
        var environment = ProcessInfo.processInfo.environment
        environment[Control.tokenVariable] = nil
        let runner = FeatureRunner(programs: programs, socket: drift.path, environment: environment, queue: DispatchQueue(label: "features"))
        runner.start()
        defer { runner.stop() }
        let deadline = Date().addingTimeInterval(30)
        while Date() < deadline, drift.onQueue({ drift.server.features.commands.isEmpty }) { Thread.sleep(forTimeInterval: 0.02) }
        #expect(drift.onQueue { drift.server.features.commands.map(\.id) } == ["todo.add"])
        #expect(drift.onQueue { drift.server.invoke("todo.add") })
        while Date() < deadline, drift.onQueue({ drift.server.features.panel("todo.list")?.items.isEmpty != false }) {
            Thread.sleep(forTimeInterval: 0.02)
        }
        #expect(drift.onQueue { drift.server.features.panel("todo.list")?.items.map(\.title) } == ["Item 1"])
    }

    @Test("A new token is long, and no two are the same")
    func tokens() {
        let (one, two) = (Control.newToken(), Control.newToken())
        #expect(one != two)
        #expect(one.count >= 32 && one.allSatisfy { $0.isASCII && ($0.isLetter || $0.isNumber) })
    }
}
