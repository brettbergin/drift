import CDrift
import Foundation
import Testing
@testable import DriftCore

/// The repository's language packs and the grammars `make grammars`
/// built from them.
enum Packs {
    static let root = URL(fileURLWithPath: #filePath)
        .deletingLastPathComponent().deletingLastPathComponent().deletingLastPathComponent()
    static let packs = root.appendingPathComponent("packs")
    static let grammars = root.appendingPathComponent("build/grammars")

    /// A session that knows the packs.
    static func session() throws -> EngineSession {
        let session = try EngineSession()
        let setup = try session.configureSyntax(packs: packs, grammars: grammars)
        #expect(setup.problems == [])
        #expect(setup.packs.contains("python"))
        return session
    }
}

/// A colored stretch of a line, as a test reads it.
struct Painted: Equatable, CustomStringConvertible {
    var start: Int
    var end: Int
    var role: SyntaxRole

    init(_ start: Int, _ end: Int, _ role: SyntaxRole) {
        self.start = start
        self.end = end
        self.role = role
    }

    var description: String { "\(start)..<\(end) \(role.rawValue)" }
}

extension EditorDocument {
    /// The colored stretches of line `line`.
    func painted(line: UInt64 = 0) -> [Painted] {
        session.withViewport(view: view, firstLine: line, count: 1) { viewport -> [Painted] in
            guard viewport.line_count > 0 else { return [] }
            let styles = UnsafeBufferPointer(start: viewport.lines[0].styles, count: Int(viewport.lines[0].style_count))
            return styles.map { Painted(Int($0.start), Int($0.end), SyntaxRole(number: Int($0.role)) ?? .plain) }
        } ?? []
    }
}

@Suite("Syntax")
struct SyntaxTests {
    @Test("The shell's roles are the engine's, in the same order")
    func roles() throws {
        #expect(try EngineSession().syntaxRoles() == SyntaxRole.allCases.map(\.rawValue))
        for (number, role) in SyntaxRole.allCases.enumerated() {
            #expect(role.number == number)
            #expect(SyntaxRole(number: number) == role)
        }
        #expect(SyntaxRole(number: SyntaxRole.allCases.count) == nil)
        #expect(SyntaxRole(number: -1) == nil)
    }

    @Test("The engine is told where the packs are, and says which it found")
    func configure() throws {
        let session = try EngineSession()
        let setup = try session.configureSyntax(packs: Packs.packs, grammars: Packs.grammars)
        #expect(setup.packs.contains("python"))
        #expect(setup.problems == [])
        #expect(try session.languages().contains(LanguageInfo(name: "python", title: "Python")))
    }

    @Test("The engine distinguishes C headers from C++ names and aliases")
    func languageNames() throws {
        let session = try Packs.session()
        let names = try session.languageNames()
        #expect(names.map(\.name) == (try session.languages().map(\.name)))
        let c = try #require(names.first { $0.name == "c" })
        #expect(c.names.contains("c"))
        #expect(c.names.contains("h"))
        #expect(HoverText.pack(forFence: "h", among: names) == "c")
        let cpp = try #require(names.first { $0.name == "cpp" })
        for name in ["cpp", "c++", "cc", "cxx", "hpp"] {
            #expect(cpp.names.contains(name))
            #expect(!c.names.contains(name))
            #expect(HoverText.pack(forFence: name, among: names) == "cpp")
        }
        #expect(HoverText.pack(forFence: "golang", among: names) == "go")
    }

    @Test("A document in a language comes with its colors")
    func colors() throws {
        let session = try Packs.session()
        let document = try EditorDocument.untitled(in: session, text: "import os # x\n")
        #expect(try document.info().language == nil)
        #expect(document.painted() == [Painted(10, 13, .comment)], "the colors any text has")

        let info = try document.setLanguage("python")
        #expect(info.language == "python")
        #expect(info.languageTitle == "Python")
        #expect(document.painted() == [Painted(0, 6, .keyword), Painted(7, 9, .variable), Painted(10, 13, .comment)])

        #expect(try document.setLanguage(nil).language == nil)
        #expect(document.painted() == [Painted(10, 13, .comment)])
    }

    @Test("A file is in the language its name says")
    func detected() throws {
        let session = try Packs.session()
        let folder = FileManager.default.temporaryDirectory.appendingPathComponent("drift-syntax-\(UUID().uuidString)")
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        defer { try? FileManager.default.removeItem(at: folder) }
        let file = folder.appendingPathComponent("tool.py")
        try Data("x = 1\n".utf8).write(to: file)
        let document = try EditorDocument.open(path: file.path, in: session)
        #expect(try document.info().language == "python")
        #expect(document.painted() == [Painted(0, 1, .variable), Painted(2, 3, .operator), Painted(4, 5, .number)])
    }

    @Test("A language nobody has is refused")
    func unknownLanguage() throws {
        let document = try EditorDocument.untitled(in: try Packs.session())
        #expect(throws: EngineError.command(code: "no_such_language", message: "there is no language pack named \"klingon\"")) {
            try document.setLanguage("klingon")
        }
    }

    @Test("What goes wrong loading a language is said once")
    func problems() throws {
        let session = try EngineSession()
        try session.configureSyntax(packs: Packs.packs, grammars: Packs.root.appendingPathComponent("build/no-grammars-here"))
        let document = try EditorDocument.untitled(in: session, text: "x = 1\n")
        try document.setLanguage("python")
        let problems = try session.syntaxProblems()
        #expect(problems.count == 1)
        #expect(problems.first?.hasPrefix("python: its grammar is not built") == true)
        #expect(try session.syntaxProblems() == [])
    }

    @Test("Parsing can be waited for")
    func waiting() throws {
        let session = try Packs.session()
        let document = try EditorDocument.untitled(in: session, text: String(repeating: "import os\n", count: 60000))
        try document.setLanguage("python")
        try document.finishParsing()
        let pending = session.withViewport(view: document.view, firstLine: 0, count: 1) { $0.pending }
        #expect(pending == false)
        #expect(document.painted() == [Painted(0, 6, .keyword), Painted(7, 9, .variable)])
    }
}

@Suite("theme.toml")
struct ThemeOverridesTests {
    private func overrides(_ text: String) -> ThemeOverrides {
        ThemeOverrides(file: TOMLDocument.parse(text))
    }

    private let mocha = ThemeColors(
        background: RGBColor(hex: "#1e1e2e")!, foreground: RGBColor(hex: "#cdd6f4")!,
        palette: [
            "#45475a", "#f38ba8", "#a6e3a1", "#f9e2af", "#89b4fa", "#f5c2e7", "#94e2d5", "#a6adc8",
            "#585b70", "#f37799", "#89d88b", "#ebd391", "#74a8fc", "#f2aede", "#6bd7ca", "#bac2de",
        ].map { RGBColor(hex: $0)! }
    )

    @Test("With no file, every role has the color the theme gives it")
    func none() {
        let overrides = ThemeOverrides(file: nil)
        #expect(overrides.syntax.isEmpty)
        #expect(overrides.diagnostics.isEmpty)
        for role in SyntaxRole.allCases {
            #expect(mocha.color(for: role, overrides: overrides) == mocha.color(for: role))
        }
        #expect(ThemeOverrides() == overrides)
    }

    @Test("A role can be given a color, one of the terminal's sixteen, or the foreground")
    func roles() {
        let overrides = overrides("""
        [syntax]
        keyword = "#ff0000"
        comment = 2
        string = "foreground"
        function = "background"
        """)
        #expect(overrides.diagnostics.isEmpty)
        #expect(mocha.color(for: .keyword, overrides: overrides) == RGBColor(hex: "#ff0000"))
        #expect(mocha.color(for: .comment, overrides: overrides) == mocha.palette[2])
        #expect(mocha.color(for: .string, overrides: overrides) == mocha.foreground)
        #expect(mocha.color(for: .function, overrides: overrides) == mocha.background)
        #expect(mocha.color(for: .type, overrides: overrides) == mocha.color(for: .type), "the rest are as they were")
        #expect(overrides != ThemeOverrides())
    }

    @Test("A mistake is reported with its line and changes nothing else")
    func mistakes() {
        let overrides = overrides("""
        [syntax]
        keyword = "#ff0000"
        keywrd = "#00ff00"
        comment = "blueish"
        string = 16
        number = true
        [chrome]
        focus = "#ffffff"
        """)
        #expect(overrides.diagnostics == [
            ThemeOverrides.Diagnostic(line: 3, message: "there is no role named keywrd"),
            ThemeOverrides.Diagnostic(line: 4, message: "syntax.comment is a color (\"#rrggbb\"), a number from 0 to 15, \"foreground\", or \"background\""),
            ThemeOverrides.Diagnostic(line: 5, message: "syntax.string is a color (\"#rrggbb\"), a number from 0 to 15, \"foreground\", or \"background\""),
            ThemeOverrides.Diagnostic(line: 6, message: "syntax.number is a color (\"#rrggbb\"), a number from 0 to 15, \"foreground\", or \"background\""),
            ThemeOverrides.Diagnostic(line: 8, message: "there is nothing named chrome.focus to set"),
        ])
        #expect(mocha.color(for: .keyword, overrides: overrides) == RGBColor(hex: "#ff0000"))
        #expect(mocha.color(for: .comment, overrides: overrides) == mocha.color(for: .comment))
    }

    @Test("A parameter is the color of a variable, whatever that has been made, unless it is given its own")
    func parameterColor() {
        #expect(mocha.color(for: .parameter, overrides: ThemeOverrides()) == mocha.foreground)
        let variable = overrides("[syntax]\nvariable = \"#00ff00\"\n")
        #expect(variable.diagnostics.isEmpty)
        #expect(mocha.color(for: .parameter, overrides: variable) == RGBColor(hex: "#00ff00"))
        let both = overrides("[syntax]\nvariable = \"#00ff00\"\nparameter = 3\n")
        #expect(both.diagnostics.isEmpty)
        #expect(mocha.color(for: .parameter, overrides: both) == mocha.palette[3])
        #expect(mocha.color(for: .variable, overrides: both) == RGBColor(hex: "#00ff00"))
    }

    @Test("Which roles are slanted can be said too")
    func slant() {
        let none = ThemeOverrides()
        #expect(none.isItalic(.parameter) && none.isItalic(.emphasis))
        #expect(!none.isItalic(.comment))
        let said = overrides("""
        [italic]
        parameter = false
        comment = true
        keyword = "yes"
        nonsense = true
        """)
        #expect(!said.isItalic(.parameter), "a parameter upright")
        #expect(said.isItalic(.comment), "and comments slanted")
        #expect(said.isItalic(.emphasis), "the rest as they were")
        #expect(!said.isItalic(.keyword))
        #expect(said.diagnostics == [
            ThemeOverrides.Diagnostic(line: 4, message: "italic.keyword is true or false"),
            ThemeOverrides.Diagnostic(line: 5, message: "there is no role named nonsense"),
        ])
        #expect(said != none)
    }

    @Test("docs/theme.md lists every role, and no others")
    func documented() throws {
        let text = try String(contentsOf: Packs.root.appendingPathComponent("docs/theme.md"), encoding: .utf8)
        let listed = text.split(separator: "\n").compactMap { line -> String? in
            guard line.hasPrefix("| `") else { return nil }
            return line.dropFirst(3).split(separator: "`").first.map(String.init)
        }
        #expect(listed == SyntaxRole.allCases.map(\.rawValue))
    }

    @Test("The file is theme.toml, beside the other two")
    func location() {
        let location = DriftConfigLocation.locate(environment: ["DRIFT_CONFIG_DIR": "/tmp/drift-config"], homeDirectory: URL(fileURLWithPath: "/Users/x"))
        #expect(location.theme.path == "/tmp/drift-config/theme.toml")
    }

    @Test("Text of no document is colored as a pack's language, line by line, by where it is in the whole")
    func colorsOfText() throws {
        let session = try Packs.session()
        let stretches = try session.syntaxRoles(of: "def f(x):\n    return \"s\"\n", as: "python")
        #expect(stretches.contains(SyntaxStretch(range: 0..<3, role: .keyword)), "\(stretches)")
        // On the second line, counted from the start of the first.
        #expect(stretches.contains(SyntaxStretch(range: 14..<20, role: .keyword)), "\(stretches)")
        #expect(stretches.contains(SyntaxStretch(range: 21..<24, role: .string)), "\(stretches)")
        // A language no pack is: nothing is colored.
        #expect(try session.syntaxRoles(of: "int x;", as: "no-such-pack").isEmpty)
    }
}
