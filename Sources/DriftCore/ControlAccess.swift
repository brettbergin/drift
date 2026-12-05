import Foundation

// What the control channel knows of its commands, and of who is asking.
//
// Every command is described: what it takes and gives, the access a
// feature needs in order to send it, and what a window has to take in
// again once it is done. The engine describes its own
// (`commands.describe`, engine/crates/drift-kernel/src/describe.rs);
// the few that are the shell's are described here, in the same shape,
// and a test holds each to the case the server has for it.
//
// A feature drift started is known by the token drift gave it, and is
// refused what its feature.toml does not allow. docs/extending.md says
// what that does and does not keep out.

extension Control {
    /// Something a feature may be allowed to do through drift.
    public enum Permission: String, CaseIterable, Sendable {
        /// Ask what drift holds: documents, cursors, folders, searches,
        /// what git and the language servers say.
        case read
        /// Change open documents, their cursors, and what is picked out
        /// in them.
        case edit
        /// Read and write files and folders: open, save, replace in files.
        case files
        /// Change a repository: stage, commit, switch, push, discard.
        case git
        /// Have programs run: the menus' commands, language servers,
        /// and where they are looked for.
        case run

        /// Every one, in the order they are listed, as words.
        static let words = allCases.map(\.rawValue).joined(separator: ", ")

        /// What `permissions` in a feature.toml allows, or what is
        /// wrong with it.
        static func read(_ value: TOMLValue) -> Result<Set<Permission>, Failure> {
            let shape = Failure("bad_permissions", "permissions is a list of any of \(words): permissions = [\"read\"]")
            guard case let .array(listed) = value else { return .failure(shape) }
            var allowed: Set<Permission> = []
            for word in listed {
                guard case let .string(text) = word else { return .failure(shape) }
                guard let permission = Permission(rawValue: text) else {
                    return .failure(Failure("bad_permissions", "there is no permission called \(text): there are \(words)"))
                }
                allowed.insert(permission)
            }
            return .success(allowed)
        }
    }

    /// What a command a program sent may have changed, for the windows
    /// to take in.
    public enum Changed: Equatable, Sendable {
        /// One document, by its number.
        case document(UInt64)
        /// The document a view is of, by the view's number.
        case view(UInt64)
        /// Anything.
        case everything
    }

    /// Who a connection is, once it has given a token.
    public struct Identity: Equatable, Sendable {
        /// The feature's name: its folder's. For the user's own token,
        /// "you".
        public var name: String
        /// What it is allowed. Nil is everything.
        public var permissions: Set<Permission>?

        public init(name: String, permissions: Set<Permission>?) {
            self.name = name
            self.permissions = permissions
        }

        /// What it is allowed, in the order permissions are listed.
        var allowed: [Permission] {
            Permission.allCases.filter { permissions?.contains($0) ?? true }
        }
    }

    /// How long `app.run` waits on a feature to say its command is
    /// done, unless the call says (`"timeout"`).
    public static let runPatience: TimeInterval = 30

    /// What a program started by drift, or by the user, finds its token in.
    public static let tokenVariable = "DRIFT_TOKEN"

    /// Where the user's own token is kept: beside the socket.
    public static func tokenPath(socket: String) -> String {
        ((socket as NSString).deletingPathExtension as NSString).appendingPathExtension("token") ?? socket + ".token"
    }

    /// A token nobody could guess: 48 letters and digits, from the
    /// system's source of randomness.
    public static func newToken() -> String {
        let letters = Array("abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789")
        var random = SystemRandomNumberGenerator()
        return String((0..<48).map { _ in letters[Int.random(in: 0..<letters.count, using: &random)] })
    }

    /// The token a program is to give: the one it was started with, or
    /// the user's, from beside the socket. Nil if there is neither.
    static func token(socket: String, environment: [String: String]) -> String? {
        if let given = environment[tokenVariable], !given.isEmpty { return given }
        guard let kept = try? String(contentsOfFile: tokenPath(socket: socket), encoding: .utf8) else { return nil }
        let token = kept.trimmingCharacters(in: .whitespacesAndNewlines)
        return token.isEmpty ? nil : token
    }

    /// Writes the user's token beside the socket, where only the user
    /// can read it. Whether it could.
    static func keep(token: String, socket: String) -> Bool {
        let path = tokenPath(socket: socket)
        unlink(path)
        // Made closed, not made and then closed.
        let descriptor = open(path, O_WRONLY | O_CREAT | O_EXCL, 0o600)
        guard descriptor >= 0 else { return false }
        defer { close(descriptor) }
        fchmod(descriptor, 0o600)
        let bytes = Array((token + "\n").utf8)
        return write(descriptor, bytes, bytes.count) == bytes.count
    }

    /// A command, as much as the server acts on: what a feature must be
    /// allowed in order to send it, and what it may change.
    struct Described: Equatable {
        /// What a window takes in after it.
        enum Changes: String {
            case nothing, document, everything
        }

        var name: String
        /// Nil for one nobody is refused.
        var access: Permission?
        var changes: Changes
        /// As `commands.describe` gives it.
        var whole: JSONValue

        /// Reads one of the descriptions `commands.describe` answers with.
        init?(_ whole: JSONValue) {
            guard let name = whole["name"]?.string, let access = whole["access"]?.string else { return nil }
            self.name = name
            self.access = Permission(rawValue: access)
            // One that does not say is taken to need the most, and to
            // change the most.
            if self.access == nil, access != "always" { self.access = .run }
            changes = whole["changes"]?.string.flatMap(Changes.init(rawValue:)) ?? .everything
            self.whole = whole
        }
    }

    private static func param(_ name: String, _ kind: String, _ required: Bool, _ about: String) -> JSONValue {
        .object(["name": .string(name), "type": .string(kind), "required": .bool(required), "about": .string(about)])
    }

    private static func described(
        _ name: String, _ title: String, _ access: String, _ about: String, _ params: [JSONValue], gives result: String
    ) -> Described {
        // The shell's own change nothing a window has to take in from
        // the engine: what they change, the shell is told as they do it.
        Described(.object([
            "name": .string(name), "title": .string(title), "about": .string(about), "access": .string(access),
            "changes": .string("nothing"), "params": .array(params), "result": .string(result),
        ]))!
    }

    /// The commands that are the shell's and not the engine's, described
    /// as the engine describes its own. A test holds this to the cases
    /// `ControlServer` has, and to the rows of docs/extending.md.
    static let shellCommands: [Described] = [
        described(
            "app.add_folder", "Add a Folder to the Window", "files",
            "Adds a folder to the window in front, as Add Folder to Window does and as `drift --add` asks: one the window has, or one inside one it has, is shown in its tree instead. A window on no folder goes onto it.",
            [param("path", "string", true, "The folder, by its path from the root.")],
            gives: "`{}`. Refused `no_such_file` if nothing is there, `not_a_folder` for a file, `not_added` if drift did not add it (it says why in the window)."
        ),
        described(
            "app.commands", "List Menu Commands", "read",
            "Every menu command, and every command a feature added.", [],
            gives: "`{commands}`: each an `id` and a `title`; a menu command its `key` if it has one, a feature's its `feature`."
        ),
        described(
            "app.open", "Open in a Window", "files",
            "Opens a file as a tab of the window in front, or a folder in a window on it, as the `drift` launcher does.",
            [param("path", "string", true, "The file or the folder, by its path from the root.")],
            gives: "`{}`. Refused `no_such_file` if nothing is there, `not_opened` if drift could not open what is."
        ),
        described(
            "app.run", "Run a Command", "run",
            "Runs a menu command, or a feature's, in the window in front, as choosing it from the menu would, and answers when it is done.",
            [
                param("command", "string", true, "The command, by its id (`app.commands`)."),
                param("wait", "boolean", false, "False to be answered as soon as the command is handed over. True when left out."),
                param(
                    "timeout", "number", false,
                    "How many seconds to wait on a feature to say its command is done, before answering `timed_out`. 30 when left out."
                ),
            ],
            gives: "`{}` for a menu command; for a feature's, the `result` the feature gave with `command.done`, or `{}`. "
                + "Refused `no_such_command`, `not_now`, `feature_gone`, or `timed_out`."
        ),
        described(
            "app.say", "Say in the Status Line", "always",
            "Says something in the status line of the window in front, until the caret next moves.",
            [param("text", "string", true, "What to say.")], gives: "`{}`."
        ),
        described(
            "app.windows", "List Windows", "read",
            "The windows, the one in front first, and the tabs of each, by the numbers commands take.", [],
            gives: "`{windows}`: each says whether it is in `front`, its `folder` and `workspace` if it is on a folder, and its `tabs`: "
                + "each a `doc`, a `title`, a `path` if it has one, whether it is `current`, and whether it is `edited`."
        ),
        described(
            "command.done", "Say a Command Is Done", "always",
            "A feature says that a run of one of its commands is done: whoever ran it with `app.run` is answered.",
            [
                param("run", "number", true, "Which run: the number its `command` event carried."),
                param("result", "any", false, "What to answer whoever ran it with. `{}` when left out."),
            ],
            gives: "`{}`. Refused `not_yours` for a run of another program's command."
        ),
        described(
            "commands.describe", "Describe Commands", "always",
            "What each command takes and gives, as data: every command of the engine's and the shell's, or the one named.",
            [param("command", "string", false, "The one command to describe. Every command when left out.")],
            gives: "`{commands}`: each a `name`, a `title`, what it is `about`, the `access` it needs, what it `changes`, "
                + "its `params` (each a `name`, a `type`, whether it is `required`, and what it is `about`), and its `result` in words."
        ),
        described(
            "connection.identify", "Say Who Is Asking", "always",
            "Gives the token this program was started with (`DRIFT_TOKEN`), so that drift knows which feature it is and what it is allowed.",
            [param("token", "string", true, "The token.")],
            gives: "`{name, permissions}`: who drift takes the program to be, and what it is allowed. Refused `bad_token`."
        ),
        described(
            "events.subscribe", "Ask to Be Told", "read",
            "Says what this connection is to be told of in place of what it asked before: "
                + "any of `doc.opened`, `doc.saved`, `doc.closed`, `caret.moved`.",
            [param("events", "array", true, "The events' names. `[]` is none.")],
            gives: "`{events}`: what it will be told of."
        ),
        described(
            "feature.register", "Add a Feature", "always",
            "Adds a feature with its commands and panels, or says again what one this program added is.",
            [
                param("id", "string", true, "The feature's name: small letters, digits, `-` and `_`, starting with a letter."),
                param("title", "string", false, "What a person reads."),
                param("commands", "array", false, "Its commands, each an `id` that starts with the feature's, a `title`, and if wanted a `key`."),
                param(
                    "panels", "array", false,
                    "Its panels, each an `id` that starts with the feature's, a `title`, and a `kind`: "
                        + "`list`, `text`, `tree`, `table`, or `form`."
                ),
            ],
            gives: "`{feature, commands, panels, settings}`: its name, how many of each it has, and its settings. "
                + "Refused `feature_taken` if another program has the name."
        ),
        described(
            "feature.unregister", "Take a Feature Away", "always", "Takes away a feature this program added.",
            [param("id", "string", true, "The feature's name.")],
            gives: "`{}`. Refused `no_such_feature`, or `not_yours`."
        ),
        described(
            "panel.set", "Set a Panel", "always", "Says what one of this program's panels shows.",
            [
                param("panel", "string", true, "The panel, by its id."),
                param("items", "array", false, "For a list or a tree: its rows, each a `title`, and if wanted a `detail`, an `id`, and for a tree `children`."),
                param("text", "string", false, "For a text: the text."),
                param("columns", "array", false, "For a table: the name of each column."),
                param("rows", "array", false, "For a table: its rows, each its `cells` and if wanted an `id`."),
                param("fields", "array", false, "For a form: its fields, each an `id`, and if wanted a `label`, a `kind`, a `value`, and `options`."),
                param("submit", "string", false, "For a form: what its button says."),
            ],
            gives: "`{}`. Refused `no_such_panel`, or `not_yours`."
        ),
        described(
            "panel.show", "Show a Panel", "always",
            "Puts a panel down the side of the window in front. The keyboard stays where it was.",
            [param("panel", "string", true, "The panel, by its id.")], gives: "`{}`. Refused `no_such_panel`."
        ),
        described(
            "status.set", "Set a Status Item", "always",
            "Says what one of this program's features reads in the status line. Empty text takes it away.",
            [
                param("feature", "string", true, "The feature, by its name."),
                param("text", "string", true, "What it reads: one line."),
            ],
            gives: "`{}`. Refused `no_such_feature`, or `not_yours`."
        ),
        described(
            "marks.set", "Set Marks", "always",
            "Makes the marks of one of this program's features in a document the ones given, in place of those it had there.",
            [
                param("feature", "string", true, "The feature, by its name."),
                param("doc", "number", true, "The document, by its number."),
                param("marks", "array", false, "The marks, each a `line` from 0, and if wanted a `note` and a `color`. None when left out."),
            ],
            gives: "`{marks}`: how many it has there now. Refused `no_such_feature`, or `not_yours`."
        ),
    ]
}
