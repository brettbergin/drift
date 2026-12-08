import Foundation
import Testing
@testable import DriftCore

/// A project served by the scripted language server (`drift-fake-lsp`,
/// which `make engine` builds): a folder of files, a pack that names
/// the server for `.demo` files, and the server's script. Gone when
/// this is.
final class ServedProject {
    static let repository = URL(fileURLWithPath: #filePath)
        .deletingLastPathComponent().deletingLastPathComponent().deletingLastPathComponent()
    /// The scripted server, as a program.
    static let fake = repository.appendingPathComponent("engine/target/debug/drift-fake-lsp").path

    let top: URL

    /// A project of `files`, served as `script` (JSON) says. `command`,
    /// if given, is what the pack says starts the server, in place of
    /// the scripted one.
    init(script: String, files: [String: String], command: [String]? = nil) throws {
        let made = FileManager.default.temporaryDirectory.appendingPathComponent("drift-served-\(UUID().uuidString)")
        try FileManager.default.createDirectory(at: made.appendingPathComponent("proj"), withIntermediateDirectories: true)
        guard let real = realpath(made.path, nil) else { throw CocoaError(.fileNoSuchFile) }
        defer { free(real) }
        top = URL(fileURLWithPath: String(cString: real))
        for (path, text) in files {
            let file = top.appendingPathComponent("proj").appendingPathComponent(path)
            try FileManager.default.createDirectory(at: file.deletingLastPathComponent(), withIntermediateDirectories: true)
            try Data(text.utf8).write(to: file)
        }
        try write(script: script)
        let words = command ?? [Self.fake, top.appendingPathComponent("script.json").path]
        let list = words.map { "\"\($0)\"" }.joined(separator: ", ")
        let pack = top.appendingPathComponent("packs/demo")
        try FileManager.default.createDirectory(at: pack, withIntermediateDirectories: true)
        let toml = """
        name = "demo"
        title = "Demo"

        [detect]
        extensions = ["demo"]

        [[lsp.servers]]
        name = "fake"
        command = [\(list)]
        install = "brew install fake-server"

        """
        try Data(toml.utf8).write(to: pack.appendingPathComponent("language.toml"))
    }

    /// Replaces the server's script; one started after this follows it.
    func write(script: String) throws {
        // The script says where its log goes: beside it.
        var object = try #require(try JSONSerialization.jsonObject(with: Data(script.utf8)) as? [String: Any])
        object["log"] = top.appendingPathComponent("log.jsonl").path
        try JSONSerialization.data(withJSONObject: object).write(to: top.appendingPathComponent("script.json"))
    }

    var root: String { top.appendingPathComponent("proj").path }

    func path(_ file: String) -> String { root + "/" + file }

    /// A session that knows the pack, with the folder open.
    func session() throws -> (EngineSession, Workspace) {
        let session = try EngineSession()
        _ = try session.configureSyntax(
            packs: top.appendingPathComponent("packs"), grammars: top.appendingPathComponent("grammars")
        )
        let workspace = try Workspace.open(path: root, in: session)
        try workspace.finishIndexing()
        return (session, workspace)
    }

    /// What the server has been sent, a message each, once one of them
    /// is of `method` (or two seconds have gone).
    func sent(until method: String) -> [[String: Any]] {
        let deadline = Date().addingTimeInterval(2)
        while true {
            let text = (try? String(contentsOf: top.appendingPathComponent("log.jsonl"), encoding: .utf8)) ?? ""
            let messages = text.split(separator: "\n").compactMap {
                try? JSONSerialization.jsonObject(with: Data($0.utf8)) as? [String: Any]
            }
            if messages.contains(where: { $0["method"] as? String == method }) || Date() > deadline {
                return messages
            }
            usleep(5000)
        }
    }

    deinit {
        try? FileManager.default.removeItem(at: top)
    }
}

extension EditorDocument {
    /// All of the document's text.
    func text() throws -> String {
        try text(in: TextRange(start: 0, end: 10_000_000))
    }
}

/// Language servers as the shell sees them: documents shown to them,
/// what they are asked and what they answer, and what they say unasked.
///
/// These need the scripted server built: `make engine`.
@Suite("Language servers")
struct LanguageServersTests {
    private let text = "let total = 1\nprint(total)\n"

    /// What a test made, kept until it is over: a session goes when the
    /// last document of it does, and takes its servers with it.
    private final class Kept {
        var things: [AnyObject] = []
    }

    private let kept = Kept()

    /// A project whose server answers `method` with `result`, with the
    /// file `a.demo` open and shown to it.
    private func served(
        capabilities: String = "{}", replies: String = "{}", after: String = "{}"
    ) throws -> (ServedProject, LanguageServers, EditorDocument) {
        let project = try ServedProject(
            script: "{\"capabilities\": \(capabilities), \"replies\": \(replies), \"after\": \(after)}",
            files: ["a.demo": text, "b.demo": "other\n"]
        )
        let (session, workspace) = try project.session()
        let document = try EditorDocument.open(path: project.path("a.demo"), in: session)
        let servers = session.languageServers
        let shown = try servers.open(document)
        #expect(shown.server?.name == "fake")
        kept.things += [project, session, workspace, document]
        return (project, servers, document)
    }

    private func range(_ line: Int, _ column: Int, _ endLine: Int, _ endColumn: Int) -> String {
        "{\"start\": {\"line\": \(line), \"character\": \(column)}, \"end\": {\"line\": \(endLine), \"character\": \(endColumn)}}"
    }

    /// Waits for `request` to be answered and gives back what its
    /// handler was given.
    private func answered<T>(
        _ servers: LanguageServers, _ ask: (@escaping (Result<T, LanguageServers.Failure>) -> Void) throws -> LanguageServers.RequestID
    ) throws -> Result<T, LanguageServers.Failure> {
        var got: Result<T, LanguageServers.Failure>?
        let request = try ask { got = $0 }
        try servers.wait(for: request, timeout: 10)
        return try #require(got, "the request was never answered")
    }

    // MARK: Servers

    @Test("A document shown to its server starts it, and its starting is an event")
    func starting() throws {
        let (project, servers, document) = try served()
        var seen: [LanguageServers.Event] = []
        let watching = servers.observe { seen.append(contentsOf: $0) }
        defer { servers.stopObserving(watching) }
        try servers.waitForEvents(timeout: 10) { $0.contains { if case .server(_, _, .running, _) = $0 { true } else { false } } }
        #expect(seen.contains { if case let .server(_, name, .running, _) = $0 { name == "fake" } else { false } })
        let status = try servers.status()
        #expect(status.servers.map(\.name) == ["fake"])
        #expect(status.servers.first?.state == .running)
        #expect(status.servers.first?.root == project.root)
        #expect(status.missing.isEmpty)
        #expect(servers.isServing(document))
    }

    @Test("A document closed with its server is no longer served by it, and the server keeps running")
    func closing() throws {
        let (project, servers, document) = try served()
        try servers.waitForEvents(timeout: 10) { $0.contains { if case .server(_, _, .running, _) = $0 { true } else { false } } }
        try servers.close(document)
        #expect(!servers.isServing(document))
        let sent = project.sent(until: "textDocument/didClose")
        let closed = sent.filter { $0["method"] as? String == "textDocument/didClose" }
        #expect(closed.count == 1)
        let status = try servers.status()
        #expect(status.servers.first?.state == .running)
        // Shown again, it is served by the same server.
        let shown = try servers.open(document)
        #expect(shown.server?.id == status.servers.first?.id)
        #expect(servers.isServing(document))
        let started = project.sent(until: "textDocument/didClose").filter { $0["method"] as? String == "initialize" }
        #expect(started.count == 1)
    }

    @Test("A server is answered from your settings file, told when it changes, and started as it says")
    func settingsFile() throws {
        let asks = #"{"textDocument/didOpen": [{"request": "workspace/configuration", "params": {"items": [{"section": "demo.level"}]}}]}"#
        let project = try ServedProject(
            script: "{\"capabilities\": {}, \"after\": \(asks)}", files: ["a.demo": text]
        )
        let config = project.top.appendingPathComponent("config.toml")
        try Data("[servers.fake.settings.demo]\nlevel = 3\n".utf8).write(to: config)
        let (session, workspace) = try project.session()
        let servers = session.languageServers
        try servers.readSettings(at: config.path)
        let document = try EditorDocument.open(path: project.path("a.demo"), in: session)
        _ = try servers.open(document)
        kept.things += [project, session, workspace, document]

        /// What the server has been sent, once `enough` holds of it.
        func sent(_ enough: ([[String: Any]]) -> Bool) throws -> [[String: Any]] {
            let deadline = Date().addingTimeInterval(30)
            while true {
                _ = try servers.pump()
                let text = (try? String(contentsOf: project.top.appendingPathComponent("log.jsonl"), encoding: .utf8)) ?? ""
                let messages = text.split(separator: "\n").compactMap {
                    try? JSONSerialization.jsonObject(with: Data($0.utf8)) as? [String: Any]
                }
                if enough(messages) || Date() > deadline { return messages }
                usleep(5000)
            }
        }
        func told(_ messages: [[String: Any]]) -> [[String: Any]] {
            messages.filter { $0["method"] as? String == "workspace/didChangeConfiguration" }
        }
        // Answered, and told at the start.
        let first = try sent { $0.contains { $0["method"] == nil && $0["result"] != nil } }
        let answer = try #require(first.first { $0["method"] == nil })
        #expect(answer["result"] as? [Int] == [3])
        #expect(told(first).count == 1)

        // Saved with another value: told again, and still serving.
        try Data("[servers.fake.settings.demo]\nlevel = 4\n".utf8).write(to: config)
        try servers.readSettings(at: config.path)
        let second = told(try sent { told($0).count >= 2 })
        try #require(second.count == 2)
        let settings = (second[1]["params"] as? [String: Any])?["settings"] as? [String: Any]
        #expect((settings?["demo"] as? [String: Any])?["level"] as? Int == 4)
        #expect(servers.isServing(document))

        // Saved with another way to start it: the one that was running
        // is let go, and the document is the new one's.
        let before = try #require(try servers.status().servers.first?.id)
        try project.write(script: "{}")
        let other = project.top.appendingPathComponent("other.json")
        try FileManager.default.copyItem(at: project.top.appendingPathComponent("script.json"), to: other)
        try Data("[servers.fake]\ncommand = [\"\(ServedProject.fake)\", \"\(other.path)\"]\n".utf8).write(to: config)
        try servers.readSettings(at: config.path)
        let after = try servers.status().servers
        #expect(after.count == 1)
        #expect(after.first?.id != before)
        #expect(servers.isServing(document))
        #expect(servers.server(for: document)?.id == after.first?.id)
    }

    @Test("Until a server has said what it can do it is taken to be able to, and then at its word")
    func beforeItHasSaid() throws {
        let (_, servers, document) = try served(capabilities: "{}")
        // What is asked now is held until the server is ready for it.
        #expect(servers.can(.hover, for: document))
        try servers.waitForEvents(timeout: 10) { $0.contains { if case .server(_, _, .running, _) = $0 { true } else { false } } }
        #expect(!servers.can(.hover, for: document))
    }

    @Test("A server that is not installed is named with how to get it")
    func missing() throws {
        let project = try ServedProject(script: "{}", files: ["a.demo": text], command: ["drift-no-such-server"])
        let (session, _) = try project.session()
        let document = try EditorDocument.open(path: project.path("a.demo"), in: session)
        let shown = try session.languageServers.open(document)
        #expect(shown.server == nil)
        #expect(shown.missing == LanguageServers.Missing(
            name: "fake", language: "demo", program: "drift-no-such-server", install: "brew install fake-server"
        ))
        #expect(!session.languageServers.isServing(document))
        #expect(LanguageServers.Missing.notice(for: try #require(shown.missing))
            == "fake is not installed. To get it: brew install fake-server")
    }

    @Test("A document no server serves is shown to none")
    func notServed() throws {
        let project = try ServedProject(script: "{}", files: ["notes.txt": "plain\n"])
        let (session, _) = try project.session()
        let document = try EditorDocument.open(path: project.path("notes.txt"), in: session)
        let shown = try session.languageServers.open(document)
        #expect(shown.server == nil && shown.missing == nil)
    }

    @Test("Where servers are looked for can be said")
    func searchPath() throws {
        let project = try ServedProject(script: "{}", files: ["a.demo": text], command: ["demo-server"])
        // A program of that name, in a folder of its own.
        let tools = project.top.appendingPathComponent("tools")
        try FileManager.default.createDirectory(at: tools, withIntermediateDirectories: true)
        let program = tools.appendingPathComponent("demo-server")
        try Data("#!/bin/sh\nexec \"\(ServedProject.fake)\" \"\(project.top.appendingPathComponent("script.json").path)\"\n".utf8)
            .write(to: program)
        try FileManager.default.setAttributes([.posixPermissions: 0o755], ofItemAtPath: program.path)
        let (session, _) = try project.session()
        let document = try EditorDocument.open(path: project.path("a.demo"), in: session)
        let servers = session.languageServers
        #expect(try servers.open(document).server == nil)
        try servers.configure(path: [tools.path])
        #expect(try servers.open(document).server?.name == "fake")
    }

    // MARK: Asking

    @Test("A hover is asked about a place and answered with text")
    func hover() throws {
        let (project, servers, document) = try served(
            capabilities: "{\"hoverProvider\": true}",
            replies: "{\"textDocument/hover\": {\"result\": {\"contents\": {\"kind\": \"markdown\", \"value\": \"`total`: int\"}, \"range\": \(range(1, 6, 1, 11))}}}"
        )
        let got = try answered(servers) { try servers.hover(in: document, at: TextPosition(line: 1, column: 8), then: $0) }
        #expect(try got.get() == LanguageServers.Hover(
            text: "`total`: int", markdown: true,
            span: LanguageServers.Span(line: 1, column: 6, endLine: 1, endColumn: 11)
        ))
        let asked = project.sent(until: "textDocument/hover").last { $0["method"] as? String == "textDocument/hover" }
        let position = (asked?["params"] as? [String: Any])?["position"] as? [String: Int]
        #expect(position == ["line": 1, "character": 8])
    }

    @Test("With nothing to say, a hover answers with nothing")
    func emptyHover() throws {
        let (_, servers, document) = try served(
            capabilities: "{\"hoverProvider\": true}", replies: "{\"textDocument/hover\": {\"result\": null}}"
        )
        let got = try answered(servers) { try servers.hover(in: document, at: nil, then: $0) }
        #expect(try got.get() == nil)
    }

    @Test("Where a name is defined, and where it is used, are places")
    func places() throws {
        let there = "[{\"uri\": \"$root/b.demo\", \"range\": \(range(0, 0, 0, 5))}]"
        let (project, servers, document) = try served(
            capabilities: "{\"definitionProvider\": true, \"referencesProvider\": true, \"implementationProvider\": true, \"typeDefinitionProvider\": true}",
            replies: """
            {"textDocument/definition": {"result": \(there)}, "textDocument/references": {"result": \(there)},
             "textDocument/implementation": {"result": \(there)}, "textDocument/typeDefinition": {"result": \(there)}}
            """
        )
        let expected = [LanguageServers.Location(
            path: project.path("b.demo"), line: 0, column: 0, endLine: 0, endColumn: 5,
            // The line it is on, to show.
            text: "other", textColumn: 0
        )]
        for kind in [LanguageServers.Place.definition, .typeDefinition, .implementation, .references] {
            let got = try answered(servers) { try servers.places(kind, in: document, at: nil, then: $0) }
            #expect(try got.get() == expected, "\(kind)")
        }
    }

    @Test("Completion answers with what could be typed")
    func completion() throws {
        let (project, servers, document) = try served(
            capabilities: "{\"completionProvider\": {}}",
            replies: """
            {"textDocument/completion": {"result": {"isIncomplete": true, "items": [
                {"label": "total", "kind": 6, "detail": "int"},
                {"label": "to_string()", "kind": 2, "insertText": "to_string", "textEdit": {"range": \(range(1, 6, 1, 8)), "newText": "to_string"}}
            ]}}}
            """
        )
        let got = try answered(servers) { try servers.completion(in: document, at: nil, trigger: ".", then: $0) }
        let completions = try got.get()
        #expect(completions.incomplete)
        #expect(completions.items.map(\.label) == ["total", "to_string()"])
        #expect(completions.items[0].kind == "variable")
        #expect(completions.items[0].detail == "int")
        #expect(completions.items[0].insert == "total")
        #expect(completions.items[1].insert == "to_string")
        #expect(completions.items[1].replace == LanguageServers.Span(line: 1, column: 6, endLine: 1, endColumn: 8))
        let asked = project.sent(until: "textDocument/completion").last
        let context = (asked?["params"] as? [String: Any])?["context"] as? [String: Any]
        #expect(context?["triggerCharacter"] as? String == ".")
    }

    @Test("Signature help answers with how a function is called")
    func signatureHelp() throws {
        let (_, servers, document) = try served(
            capabilities: "{\"signatureHelpProvider\": {}}",
            replies: """
            {"textDocument/signatureHelp": {"result": {"signatures": [
                {"label": "print(value, sep)", "documentation": "Prints.", "parameters": [{"label": "value"}, {"label": "sep"}]}
            ], "activeSignature": 0, "activeParameter": 1}}}
            """
        )
        let got = try answered(servers) { try servers.signatureHelp(in: document, at: nil, then: $0) }
        let help = try #require(try got.get())
        #expect(help.signatures.map(\.label) == ["print(value, sep)"])
        #expect(help.signatures[0].documentation == "Prints.")
        #expect(help.signatures[0].parameters == [[6, 11], [13, 16]])
        #expect(help.active == 0 && help.activeParameter == 1)
    }

    @Test("A rename answers with its changes, which are made when asked for")
    func rename() throws {
        let (project, servers, document) = try served(
            capabilities: "{\"renameProvider\": true}",
            replies: """
            {"textDocument/rename": {"result": {"changes": {
                "$uri": [{"range": \(range(0, 4, 0, 9)), "newText": "sum"}, {"range": \(range(1, 6, 1, 11)), "newText": "sum"}],
                "$root/b.demo": [{"range": \(range(0, 0, 0, 5)), "newText": "sum"}]
            }}}}
            """
        )
        let got = try answered(servers) {
            try servers.rename(in: document, at: TextPosition(line: 0, column: 5), to: "sum", then: $0)
        }
        let edit = try got.get()
        let asked = project.sent(until: "textDocument/rename").last { $0["method"] as? String == "textDocument/rename" }
        #expect((asked?["params"] as? [String: Any])?["newName"] as? String == "sum")
        #expect(edit.files.map(\.path) == [project.path("a.demo"), project.path("b.demo")])
        #expect(edit.files[0].edits.count == 2)
        #expect(edit.editCount == 3)
        #expect(try document.text() == text, "nothing is changed by asking")
        let applied = try servers.apply(edit)
        #expect(applied.changed == [document.id])
        #expect(applied.written == [project.path("b.demo")])
        #expect(applied.failed.isEmpty)
        #expect(try document.text() == "let sum = 1\nprint(sum)\n")
        #expect(try String(contentsOfFile: project.path("b.demo"), encoding: .utf8) == "sum\n")
    }

    @Test("An edit may rename and delete files; deleting is asked about first, and asking changes nothing")
    func fileOperations() throws {
        let (project, servers, document) = try served(
            capabilities: "{\"renameProvider\": true}",
            replies: """
            {"textDocument/rename": {"result": {"documentChanges": [
                {"kind": "rename", "oldUri": "$root/a.demo", "newUri": "$root/c.demo", "options": {"ignoreIfExists": true}},
                {"textDocument": {"uri": "$root/c.demo"}, "edits": [{"range": \(range(0, 4, 0, 9)), "newText": "sum"}]},
                {"kind": "delete", "uri": "$root/b.demo"}
            ]}}}
            """
        )
        let got = try answered(servers) {
            try servers.rename(in: document, at: TextPosition(line: 0, column: 5), to: "sum", then: $0)
        }
        let edit = try got.get()
        typealias Operation = LanguageServers.FileOperation
        #expect(edit.operations == [
            Operation(kind: .rename, path: project.path("a.demo"), to: project.path("c.demo"), ignoreIfExists: true),
            Operation(kind: .delete, path: project.path("b.demo"), before: 1),
        ])
        #expect(edit.files.map(\.path) == [project.path("c.demo")])
        var seen: [LanguageServers.Event] = []
        let watching = servers.observe { seen.append(contentsOf: $0) }
        defer { servers.stopObserving(watching) }
        let asked = try servers.apply(edit)
        #expect(asked.asked?.message == "Delete b.demo?")
        #expect(asked.changed.isEmpty && asked.renamed.isEmpty && asked.deleted.isEmpty)
        #expect(FileManager.default.fileExists(atPath: project.path("b.demo")))
        #expect(try document.info().path == project.path("a.demo"))
        #expect(seen.isEmpty, "nothing was done, so nobody is told")
        let applied = try servers.apply(edit, confirmed: true)
        #expect(applied.asked == nil)
        #expect(applied.failed.isEmpty)
        #expect(applied.renamed == [
            LanguageServers.RenamedFile(from: project.path("a.demo"), to: project.path("c.demo"), doc: document.id),
        ])
        #expect(applied.deleted == [project.path("b.demo")])
        #expect(applied.changed == [document.id])
        #expect(try document.info().path == project.path("c.demo"))
        #expect(try document.text() == "let sum = 1\nprint(total)\n")
        #expect(!FileManager.default.fileExists(atPath: project.path("b.demo")))
        #expect(seen.contains(.files(created: [], renamed: applied.renamed, deleted: applied.deleted)))
        #expect(seen.contains(.edited(changed: [document.id], written: [])))
    }

    @Test("An edit that only makes, renames, or deletes files is not one that does nothing")
    func operationsCount() {
        typealias Edit = LanguageServers.WorkspaceEdit
        let made = LanguageServers.FileOperation(kind: .create, path: "/p/new")
        #expect(Edit(files: []).isEmpty)
        #expect(!Edit(files: [], operations: [made]).isEmpty)
        let one = LanguageServers.TextEdit(line: 0, column: 0, endLine: 0, endColumn: 1, text: "x")
        #expect(!Edit(files: [LanguageServers.FileEdit(path: "/a", edits: [one])]).isEmpty)
    }

    @Test("How far an edit reaches reads as a person would say it")
    func extent() {
        typealias Edit = LanguageServers.TextEdit
        let one = Edit(line: 0, column: 0, endLine: 0, endColumn: 1, text: "x")
        let here = LanguageServers.FileEdit(path: "/a", edits: [one])
        #expect(LanguageServers.WorkspaceEdit(files: [here]).extent == "in 1 place")
        let twice = LanguageServers.FileEdit(path: "/a", edits: [one, one])
        #expect(LanguageServers.WorkspaceEdit(files: [twice]).extent == "in 2 places")
        #expect(LanguageServers.WorkspaceEdit(files: [twice, here]).extent == "in 3 places in 2 files")
    }

    @Test("An edit that changes nothing tells nobody")
    func emptyEdit() throws {
        let (_, servers, _) = try served()
        var told = 0
        let watching = servers.observe { told += $0.count }
        defer { servers.stopObserving(watching) }
        let applied = try servers.apply(LanguageServers.WorkspaceEdit(files: []))
        #expect(applied.changed.isEmpty && applied.written.isEmpty)
        #expect(told == 0)
    }

    @Test("Code actions are edits or commands, and a command is run by its server as it was given")
    func codeActions() throws {
        let (project, servers, document) = try served(
            capabilities: "{\"codeActionProvider\": true, \"executeCommandProvider\": {\"commands\": [\"demo.run\"]}}",
            replies: """
            {"textDocument/codeAction": {"result": [
                {"title": "Define it", "kind": "quickfix", "isPreferred": true,
                 "edit": {"changes": {"$uri": [{"range": \(range(0, 0, 0, 0)), "newText": "x\\n"}]}}},
                {"title": "Run a thing", "command": "demo.run", "arguments": [{"someKey": 1, "snake_key": [true, null, "s"]}]},
                {"title": "Not now", "disabled": {"reason": "nothing selected"}}
            ]}, "workspace/executeCommand": {"result": null}}
            """
        )
        let got = try answered(servers) { try servers.codeActions(in: document, then: $0) }
        let actions = try got.get()
        #expect(actions.map(\.title) == ["Define it", "Run a thing", "Not now"])
        #expect(actions[0].preferred && actions[0].kind == "quickfix")
        #expect(actions[0].edit?.files.first?.path == project.path("a.demo"))
        #expect(actions[0].command == nil)
        #expect(actions[1].edit == nil)
        #expect(actions[2].disabled == "nothing selected")
        // Run, the command goes back to the server with every key as
        // the server wrote it.
        let ran = try answered(servers) { try servers.run(actions[1], then: $0) }
        _ = try ran.get()
        let asked = project.sent(until: "workspace/executeCommand").last
        let params = try #require(asked?["params"] as? [String: Any])
        #expect(params["command"] as? String == "demo.run")
        let argument = try #require((params["arguments"] as? [[String: Any]])?.first)
        #expect(argument["someKey"] as? Int == 1)
        #expect(argument.keys.sorted() == ["snake_key", "someKey"])
    }

    @Test("Formatting is made to the text when it is answered")
    func formatting() throws {
        let (_, servers, document) = try served(
            capabilities: "{\"documentFormattingProvider\": true}",
            replies: "{\"textDocument/formatting\": {\"result\": [{\"range\": \(range(1, 0, 1, 0)), \"newText\": \"    \"}]}}"
        )
        let got = try answered(servers) { try servers.format(document, then: $0) }
        #expect(try got.get() == LanguageServers.Formatted(applied: true, edits: 1))
        #expect(try document.text() == "let total = 1\n    print(total)\n")
    }

    @Test("A call hierarchy is started from a function and followed with the item the server gave")
    func callHierarchy() throws {
        let item = """
        {"name": "total", "kind": 12, "uri": "$uri", "range": \(range(0, 0, 0, 13)), "selectionRange": \(range(0, 4, 0, 9)), "data": {"keptKey": 7}}
        """
        let caller = """
        {"name": "main", "kind": 12, "uri": "$root/b.demo", "range": \(range(0, 0, 0, 5)), "selectionRange": \(range(0, 0, 0, 5))}
        """
        let (project, servers, document) = try served(
            capabilities: "{\"callHierarchyProvider\": true}",
            replies: """
            {"textDocument/prepareCallHierarchy": {"result": [\(item)]},
             "callHierarchy/incomingCalls": {"result": [{"from": \(caller), "fromRanges": [\(range(0, 2, 0, 4))]}]},
             "callHierarchy/outgoingCalls": {"result": []}}
            """
        )
        let started = try answered(servers) { try servers.callHierarchy(in: document, at: nil, then: $0) }
        let items = try started.get()
        #expect(items.map(\.name) == ["total"])
        #expect(items.first?.kind == "function")
        #expect(items.first?.path == project.path("a.demo"))
        #expect(items.first?.line == 0 && items.first?.column == 4)
        let first = try #require(items.first)
        let incoming = try answered(servers) { try servers.calls(.incoming, of: first, then: $0) }
        let calls = try incoming.get()
        #expect(calls.map(\.item.name) == ["main"])
        #expect(calls.first?.item.path == project.path("b.demo"))
        #expect(calls.first?.sites == [LanguageServers.Span(line: 0, column: 2, endLine: 0, endColumn: 4)])
        // The item went back as it came, with the keys the server chose.
        let asked = project.sent(until: "callHierarchy/incomingCalls").last
        let sent = try #require((asked?["params"] as? [String: Any])?["item"] as? [String: Any])
        #expect(sent["selectionRange"] != nil)
        #expect((sent["data"] as? [String: Any])?["keptKey"] as? Int == 7)
        let outgoing = try answered(servers) { try servers.calls(.outgoing, of: first, then: $0) }
        #expect(try outgoing.get().isEmpty)
    }

    @Test("A server's refusal, and what it cannot do, are failures that say why")
    func failures() throws {
        let (_, servers, document) = try served(
            capabilities: "{\"hoverProvider\": true}",
            replies: "{\"textDocument/hover\": {\"error\": {\"code\": -32603, \"message\": \"it broke\"}}}"
        )
        let got = try answered(servers) { try servers.hover(in: document, at: nil, then: $0) }
        #expect(got == .failure(LanguageServers.Failure(message: "it broke")))
        // Once it has said what it can do (it has: it answered), what
        // it cannot is not asked.
        #expect(throws: EngineError.self) {
            try servers.places(.definition, in: document, at: nil) { _ in }
        }
        #expect(!servers.can(.definition, for: document))
        #expect(servers.can(.hover, for: document))
    }

    @Test("A request called off is never answered")
    func cancelling() throws {
        let (_, servers, document) = try served(
            capabilities: "{\"hoverProvider\": true, \"definitionProvider\": true}",
            replies: "{\"textDocument/hover\": {\"delay_ms\": 80, \"result\": {\"contents\": \"late\"}}, \"textDocument/definition\": {\"result\": null}}"
        )
        try servers.waitForEvents(timeout: 10) { $0.contains { if case .server(_, _, .running, _) = $0 { true } else { false } } }
        var answeredLate = false
        let request = try servers.hover(in: document, at: nil) { _ in answeredLate = true }
        servers.cancel(request)
        let after = try answered(servers) { try servers.places(.definition, in: document, at: nil, then: $0) }
        #expect(try after.get().isEmpty)
        #expect(!answeredLate)
    }

    @Test("A request called off lets go of whoever asked")
    func cancellingLetsGo() throws {
        final class Asker {}
        let (_, servers, document) = try served(
            capabilities: "{\"hoverProvider\": true}",
            replies: "{\"textDocument/hover\": {\"delay_ms\": 80, \"result\": null}}"
        )
        weak var asker: Asker?
        var request: LanguageServers.RequestID?
        do {
            let made = Asker()
            asker = made
            request = try servers.hover(in: document, at: nil) { _ in _ = made }
        }
        #expect(asker != nil, "kept while its answer may come")
        servers.cancel(try #require(request))
        #expect(asker == nil)
    }

    // MARK: What a server says unasked

    @Test("An observer that has stopped is told nothing more")
    func stoppedObserving() throws {
        let (_, servers, _) = try served()
        var told = 0
        let watching = servers.observe { told += $0.count }
        servers.stopObserving(watching)
        try servers.waitForEvents(timeout: 10) { $0.contains { if case .server(_, _, .running, _) = $0 { true } else { false } } }
        #expect(told == 0)
    }

    @Test("What a server finds wrong is an event, and can be asked for where its text is now")
    func diagnostics() throws {
        let (project, servers, document) = try served(after: """
        {"textDocument/didOpen": [{"notify": "textDocument/publishDiagnostics", "params": {"uri": "$uri", "diagnostics": [
            {"range": \(range(1, 6, 1, 11)), "severity": 1, "message": "undefined name", "source": "demo", "code": "E1"},
            {"range": \(range(0, 0, 0, 3)), "severity": 2, "message": "prefer const"}
        ]}}]}
        """)
        var seen: [LanguageServers.Event] = []
        let watching = servers.observe { seen.append(contentsOf: $0) }
        defer { servers.stopObserving(watching) }
        try servers.waitForEvents(timeout: 10) { $0.contains { if case .diagnostics = $0 { true } else { false } } }
        #expect(seen.contains(.diagnostics(path: project.path("a.demo"), document: document.id, errors: 1, warnings: 1)))
        #expect(servers.problemCount(in: document) == LanguageServers.ProblemCount(errors: 1, warnings: 1))
        try document.setCursor(TextPosition(line: 0, column: 0))
        try document.insert("// top\n")
        let found = try servers.diagnostics(of: document)
        #expect(found == [
            LanguageServers.Diagnostic(
                line: 1, column: 0, endLine: 1, endColumn: 3, severity: .warning, message: "prefer const", source: nil, code: nil
            ),
            LanguageServers.Diagnostic(
                line: 2, column: 6, endLine: 2, endColumn: 11, severity: .error, message: "undefined name", source: "demo", code: "E1"
            ),
        ])
        let everywhere = try servers.problems()
        #expect(everywhere.map(\.path) == [project.path("a.demo")])
        #expect(everywhere.first?.document == document.id)
        #expect(everywhere.first?.diagnostics.count == 2)
    }

    @Test("What a server says to the person, how far it has got, and what it changed are events")
    func otherEvents() throws {
        let (_, servers, document) = try served(
            capabilities: "{\"executeCommandProvider\": {}}",
            replies: "{\"workspace/executeCommand\": {\"result\": null}}",
            after: """
            {"textDocument/didOpen": [
                {"notify": "window/showMessage", "params": {"type": 2, "message": "no config found"}},
                {"notify": "$/progress", "params": {"token": "t", "value": {"kind": "begin", "title": "Indexing", "percentage": 10}}},
                {"notify": "$/progress", "params": {"token": "t", "value": {"kind": "end"}}},
                {"request": "workspace/applyEdit", "params": {"edit": {"changes": {"$uri": [{"range": \(range(0, 0, 0, 3)), "newText": "const"}]}}}}
            ]}
            """
        )
        var seen: [LanguageServers.Event] = []
        let watching = servers.observe { seen.append(contentsOf: $0) }
        defer { servers.stopObserving(watching) }
        try servers.waitForEvents(timeout: 10) { $0.contains { if case .edited = $0 { true } else { false } } }
        let server = try #require(try servers.status().servers.first?.id)
        #expect(seen.contains(.message(server: server, level: .warning, text: "no config found")))
        #expect(seen.contains(.progress(server: server, title: "Indexing", message: nil, percent: 10)))
        #expect(seen.contains(.progress(server: server, title: nil, message: nil, percent: nil)))
        #expect(seen.contains(.edited(changed: [document.id], written: [])))
        #expect(try document.text() == "const total = 1\nprint(total)\n")
    }

    @Test("A server that dies is started again, under the same number, and serves what it served")
    func startedAgain() throws {
        let (_, servers, document) = try served(
            capabilities: "{\"hoverProvider\": true, \"definitionProvider\": true}",
            replies: "{\"textDocument/hover\": {\"result\": null}, \"textDocument/definition\": {\"exit\": 7}}"
        )
        try servers.waitForEvents(timeout: 10) { $0.contains { if case .server(_, _, .running, _) = $0 { true } else { false } } }
        let server = try #require(servers.server(for: document)?.id)
        var seen: [LanguageServers.Event] = []
        let watching = servers.observe { seen.append(contentsOf: $0) }
        defer { servers.stopObserving(watching) }
        try servers.places(.definition, in: document, at: nil) { _ in }
        try servers.waitForEvents(timeout: 10) { $0.contains { if case .server(_, _, .running, _) = $0 { true } else { false } } }
        let why = seen.compactMap { if case let .server(id, _, .starting, message?) = $0, id == server { message } else { nil } }.first
        #expect(why?.contains("status 7") == true, "said why, and that it is starting again")
        #expect(!seen.contains { if case .server(_, _, .failed, _) = $0 { true } else { false } })
        #expect(servers.isServing(document))
        #expect(servers.server(for: document)?.id == server)
        let again = try answered(servers) { try servers.hover(in: document, at: nil, then: $0) }
        #expect(try again.get() == nil)
    }

    @Test("A server that keeps dying is given up on, with why, and can be started again by hand")
    func dying() throws {
        let (project, servers, document) = try served(
            capabilities: "{\"hoverProvider\": true}", after: "{\"initialized\": [{\"exit\": 7}]}"
        )
        var seen: [LanguageServers.Event] = []
        let watching = servers.observe { seen.append(contentsOf: $0) }
        defer { servers.stopObserving(watching) }
        var got: Result<LanguageServers.Hover?, LanguageServers.Failure>?
        _ = try servers.hover(in: document, at: nil) { got = $0 }
        try servers.waitForEvents(timeout: 10) { $0.contains { if case .server(_, _, .failed, _) = $0 { true } else { false } } }
        let why = seen.compactMap { if case let .server(_, _, .failed, message) = $0 { message } else { nil } }.first
        #expect(why?.contains("status 7") == true)
        #expect(got.map { if case .failure = $0 { true } else { false } } == true, "what it was asked is answered with that")
        #expect(!servers.isServing(document))
        // A file of the folder opened now has no server to ask either:
        // the folder's server is the one that died.
        let other = try EditorDocument.open(path: project.path("b.demo"), in: document.session)
        kept.things.append(other)
        #expect(try servers.open(other).server?.state == .failed)
        #expect(!servers.isServing(other))
        try project.write(script: "{\"capabilities\": {\"hoverProvider\": true}, \"replies\": {\"textDocument/hover\": {\"result\": null}}}")
        try servers.restart()
        #expect(servers.isServing(document))
        let again = try answered(servers) { try servers.hover(in: document, at: nil, then: $0) }
        #expect(try again.get() == nil)
    }

    @Test("One server that died can be started again by itself, with what it had been shown")
    func restartingOne() throws {
        let (project, servers, document) = try served(
            // One that dies each time it starts, so that starting it
            // again of itself gives up.
            capabilities: "{\"hoverProvider\": true}", after: "{\"initialized\": [{\"exit\": 7}]}"
        )
        _ = try servers.hover(in: document, at: nil) { _ in }
        try servers.waitForEvents(timeout: 10) { $0.contains { if case .server(_, _, .failed, _) = $0 { true } else { false } } }
        let dead = try #require(try servers.status().servers.first)
        #expect(dead.state == .failed)
        #expect(!servers.isServing(document))
        try project.write(script: "{\"capabilities\": {\"hoverProvider\": true}, \"replies\": {\"textDocument/hover\": {\"result\": null}}}")
        try servers.restart(dead.id)
        #expect(servers.isServing(document))
        #expect(try servers.status().servers.map(\.state).allSatisfy { $0 != .failed })
        let again = try answered(servers) { try servers.hover(in: document, at: nil, then: $0) }
        #expect(try again.get() == nil)
    }

    @Test("The list of servers says how each is doing, where it serves, and how to get one that is missing")
    func serverLines() {
        typealias Server = LanguageServers.Server
        let status = LanguageServers.Status(
            servers: [
                Server(id: 1, name: "clangd", root: "/Users/me/code/app", state: .running),
                Server(id: 2, name: "pyright", root: "/tmp/py", state: .running, progress: "indexing"),
                Server(id: 3, name: "gopls", root: "/Users/me/go", state: .starting),
                Server(id: 4, name: "rust-analyzer", root: "/Users/me/rs", state: .failed, message: "exited with status 7\nmore"),
                Server(id: 5, name: "sourcekit-lsp", root: "/Users/me", state: .stopped),
                Server(id: 6, name: "pylsp", root: "/tmp/b", state: .starting, message: "exited with status 1\nmore"),
            ],
            missing: [
                LanguageServers.Missing(
                    name: "typescript-language-server", language: "typescript", program: "typescript-language-server",
                    install: "npm install -g typescript-language-server typescript"
                ),
                LanguageServers.Missing(name: "zls", language: "zig", program: "zls", install: nil),
            ]
        )
        let lines = ServerLine.lines(status, home: "/Users/me")
        #expect(lines.map(\.title) == [
            "clangd", "pyright", "gopls", "rust-analyzer", "sourcekit-lsp", "pylsp", "typescript-language-server", "zls",
        ])
        #expect(lines.map(\.detail) == [
            "running   ~/code/app",
            "running: indexing   /tmp/py",
            "starting   ~/go",
            "crashed: exited with status 7   ~/rs",
            "stopped   ~",
            "starting again after a crash: exited with status 1   /tmp/b",
            "missing, for typescript. To get it: npm install -g typescript-language-server typescript",
            "missing, for zig: zls was not found",
        ])
        #expect(lines.map(\.choice) == [
            .restart(1), .restart(2), .restart(3), .restart(4), .restart(5), .restart(6),
            .install(status.missing[0]), .install(status.missing[1]),
        ])
    }

    @Test("Whether there is anything to listen for")
    func listening() throws {
        let session = try EngineSession()
        #expect(!session.languageServers.hasServers)
        let (_, servers, _) = try served()
        #expect(servers.hasServers)
        try servers.stop()
        #expect(!servers.hasServers)
    }

    @Test("Listening stops when the last server has gone")
    func listeningStops() throws {
        let (_, servers, document) = try served(
            capabilities: "{\"hoverProvider\": true}", after: "{\"initialized\": [{\"exit\": 7}]}"
        )
        servers.listen(every: 0.01)
        defer { servers.stopListening() }
        #expect(servers.isListening)
        _ = try servers.hover(in: document, at: nil) { _ in }
        // The timer is this thread's: let it run until it stops itself.
        let deadline = Date().addingTimeInterval(10)
        while servers.isListening, Date() < deadline {
            RunLoop.current.run(until: Date().addingTimeInterval(0.02))
        }
        #expect(!servers.hasServers)
        #expect(!servers.isListening)
    }

    @Test("Servers asked anything after their engine has gone say it is not there")
    func afterTheEngine() throws {
        var session: EngineSession? = try EngineSession()
        let servers = try #require(session?.languageServers)
        session = nil
        #expect(throws: EngineError.unavailable) { try servers.status() }
        #expect(throws: EngineError.unavailable) { try servers.pump() }
        #expect(!servers.hasServers)
    }
}

/// JSON kept as it came, for what the shell hands back to a language
/// server without reading it.
@Suite("JSON values")
struct JSONValueTests {
    @Test("A value keeps its keys as they were written, whatever the coder would do to a name")
    func keys() throws {
        let text = "{\"selectionRange\":{\"end_line\":3},\"some_key\":[1,2.5,true,null,\"s\"],\"URI\":\"x\"}"
        let decoder = JSONDecoder()
        decoder.keyDecodingStrategy = .convertFromSnakeCase
        let value = try decoder.decode(JSONValue.self, from: Data(text.utf8))
        #expect(value["selectionRange"]?["end_line"] == .number(3))
        #expect(value["some_key"] == .array([.number(1), .number(2.5), .bool(true), .null, .string("s")]))
        let encoder = JSONEncoder()
        encoder.keyEncodingStrategy = .convertToSnakeCase
        encoder.outputFormatting = .sortedKeys
        let written = String(decoding: try encoder.encode(value), as: UTF8.self)
        #expect(written == "{\"URI\":\"x\",\"selectionRange\":{\"end_line\":3},\"some_key\":[1,2.5,true,null,\"s\"]}")
    }

    @Test("A count is a whole number that is not negative, and a key that is not there is nothing")
    func reading() {
        #expect(JSONValue.number(7).unsigned == 7)
        #expect(JSONValue.number(1.5).unsigned == nil)
        #expect(JSONValue.number(-1).unsigned == nil)
        #expect(JSONValue.string("7").unsigned == nil)
        let object = JSONValue.object(["a": .null])
        #expect(object["a"] == JSONValue.null)
        #expect(object["b"] == nil)
        #expect(JSONValue.array([])["a"] == nil)
    }

    @Test("A whole number is written as one")
    func wholeNumbers() throws {
        let value = try JSONDecoder().decode(JSONValue.self, from: Data("[7, -3, 1e3, 0.5]".utf8))
        #expect(String(decoding: try JSONEncoder().encode(value), as: UTF8.self) == "[7,-3,1000,0.5]")
    }
}

/// The search path a login shell has, which is where a person's tools
/// are and an app started from the Dock is not told.
@Suite("Shell path")
struct ShellPathTests {
    @Test("The folders are read from between the marks, whatever else the shell printed")
    func reading() {
        let output = "Welcome back\n\(ShellPath.mark)/opt/homebrew/bin:/usr/bin::/bin\(ShellPath.mark)\nbye\n"
        #expect(ShellPath.folders(in: output) == ["/opt/homebrew/bin", "/usr/bin", "/bin"])
    }

    @Test("Output with no marks, or nothing between them, is no answer")
    func noAnswer() {
        #expect(ShellPath.folders(in: "/usr/bin:/bin") == nil)
        #expect(ShellPath.folders(in: "\(ShellPath.mark)\(ShellPath.mark)") == nil)
        #expect(ShellPath.folders(in: "\(ShellPath.mark)/usr/bin") == nil)
    }

    @Test("A shell is asked, and answers with its path")
    func asking() throws {
        // `sh` for a shell: it has a path, and no startup files to wait on.
        let folders = try #require(ShellPath.ask(shell: "/bin/sh", timeout: 5))
        #expect(folders.contains("/usr/bin") || folders.contains("/bin"), "\(folders)")
    }

    @Test("A shell that cannot be run, or does not answer in time, gives no path")
    func noShell() {
        #expect(ShellPath.ask(shell: "/nonexistent/shell", timeout: 1) == nil)
    }

    @Test("A shell that does not answer is not waited for past the time it was given")
    func slowShell() throws {
        let shell = FileManager.default.temporaryDirectory.appendingPathComponent("drift-slow-shell-\(UUID().uuidString)")
        try Data("#!/bin/sh\nexec sleep 20\n".utf8).write(to: shell)
        try FileManager.default.setAttributes([.posixPermissions: 0o755], ofItemAtPath: shell.path)
        defer { try? FileManager.default.removeItem(at: shell) }
        let began = Date()
        #expect(ShellPath.ask(shell: shell.path, timeout: 0.3) == nil)
        #expect(Date().timeIntervalSince(began) < 5)
    }
}
