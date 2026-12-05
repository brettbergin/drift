import Foundation

// Languages and colors: telling the engine where the language packs
// are, putting a document in a language, and `theme.toml`, which gives
// a role a color other than the one the Ghostty theme gives it.

/// What the engine found when it was told where the packs are.
public struct SyntaxSetup: Decodable, Equatable, Sendable {
    /// The name of every pack that could be read.
    public let packs: [String]
    /// What was wrong with any that could not.
    public let problems: [String]
}

/// A language as a list offers it.
public struct LanguageInfo: Decodable, Equatable, Sendable {
    /// The pack's name: what `setLanguage` takes.
    public let name: String
    /// What a person calls it.
    public let title: String

    public init(name: String, title: String) {
        self.name = name
        self.title = title
    }
}

/// A language and every name it answers to.
public struct LanguageNames: Decodable, Equatable, Sendable {
    /// The pack's name.
    public let name: String
    /// What a fence, or a language inside another, can call it: its
    /// own name, its aliases, what a modeline says, its extensions.
    /// Empty from an engine that does not say.
    public let names: [String]

    public init(name: String, names: [String]) {
        self.name = name
        self.names = names
    }

    private enum CodingKeys: String, CodingKey {
        case name, names
    }

    public init(from decoder: any Decoder) throws {
        let container = try decoder.container(keyedBy: CodingKeys.self)
        name = try container.decode(String.self, forKey: .name)
        names = try container.decodeIfPresent([String].self, forKey: .names) ?? []
    }
}

extension EngineSession {
    private struct Folders: Encodable {
        var packs: String
        var grammars: String
    }

    private struct Roles: Decodable {
        var roles: [String]
    }

    private struct Languages: Decodable {
        var languages: [LanguageInfo]
    }

    private struct Named: Decodable {
        var languages: [LanguageNames]
    }

    private struct Problems: Decodable {
        var problems: [String]
    }

    /// Tells the engine where the language packs and their built
    /// grammars are. Until it is told, every file gets the colors any
    /// text has. Documents already open get their languages.
    @discardableResult
    public func configureSyntax(packs: URL, grammars: URL) throws(EngineError) -> SyntaxSetup {
        try run(.syntaxConfigure, Folders(packs: packs.path, grammars: grammars.path))
    }

    /// The engine's name for each role, by number. `SyntaxRole` is the
    /// same list; a test holds the two together.
    public func syntaxRoles() throws(EngineError) -> [String] {
        try run(.syntaxRoles, as: Roles.self).roles
    }

    /// Every language there is a pack for.
    public func languages() throws(EngineError) -> [LanguageInfo] {
        try run(.syntaxLanguages, as: Languages.self).languages
    }

    /// Every language there is a pack for, with the names each answers
    /// to, in the order `languages` gives them.
    public func languageNames() throws(EngineError) -> [LanguageNames] {
        try run(.syntaxLanguages, as: Named.self).languages
    }

    /// What has gone wrong loading languages since this was last asked:
    /// a grammar that was not built, a query that does not compile.
    public func syntaxProblems() throws(EngineError) -> [String] {
        try run(.syntaxProblems, as: Problems.self).problems
    }
}

extension EditorDocument {
    private struct Language: Encodable {
        var doc: DocumentID
        var view: ViewID
        var language: String?
    }

    private struct Waited: Decodable {
        var pending: Bool
    }

    /// Puts the document in the language pack called `name`, whatever
    /// its file is called. Nil goes back to what the file's name and
    /// first lines say.
    @discardableResult
    public func setLanguage(_ name: String?) throws(EngineError) -> DocumentInfo {
        try session.run(.docSetLanguage, Language(doc: id, view: view, language: name))
    }

    /// Does not return until the document is parsed. A window has no
    /// need of this: a viewport says when more colors are coming, and
    /// the window asks again. For tests and measurements.
    public func finishParsing() throws(EngineError) {
        let _: Waited = try session.run(.syntaxWait, Language(doc: id, view: view, language: nil))
    }
}

/// What `~/.config/drift/theme.toml` says: colors for roles, over the
/// ones the Ghostty theme gives them, and which roles are slanted.
///
///     [syntax]
///     keyword = "#ff79c6"     # a color
///     comment = 8             # one of the terminal's sixteen
///     string = "foreground"
///
///     [italic]
///     parameter = false       # upright
///     comment = true          # slanted
///
/// A mistake is reported with its line and changes nothing else.
/// docs/theme.md lists the roles, and a test holds it to `SyntaxRole`.
public struct ThemeOverrides: Equatable, Sendable {
    public struct Diagnostic: Equatable, Sendable {
        /// The line of the theme file.
        public var line: Int
        public var message: String

        public init(line: Int, message: String) {
            self.line = line
            self.message = message
        }
    }

    /// Where each role named in the file takes its color from.
    public var syntax: [SyntaxRole: ColorSource] = [:]

    /// Whether each role named under `[italic]` is slanted.
    public var italic: [SyntaxRole: Bool] = [:]

    /// Whether `role` is drawn slanted: what the file says, or failing
    /// that what the role is by itself.
    public func isItalic(_ role: SyntaxRole) -> Bool {
        italic[role] ?? role.isItalic
    }

    /// What is wrong with the file, in the order of its lines.
    public private(set) var diagnostics: [Diagnostic] = []

    /// No file: every role as the theme has it.
    public init() {}

    /// What `file` says. Nil is no file.
    public init(file: TOMLDocument?) {
        guard let file else { return }
        var problems = file.diagnostics.map { Diagnostic(line: $0.line, message: $0.message) }
        for entry in file.entries {
            let slant = entry.path.hasPrefix("italic.")
            guard slant || entry.path.hasPrefix("syntax.") else {
                problems.append(Diagnostic(line: entry.line, message: "there is nothing named \(entry.path) to set"))
                continue
            }
            let name = String(entry.path.dropFirst((slant ? "italic." : "syntax.").count))
            guard let role = SyntaxRole(rawValue: name) else {
                problems.append(Diagnostic(line: entry.line, message: "there is no role named \(name)"))
                continue
            }
            if slant {
                if case let .boolean(whether) = entry.value {
                    italic[role] = whether
                } else {
                    problems.append(Diagnostic(line: entry.line, message: "\(entry.path) is true or false"))
                }
                continue
            }
            guard let source = Self.source(entry.value) else {
                problems.append(Diagnostic(
                    line: entry.line,
                    message: "\(entry.path) is a color (\"#rrggbb\"), a number from 0 to 15, \"foreground\", or \"background\""
                ))
                continue
            }
            syntax[role] = source
        }
        diagnostics = problems.sorted { $0.line < $1.line }
    }

    private static func source(_ value: TOMLValue) -> ColorSource? {
        switch value {
        case .integer(let index) where (0...15).contains(index): .palette(Int(index))
        case .string("foreground"): .foreground
        case .string("background"): .background
        case .string(let text) where text.hasPrefix("#"): RGBColor(hex: text).map { .fixed($0) }
        default: nil
        }
    }
}

extension ThemeColors {
    /// The color of `role`: what `overrides` gives it, or failing that
    /// what the theme does. A parameter given no color of its own has
    /// the one a variable was given.
    public func color(for role: SyntaxRole, overrides: ThemeOverrides) -> RGBColor {
        if role == .parameter, overrides.syntax[.parameter] == nil {
            return color(for: .variable, overrides: overrides)
        }
        return color(overrides.syntax[role] ?? role.source)
    }
}

extension DriftConfigLocation {
    /// The theme file: colors for roles, over the Ghostty theme's.
    public var theme: URL { directory.appendingPathComponent("theme.toml") }

    /// The theme file, read. Nil if there is none or it cannot be read
    /// as text.
    public func readTheme() -> TOMLDocument? {
        guard let data = try? Data(contentsOf: theme), let text = String(data: data, encoding: .utf8) else { return nil }
        return TOMLDocument.parse(text)
    }
}

/// A stretch of text, in UTF-16 units, and the role its language gives
/// it.
public struct SyntaxStretch: Equatable, Sendable {
    public var range: Range<Int>
    public var role: SyntaxRole

    public init(range: Range<Int>, role: SyntaxRole) {
        self.range = range
        self.role = role
    }
}

extension EngineSession {
    /// What each stretch of `text` is in the language pack called
    /// `language`: how a block of code a server wrote is colored. The
    /// text is put in a document of its own for as long as this takes,
    /// which is no file. Nothing is colored in a language no pack is.
    public func syntaxRoles(of text: String, as language: String) throws(EngineError) -> [SyntaxStretch] {
        let document = try EditorDocument.untitled(in: self, text: text)
        defer { try? document.close() }
        do {
            try document.setLanguage(language)
        } catch {
            return []
        }
        return try roles(of: text, in: document)
    }

    /// What each stretch of `text` is in the language a file called
    /// `name` would be in: how lines of a file are colored where the
    /// file itself is not what is shown. Nothing is colored if no pack
    /// is that file's.
    public func syntaxRoles(of text: String, like name: String) throws(EngineError) -> [SyntaxStretch] {
        guard !text.isEmpty else { return [] }
        let document = try EditorDocument.untitled(in: self, text: text, like: name)
        defer { try? document.close() }
        return try roles(of: text, in: document)
    }

    /// The roles of `document`, which holds `text`, once it is parsed.
    private func roles(of text: String, in document: EditorDocument) throws(EngineError) -> [SyntaxStretch] {
        try document.finishParsing()
        let lines = text.components(separatedBy: "\n")
        // Where each line starts in the whole, in UTF-16 units.
        var starts: [Int] = []
        var offset = 0
        for line in lines {
            starts.append(offset)
            offset += line.utf16.count + 1
        }
        return withViewport(view: document.view, firstLine: 0, count: UInt32(lines.count)) { viewport in
            var stretches: [SyntaxStretch] = []
            for index in 0..<Int(viewport.line_count) {
                let line = viewport.lines[index]
                guard starts.indices.contains(Int(line.number)) else { continue }
                let start = starts[Int(line.number)]
                for style in UnsafeBufferPointer(start: line.styles, count: Int(line.style_count)) {
                    guard style.end > style.start, let role = SyntaxRole(number: Int(style.role)), role != .plain else {
                        continue
                    }
                    stretches.append(SyntaxStretch(range: (start + Int(style.start))..<(start + Int(style.end)), role: role))
                }
            }
            return stretches
        } ?? []
    }
}
