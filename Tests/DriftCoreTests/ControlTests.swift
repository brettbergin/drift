import Foundation
import Testing
@testable import DriftCore

/// A drift that listens, for a test: a socket in a folder of its own,
/// an engine behind it, and a shell that writes down what it is asked.
/// Everything the socket hands over is dealt with on one queue, as the
/// app deals with it on the main thread.
final class ListeningDrift: @unchecked Sendable {
    let folder: URL
    let path: String
    let queue = DispatchQueue(label: "drift.control.test")
    private(set) var server: ControlServer!
    /// What the shell was asked to say, to run, and to show.
    private(set) var said: [String] = []
    private(set) var ran: [String] = []
    private(set) var shown: [String] = []
    private(set) var changes = 0
    /// What the shell has been asked to run and has not finished: the
    /// slow command's, which is finished when a test says.
    private var unfinished: [() -> Void] = []
    /// What the shell was asked to open, and how often it was told
    /// that the engine had been asked something.
    private(set) var opened: [String] = []
    /// What the shell was asked to add to the window in front.
    private(set) var added: [String] = []
    private(set) var told = 0
    /// What the shell was told the engine may have changed, each time.
    private(set) var changed: [Control.Changed] = []
    /// What the shell says its windows are.
    static let windows = [
        ControlShell.Window(front: true, folder: "/code/app", workspace: 7, tabs: [
            ControlShell.Tab(document: 12, title: "app.py", path: "/code/app/app.py", current: false, edited: true),
            ControlShell.Tab(document: 15, title: "untitled", path: nil, current: true, edited: false),
        ]),
        ControlShell.Window(front: false, folder: nil, workspace: nil, tabs: []),
    ]

    init() throws {
        // Short: a socket's path has little room.
        folder = URL(fileURLWithPath: "/tmp/drift-ctl-\(UUID().uuidString.prefix(8))")
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        path = folder.appendingPathComponent("ctl.sock").path
        var shell = ControlShell(
            say: { [weak self] in self?.said.append($0) },
            commands: { [ControlShell.Command(id: "file.save", title: "Save", key: "cmd+s")] },
            run: { [weak self] id, done in
                guard ["file.save", "edit.undo", "file.slow"].contains(id) else { return .noSuchCommand }
                guard id != "edit.undo" else { return .notNow }
                self?.ran.append(id)
                // Saving is done at once; the slow one when a test says.
                if id == "file.slow" { self?.unfinished.append(done) } else { done() }
                return .ran
            },
            showPanel: { [weak self] in self?.shown.append($0) }
        )
        shell.windows = { Self.windows }
        shell.open = { [weak self] path in
            self?.opened.append(path)
            // A shell may fail to open what is there.
            return !path.hasSuffix("locked.txt")
        }
        shell.addFolder = { [weak self] path in
            self?.added.append(path)
            // A shell may fail to add what is there.
            return !path.hasSuffix("locked")
        }
        shell.engineAsked = { [weak self] what in
            self?.told += 1
            self?.changed.append(what)
        }
        // The keys file gives one feature's command a key.
        shell.key = { $0 == "kit.go" ? "cmd+ctrl+g" : nil }
        let session = try EngineSession()
        server = try queue.sync {
            let server = try ControlServer(path: path, session: session, shell: shell, deliver: { [queue] work in queue.async(execute: work) })
            // Weakly: a program's going may be heard of while this is
            // itself being let go of.
            server.features.onChange = { [weak self] in self?.changes += 1 }
            return server
        }
    }

    /// Finishes what the shell was asked to run and has not finished.
    func finish() {
        queue.sync {
            let finishing = unfinished
            unfinished = []
            for done in finishing { done() }
        }
    }

    /// Runs `work` where the server's own work is done, and waits.
    func onQueue<T>(_ work: () throws -> T) rethrows -> T {
        try queue.sync(execute: work)
    }

    /// Waits until `holds`, asked where the server's work is done.
    func wait(_ what: String, until holds: @escaping () -> Bool) {
        let deadline = Date().addingTimeInterval(30)
        while Date() < deadline {
            if queue.sync(execute: holds) { return }
            Thread.sleep(forTimeInterval: 0.01)
        }
        Issue.record("never came about: \(what)")
    }

    func client() throws -> ControlClient {
        try ControlClient(path: path)
    }

    deinit {
        queue.sync { server?.stop() }
        try? FileManager.default.removeItem(at: folder)
    }
}

extension ControlClient {
    /// Sends a request and gives its answer, as JSON read. Events that
    /// come first are kept in `events`.
    func ask(_ cmd: String, _ args: [String: Any] = [:], id: Any = 1, events: inout [[String: Any]]) throws -> [String: Any] {
        try send(JSONSerialization.data(withJSONObject: ["id": id, "cmd": cmd, "args": args]))
        while true {
            let line = try receive()
            guard let object = try JSONSerialization.jsonObject(with: line) as? [String: Any] else {
                throw ControlSocketError.system("read an answer", String(decoding: line, as: UTF8.self))
            }
            if object["event"] != nil {
                events.append(object)
            } else {
                return object
            }
        }
    }

    func ask(_ cmd: String, _ args: [String: Any] = [:], id: Any = 1) throws -> [String: Any] {
        var events: [[String: Any]] = []
        return try ask(cmd, args, id: id, events: &events)
    }

    /// The next event that comes.
    func event() throws -> [String: Any] {
        let line = try receive()
        return (try JSONSerialization.jsonObject(with: line) as? [String: Any]) ?? [:]
    }
}

/// The code a request was refused with, or "ok".
private func outcome(_ answer: [String: Any]) -> String {
    if answer["ok"] as? Bool == true { return "ok" }
    return (answer["error"] as? [String: Any])?["code"] as? String ?? "no code"
}

/// The control channel: a running drift listens on a socket, and a
/// program that connects can run any command a menu, a key, or a test
/// can, add commands and panels of its own, and be told when they are
/// used.
@Suite("The control channel")
struct ControlTests {
    private static var todo: [String: Any] { [
        "id": "todo", "title": "Todo",
        "commands": [["id": "todo.add", "title": "Add a Todo"], ["id": "todo.clear", "title": "Clear Todos"]],
        "panels": [["id": "todo.list", "title": "Todos", "kind": "list"], ["id": "todo.notes", "title": "Notes", "kind": "text"]],
    ] }

    // MARK: Commands

    @Test("A command sent down the socket is run by the engine, and its answer comes back with the id it was sent with")
    func engineCommands() throws {
        let drift = try ListeningDrift()
        let client = try drift.client()
        let made = try client.ask("doc.new", ["text": "one\ntwo\n"], id: 7)
        #expect(made["id"] as? Int == 7)
        #expect(made["ok"] as? Bool == true)
        let document = try #require((made["result"] as? [String: Any])?["id"] as? Int)
        let info = try client.ask("doc.info", ["doc": document], id: "second")
        #expect(info["id"] as? String == "second", "an id is whatever was sent")
        #expect((info["result"] as? [String: Any])?["lines"] as? Int == 3)
        // Keys go to the engine as they are written, and come back so.
        let inserted = try client.ask("edit.insert", ["doc": document, "text": "zero "])
        #expect(outcome(inserted) == "ok")
        let text = try client.ask("doc.text", ["doc": document, "start": 0, "end": 8])
        #expect(text["result"] as? String == "zero one", "what the engine answers with, as it answers: here a string")
    }

    @Test("What the engine refuses comes back as it refused it, and the connection goes on")
    func refusals() throws {
        let drift = try ListeningDrift()
        let client = try drift.client()
        let unknown = try client.ask("no.such.command")
        #expect(unknown["ok"] as? Bool == false)
        #expect(outcome(unknown) == "unknown_command")
        #expect(((unknown["error"] as? [String: Any])?["message"] as? String)?.isEmpty == false)
        #expect(outcome(try client.ask("doc.info", ["doc": 999_999])) == "no_such_document")
        #expect(outcome(try client.ask("doc.new")) == "ok")
    }

    @Test("A line that cannot be read as a request is refused, and the next is answered")
    func badLines() throws {
        let drift = try ListeningDrift()
        let client = try drift.client()
        let lines = [
            "not json", "[1, 2]", "{\"id\": 3}", "{\"id\": 3, \"cmd\": 5}", "{\"id\": 3, \"cmd\": \"\"}",
            "{\"id\": 3, \"cmd\": \"doc.new\", \"args\": [1]}", "{\"id\": 3, \"cmd\": \"doc.new\", \"args\": \"text\"}",
        ]
        for line in lines {
            try client.send(Data(line.utf8))
            let answer = try #require(try JSONSerialization.jsonObject(with: client.receive()) as? [String: Any])
            #expect(outcome(answer) == "bad_request", "\(line)")
            // Refused by the id it came with, where it had one that
            // could be read: a program knows which of its lines it was.
            if line.contains("\"id\": 3") {
                #expect(answer["id"] as? Int == 3, "\(line)")
            } else {
                #expect(answer["id"] is NSNull, "\(line)")
            }
        }
        // One with no id and no arguments is a request all the same.
        try client.send(Data("{\"cmd\": \"doc.new\"}".utf8))
        let answer = try #require(try JSONSerialization.jsonObject(with: client.receive()) as? [String: Any])
        #expect(outcome(answer) == "ok")
        #expect(answer["id"] is NSNull)
        // An empty line is nothing, and is not answered.
        try client.send(Data())
        #expect(outcome(try client.ask("doc.new", id: 9)) == "ok")
    }

    @Test("Two programs talk at once, each answered on its own connection")
    func twoClients() throws {
        let drift = try ListeningDrift()
        let (one, two) = (try drift.client(), try drift.client())
        try one.send(Data("{\"id\": \"a\", \"cmd\": \"doc.new\"}".utf8))
        try two.send(Data("{\"id\": \"b\", \"cmd\": \"doc.new\"}".utf8))
        let first = try #require(try JSONSerialization.jsonObject(with: one.receive()) as? [String: Any])
        let second = try #require(try JSONSerialization.jsonObject(with: two.receive()) as? [String: Any])
        #expect(first["id"] as? String == "a")
        #expect(second["id"] as? String == "b")
    }

    // MARK: The shell

    @Test("What is the shell's to do is handed to the shell: saying, listing its commands, running one")
    func shell() throws {
        let drift = try ListeningDrift()
        let client = try drift.client()
        #expect(outcome(try client.ask("app.say", ["text": "hello from outside"])) == "ok")
        #expect(drift.onQueue { drift.said } == ["hello from outside"])
        #expect(outcome(try client.ask("app.say")) == "bad_arguments")

        let listed = try client.ask("app.commands")
        let commands = try #require((listed["result"] as? [String: Any])?["commands"] as? [[String: Any]])
        #expect(commands.count == 1)
        #expect(commands[0]["id"] as? String == "file.save")
        #expect(commands[0]["title"] as? String == "Save")
        #expect(commands[0]["key"] as? String == "cmd+s")

        #expect(outcome(try client.ask("app.run", ["command": "file.save"])) == "ok")
        #expect(drift.onQueue { drift.ran } == ["file.save"])
        #expect(outcome(try client.ask("app.run", ["command": "no.such"])) == "no_such_command")
        #expect(outcome(try client.ask("app.run", ["command": "edit.undo"])) == "not_now", "there, but with nothing to act on")
        #expect(outcome(try client.ask("app.run")) == "bad_arguments")
    }

    @Test("What the windows show is told: each window's folder and tabs, by the numbers commands take")
    func windows() throws {
        let drift = try ListeningDrift()
        let client = try drift.client()
        let answer = try client.ask("app.windows")
        #expect(outcome(answer) == "ok")
        let windows = try #require((answer["result"] as? [String: Any])?["windows"] as? [[String: Any]])
        try #require(windows.count == 2)
        #expect(windows[0]["front"] as? Bool == true)
        #expect(windows[0]["folder"] as? String == "/code/app")
        #expect(windows[0]["workspace"] as? Int == 7)
        let tabs = try #require(windows[0]["tabs"] as? [[String: Any]])
        try #require(tabs.count == 2)
        #expect(tabs[0]["doc"] as? Int == 12)
        #expect(tabs[0]["title"] as? String == "app.py")
        #expect(tabs[0]["path"] as? String == "/code/app/app.py")
        #expect(tabs[0]["current"] as? Bool == false)
        #expect(tabs[0]["edited"] as? Bool == true)
        #expect(tabs[1]["doc"] as? Int == 15)
        #expect(tabs[1]["current"] as? Bool == true)
        #expect(tabs[1]["edited"] as? Bool == false)
        // What a window or a tab has none of is left out, not said to
        // be nothing.
        #expect(tabs[1].keys.sorted() == ["current", "doc", "edited", "title"])
        #expect(windows[1].keys.sorted() == ["front", "tabs"])
        #expect(windows[1]["front"] as? Bool == false)
        #expect((windows[1]["tabs"] as? [Any])?.isEmpty == true)
    }

    @Test("A file or a folder that is there is handed to the shell to open; what is not there, or not a whole path, is refused")
    func opening() throws {
        let drift = try ListeningDrift()
        let client = try drift.client()
        let file = drift.folder.appendingPathComponent("notes.txt").path
        try Data("words\n".utf8).write(to: URL(fileURLWithPath: file))
        #expect(outcome(try client.ask("app.open", ["path": file])) == "ok")
        #expect(outcome(try client.ask("app.open", ["path": drift.folder.path])) == "ok", "a folder is opened too")
        #expect(drift.onQueue { drift.opened } == [file, drift.folder.path])

        #expect(outcome(try client.ask("app.open", ["path": drift.folder.appendingPathComponent("nothing.txt").path])) == "no_such_file")
        #expect(outcome(try client.ask("app.open", ["path": "notes.txt"])) == "bad_arguments", "from where, drift cannot know")
        #expect(outcome(try client.ask("app.open")) == "bad_arguments")
        #expect(drift.onQueue { drift.opened.count } == 2, "none of those reached the shell")

        // What is there and the shell cannot open is said so.
        let locked = drift.folder.appendingPathComponent("locked.txt").path
        try Data().write(to: URL(fileURLWithPath: locked))
        #expect(outcome(try client.ask("app.open", ["path": locked])) == "not_opened")
    }

    @Test("A folder that is there is handed to the shell to add to the window in front; a file, nothing, or not a whole path is refused")
    func addingFolders() throws {
        let drift = try ListeningDrift()
        let client = try drift.client()
        let file = drift.folder.appendingPathComponent("notes.txt").path
        try Data("words\n".utf8).write(to: URL(fileURLWithPath: file))
        #expect(outcome(try client.ask("app.add_folder", ["path": drift.folder.path])) == "ok")
        #expect(drift.onQueue { drift.added } == [drift.folder.path])

        #expect(outcome(try client.ask("app.add_folder", ["path": file])) == "not_a_folder")
        #expect(outcome(try client.ask("app.add_folder", ["path": drift.folder.appendingPathComponent("nothing").path])) == "no_such_file")
        #expect(outcome(try client.ask("app.add_folder", ["path": "code"])) == "bad_arguments")
        #expect(outcome(try client.ask("app.add_folder")) == "bad_arguments")
        #expect(drift.onQueue { drift.added.count } == 1, "none of those reached the shell")

        let locked = drift.folder.appendingPathComponent("locked")
        try FileManager.default.createDirectory(at: locked, withIntermediateDirectories: true)
        #expect(outcome(try client.ask("app.add_folder", ["path": locked.path])) == "not_added")
    }

    @Test("When the engine has done what a program asked, the shell is told, so that the windows show it; not when it refused, and not for what is the shell's own")
    func tellingTheShell() throws {
        let drift = try ListeningDrift()
        let client = try drift.client()
        #expect(drift.onQueue { drift.told } == 0)
        let made = try client.ask("doc.new", ["text": "zero"])
        #expect(drift.onQueue { drift.told } == 1)
        let id = try #require((made["result"] as? [String: Any])?["id"] as? Int)
        #expect(outcome(try client.ask("edit.insert", ["doc": id, "text": " one"])) == "ok")
        #expect(drift.onQueue { drift.told } == 2)
        #expect(outcome(try client.ask("edit.insert", ["doc": 9999, "text": "x"])) != "ok")
        #expect(outcome(try client.ask("no.such.command")) == "unknown_command")
        #expect(outcome(try client.ask("app.say", ["text": "hello"])) == "ok")
        #expect(outcome(try client.ask("app.commands")) == "ok")
        #expect(outcome(try client.ask("feature.register", Self.todo)) == "ok")
        #expect(drift.onQueue { drift.told } == 2)
    }

    // MARK: Features

    @Test("A program adds a feature: commands and panels of its own, which the shell's list of commands then has")
    func registering() throws {
        let drift = try ListeningDrift()
        let client = try drift.client()
        let registered = try client.ask("feature.register", Self.todo)
        #expect(outcome(registered) == "ok")
        let features = drift.onQueue { drift.server.features }
        #expect(drift.onQueue { features.commands.map(\.id) } == ["todo.add", "todo.clear"])
        #expect(drift.onQueue { features.commands.map(\.title) } == ["Add a Todo", "Clear Todos"])
        #expect(drift.onQueue { features.panels.map(\.id) } == ["todo.list", "todo.notes"])
        #expect(drift.onQueue { features.panels.map(\.kind) } == [.list, .text])
        #expect(drift.onQueue { features.panels.map(\.feature) } == ["todo", "todo"])
        #expect(drift.onQueue { drift.changes } == 1, "the shell is told there is something new to show")
        let listed = try client.ask("app.commands")
        let commands = try #require((listed["result"] as? [String: Any])?["commands"] as? [[String: Any]])
        #expect(commands.map { $0["id"] as? String } == ["file.save", "todo.add", "todo.clear"])
        #expect(commands[1]["feature"] as? String == "todo")
    }

    @Test("What is wrong with a feature is said, and nothing of it is added")
    func registeringWrongly() throws {
        let drift = try ListeningDrift()
        let client = try drift.client()
        func refused(_ change: (inout [String: Any]) -> Void) throws -> String {
            var feature = Self.todo
            change(&feature)
            return outcome(try client.ask("feature.register", feature))
        }
        #expect(try refused { $0["id"] = nil } == "bad_arguments")
        #expect(try refused { $0["id"] = "To Do" } == "bad_arguments", "a name is small letters, digits, - and _")
        #expect(try refused { $0["commands"] = [["id": "other.add", "title": "Add"]] } == "bad_arguments", "its commands are named for it")
        #expect(try refused { $0["commands"] = [["id": "todo.add"]] } == "bad_arguments", "a command has a title")
        #expect(try refused { $0["commands"] = [["id": "todo.a", "title": "A"], ["id": "todo.a", "title": "B"]] } == "bad_arguments")
        #expect(try refused { $0["panels"] = [["id": "todo.list", "title": "Todos", "kind": "canvas"]] } == "bad_arguments")
        #expect(try refused { $0["panels"] = [["id": "list", "title": "Todos", "kind": "list"]] } == "bad_arguments")
        // A name: small letters, digits, - and _, starting with a
        // letter. Asked of features with nothing else in them, so that
        // the name is all there is to refuse.
        for name in ["", "to do", "toDo", "todo!", "todo.list", "caf\u{E9}", "1todo", "-todo", "_todo", "Todo"] {
            #expect(outcome(try client.ask("feature.register", ["id": name])) == "bad_arguments", "\"\(name)\"")
        }
        // And what comes after the feature's name in a command's or a
        // panel's is a name too.
        for name in ["todo.", "todo.Add", "todo.add it", "todo.9", "todo.a.b"] {
            #expect(try refused { $0["commands"] = [["id": name, "title": "A"]] } == "bad_arguments", "\"\(name)\"")
            #expect(try refused { $0["panels"] = [["id": name, "title": "A", "kind": "list"]] } == "bad_arguments", "\"\(name)\"")
        }
        #expect(drift.onQueue { drift.server.features.commands.isEmpty && drift.server.features.panels.isEmpty })
        #expect(drift.onQueue { drift.changes } == 0)
        // A feature with nothing in it but a name is one.
        #expect(outcome(try client.ask("feature.register", ["id": "bare"])) == "ok")
        for name in ["t", "todo-list", "todo_2", "a1"] {
            #expect(outcome(try client.ask("feature.register", ["id": name])) == "ok", "\"\(name)\"")
        }
    }

    @Test("A feature's name is its own while it is connected: another program cannot take it, and it can say itself again")
    func names() throws {
        let drift = try ListeningDrift()
        let (first, second) = (try drift.client(), try drift.client())
        #expect(outcome(try first.ask("feature.register", Self.todo)) == "ok")
        #expect(outcome(try second.ask("feature.register", Self.todo)) == "feature_taken")
        // Said again by the one that has it, it is as last said.
        var fewer = Self.todo
        fewer["commands"] = [["id": "todo.add", "title": "Add One"]]
        #expect(outcome(try first.ask("feature.register", fewer)) == "ok")
        #expect(drift.onQueue { drift.server.features.commands.map(\.title) } == ["Add One"])
        let before = drift.onQueue { drift.changes }
        #expect(outcome(try second.ask("feature.unregister", ["id": "todo"])) == "not_yours")
        #expect(drift.onQueue { drift.changes } == before, "refused: nothing has changed")
        #expect(outcome(try first.ask("feature.unregister", ["id": "todo"])) == "ok")
        #expect(drift.onQueue { drift.changes } == before + 1, "the shell is told there is less to show")
        #expect(outcome(try first.ask("feature.unregister", ["id": "todo"])) == "no_such_feature")
        #expect(drift.onQueue { drift.changes } == before + 1)
        #expect(outcome(try second.ask("feature.register", Self.todo)) == "ok", "the name is free again")
    }

    @Test("When a feature's command is run, the feature is told; and when an item of its panel is chosen, it is told which")
    func events() throws {
        let drift = try ListeningDrift()
        let (feature, other) = (try drift.client(), try drift.client())
        #expect(outcome(try feature.ask("feature.register", Self.todo)) == "ok")
        #expect(drift.onQueue { drift.server.invoke("todo.add") })
        let ran = try feature.event()
        #expect(ran["event"] as? String == "command")
        #expect(ran["command"] as? String == "todo.add")
        #expect(drift.onQueue { drift.server.choose("3", in: "todo.list") })
        let chosen = try feature.event()
        #expect(chosen["event"] as? String == "panel.chosen")
        #expect(chosen["panel"] as? String == "todo.list")
        #expect(chosen["item"] as? String == "3")
        // What nobody added cannot be run.
        #expect(!drift.onQueue { drift.server.invoke("todo.nothing") })
        #expect(!drift.onQueue { drift.server.choose("3", in: "no.panel") })
        // Another program can run a feature's command too, by its name;
        // here without waiting for it to be done.
        #expect(outcome(try other.ask("app.run", ["command": "todo.clear", "wait": false])) == "ok")
        #expect(try feature.event()["command"] as? String == "todo.clear")
    }

    /// The next line `client` is sent, read.
    private func line(_ client: ControlClient, timeout: TimeInterval = 10) throws -> [String: Any] {
        (try JSONSerialization.jsonObject(with: try client.receive(timeout: timeout)) as? [String: Any]) ?? [:]
    }

    /// Whether nothing comes to `client` for a while.
    private func nothingComes(_ client: ControlClient) -> Bool {
        do {
            _ = try client.receive(timeout: 0.3)
            return false
        } catch ControlSocketError.timedOut {
            return true
        } catch {
            return false
        }
    }

    private func send(_ client: ControlClient, _ cmd: String, _ args: [String: Any], id: Int) throws {
        try client.send(JSONSerialization.data(withJSONObject: ["id": id, "cmd": cmd, "args": args]))
    }

    @Test("app.run is answered when the command is done, not when it is handed over; and at once if it is asked not to wait")
    func runningToTheEnd() throws {
        let drift = try ListeningDrift()
        let client = try drift.client()
        try send(client, "app.run", ["command": "file.slow"], id: 5)
        drift.wait("it to be run") { drift.ran == ["file.slow"] }
        #expect(nothingComes(client), "it is not done yet")
        drift.finish()
        let answer = try line(client)
        #expect(answer["id"] as? Int == 5)
        #expect(outcome(answer) == "ok")

        // Asked not to wait, it is answered once it is handed over, and
        // nothing more is said when it is done.
        #expect(outcome(try client.ask("app.run", ["command": "file.slow", "wait": false])) == "ok")
        drift.finish()
        #expect(nothingComes(client))
        // One that is done at once is answered at once, once.
        #expect(outcome(try client.ask("app.run", ["command": "file.save"])) == "ok")
        #expect(nothingComes(client))
        #expect(outcome(try client.ask("app.run", ["command": "file.save", "wait": "no"])) == "bad_arguments")
    }

    @Test("A feature's command run by app.run is answered when the feature says it is done, or refused if the feature goes first")
    func runningAFeatureToTheEnd() throws {
        let drift = try ListeningDrift()
        let (feature, asker) = (try drift.client(), try drift.client())
        #expect(outcome(try feature.ask("feature.register", Self.todo)) == "ok")
        try send(asker, "app.run", ["command": "todo.add"], id: 9)
        let told = try feature.event()
        #expect(told["event"] as? String == "command")
        #expect(told["command"] as? String == "todo.add")
        let run = try #require(told["run"] as? Int, "the feature is told which run it is: \(told)")
        #expect(nothingComes(asker), "the feature has not said it is done")

        // Only the feature that was told can say it is done.
        #expect(outcome(try asker.ask("command.done", ["run": run])) == "not_yours")
        #expect(outcome(try feature.ask("command.done", ["run": run, "result": ["added": 1]])) == "ok")
        let answer = try line(asker)
        #expect(answer["id"] as? Int == 9)
        #expect(outcome(answer) == "ok")
        #expect((answer["result"] as? [String: Any])?["added"] as? Int == 1, "what the feature gave is the answer")

        // A run nobody waits on, or one said done before, is done.
        #expect(drift.onQueue { drift.server.invoke("todo.clear") })
        let fromTheMenu = try #require(try feature.event()["run"] as? Int)
        #expect(fromTheMenu != run, "each run has a number of its own")
        #expect(outcome(try feature.ask("command.done", ["run": fromTheMenu])) == "ok")
        #expect(outcome(try feature.ask("command.done", ["run": run])) == "ok")
        #expect(outcome(try feature.ask("command.done")) == "bad_arguments")

        // Not waiting, it is answered at once, and the feature is told.
        #expect(outcome(try asker.ask("app.run", ["command": "todo.add", "wait": false])) == "ok")
        #expect(try feature.event()["command"] as? String == "todo.add")

        // A feature that goes before it is done leaves no one waiting.
        try send(asker, "app.run", ["command": "todo.clear"], id: 10)
        _ = try feature.event()
        feature.close()
        let refused = try line(asker)
        #expect(refused["id"] as? Int == 10)
        #expect(outcome(refused) == "feature_gone")
    }

    @Test("A program that asks is told when a document is opened, saved, or closed, and where the caret comes to rest; one that does not is told nothing")
    func happenings() throws {
        let drift = try ListeningDrift()
        let (program, saves, quiet) = (try drift.client(), try drift.client(), try drift.client())
        let everything = ["doc.opened", "doc.saved", "doc.closed", "caret.moved"]
        let subscribed = try program.ask("events.subscribe", ["events": everything])
        #expect(outcome(subscribed) == "ok")
        #expect((subscribed["result"] as? [String: Any])?["events"] as? [String] == everything.sorted())
        #expect(outcome(try saves.ask("events.subscribe", ["events": ["doc.saved"]])) == "ok")
        #expect(outcome(try program.ask("events.subscribe", ["events": ["doc.typed"]])) == "bad_arguments")
        #expect(outcome(try program.ask("events.subscribe", ["events": "doc.saved"])) == "bad_arguments")
        #expect(outcome(try program.ask("events.subscribe")) == "bad_arguments")

        drift.onQueue { drift.server.documentOpened(12, path: "/code/app/app.py") }
        var told = try program.event()
        #expect(told["event"] as? String == "doc.opened")
        #expect(told["doc"] as? Int == 12)
        #expect(told["path"] as? String == "/code/app/app.py")
        drift.onQueue { drift.server.documentOpened(15, path: nil) }
        told = try program.event()
        #expect(told["doc"] as? Int == 15)
        #expect(told["path"] == nil, "a document with no file has no path")
        drift.onQueue { drift.server.documentSaved(12, path: "/code/app/app.py") }
        #expect(try program.event()["event"] as? String == "doc.saved")
        told = try saves.event()
        #expect(told["event"] as? String == "doc.saved", "the one that asked only for saves is told of them")
        #expect(told["doc"] as? Int == 12)

        // The caret is said where it comes to rest, not on its way.
        drift.onQueue {
            for column in 0..<5 { drift.server.caretMoved(in: 12, path: "/code/app/app.py", line: 3, column: UInt64(column)) }
        }
        told = try program.event()
        #expect(told["event"] as? String == "caret.moved")
        #expect(told["doc"] as? Int == 12)
        #expect(told["line"] as? Int == 3)
        #expect(told["column"] as? Int == 4)
        // Where it is already said to be is not said again.
        drift.onQueue { drift.server.caretMoved(in: 12, path: "/code/app/app.py", line: 3, column: 4) }
        drift.onQueue { drift.server.documentClosed(12, path: "/code/app/app.py") }
        told = try program.event()
        #expect(told["event"] as? String == "doc.closed", "\(told)")
        #expect(told["doc"] as? Int == 12)

        // Asking again replaces what was asked for; nothing is nothing.
        #expect(outcome(try program.ask("events.subscribe", ["events": [String]()])) == "ok")
        drift.onQueue { drift.server.documentSaved(15, path: "/tmp/b.txt") }
        #expect(try saves.event()["doc"] as? Int == 15)
        var heard: [[String: Any]] = []
        _ = try program.ask("app.commands", events: &heard)
        #expect(heard.isEmpty, "\(heard)")
        _ = try quiet.ask("app.commands", events: &heard)
        #expect(heard.isEmpty, "a program that never asked is told nothing")
    }

    @Test("A feature says what its panels show: a list's items, a text's text; and only its own")
    func panels() throws {
        let drift = try ListeningDrift()
        let (feature, other) = (try drift.client(), try drift.client())
        #expect(outcome(try feature.ask("feature.register", Self.todo)) == "ok")
        let before = drift.onQueue { drift.changes }
        let items: [[String: Any]] = [["id": "1", "title": "Buy milk", "detail": "today"], ["id": "2", "title": "Write tests"]]
        #expect(outcome(try feature.ask("panel.set", ["panel": "todo.list", "items": items])) == "ok")
        let list = try #require(drift.onQueue { drift.server.features.panel("todo.list") })
        #expect(list.items == [
            Features.Item(id: "1", title: "Buy milk", detail: "today"), Features.Item(id: "2", title: "Write tests", detail: ""),
        ])
        #expect(drift.onQueue { drift.changes } == before + 1)
        #expect(outcome(try feature.ask("panel.set", ["panel": "todo.notes", "text": "Remember\nthe milk"])) == "ok")
        #expect(drift.onQueue { drift.server.features.panel("todo.notes")?.text } == "Remember\nthe milk")

        #expect(outcome(try feature.ask("panel.set", ["panel": "todo.list", "text": "words"])) == "bad_arguments", "a list is given items")
        #expect(outcome(try feature.ask("panel.set", ["panel": "todo.notes", "items": items])) == "bad_arguments")
        #expect(outcome(try feature.ask("panel.set", ["panel": "todo.none", "items": items])) == "no_such_panel")
        #expect(outcome(try other.ask("panel.set", ["panel": "todo.list", "items": []])) == "not_yours")
        #expect(outcome(try feature.ask("panel.set", ["panel": "todo.list", "items": [["id": "x"]]])) == "bad_arguments", "an item has a title")
        #expect(drift.onQueue { drift.server.features.panel("todo.list")?.items.count } == 2, "and what was shown is still shown")

        #expect(outcome(try feature.ask("panel.show", ["panel": "todo.list"])) == "ok")
        #expect(drift.onQueue { drift.shown } == ["todo.list"])
        #expect(outcome(try feature.ask("panel.show", ["panel": "todo.none"])) == "no_such_panel")

        // An item given no id is known by its place in the list.
        let unnamed: [[String: Any]] = [["title": "A"], ["id": "b", "title": "B"], ["title": "C"]]
        #expect(outcome(try feature.ask("panel.set", ["panel": "todo.list", "items": unnamed])) == "ok")
        #expect(drift.onQueue { drift.server.features.panel("todo.list")?.items.map(\.id) } == ["0", "b", "2"])

        // A feature said again keeps what its panels showed, where a
        // panel is still the kind it was; one that is now another kind
        // starts with nothing.
        #expect(outcome(try feature.ask("feature.register", Self.todo)) == "ok")
        #expect(drift.onQueue { drift.server.features.panel("todo.list")?.items.map(\.title) } == ["A", "B", "C"])
        #expect(drift.onQueue { drift.server.features.panel("todo.notes")?.text } == "Remember\nthe milk")
        var turned = Self.todo
        turned["panels"] = [["id": "todo.list", "title": "Todos", "kind": "text"], ["id": "todo.notes", "title": "Notes", "kind": "list"]]
        #expect(outcome(try feature.ask("feature.register", turned)) == "ok")
        let list2 = try #require(drift.onQueue { drift.server.features.panel("todo.list") })
        #expect(list2.kind == .text)
        #expect(list2.items.isEmpty && list2.text.isEmpty)
        let notes = try #require(drift.onQueue { drift.server.features.panel("todo.notes") })
        #expect(notes.items.isEmpty && notes.text.isEmpty)
    }

    @Test("When a feature's program goes away, what it added goes with it")
    func goingAway() throws {
        let drift = try ListeningDrift()
        var feature: ControlClient? = try drift.client()
        let other = try drift.client()
        #expect(outcome(try #require(feature).ask("feature.register", Self.todo)) == "ok")
        #expect(outcome(try other.ask("feature.register", ["id": "stays", "commands": [["id": "stays.put", "title": "Stay"]]])) == "ok")
        let before = drift.onQueue { drift.changes }
        feature?.close()
        feature = nil
        drift.wait("its commands going") { drift.server.features.commands.map(\.id) == ["stays.put"] }
        #expect(drift.onQueue { drift.changes } == before + 1, "the shell is told, once")
        #expect(drift.onQueue { drift.server.features.panels.isEmpty })
        #expect(!drift.onQueue { drift.server.invoke("todo.add") })
    }

    @Test("When drift stops listening, what programs added goes at once, and it is said to have changed once")
    func stopping() throws {
        let drift = try ListeningDrift()
        let (feature, other) = (try drift.client(), try drift.client())
        #expect(outcome(try feature.ask("feature.register", Self.todo)) == "ok")
        #expect(outcome(try other.ask("feature.register", ["id": "stays", "commands": [["id": "stays.put", "title": "Stay"]]])) == "ok")
        // In the one piece of work that stops it: nobody waits for the
        // programs to be found gone.
        let (left, changes) = drift.onQueue {
            let before = drift.changes
            drift.server.stop()
            return (drift.server.features.commands.count + drift.server.features.panels.count, drift.changes - before)
        }
        #expect(left == 0)
        #expect(changes == 1)
        #expect(!drift.onQueue { drift.server.invoke("todo.add") })
        // Stopping what is stopped changes nothing, and neither does
        // each program being found gone a moment later.
        let after = drift.onQueue { drift.changes }
        drift.onQueue { drift.server.stop() }
        Thread.sleep(forTimeInterval: 0.1)
        #expect(drift.onQueue { drift.changes } == after)
    }

    // MARK: The socket

    @Test("The socket is the user's alone, and goes when drift stops listening")
    func theSocket() throws {
        let drift = try ListeningDrift()
        let mode = try #require(try FileManager.default.attributesOfItem(atPath: drift.path)[.posixPermissions] as? Int)
        #expect(mode & 0o077 == 0, "nobody else can open it: \(String(mode, radix: 8))")
        // A second drift cannot listen where one is listening.
        #expect(throws: ControlSocketError.inUse(drift.path)) {
            _ = try ControlSocket(path: drift.path, onLine: { _, _ in })
        }
        let client = try drift.client()
        #expect(outcome(try client.ask("doc.new")) == "ok")
        drift.onQueue { drift.server.stop() }
        #expect(!FileManager.default.fileExists(atPath: drift.path))
        // A program that was connected is told so: its end is closed,
        // and it is not left to find that no answer comes.
        #expect(throws: ControlSocketError.closed) { _ = try client.receive(timeout: 5) }
        #expect(throws: ControlSocketError.closed) { _ = try client.ask("doc.new") }
        #expect(throws: ControlSocketError.nobodyListening(drift.path)) { _ = try ControlClient(path: drift.path) }
    }

    @Test("Sockets that start and stop beside each other never take each other's connections")
    func startingAndStoppingAtOnce() {
        // What went wrong once in twenty runs of these tests: a socket
        // that was stopping shut a connection down by its descriptor's
        // number after that connection had ended and closed, when the
        // number was by then another socket's connection. Whoever was
        // connected there was told the other end had gone.
        final class Wrong: @unchecked Sendable {
            private let lock = NSLock()
            private var said: [String] = []
            func add(_ what: String) {
                lock.lock()
                said.append(what)
                lock.unlock()
            }

            var all: [String] {
                lock.lock()
                defer { lock.unlock() }
                return said
            }
        }
        let wrong = Wrong()
        DispatchQueue.concurrentPerform(iterations: 8) { worker in
            for turn in 0..<150 {
                let path = "/tmp/drift-race-\(getpid())-\(worker)-\(turn).sock"
                do {
                    // A program connects and says something. The socket
                    // it connected to is the one that hears it.
                    let heard = DispatchSemaphore(value: 0)
                    let socket = try ControlSocket(path: path, deliver: { $0() }, onLine: { _, _ in heard.signal() })
                    let client = try ControlClient(path: path)
                    try client.send(Data("{}".utf8))
                    if heard.wait(timeout: .now() + 2) == .timedOut {
                        wrong.add("\(worker).\(turn): what was said to it never came")
                    }
                    // And it stays connected, whoever else is stopping:
                    // nothing comes, and nothing ends.
                    do {
                        _ = try client.receive(timeout: 0.003)
                        wrong.add("\(worker).\(turn): a line nobody sent")
                    } catch ControlSocketError.timedOut {
                        // As it should be.
                    } catch {
                        wrong.add("\(worker).\(turn): \(error)")
                    }
                    // The program goes and the socket stops, one right
                    // after the other, as they do at a test's end.
                    client.close()
                    socket.close()
                } catch {
                    wrong.add("\(worker).\(turn): \(error)")
                }
            }
        }
        #expect(wrong.all.isEmpty, "\(wrong.all.prefix(5))")
    }

    @Test("A socket that has stopped keeps nothing open: not what it listened on, and not its connections")
    func nothingLeftOpen() throws {
        /// How many descriptors this program has open.
        func open() -> Int {
            (0..<Int(getdtablesize())).count { fcntl(Int32($0), F_GETFD) != -1 }
        }
        // Other tests open and close things meanwhile, a few at a
        // time; this opens three hundred sockets, one after another,
        // each with a program connected, and each would keep two or
        // three descriptors if stopping did not let go of them.
        let before = open()
        for turn in 0..<300 {
            let path = "/tmp/drift-open-\(getpid())-\(turn).sock"
            let heard = DispatchSemaphore(value: 0)
            let socket = try ControlSocket(path: path, deliver: { $0() }, onLine: { _, _ in heard.signal() })
            let client = try ControlClient(path: path)
            try client.send(Data("{}".utf8))
            #expect(heard.wait(timeout: .now() + 5) == .success)
            socket.close()
        }
        // The threads that were waiting are given a moment to let go.
        var after = open()
        let waited = Date().addingTimeInterval(5)
        while after - before > 100, Date() < waited {
            Thread.sleep(forTimeInterval: 0.02)
            after = open()
        }
        #expect(after - before < 100, "\(before) open before, \(after) after")
    }

    @Test("A program that does not take what it is sent is let go, and nobody waits on it for long")
    func notListening() throws {
        let path = "/tmp/drift-deaf-\(UUID().uuidString.prefix(8)).sock"
        let ended = DispatchSemaphore(value: 0)
        let socket = try ControlSocket(
            path: path, patience: 0.2, deliver: { $0() }, onLine: { _, _ in }, onClose: { _ in ended.signal() }
        )
        defer { socket.close() }
        // Two programs: one that will read nothing, and one that reads.
        let deaf = try ControlClient(path: path)
        let waited = Date().addingTimeInterval(5)
        while socket.connections < 1, Date() < waited { Thread.sleep(forTimeInterval: 0.002) }
        let other = try ControlClient(path: path)
        while socket.connections < 2, Date() < waited { Thread.sleep(forTimeInterval: 0.002) }
        try #require(socket.connections == 2)

        // More than a socket holds, sent to the one that reads none of
        // it. From another thread: that it comes back is what is being
        // asked, and drift sends from the thread its windows are on.
        let sent = DispatchSemaphore(value: 0)
        Thread.detachNewThread {
            socket.send(Data(count: 8 * 1024 * 1024), to: 1)
            sent.signal()
        }
        guard sent.wait(timeout: .now() + 5) == .success else {
            Issue.record("the sending never came back: whoever sent is still waiting on a program that is not listening")
            // Its going is the one thing that ends the wait.
            deaf.close()
            return
        }
        #expect(ended.wait(timeout: .now() + 5) == .success, "the program that was not listening was let go")
        #expect(socket.connections == 1)
        // The other is still there, and is sent to.
        socket.send(Data("{\"event\":\"still here\"}".utf8), to: 2)
        #expect(String(decoding: try other.receive(timeout: 5), as: UTF8.self).contains("still here"))
    }

    @Test("A socket file left by a drift that is gone is taken over")
    func staleFile() throws {
        let folder = URL(fileURLWithPath: "/tmp/drift-ctl-\(UUID().uuidString.prefix(8))")
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        defer { try? FileManager.default.removeItem(at: folder) }
        let path = folder.appendingPathComponent("ctl.sock").path
        try Data().write(to: URL(fileURLWithPath: path))
        let socket = try ControlSocket(path: path, deliver: { $0() }, onLine: { _, _ in })
        let client = try ControlClient(path: path)
        client.close()
        socket.close()
        // And a path too long to be a socket's is said to be.
        let long = folder.appendingPathComponent(String(repeating: "x", count: 120)).path
        #expect(throws: ControlSocketError.pathTooLong(long)) { _ = try ControlSocket(path: long, onLine: { _, _ in }) }
    }

    @Test("Lines come whole however they are cut on the way, and one too long is not taken")
    func lines() {
        var lines = ControlLines()
        #expect(lines.take(Data("{\"a\":".utf8)) == [])
        #expect(lines.take(Data("1}\n{\"b\":2}\n{\"c\"".utf8)) == [Data("{\"a\":1}".utf8), Data("{\"b\":2}".utf8)])
        #expect(lines.take(Data(":3}\n".utf8)) == [Data("{\"c\":3}".utf8)])
        #expect(lines.take(Data("\n".utf8)) == [Data()])
        var long = ControlLines()
        #expect(long.take(Data(count: ControlLines.longest)) == [])
        #expect(long.take(Data(count: 1)) == nil)
    }

    @Test("Where the socket is: where the environment says, or beside the session")
    func whereItIs() {
        #expect(Control.socketPath(environment: ["DRIFT_SOCKET": "/tmp/x.sock"]) == "/tmp/x.sock")
        let usual = Control.socketPath(environment: [:])
        #expect(usual.hasSuffix("/drift/ctl.sock"), "\(usual)")
        #expect(Control.socketPath(environment: ["DRIFT_SOCKET": ""]) == usual)
        #expect(usual == SessionStore.standard(environment: [:]).file.deletingLastPathComponent().appendingPathComponent("ctl.sock").path)
        // A drift that keeps its session somewhere of its own (a test
        // run, say) listens beside it, and leaves the usual place alone.
        let apart = ["DRIFT_SESSION_FILE": "/tmp/apart/state/session.json"]
        #expect(Control.socketPath(environment: apart) == "/tmp/apart/state/ctl.sock")
        #expect(Control.socketPath(environment: apart.merging(["DRIFT_SOCKET": "/tmp/x.sock"]) { $1 }) == "/tmp/x.sock")
        #expect(Control.socketPath(environment: ["DRIFT_SESSION_FILE": ""]) == usual)
    }
}
