import Foundation

/// drift's own settings: what `~/.config/drift/config.toml` says, over
/// what drift does when the file says nothing.
///
///     [editor]
///     soft_wrap = true
///
/// The look is not here (it comes from the Ghostty config) and neither
/// are keys (`keys.toml`). A table for a language server
/// (`[servers.<name>]`) is not one of the settings listed in `all`: it
/// holds how to start the server and the server's own settings, which
/// the engine reads. A mistake in the file is reported with its
/// line and changes nothing else.
///
/// Adding a setting: a property, a line in `all`, a case in
/// `init(file:)`, and a row in docs/config.md, which a test holds to
/// `all`.
public struct Settings: Equatable, Sendable {
    /// A setting as the file and the documentation name it.
    public struct Setting: Equatable, Sendable {
        /// Its table and key, joined with a dot: `editor.soft_wrap`.
        public let name: String
        /// What it decides, in a few words.
        public let summary: String
        /// Its value when the file is silent, as the file would write it.
        public let standard: String
    }

    public struct Diagnostic: Equatable, Sendable {
        /// The line of the config file.
        public var line: Int
        public var message: String
    }

    /// Every setting there is.
    public static let all: [Setting] = [
        Setting(name: "editor.soft_wrap", summary: "whether a window wraps lines too long for its panes", standard: "false"),
        Setting(name: "updates.check", summary: "whether drift asks for a newer release by itself", standard: "true"),
        Setting(name: "languages.servers", summary: "whether drift starts the language servers its packs name", standard: "true"),
        Setting(name: "control.socket", summary: "whether drift listens on its socket for programs that drive it", standard: "true"),
        Setting(
            name: "control.require_token", summary: "whether a program must give a token before the socket listens to it", standard: "false"
        ),
        Setting(name: "git.enabled", summary: "whether drift asks git how a folder's repository stands", standard: "true"),
    ]

    /// `editor.soft_wrap`: whether a window you open wraps lines too
    /// long for its panes.
    public var softWrap = false

    /// `updates.check`: whether drift asks its feed for a newer release
    /// by itself, at launch and once an hour. Check for Updates still asks
    /// when this is off.
    public var checksForUpdates = true

    /// `languages.servers`: whether drift starts the language servers
    /// its packs name, for the files of a folder a window is on.
    public var languageServers = true

    /// `control.socket`: whether drift listens on its socket for
    /// programs that drive it and add to it (`drift ctl`, features).
    public var controlSocket = true

    /// What the file says of language servers, each line of it by its
    /// whole name: `servers.pyright.settings.python.analysis.typeCheckingMode`.
    /// The engine reads the file for these itself (`lsp.configure`);
    /// they are kept here so that a change to them is a change.
    public private(set) var servers: [String: TOMLValue] = [:]

    /// `control.require_token`: whether a program that connects to the
    /// socket must give a token (`connection.identify`) before anything
    /// else it sends is done.
    public var controlRequiresToken = false

    /// `git.enabled`: whether drift uses git at all: asks how a
    /// folder's repository stands, marks what has changed, and offers
    /// what the Git menu does.
    public var usesGit = true

    /// What is wrong with the file, in the order of its lines.
    public private(set) var diagnostics: [Diagnostic] = []

    /// What drift does with no config file.
    public init() {}

    /// The settings `file` gives, over the standard ones. Nil is no file.
    public init(file: TOMLDocument?) {
        guard let file else { return }
        var problems = file.diagnostics.map { Diagnostic(line: $0.line, message: $0.message) }
        for entry in file.entries {
            switch entry.path {
            case "editor.soft_wrap":
                if case let .boolean(value) = entry.value {
                    softWrap = value
                } else {
                    problems.append(Diagnostic(
                        line: entry.line, message: "editor.soft_wrap is true or false, without quotes"
                    ))
                }
            case "updates.check":
                if case let .boolean(value) = entry.value {
                    checksForUpdates = value
                } else {
                    problems.append(Diagnostic(
                        line: entry.line, message: "updates.check is true or false, without quotes"
                    ))
                }
            case "languages.servers":
                if case let .boolean(value) = entry.value {
                    languageServers = value
                } else {
                    problems.append(Diagnostic(
                        line: entry.line, message: "languages.servers is true or false, without quotes"
                    ))
                }
            case "control.socket":
                if case let .boolean(value) = entry.value {
                    controlSocket = value
                } else {
                    problems.append(Diagnostic(
                        line: entry.line, message: "control.socket is true or false, without quotes"
                    ))
                }
            case "control.require_token":
                if case let .boolean(value) = entry.value {
                    controlRequiresToken = value
                } else {
                    problems.append(Diagnostic(
                        line: entry.line, message: "control.require_token is true or false, without quotes"
                    ))
                }
            case "git.enabled":
                if case let .boolean(value) = entry.value {
                    usesGit = value
                } else {
                    problems.append(Diagnostic(
                        line: entry.line, message: "git.enabled is true or false, without quotes"
                    ))
                }
            case let path where path.hasPrefix("servers."):
                // `servers.<name>.command`, or anything under
                // `servers.<name>.settings`, which is the server's own.
                let parts = path.split(separator: ".", omittingEmptySubsequences: false)
                if parts.count >= 3, parts[2] == "command" && parts.count == 3 || parts[2] == "settings" {
                    servers[path] = entry.value
                } else {
                    problems.append(Diagnostic(
                        line: entry.line, message: "a server has command and settings: there is no \(path)"
                    ))
                }
            case let path where path.hasPrefix("features.") && path.dropFirst("features.".count).contains("."):
                // A feature's own setting (`[features.<id>]`): its
                // feature.toml says what it may be (`FeatureSettings`).
                break
            default:
                problems.append(Diagnostic(line: entry.line, message: "there is no setting named \(entry.path)"))
            }
        }
        diagnostics = problems.sorted { $0.line < $1.line }
    }
}

extension DriftConfigLocation {
    /// The settings file.
    public var config: URL { directory.appendingPathComponent("config.toml") }

    /// The settings file, read. Nil if there is none or it cannot be
    /// read as text.
    public func readConfig() -> TOMLDocument? {
        guard let data = try? Data(contentsOf: config), let text = String(data: data, encoding: .utf8) else { return nil }
        return TOMLDocument.parse(text)
    }
}
