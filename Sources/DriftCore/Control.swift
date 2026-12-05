import Foundation

// The control channel: how a program outside drift drives a running
// drift, and adds to it. docs/extending.md is how to use it.
//
// A program connects to drift's socket and sends requests, a JSON
// object to a line: `{"id": 1, "cmd": "doc.new", "args": {}}`. Each is
// answered on its own line with the id it came with: `{"id": 1, "ok":
// true, "result": ...}`, or `"ok": false` and an `"error"` with a code
// and a message. A command is any the engine has (the ones the menus,
// the keys, and the tests use), or one of the few that are the shell's
// (`app.*`), or one that adds to drift (`feature.*`, `panel.*`).
//
// A program that adds a feature is sent events, a JSON object to a
// line with an `"event"` and no id: that one of its commands was run,
// that an item of one of its panels was chosen. What it added is there
// for as long as it stays connected, and goes when it goes. Any
// program can ask to be told of what happens in the windows as well:
// that a document was opened, saved, or closed, and where the caret
// came to rest.

/// The control channel's words.
public enum Control {
    /// Why a request was refused.
    public struct Failure: Error, Equatable, Sendable {
        public var code: String
        public var message: String

        public init(_ code: String, _ message: String) {
            self.code = code
            self.message = message
        }
    }

    /// A request, read from a line.
    public struct Request: Equatable, Sendable {
        /// Whatever the program sent to know the answer by.
        public var id: JSONValue
        public var cmd: String
        public var args: JSONValue
    }

    /// A line that is not a request: the id it came with, if that could
    /// be read, and what is wrong with it.
    struct Refused: Error {
        var id: JSONValue
        var why: Failure
    }

    /// What happens in the windows that a program can ask to be told
    /// of (`events.subscribe`).
    public static let happenings: Set<String> = ["doc.opened", "doc.saved", "doc.closed", "caret.moved"]

    /// How long the caret is still before where it came to rest is
    /// said: it is said where it stops, not on its way.
    public static let caretQuiet: TimeInterval = 0.2

    /// Reads a line as a request, or says why it is not one.
    static func request(_ line: Data) -> Result<Request, Refused> {
        guard let read = try? JSONDecoder().decode(JSONValue.self, from: line), case .object = read else {
            return .failure(Refused(id: .null, why: Failure("bad_request", "a request is a JSON object on one line")))
        }
        let id = read["id"] ?? .null
        guard let cmd = read["cmd"]?.string, !cmd.isEmpty else {
            return .failure(Refused(id: id, why: Failure("bad_request", "a request names a command: \"cmd\"")))
        }
        let args = read["args"] ?? .object([:])
        guard case .object = args else {
            return .failure(Refused(id: id, why: Failure("bad_request", "a command's \"args\" are a JSON object")))
        }
        return .success(Request(id: id, cmd: cmd, args: args))
    }

    private static func line(_ value: JSONValue) -> Data {
        (try? JSONEncoder().encode(value)) ?? Data("{}".utf8)
    }

    /// The line that answers request `id` with `result`.
    static func answer(_ id: JSONValue, _ result: JSONValue) -> Data {
        line(.object(["id": id, "ok": .bool(true), "result": result]))
    }

    /// The line that refuses request `id`.
    static func refusal(_ id: JSONValue, _ why: Failure) -> Data {
        line(.object([
            "id": id, "ok": .bool(false),
            "error": .object(["code": .string(why.code), "message": .string(why.message)]),
        ]))
    }

    /// The line that tells a program of `event`.
    static func event(_ event: String, _ about: [String: JSONValue]) -> Data {
        line(.object(about.merging(["event": .string(event)]) { _, name in name }))
    }

    /// Where drift's socket is: where `DRIFT_SOCKET` says, or beside
    /// the saved session, `~/Library/Application Support/drift/ctl.sock`.
    ///
    /// Beside the session wherever that is: a drift whose session is
    /// kept apart (`DRIFT_SESSION_FILE`, as a test run's is) listens
    /// apart too, and the usual socket is left to the usual drift.
    public static func socketPath(environment: [String: String] = ProcessInfo.processInfo.environment) -> String {
        if let override = environment["DRIFT_SOCKET"], !override.isEmpty { return override }
        let session = SessionStore.standard(environment: environment).file
        return session.deletingLastPathComponent().appendingPathComponent("ctl.sock").path
    }
}

/// What the shell does for the control channel: the few things that
/// are a window's to do and not the engine's.
public struct ControlShell {
    /// A command of the shell's: one of the menus'.
    public struct Command: Equatable, Sendable {
        public var id: String
        public var title: String
        /// Its key, as the keys file writes one. Nil if it has none.
        public var key: String?

        public init(id: String, title: String, key: String?) {
            self.id = id
            self.title = title
            self.key = key
        }
    }

    /// What came of running a command.
    public enum Ran: Equatable, Sendable {
        case ran
        /// There is no such command.
        case noSuchCommand
        /// There is, but it has nothing to act on now.
        case notNow
    }

    /// A window, as a program outside drift is told of it.
    public struct Window: Equatable, Sendable {
        /// Whether it is the window in front.
        public var front: Bool
        /// The folder it is on, and the number commands know that
        /// folder by. Nil for a window on no folder.
        public var folder: String?
        public var workspace: UInt64?
        public var tabs: [Tab]

        public init(front: Bool, folder: String?, workspace: UInt64?, tabs: [Tab]) {
            self.front = front
            self.folder = folder
            self.workspace = workspace
            self.tabs = tabs
        }
    }

    /// A tab of a window.
    public struct Tab: Equatable, Sendable {
        /// The number commands know its document by.
        public var document: UInt64
        public var title: String
        /// Its file. Nil for a document that has never been saved.
        public var path: String?
        /// Whether it is the tab its window shows.
        public var current: Bool
        /// Whether it has changes that are not saved.
        public var edited: Bool

        public init(document: UInt64, title: String, path: String?, current: Bool, edited: Bool) {
            self.document = document
            self.title = title
            self.path = path
            self.current = current
            self.edited = edited
        }
    }

    /// The windows, the one in front first.
    public var windows: () -> [Window] = { [] }
    /// Open the file or the folder at a path, as the launcher does.
    /// Whether it could.
    public var open: (String) -> Bool = { _ in false }
    /// The engine did something a program asked of it that may have
    /// changed what a window shows: the windows it may have changed
    /// are to show what the engine holds now. Not called for a command
    /// that only reads.
    public var engineAsked: (Control.Changed) -> Void = { _ in }

    /// Say something in the status line of the window in front.
    public var say: (String) -> Void
    /// The shell's commands.
    public var commands: () -> [Command]
    /// Run one of them, in the window in front, and call the closure
    /// it is given when it has been done.
    public var run: (String, @escaping () -> Void) -> Ran
    /// Show a feature's panel.
    public var showPanel: (String) -> Void

    public init(
        say: @escaping (String) -> Void, commands: @escaping () -> [Command], run: @escaping (String, @escaping () -> Void) -> Ran,
        showPanel: @escaping (String) -> Void
    ) {
        self.say = say
        self.commands = commands
        self.run = run
        self.showPanel = showPanel
    }
}

/// What programs outside drift have added to it: their commands and
/// their panels, and what each panel shows.
///
/// A feature belongs to the connection that added it. It is there
/// while that connection is, and only that connection can change it.
public final class Features {
    /// A command a feature added.
    public struct Command: Equatable, Sendable {
        public var id: String
        public var title: String
        public var feature: String
    }

    /// What a panel shows.
    public enum Kind: String, Equatable, Sendable {
        /// Rows, each of which can be chosen.
        case list
        /// Text, to read.
        case text
    }

    /// A row of a list.
    public struct Item: Equatable, Sendable {
        /// What the feature knows the row by.
        public var id: String
        public var title: String
        public var detail: String

        public init(id: String, title: String, detail: String) {
            self.id = id
            self.title = title
            self.detail = detail
        }
    }

    /// A panel a feature added, and what it shows now.
    public struct Panel: Equatable, Sendable {
        public var id: String
        public var title: String
        public var feature: String
        public var kind: Kind
        public var items: [Item] = []
        public var text = ""
    }

    private struct Feature {
        var title: String
        var connection: ControlSocket.Connection
        var commands: [Command]
        var panels: [Panel]
    }

    private var features: [String: Feature] = [:]

    /// Called when what there is to show has changed: a feature came
    /// or went, or a panel shows something else.
    public var onChange: (() -> Void)?

    public init() {}

    /// Every command features have added, in order of name.
    public var commands: [Command] {
        features.values.flatMap(\.commands).sorted { $0.id < $1.id }
    }

    /// Every panel features have added, in order of name.
    public var panels: [Panel] {
        features.values.flatMap(\.panels).sorted { $0.id < $1.id }
    }

    /// The panel called `id`.
    public func panel(_ id: String) -> Panel? {
        features.values.lazy.flatMap(\.panels).first { $0.id == id }
    }

    /// The connection to tell when the command `id` is run.
    func owner(ofCommand id: String) -> ControlSocket.Connection? {
        features.values.first { $0.commands.contains { $0.id == id } }?.connection
    }

    /// The connection to tell when something of the panel `id` is chosen.
    func owner(ofPanel id: String) -> ControlSocket.Connection? {
        features.values.first { $0.panels.contains { $0.id == id } }?.connection
    }

    /// Whether `name` is one a feature, a command, or a panel may have:
    /// small letters, digits, `-` and `_`, starting with a letter.
    private static func isName(_ name: String) -> Bool {
        guard let first = name.unicodeScalars.first, ("a"..."z").contains(first) else { return false }
        return name.unicodeScalars.allSatisfy { ("a"..."z").contains($0) || ("0"..."9").contains($0) || $0 == "-" || $0 == "_" }
    }

    /// The name after `feature.` in `id`, if `id` is one of `feature`'s.
    private static func isNamed(_ id: String, for feature: String) -> Bool {
        guard id.hasPrefix(feature + ".") else { return false }
        return isName(String(id.dropFirst(feature.count + 1)))
    }

    private static func wrong(_ message: String) -> Control.Failure {
        Control.Failure("bad_arguments", message)
    }

    /// Adds the feature `args` describes, for `connection`; or, if it
    /// has it already, makes it as it is now described.
    func register(_ args: JSONValue, for connection: ControlSocket.Connection) -> Result<JSONValue, Control.Failure> {
        guard let id = args["id"]?.string, Self.isName(id) else {
            return .failure(Self.wrong("a feature has an \"id\": small letters, digits, - and _, starting with a letter"))
        }
        if let held = features[id], held.connection != connection {
            return .failure(Control.Failure("feature_taken", "another program has added a feature called \(id)"))
        }
        var commands: [Command] = []
        for described in args["commands"]?.array ?? [] {
            guard let command = described["id"]?.string, Self.isNamed(command, for: id) else {
                return .failure(Self.wrong("a command of \(id) has an \"id\" that starts with \"\(id).\""))
            }
            guard let title = described["title"]?.string, !title.isEmpty else {
                return .failure(Self.wrong("the command \(command) has no \"title\""))
            }
            guard !commands.contains(where: { $0.id == command }) else {
                return .failure(Self.wrong("the command \(command) is there twice"))
            }
            commands.append(Command(id: command, title: title, feature: id))
        }
        var panels: [Panel] = []
        for described in args["panels"]?.array ?? [] {
            guard let panel = described["id"]?.string, Self.isNamed(panel, for: id) else {
                return .failure(Self.wrong("a panel of \(id) has an \"id\" that starts with \"\(id).\""))
            }
            guard let title = described["title"]?.string, !title.isEmpty else {
                return .failure(Self.wrong("the panel \(panel) has no \"title\""))
            }
            guard let kind = described["kind"]?.string.flatMap(Kind.init(rawValue:)) else {
                return .failure(Self.wrong("the panel \(panel) has a \"kind\": \"list\" or \"text\""))
            }
            guard !panels.contains(where: { $0.id == panel }) else {
                return .failure(Self.wrong("the panel \(panel) is there twice"))
            }
            // A panel that was there keeps what it showed, if it is
            // still the kind of panel it was.
            var made = Panel(id: panel, title: title, feature: id, kind: kind)
            if let was = features[id]?.panels.first(where: { $0.id == panel && $0.kind == kind }) {
                made.items = was.items
                made.text = was.text
            }
            panels.append(made)
        }
        features[id] = Feature(
            title: args["title"]?.string ?? id, connection: connection, commands: commands, panels: panels
        )
        onChange?()
        return .success(.object([
            "feature": .string(id), "commands": .number(Double(commands.count)), "panels": .number(Double(panels.count)),
        ]))
    }

    /// Takes the feature called `args["id"]` away, if it is `connection`'s.
    func unregister(_ args: JSONValue, for connection: ControlSocket.Connection) -> Result<JSONValue, Control.Failure> {
        guard let id = args["id"]?.string else { return .failure(Self.wrong("which feature: \"id\"")) }
        guard let held = features[id] else {
            return .failure(Control.Failure("no_such_feature", "there is no feature called \(id)"))
        }
        guard held.connection == connection else {
            return .failure(Control.Failure("not_yours", "the feature \(id) is another program's"))
        }
        features[id] = nil
        onChange?()
        return .success(.object([:]))
    }

    /// Makes a panel show what `args` says: `items` for a list, `text`
    /// for a text.
    func setPanel(_ args: JSONValue, for connection: ControlSocket.Connection) -> Result<JSONValue, Control.Failure> {
        guard let id = args["panel"]?.string else { return .failure(Self.wrong("which panel: \"panel\"")) }
        guard let feature = features.first(where: { $0.value.panels.contains { $0.id == id } })?.key,
              let index = features[feature]?.panels.firstIndex(where: { $0.id == id })
        else {
            return .failure(Control.Failure("no_such_panel", "there is no panel called \(id)"))
        }
        guard features[feature]?.connection == connection else {
            return .failure(Control.Failure("not_yours", "the panel \(id) is another program's"))
        }
        switch features[feature]?.panels[index].kind {
        case .list:
            guard let described = args["items"]?.array else {
                return .failure(Self.wrong("\(id) is a list: it is given \"items\""))
            }
            var items: [Item] = []
            for (place, item) in described.enumerated() {
                guard let title = item["title"]?.string else {
                    return .failure(Self.wrong("an item of \(id) has a \"title\""))
                }
                // An item with no id is known by its place.
                items.append(Item(id: item["id"]?.string ?? String(place), title: title, detail: item["detail"]?.string ?? ""))
            }
            features[feature]?.panels[index].items = items
        case .text:
            guard let text = args["text"]?.string else {
                return .failure(Self.wrong("\(id) is text: it is given \"text\""))
            }
            features[feature]?.panels[index].text = text
        case nil:
            break
        }
        onChange?()
        return .success(.object([:]))
    }

    /// Takes away what every program added: drift has stopped
    /// listening to them.
    func closedAll() {
        guard !features.isEmpty else { return }
        features = [:]
        onChange?()
    }

    /// Takes away what `connection` added: its program has gone.
    func closed(_ connection: ControlSocket.Connection) {
        let gone = features.filter { $0.value.connection == connection }.map(\.key)
        guard !gone.isEmpty else { return }
        for id in gone { features[id] = nil }
        onChange?()
    }
}

/// drift's end of the control channel: the socket, the engine behind
/// it, the shell beside it, and what programs have added.
///
/// Everything here but the socket's own threads runs where `deliver`
/// puts it: the main thread, in the app. The engine is asked from
/// there and nowhere else.
public final class ControlServer {
    public let features = Features()
    private let session: EngineSession
    private let shell: ControlShell
    private var socket: ControlSocket?
    private let deliver: @Sendable (@escaping @Sendable () -> Void) -> Void

    /// A run of a feature's command that someone is waiting on: who
    /// asked, by which request, and the feature that was told.
    private struct Waiting {
        var asker: ControlSocket.Connection
        var request: JSONValue
        var feature: ControlSocket.Connection
    }

    /// How many runs of features' commands there have been: each is
    /// known by its number.
    private var runs = 0
    private var waiting: [Int: Waiting] = [:]
    /// What each connection has asked to be told of.
    private var subscriptions: [ControlSocket.Connection: Set<String>] = [:]

    /// Where the caret is in a document, as it was last said or is
    /// waiting to be.
    private struct Caret: Equatable {
        var path: String?
        var line: UInt64
        var column: UInt64
    }

    private var caretSaid: [DocumentID: Caret] = [:]
    /// Where the caret has moved to and not been said, and how many
    /// times it has moved: only the last of a quick run is said.
    private var caretMoving: [DocumentID: (caret: Caret, move: Int)] = [:]
    private var caretMoves = 0

    /// Who each connection that has given a token is.
    private var identities: [ControlSocket.Connection: Control.Identity] = [:]
    /// The tokens there are, and whose each is.
    private var tokens: [String: Control.Identity] = [:]
    /// Whether a connection must give a token before anything else it
    /// sends is done (`control.require_token`).
    public var requiresToken = false
    /// How long `app.run` waits on a feature to say its command is
    /// done, unless the call says.
    public var runPatience = Control.runPatience
    /// The user's own token, kept beside the socket for `drift ctl`
    /// and for whatever else the user runs: it is allowed everything.
    public let userToken = Control.newToken()
    /// Every command, by name: the engine's as the engine describes
    /// them, and the shell's.
    private var described: [String: Control.Described] = [:]

    /// Where it listens.
    public let path: String

    /// Listens at `path`.
    public init(
        path: String, session: EngineSession, shell: ControlShell,
        deliver: @escaping @Sendable (@escaping @Sendable () -> Void) -> Void = { DispatchQueue.main.async(execute: $0) }
    ) throws(ControlSocketError) {
        self.path = path
        self.session = session
        self.shell = shell
        self.deliver = deliver
        // The socket's threads know this server only as something to
        // hand lines to, where `deliver` says; it may be gone by then.
        let handing = Handing()
        socket = try ControlSocket(
            path: path, deliver: deliver,
            onLine: { connection, line in handing.server?.received(line, from: connection) },
            onClose: { connection in handing.server?.closed(connection) }
        )
        handing.server = self
        for command in Control.shellCommands { described[command.name] = command }
        if let engines = try? session.run(.commandsDescribe, JSONValue.object([:]), as: JSONValue.self) {
            for one in engines["commands"]?.array ?? [] {
                // The shell answers `commands.describe` itself, for both.
                guard let command = Control.Described(one), described[command.name] == nil else { continue }
                described[command.name] = command
            }
        }
        tokens[userToken] = Control.Identity(name: "you", permissions: nil)
        if !Control.keep(token: userToken, socket: path) {
            DriftLog.problem("could not keep a token beside the socket: drift ctl has none to give", category: "control")
        }
    }

    /// From now on, a connection that gives `token` is `identity`, and
    /// is allowed what it is.
    public func admit(token: String, as identity: Control.Identity) {
        tokens[token] = identity
    }

    /// `token` is nobody's from now on. A connection that gave it
    /// already goes on as it was, for as long as it lasts.
    public func forget(token: String) {
        guard token != userToken else { return }
        tokens[token] = nil
    }

    deinit {
        // The socket is listening until it is told not to.
        socket?.close()
    }

    /// What the socket's threads hold of the server.
    private final class Handing: @unchecked Sendable {
        weak var server: ControlServer?
    }

    /// Stops listening, and lets go of every program and what it
    /// added: at once, not when each is found to have gone.
    public func stop() {
        socket?.close()
        socket = nil
        waiting = [:]
        subscriptions = [:]
        identities = [:]
        if Control.token(socket: path, environment: [:]) == userToken { unlink(Control.tokenPath(socket: path)) }
        features.closedAll()
    }

    private func send(_ line: Data, to connection: ControlSocket.Connection) {
        socket?.send(line, to: connection)
    }

    /// Answers request `id` of `connection` with what came of it.
    private func answer(_ id: JSONValue, _ outcome: Result<JSONValue, Control.Failure>, to connection: ControlSocket.Connection) {
        switch outcome {
        case let .success(result): send(Control.answer(id, result), to: connection)
        case let .failure(why): send(Control.refusal(id, why), to: connection)
        }
    }

    /// Deals with a line that came down `connection`, and answers it.
    func received(_ line: Data, from connection: ControlSocket.Connection) {
        switch Control.request(line) {
        case let .failure(refused):
            send(Control.refusal(refused.id, refused.why), to: connection)
        case let .success(request):
            if let refusal = refusal(of: request.cmd, from: connection) {
                return send(Control.refusal(request.id, refusal), to: connection)
            }
            // Answered when the command is done, which may be later.
            if request.cmd == "app.run" { return runCommand(request, from: connection) }
            answer(request.id, run(request, from: connection), to: connection)
        }
    }

    /// Why `connection` may not send `command`, if it may not: it has
    /// given no token and one is required, or it is a feature whose
    /// feature.toml does not allow it.
    private func refusal(of command: String, from connection: ControlSocket.Connection) -> Control.Failure? {
        if command == "connection.identify" { return nil }
        guard let identity = identities[connection] else {
            guard requiresToken else { return nil }
            return Control.Failure(
                "token_needed",
                "drift is set to listen only to programs that give a token (control.require_token): "
                    + "send connection.identify with the token in DRIFT_TOKEN, or in ctl.token beside the socket"
            )
        }
        guard let allowed = identity.permissions else { return nil }
        // One nobody has described is one nobody can have allowed: the
        // engine's are all described, and the shell's (a test holds
        // both), so this is a command there is not.
        guard let described = described[command] else {
            return Control.Failure("unknown_command", "there is no command named \"\(command)\"")
        }
        guard let needed = described.access, !allowed.contains(needed) else { return nil }
        let has = identity.allowed.isEmpty ? "nothing" : identity.allowed.map(\.rawValue).joined(separator: ", ")
        return Control.Failure(
            "not_allowed",
            "the feature \(identity.name) is not allowed \(command): it needs \"\(needed.rawValue)\", "
                + "and the permissions in its feature.toml allow \(has)"
        )
    }

    /// `connection` says who it is, by the token it was started with.
    private func identify(_ args: JSONValue, _ connection: ControlSocket.Connection) -> Result<JSONValue, Control.Failure> {
        guard let token = args["token"]?.string else {
            return .failure(Control.Failure("bad_arguments", "which program this is: \"token\", from DRIFT_TOKEN"))
        }
        guard let identity = tokens[token] else {
            return .failure(Control.Failure("bad_token", "that is no token drift gave: it gives a new one each time it starts a feature"))
        }
        identities[connection] = identity
        return .success(.object([
            "name": .string(identity.name), "permissions": .array(identity.allowed.map { .string($0.rawValue) }),
        ]))
    }

    /// What `commands.describe` answers: every command, in order of
    /// name, or the one `args["command"]` names.
    private func describe(_ args: JSONValue) -> Result<JSONValue, Control.Failure> {
        switch args["command"] {
        case nil:
            let all = described.values.sorted { $0.name < $1.name }.map(\.whole)
            return .success(.object(["commands": .array(all)]))
        case let .string(name):
            guard let one = described[name] else {
                return .failure(Control.Failure("unknown_command", "there is no command named \"\(name)\""))
            }
            return .success(.object(["commands": .array([one.whole])]))
        default:
            return .failure(Control.Failure("bad_arguments", "which command: \"command\", its name"))
        }
    }

    /// Has the windows take in what the command `name`, sent with
    /// `args`, may have changed in the engine: nothing, if it only
    /// reads; the document it named; or everything.
    private func changed(by name: String, _ args: JSONValue) {
        switch described[name]?.changes ?? .everything {
        case .nothing:
            break
        case .document:
            if let doc = args["doc"]?.number.flatMap({ UInt64(exactly: $0) }) {
                shell.engineAsked(.document(doc))
            } else if let view = args["view"]?.number.flatMap({ UInt64(exactly: $0) }) {
                shell.engineAsked(.view(view))
            } else {
                shell.engineAsked(.everything)
            }
        case .everything:
            shell.engineAsked(.everything)
        }
    }

    /// `connection` has closed: what it added goes, what it asked to be
    /// told of is forgotten, and whoever waits on a run of its
    /// feature's commands is told it will not be done.
    private func closed(_ connection: ControlSocket.Connection) {
        subscriptions[connection] = nil
        identities[connection] = nil
        for (run, waiter) in waiting where waiter.asker == connection || waiter.feature == connection {
            waiting[run] = nil
            guard waiter.asker != connection else { continue }
            let why = Control.Failure("feature_gone", "the program whose command it was went before it said it was done")
            answer(waiter.request, .failure(why), to: waiter.asker)
        }
        features.closed(connection)
    }

    /// Runs a menu command or a feature's for `app.run`, and answers
    /// when it has been done; or, with `"wait": false`, as soon as it
    /// has been handed over.
    private func runCommand(_ request: Control.Request, from connection: ControlSocket.Connection) {
        let id = request.id
        guard let command = request.args["command"]?.string else {
            return answer(id, .failure(Control.Failure("bad_arguments", "which command: \"command\"")), to: connection)
        }
        let waits: Bool
        switch request.args["wait"] {
        case nil: waits = true
        case let .bool(wanted): waits = wanted
        default: return answer(id, .failure(Control.Failure("bad_arguments", "\"wait\" is true or false")), to: connection)
        }
        let patience: TimeInterval
        switch request.args["timeout"] {
        case nil: patience = runPatience
        case let .number(seconds) where seconds > 0: patience = seconds
        default:
            return answer(id, .failure(Control.Failure("bad_arguments", "\"timeout\" is a number of seconds, more than 0")), to: connection)
        }
        // A feature's: done when the feature says so, or when it has
        // been waited on long enough.
        if let (run, feature) = tell(command) {
            if waits {
                waiting[run] = Waiting(asker: connection, request: id, feature: feature)
                let deliver = deliver
                let handing = Handing()
                handing.server = self
                DispatchQueue.global().asyncAfter(deadline: .now() + patience) {
                    deliver { handing.server?.waitedLongEnough(on: run, of: command, for: patience) }
                }
            } else {
                answer(id, .success(.object([:])), to: connection)
            }
            return
        }
        // A menu's: done when the shell says so, which may be before
        // it says it was run.
        var handedOver = false
        var done = false
        let ran = shell.run(command) { [weak self] in
            done = true
            if waits, handedOver { self?.answer(id, .success(.object([:])), to: connection) }
        }
        switch ran {
        case .ran:
            handedOver = true
            if !waits || done { answer(id, .success(.object([:])), to: connection) }
        case .noSuchCommand:
            answer(id, .failure(Control.Failure("no_such_command", "there is no command called \(command)")), to: connection)
        case .notNow:
            answer(id, .failure(Control.Failure("not_now", "\(command) has nothing to act on now")), to: connection)
        }
    }

    /// Run `run` of the feature's command `command` has been waited on
    /// for `patience` seconds: if it is waited on still, whoever waits
    /// is told it was not said to be done. The feature is not stopped,
    /// and may say so yet, to nobody.
    private func waitedLongEnough(on run: Int, of command: String, for patience: TimeInterval) {
        guard let waiter = waiting[run] else { return }
        waiting[run] = nil
        let time = patience == patience.rounded() ? String(Int(patience)) : String(patience)
        let why = Control.Failure(
            "timed_out",
            "\(command) was not said to be done in \(time) seconds: its feature has not sent command.done for run \(run). "
                + "It may be running still; \"timeout\" waits longer, and \"wait\": false does not wait"
        )
        answer(waiter.request, .failure(why), to: waiter.asker)
    }

    /// A feature says a run of its command is done: whoever waits on
    /// it is answered, with the result the feature gives, if any.
    private func commandDone(_ args: JSONValue, from connection: ControlSocket.Connection) -> Result<JSONValue, Control.Failure> {
        guard let number = args["run"]?.number, let run = Int(exactly: number) else {
            return .failure(Control.Failure("bad_arguments", "which run of a command: \"run\", the number it was told"))
        }
        // A run nobody waits on is done as well.
        guard let waiter = waiting[run] else { return .success(.object([:])) }
        guard waiter.feature == connection else {
            return .failure(Control.Failure("not_yours", "run \(run) is of another program's command"))
        }
        waiting[run] = nil
        answer(waiter.request, .success(args["result"] ?? .object([:])), to: waiter.asker)
        return .success(.object([:]))
    }

    /// Sets what `connection` is told of to what `args["events"]` names.
    private func subscribe(_ args: JSONValue, for connection: ControlSocket.Connection) -> Result<JSONValue, Control.Failure> {
        let known = Control.happenings.sorted().joined(separator: ", ")
        guard let names = args["events"]?.array else {
            return .failure(Control.Failure("bad_arguments", "what to be told of: \"events\", a list of any of \(known)"))
        }
        var wanted: Set<String> = []
        for name in names {
            guard let name = name.string, Control.happenings.contains(name) else {
                return .failure(Control.Failure("bad_arguments", "there is no event called \(name.string ?? "that"): there are \(known)"))
            }
            wanted.insert(name)
        }
        subscriptions[connection] = wanted.isEmpty ? nil : wanted
        return .success(.object(["events": .array(wanted.sorted().map(JSONValue.string))]))
    }

    /// Tells every program that asked to be told of `event`.
    private func happened(_ event: String, _ about: [String: JSONValue]) {
        let line = Control.event(event, about)
        for (connection, wanted) in subscriptions where wanted.contains(event) {
            send(line, to: connection)
        }
    }

    private func hears(_ event: String) -> Bool {
        subscriptions.values.contains { $0.contains(event) }
    }

    private static func about(_ doc: DocumentID, _ path: String?) -> [String: JSONValue] {
        var about: [String: JSONValue] = ["doc": .number(Double(doc))]
        if let path { about["path"] = .string(path) }
        return about
    }

    /// A window has opened document `doc`, whose file is at `path`.
    public func documentOpened(_ doc: DocumentID, path: String?) {
        happened("doc.opened", Self.about(doc, path))
    }

    /// A window has saved document `doc` to its file, at `path`.
    public func documentSaved(_ doc: DocumentID, path: String?) {
        happened("doc.saved", Self.about(doc, path))
    }

    /// A window has closed document `doc`.
    public func documentClosed(_ doc: DocumentID, path: String?) {
        caretSaid[doc] = nil
        caretMoving[doc] = nil
        happened("doc.closed", Self.about(doc, path))
    }

    /// The caret in document `doc` is at `line` and `column`, counted
    /// from 0. It is said once it has been still a moment, and only if
    /// that is somewhere else than it was last said to be.
    public func caretMoved(in doc: DocumentID, path: String?, line: UInt64, column: UInt64) {
        guard hears("caret.moved") else { return }
        let caret = Caret(path: path, line: line, column: column)
        guard caretMoving[doc]?.caret != caret else { return }
        if caretMoving[doc] == nil, caretSaid[doc] == caret { return }
        caretMoves += 1
        let move = caretMoves
        caretMoving[doc] = (caret, move)
        let deliver = deliver
        let handing = Handing()
        handing.server = self
        DispatchQueue.global().asyncAfter(deadline: .now() + Control.caretQuiet) {
            deliver { handing.server?.caretStill(in: doc, after: move) }
        }
    }

    /// The caret in `doc` has not moved since `move`, if that was its
    /// last: where it is, is said.
    private func caretStill(in doc: DocumentID, after move: Int) {
        guard let moving = caretMoving[doc], moving.move == move else { return }
        caretMoving[doc] = nil
        guard caretSaid[doc] != moving.caret else { return }
        caretSaid[doc] = moving.caret
        var about = Self.about(doc, moving.caret.path)
        about["line"] = .number(Double(moving.caret.line))
        about["column"] = .number(Double(moving.caret.column))
        happened("caret.moved", about)
    }

    /// Runs a request: the shell's own commands and the ones that add
    /// to drift here, and every other by the engine.
    private func run(_ request: Control.Request, from connection: ControlSocket.Connection) -> Result<JSONValue, Control.Failure> {
        let args = request.args
        switch request.cmd {
        case "feature.register":
            return features.register(args, for: connection)
        case "feature.unregister":
            return features.unregister(args, for: connection)
        case "panel.set":
            return features.setPanel(args, for: connection)
        case "command.done":
            return commandDone(args, from: connection)
        case "events.subscribe":
            return subscribe(args, for: connection)
        case "connection.identify":
            return identify(args, connection)
        case "commands.describe":
            return describe(args)
        case "panel.show":
            guard let panel = args["panel"]?.string else {
                return .failure(Control.Failure("bad_arguments", "which panel: \"panel\""))
            }
            guard features.panel(panel) != nil else {
                return .failure(Control.Failure("no_such_panel", "there is no panel called \(panel)"))
            }
            shell.showPanel(panel)
            return .success(.object([:]))
        case "app.windows":
            let windows = shell.windows().map { window -> JSONValue in
                let tabs = window.tabs.map { tab -> JSONValue in
                    var told: [String: JSONValue] = [
                        "doc": .number(Double(tab.document)), "title": .string(tab.title),
                        "current": .bool(tab.current), "edited": .bool(tab.edited),
                    ]
                    if let path = tab.path { told["path"] = .string(path) }
                    return .object(told)
                }
                var told: [String: JSONValue] = ["front": .bool(window.front), "tabs": .array(tabs)]
                if let folder = window.folder { told["folder"] = .string(folder) }
                if let workspace = window.workspace { told["workspace"] = .number(Double(workspace)) }
                return .object(told)
            }
            return .success(.object(["windows": .array(windows)]))
        case "app.open":
            // From the root: drift cannot know where a program is.
            guard let path = args["path"]?.string, path.hasPrefix("/") else {
                return .failure(Control.Failure("bad_arguments", "what to open: \"path\", from the root"))
            }
            guard FileManager.default.fileExists(atPath: path) else {
                return .failure(Control.Failure("no_such_file", "there is nothing at \(path)"))
            }
            guard shell.open(path) else {
                return .failure(Control.Failure("not_opened", "drift could not open \(path)"))
            }
            return .success(.object([:]))
        case "app.say":
            guard let text = args["text"]?.string else {
                return .failure(Control.Failure("bad_arguments", "what to say: \"text\""))
            }
            shell.say(text)
            return .success(.object([:]))
        case "app.commands":
            let ours = shell.commands().map { command -> JSONValue in
                var described: [String: JSONValue] = ["id": .string(command.id), "title": .string(command.title)]
                if let key = command.key { described["key"] = .string(key) }
                return .object(described)
            }
            let added = features.commands.map { command -> JSONValue in
                .object(["id": .string(command.id), "title": .string(command.title), "feature": .string(command.feature)])
            }
            return .success(.object(["commands": .array(ours + added)]))
        default:
            let result: JSONValue
            do {
                result = try session.run(named: request.cmd, args)
            } catch let .command(code, message) {
                return .failure(Control.Failure(code, message))
            } catch {
                return .failure(Control.Failure("engine", "\(error)"))
            }
            // It may have changed what a window shows.
            changed(by: request.cmd, args)
            return .success(result)
        }
    }

    /// Runs a feature's command: tells the program that added it.
    /// Whether there is such a command.
    @discardableResult
    public func invoke(_ command: String) -> Bool {
        tell(command) != nil
    }

    /// Tells the program that added `command` that it is run, and
    /// which run it is: the number it says is done. The number, and
    /// whom it told; nil if no feature has such a command.
    private func tell(_ command: String) -> (run: Int, feature: ControlSocket.Connection)? {
        guard let owner = features.owner(ofCommand: command) else { return nil }
        runs += 1
        send(Control.event("command", ["command": .string(command), "run": .number(Double(runs))]), to: owner)
        return (runs, owner)
    }

    /// Tells the program that added `panel` that `item` of it was
    /// chosen. Whether there is such a panel.
    @discardableResult
    public func choose(_ item: String, in panel: String) -> Bool {
        guard let owner = features.owner(ofPanel: panel) else { return false }
        send(Control.event("panel.chosen", ["panel": .string(panel), "item": .string(item)]), to: owner)
        return true
    }
}
