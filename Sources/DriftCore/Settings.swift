import Foundation

/// drift's own settings: what the person set, over what drift does when
/// they set nothing. They are read as the text of `config.toml`: the
/// settings database's, written out as that file (`KeptSettings`), or
/// without a database the file in drift's settings folder.
///
///     [editor]
///     soft_wrap = true
///
/// The look is here too, under `[appearance]`; keys are not
/// (`keys.toml`), nor the colors of syntax roles (`theme.toml`). A table for a language server
/// (`[servers.<name>]`) is not one of the settings listed in `all`: it
/// holds how to start the server and the server's own settings, which
/// the engine reads. A mistake in the file is reported with its
/// line and changes nothing else.
///
/// Adding a setting: a property, a line in `all`, a case in
/// `init(file:)`, and a row in docs/config.md, which a test holds to
/// `all`.
public struct Settings: Equatable, Sendable {
    public enum AIProvider: String, CaseIterable, Sendable {
        case copilot, anthropic, openai, local

        public var title: String {
            switch self {
            case .copilot: "GitHub Copilot"
            case .anthropic: "Anthropic"
            case .openai: "OpenAI"
            case .local: "Local"
            }
        }
    }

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
        Setting(name: "ai.provider", summary: "the provider used by Ask Drift", standard: "\"copilot\""),
        Setting(name: "ai.local_port", summary: "the local model server port", standard: "1234"),
        Setting(name: "updates.check", summary: "whether drift asks for a newer release by itself", standard: "true"),
        Setting(name: "languages.servers", summary: "whether drift starts the language servers its packs name", standard: "true"),
        Setting(
            name: "languages.get_servers", summary: "whether drift gets a server it ships with when the server is not installed",
            standard: "true"
        ),
        Setting(name: "control.socket", summary: "whether drift listens on its socket for programs that drive it", standard: "true"),
        Setting(
            name: "control.require_token", summary: "whether a program must give a token before the socket listens to it", standard: "false"
        ),
        Setting(name: "git.enabled", summary: "whether drift asks git how a folder's repository stands", standard: "true"),
        Setting(name: "updates.interval_minutes", summary: "how many minutes pass between the times drift asks for a newer release", standard: "60"),
        Setting(name: "appearance.theme_dark", summary: "the theme drift is shown in when the Mac is in dark mode", standard: "\"Drift Dark\""),
        Setting(name: "appearance.theme_light", summary: "the theme drift is shown in when the Mac is in light mode", standard: "\"Drift Dark\""),
        Setting(name: "appearance.font_family", summary: "the font text is drawn in", standard: "\"JetBrainsMono NF\""),
        Setting(name: "appearance.font_size", summary: "the size of the text, in points", standard: "14"),
        Setting(name: "appearance.line_height", summary: "how much taller than the font's own a line is, in percent", standard: "10"),
        Setting(name: "appearance.padding_x", summary: "the space left and right of a pane's text, in points", standard: "12"),
        Setting(name: "appearance.padding_y", summary: "the space above and below a pane's text, in points", standard: "10"),
        Setting(name: "appearance.background_opacity", summary: "how opaque a window's background is, from 0 to 1", standard: "0.92"),
        Setting(name: "appearance.cursor", summary: "the cursor's shape", standard: "\"bar\""),
        Setting(
            name: "appearance.unfocused_pane_opacity", summary: "how opaque a pane without the keyboard is, from 0.15 to 1",
            standard: "0.7"
        ),
        Setting(name: "appearance.divider_color", summary: "the color of the line between panes", standard: "\"\""),
        Setting(name: "flow.auto_look", summary: "whether flow looks again by itself when the folder changes", standard: "true"),
        Setting(name: "flow.group_by", summary: "how a window's list of flows is grouped at first", standard: "\"kind\""),
    ]

    /// How often drift may be told to ask for a release, in minutes:
    /// from every five minutes to once a week.
    public static let updateIntervals: ClosedRange<Int> = 5...10080

    /// `editor.soft_wrap`: whether a window you open wraps lines too
    /// long for its panes.
    public var softWrap = false

    public var aiProvider: AIProvider = .copilot
    public var localPort = 1234

    /// `updates.check`: whether drift asks its feed for a newer release
    /// by itself, at launch and once an hour. Check for Updates still asks
    /// when this is off.
    public var checksForUpdates = true

    /// `languages.servers`: whether drift starts the language servers
    /// its packs name, for the files of a folder a window is on.
    public var languageServers = true

    /// `languages.get_servers`: whether drift gets a server it ships
    /// with (`ServerSupply`) when one of a file's language is found
    /// nowhere.
    public var getsServers = true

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

    /// `updates.interval_minutes`: how long drift waits between the
    /// times it asks for a newer release by itself.
    public var updateIntervalMinutes = 60

    /// `appearance.theme_dark` and `appearance.theme_light`: the theme
    /// for each mode of the Mac, by name (Themes.swift).
    public var themeDark = Themes.standard
    public var themeLight = Themes.standard
    /// `appearance.font_family`: the font, most preferred first. The
    /// file gives one name, or a list of them.
    public var fontFamilies = ["JetBrainsMono NF"]
    /// `appearance.font_size`, in points.
    public var fontSize: Double = 14
    /// `appearance.line_height`: percent on top of the font's own.
    public var lineHeight: Double = 10
    /// `appearance.padding_x` and `appearance.padding_y`, in points.
    public var paddingX = 12
    public var paddingY = 10
    /// `appearance.background_opacity`, from 0 to 1.
    public var backgroundOpacity = 0.92
    /// `appearance.cursor`.
    public var cursor = Appearance.CursorStyle.bar
    /// `appearance.unfocused_pane_opacity`, from 0.15 to 1.
    public var unfocusedPaneOpacity = 0.7
    /// `appearance.divider_color`; nil (`""`) is a line that suits the
    /// theme.
    public var dividerColor: RGBColor?
    /// `flow.auto_look`: whether a look for flows that has been made
    /// is made again by itself when the folder's files or its rules
    /// change. Off, the list stays as it was until Find Flows.
    public var flowAutoLook = true
    /// `flow.group_by`: how a window's list of flows is grouped when
    /// it opens. The list's own Group By still changes one window.
    public var flowGroupBy = FlowGrouping.kind

    /// The look these settings ask for, with each theme's colors as
    /// `themes` gives them for its name. A theme there is none of is
    /// left out, and the look then has drift's own colors.
    public func appearance(themes: (String) -> ThemeColors?) -> Appearance {
        var appearance = Appearance(
            fontFamilies: fontFamilies,
            fontSize: fontSize,
            cellHeightAdjustment: .percent(lineHeight),
            backgroundOpacity: backgroundOpacity,
            windowPadding: .init(left: paddingX, right: paddingX, top: paddingY, bottom: paddingY),
            cursorStyle: cursor,
            light: themes(themeLight),
            dark: themes(themeDark)
        )
        appearance.unfocusedSplitOpacity = unfocusedPaneOpacity
        appearance.splitDividerColor = dividerColor
        return appearance
    }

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
            case "ai.provider":
                if case let .string(id) = entry.value, let provider = AIProvider(rawValue: id) {
                    aiProvider = provider
                } else {
                    problems.append(Diagnostic(line: entry.line, message: "ai.provider must be copilot, anthropic, openai or local"))
                }
            case "ai.local_port":
                if let value = Self.number(entry.value), let port = Int(exactly: value), (1...65535).contains(port) {
                    localPort = port
                } else {
                    problems.append(Diagnostic(line: entry.line, message: "ai.local_port must be a whole number from 1 to 65535"))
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
            case "languages.get_servers":
                if case let .boolean(value) = entry.value {
                    getsServers = value
                } else {
                    problems.append(Diagnostic(
                        line: entry.line, message: "languages.get_servers is true or false, without quotes"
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
            case "updates.interval_minutes":
                if let value = Self.number(entry.value), value == value.rounded(),
                   Self.updateIntervals.contains(Int(value)) {
                    updateIntervalMinutes = Int(value)
                } else {
                    problems.append(Diagnostic(
                        line: entry.line,
                        message: "updates.interval_minutes is a whole number from \(Self.updateIntervals.lowerBound) to \(Self.updateIntervals.upperBound)"
                    ))
                }
            case "appearance.theme_dark", "appearance.theme_light":
                if case let .string(name) = entry.value, !name.isEmpty {
                    if entry.path == "appearance.theme_dark" { themeDark = name } else { themeLight = name }
                } else {
                    problems.append(Diagnostic(line: entry.line, message: "\(entry.path) is a theme's name, in quotes"))
                }
            case "appearance.font_family":
                switch entry.value {
                case let .string(name):
                    fontFamilies = name.isEmpty ? [] : [name]
                case let .array(values) where values.allSatisfy({ if case .string = $0 { true } else { false } }):
                    fontFamilies = values.compactMap { if case let .string(name) = $0, !name.isEmpty { name } else { nil } }
                default:
                    problems.append(Diagnostic(
                        line: entry.line, message: "appearance.font_family is a font's name in quotes, or a list of them"
                    ))
                }
            case "appearance.font_size":
                if let value = Self.number(entry.value), (FontSize.smallest...FontSize.largest).contains(value) {
                    fontSize = value
                } else {
                    problems.append(Diagnostic(
                        line: entry.line,
                        message: "appearance.font_size is a number from \(Int(FontSize.smallest)) to \(Int(FontSize.largest))"
                    ))
                }
            case "appearance.line_height":
                if let value = Self.number(entry.value), (-50...300).contains(value) {
                    lineHeight = value
                } else {
                    problems.append(Diagnostic(line: entry.line, message: "appearance.line_height is a number from -50 to 300"))
                }
            case "appearance.padding_x", "appearance.padding_y":
                if case let .integer(value) = entry.value, (0...200).contains(value) {
                    if entry.path == "appearance.padding_x" { paddingX = Int(value) } else { paddingY = Int(value) }
                } else {
                    problems.append(Diagnostic(line: entry.line, message: "\(entry.path) is a whole number from 0 to 200"))
                }
            case "appearance.background_opacity":
                if let value = Self.number(entry.value), (0...1).contains(value) {
                    backgroundOpacity = value
                } else {
                    problems.append(Diagnostic(line: entry.line, message: "appearance.background_opacity is a number from 0 to 1"))
                }
            case "appearance.cursor":
                if case let .string(name) = entry.value, let style = Appearance.CursorStyle(rawValue: name) {
                    cursor = style
                } else {
                    let names = Appearance.CursorStyle.allCases.map { "\"\($0.rawValue)\"" }.joined(separator: ", ")
                    problems.append(Diagnostic(line: entry.line, message: "appearance.cursor is one of \(names)"))
                }
            case "appearance.unfocused_pane_opacity":
                if let value = Self.number(entry.value), (0.15...1).contains(value) {
                    unfocusedPaneOpacity = value
                } else {
                    problems.append(Diagnostic(
                        line: entry.line, message: "appearance.unfocused_pane_opacity is a number from 0.15 to 1"
                    ))
                }
            case "appearance.divider_color":
                if case .string("") = entry.value {
                    dividerColor = nil
                } else if case let .string(text) = entry.value, let color = RGBColor(hex: text) {
                    dividerColor = color
                } else {
                    problems.append(Diagnostic(
                        line: entry.line, message: "appearance.divider_color is a color in quotes, as in \"#585b70\", or \"\""
                    ))
                }
            case "flow.auto_look":
                if case let .boolean(value) = entry.value {
                    flowAutoLook = value
                } else {
                    problems.append(Diagnostic(line: entry.line, message: "flow.auto_look is true or false, without quotes"))
                }
            case "flow.group_by":
                if case let .string(name) = entry.value, let grouping = FlowGrouping(rawValue: name) {
                    flowGroupBy = grouping
                } else {
                    let names = FlowGrouping.allCases.map { "\"\($0.rawValue)\"" }.joined(separator: ", ")
                    problems.append(Diagnostic(line: entry.line, message: "flow.group_by is one of \(names)"))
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

extension Settings {
    /// A number of the file, whole or not.
    fileprivate static func number(_ value: TOMLValue) -> Double? {
        switch value {
        case let .integer(number): Double(number)
        case let .float(number) where number.isFinite: number
        default: nil
        }
    }
}

extension Settings.Setting {
    /// Its standard value, as a value.
    public var standardValue: TOMLValue {
        TOMLValue.read(standard) ?? .string(standard)
    }
}

extension DriftConfigLocation {
    /// The settings file.
    public var config: URL { directory.appendingPathComponent("config.toml") }

    /// The settings file, read: from the database when there is one.
    /// Nil if there is no file or it cannot be read as text.
    public func readConfig() -> TOMLDocument? {
        text(of: .config).map(TOMLDocument.parse)
    }
}
