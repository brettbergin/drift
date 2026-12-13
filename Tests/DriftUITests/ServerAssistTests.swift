import AppKit
import DriftCore
import Testing
@testable import DriftUI

/// What a language server says while you read and type, in small
/// panels by the caret: what a name is, how a function is called, and
/// what could be typed next.
///
/// These need the scripted server built: `make engine`.
@MainActor
@Suite("Hover, signatures, and completion")
struct ServerAssistTests {
    /// Lines: 0 `let total = 1`, 1 `print(total)`, 2 empty.
    private let text = "let total = 1\nprint(total)\n"

    private func range(_ line: Int, _ column: Int, _ endLine: Int, _ endColumn: Int) -> String {
        "{\"start\": {\"line\": \(line), \"character\": \(column)}, \"end\": {\"line\": \(endLine), \"character\": \(endColumn)}}"
    }

    private final class Kept {
        var folders: [ServedFolder] = []
    }

    private let kept = Kept()

    /// A window on a folder whose server can do `capabilities` and
    /// behaves as the rest of the script says, with `a.demo` open, the
    /// caret at the end of the file, and the server known to be running.
    private func window(
        capabilities: String, replies: String = "{}", after: String = "{}", languages: [String] = []
    ) throws -> (EditorWindowController, ServedFolder) {
        let folder = try ServedFolder(
            script: "{\"capabilities\": \(capabilities), \"replies\": \(replies), \"after\": \(after)}",
            files: ["a.demo": text], languages: languages
        )
        kept.folders.append(folder)
        let controller = try folder.window()
        controller.openFile("a.demo")
        #expect(try controller.servers.waitForEvents(timeout: 10) { events in
            events.contains { if case .server(_, _, .running, _) = $0 { true } else { false } }
        })
        controller.goTo(TextPosition(line: 2, column: 0))
        return (controller, folder)
    }

    private func shown(_ controller: EditorWindowController) throws -> String {
        try controller.editorDocument.text(in: TextRange(start: 0, end: 1_000_000))
    }

    private func type(_ text: String, in controller: EditorWindowController) {
        for character in text {
            controller.editor.insertText(String(character), replacementRange: NSRange(location: NSNotFound, length: 0))
        }
    }

    private func press(_ key: Selector, in controller: EditorWindowController) {
        controller.editor.doCommand(by: key)
    }

    /// Lets the server answer whatever the window last asked it for
    /// the caret.
    private func answered(_ controller: EditorWindowController) throws {
        let request = try #require(controller.pendingAssist, "nothing was asked")
        try controller.servers.wait(for: request, timeout: 10)
    }

    /// Takes in what the server says until it has said what is wrong
    /// with the file in front. A server says that when it likes: once
    /// it is running is not yet once it has said.
    private func heardWhatIsWrong(_ controller: EditorWindowController) throws {
        let deadline = Date().addingTimeInterval(10)
        while try controller.servers.diagnostics(of: controller.editorDocument).isEmpty, Date() < deadline {
            try controller.servers.waitForEvents(timeout: 0.2) { _ in true }
        }
    }

    /// The requests of one kind the server has been sent.
    private func asked(_ method: String, of folder: ServedFolder) -> [[String: Any]] {
        folder.sent(until: method).filter { $0["method"] as? String == method }
    }

    // MARK: Hover

    private func hovering(_ contents: String) -> String {
        "{\"textDocument/hover\": {\"result\": \(contents)}}"
    }

    @Test("Show Hover shows what the server says of the name at the caret, in a panel by it")
    func hover() throws {
        let (controller, folder) = try window(
            capabilities: "{\"hoverProvider\": true}",
            replies: hovering("{\"contents\": {\"kind\": \"markdown\", \"value\": \"```demo\\nlet total: Int\\n```\\n\\nThe sum so far.\"}}")
        )
        controller.goTo(TextPosition(line: 1, column: 8))
        controller.showHover(nil)
        #expect(!controller.isShowingTip, "not until there is something to show")
        try answered(controller)
        #expect(controller.isShowingTip)
        #expect(controller.tipText == "let total: Int\n\nThe sum so far.")
        let sent = asked("textDocument/hover", of: folder)
        #expect((sent.last?["params"] as? [String: Any])?["position"] as? [String: Int] == ["line": 1, "character": 8])
    }

    /// The traits of the font at `index` of `text`.
    private func traits(_ text: NSAttributedString, at index: Int) -> NSFontDescriptor.SymbolicTraits {
        (text.attribute(.font, at: index, effectiveRange: nil) as? NSFont)?.fontDescriptor.symbolicTraits ?? []
    }

    // Some fixed-width faces omit the monoSpace descriptor flag.
    private func isEditorCode(_ text: NSAttributedString, at index: Int) -> Bool {
        let actual = text.attribute(.font, at: index, effectiveRange: nil) as? NSFont
        let expected = Rice.mono(TipStyle.size)
        return actual?.fontName == expected.fontName && actual?.pointSize == expected.pointSize
    }

    private func color(_ text: NSAttributedString, at index: Int) -> NSColor? {
        text.attribute(.foregroundColor, at: index, effectiveRange: nil) as? NSColor
    }

    private var markdownHover: String {
        hovering(
            "{\"contents\": {\"kind\": \"markdown\", \"value\": \"```python\\ndef f(x): pass\\n```\\nReturns **the sum**, *maybe*; see `f` and [the docs](https://example.com/f).\"}}"
        )
    }

    @Test("A hover's Markdown is drawn as what it marks: bold, italics, code in the editor's font colored as its language, links", arguments: [false, true])
    func hoverMarkdown(preferred: Bool) throws {
        let families = Rice.families
        defer { Rice.families = families }
        Rice.families = preferred ? ["JetBrainsMono NF", "Menlo"] : []
        let (controller, _) = try window(
            capabilities: "{\"hoverProvider\": true}", replies: markdownHover, languages: ["python"]
        )
        controller.goTo(TextPosition(line: 1, column: 8))
        controller.showHover(nil)
        try answered(controller)
        let shown = try #require(controller.tip.attributedText)
        let text = "def f(x): pass\nReturns the sum, maybe; see f and the docs."
        #expect(shown.string == text)
        func at(_ part: String) -> Int { (text as NSString).range(of: part).location }
        // The block: the editor's font, colored as Python.
        #expect(isEditorCode(shown, at: 0))
        if !preferred { #expect(traits(shown, at: 0).contains(.monoSpace)) }
        #expect(color(shown, at: 0) == controller.theme.syntax[SyntaxRole.keyword.number], "def is a keyword")
        #expect(color(shown, at: at("pass")) == controller.theme.syntax[SyntaxRole.keyword.number])
        // Prose is not the editor's font; what it marks is bold, or
        // italic, or code.
        #expect(!traits(shown, at: at("Returns")).contains(.monoSpace))
        #expect(traits(shown, at: at("the sum")).contains(.bold))
        #expect(!traits(shown, at: at("Returns")).contains(.bold))
        #expect(traits(shown, at: at("maybe")).contains(.italic))
        #expect(isEditorCode(shown, at: at(" f ") + 1))
        if !preferred { #expect(traits(shown, at: at(" f ") + 1).contains(.monoSpace)) }
        #expect(shown.attribute(.link, at: at("the docs"), effectiveRange: nil) as? URL == URL(string: "https://example.com/f"))
        #expect(shown.attribute(.link, at: at("Returns"), effectiveRange: nil) == nil)
    }

    /// Whether the font at `index` leans: an italic, or a face leaned over.
    private func slants(_ text: NSAttributedString, at index: Int) -> Bool {
        guard let font = text.attribute(.font, at: index, effectiveRange: nil) as? NSFont else { return false }
        return font.fontDescriptor.symbolicTraits.contains(.italic) || CTFontGetMatrix(font as CTFont).c > 0
    }

    @Test("A parameter in a hover's code is slanted, as it is in the editor; the rest of the code is not")
    func hoverParameterSlanted() throws {
        let (controller, _) = try window(
            capabilities: "{\"hoverProvider\": true}", replies: markdownHover, languages: ["python"]
        )
        controller.goTo(TextPosition(line: 1, column: 8))
        controller.showHover(nil)
        try answered(controller)
        let shown = try #require(controller.tip.attributedText)
        #expect(shown.string.hasPrefix("def f(x): pass\n"))
        #expect(color(shown, at: 6) == controller.theme.syntax[SyntaxRole.parameter.number], "x is a parameter")
        #expect(slants(shown, at: 6))
        #expect(!slants(shown, at: 0), "def")
        #expect(!slants(shown, at: 4), "f")
        #expect(!slants(shown, at: 10), "pass")
    }

    @Test("A parameter in the code of a completion's notes is slanted too")
    func completionNotesParameterSlanted() throws {
        let items = """
        {"label": "print", "kind": 3, "documentation": {"kind": "markdown", "value": "```python\\ndef f(x): pass\\n```\\nPrints."}}
        """
        let (controller, _) = try window(
            capabilities: "{\"completionProvider\": {}}", replies: completing(items), languages: ["python"]
        )
        type("p", in: controller)
        try answered(controller)
        let drawn = try #require(controller.completionDoc.attributedText)
        #expect(drawn.string == "def f(x): pass\nPrints.")
        #expect(slants(drawn, at: 6))
        #expect(!slants(drawn, at: 0))
        #expect(!slants(drawn, at: 15), "prose")
    }

    @Test("A fence named for what a pack answers to is colored by that pack: cpp in a hover, by the C++ pack")
    func hoverFenceByAlias() throws {
        let (controller, _) = try window(
            capabilities: "{\"hoverProvider\": true}",
            replies: hovering("{\"contents\": {\"kind\": \"markdown\", \"value\": \"```cpp\\nreturn 1;\\n```\"}}"),
            languages: ["c", "cpp"]
        )
        controller.showHover(nil)
        try answered(controller)
        let shown = try #require(controller.tip.attributedText)
        #expect(shown.string == "return 1;")
        #expect(color(shown, at: 0) == controller.theme.syntax[SyntaxRole.keyword.number], "return is a keyword")
        #expect(color(shown, at: 7) == controller.theme.syntax[SyntaxRole.number.number])
        // As the same code under its own name is.
        #expect(controller.drawn("```cpp\nreturn 1;\n```", markdown: true) == controller.drawn("```c\nreturn 1;\n```", markdown: true))
        #expect(controller.drawn("```C++\nreturn 1;\n```", markdown: true) == controller.drawn("```c\nreturn 1;\n```", markdown: true))
    }

    @Test("A fence in a language no pack is, is the editor's font in the text's own color", arguments: [false, true])
    func hoverPlainBlock(preferred: Bool) throws {
        let families = Rice.families
        defer { Rice.families = families }
        Rice.families = preferred ? ["JetBrainsMono NF", "Menlo"] : []
        let (controller, _) = try window(
            capabilities: "{\"hoverProvider\": true}",
            replies: hovering("{\"contents\": {\"kind\": \"markdown\", \"value\": \"```cobol\\ndef x\\n```\"}}"),
            languages: ["python"]
        )
        controller.showHover(nil)
        try answered(controller)
        let shown = try #require(controller.tip.attributedText)
        #expect(shown.string == "def x")
        #expect(isEditorCode(shown, at: 0))
        if !preferred { #expect(traits(shown, at: 0).contains(.monoSpace)) }
        #expect(color(shown, at: 0) == controller.theme.text)
    }

    @Test("A link in a hover opens in the browser when it is clicked; a panel with no link takes no clicks")
    func hoverLink() throws {
        let (controller, _) = try window(capabilities: "{\"hoverProvider\": true}", replies: markdownHover)
        var opened: [URL] = []
        controller.tip.openLink = { opened.append($0) }
        controller.showHover(nil)
        try answered(controller)
        #expect(controller.tip.takesClicks)
        let text = controller.tip.attributedText?.string ?? ""
        let docs = (text as NSString).range(of: "the docs").location + 2
        controller.tip.click(atCharacter: (text as NSString).range(of: "Returns").location)
        #expect(opened.isEmpty, "not on a link")
        controller.tip.click(atCharacter: docs)
        #expect(opened == [URL(string: "https://example.com/f")])

        let (plain, _) = try window(capabilities: "{\"hoverProvider\": true}", replies: hovering("{\"contents\": \"a thing\"}"))
        plain.showHover(nil)
        try answered(plain)
        #expect(plain.isShowingTip)
        #expect(!plain.tip.takesClicks)
    }

    @Test("A panel by the caret is its window's: it is not put away when another app comes forward")
    func panelsAreTheirWindows() throws {
        // A panel hides itself when its app is left, unless told not
        // to, and someone reading drift beside another app has left it.
        // A test cannot leave its app, so this is what AppKit goes by;
        // that it does go by it was seen in the running app.
        let (controller, _) = try window(capabilities: "{}")
        #expect(controller.tip.staysWhenAppIsLeft)
        #expect(controller.completionPanel.staysWhenAppIsLeft)
    }

    @Test("The panel goes when the caret moves, when something is typed, and at Escape")
    func hoverGoes() throws {
        let (controller, _) = try window(
            capabilities: "{\"hoverProvider\": true}", replies: hovering("{\"contents\": \"a thing\"}")
        )
        func show() throws {
            controller.goTo(TextPosition(line: 1, column: 8))
            controller.showHover(nil)
            try answered(controller)
            #expect(controller.isShowingTip)
        }
        try show()
        press(#selector(NSResponder.moveRight(_:)), in: controller)
        #expect(!controller.isShowingTip, "the caret moved")
        try show()
        type("x", in: controller)
        #expect(!controller.isShowingTip, "something was typed")
        try show()
        press(#selector(NSResponder.cancelOperation(_:)), in: controller)
        #expect(!controller.isShowingTip, "Escape")
    }

    @Test("What is wrong at the caret is said first, with or without a server's word on the name")
    func hoverOverAProblem() throws {
        let wrong = """
        {"textDocument/didOpen": [{"notify": "textDocument/publishDiagnostics", "params": {"uri": "$uri", "diagnostics": [
            {"range": \(range(1, 6, 1, 11)), "severity": 1, "message": "undefined name", "source": "demo"}
        ]}}]}
        """
        let (controller, _) = try window(
            capabilities: "{\"hoverProvider\": true}", replies: hovering("{\"contents\": \"a thing\"}"), after: wrong
        )
        try heardWhatIsWrong(controller)
        controller.goTo(TextPosition(line: 1, column: 8))
        controller.showHover(nil)
        #expect(controller.isShowingTip, "what is wrong is known already")
        #expect(controller.tipText == "error: undefined name (demo)")
        try answered(controller)
        #expect(controller.tipText == "error: undefined name (demo)\n\na thing")

        // And where the server has nothing to say of the name.
        let (quiet, _) = try window(capabilities: "{\"hoverProvider\": true}", replies: hovering("null"), after: wrong)
        try heardWhatIsWrong(quiet)
        quiet.goTo(TextPosition(line: 1, column: 8))
        quiet.showHover(nil)
        try answered(quiet)
        #expect(quiet.tipText == "error: undefined name (demo)")
    }

    @Test("With nothing to say, nothing is shown, and that is said")
    func nothingToSay() throws {
        let (controller, _) = try window(capabilities: "{\"hoverProvider\": true}", replies: hovering("null"))
        controller.goTo(TextPosition(line: 1, column: 8))
        controller.showHover(nil)
        try answered(controller)
        #expect(!controller.isShowingTip)
        #expect(controller.statusText.hasPrefix("fake has nothing to say here   "), "\(controller.statusText)")
    }

    @Test("Resting the pointer on a name shows what the server says of it, and not of where the caret is")
    func hoverByPointer() throws {
        let (controller, folder) = try window(
            capabilities: "{\"hoverProvider\": true}", replies: hovering("{\"contents\": \"a thing\"}")
        )
        controller.pointerRested(at: TextPosition(line: 0, column: 5), in: controller.editor)
        try answered(controller)
        #expect(controller.isShowingTip)
        let sent = asked("textDocument/hover", of: folder)
        #expect((sent.last?["params"] as? [String: Any])?["position"] as? [String: Int] == ["line": 0, "character": 5])
        // A pointer that rests over nothing says nothing, quietly.
        let (quiet, _) = try window(capabilities: "{\"hoverProvider\": true}", replies: hovering("null"))
        quiet.pointerRested(at: TextPosition(line: 0, column: 5), in: quiet.editor)
        try answered(quiet)
        #expect(!quiet.isShowingTip)
        #expect(!quiet.statusText.contains("nothing to say"), "\(quiet.statusText)")
    }

    @Test("A pointer that comes to rest does not put away what the keyboard asked to see")
    func pointerLeavesAHoverAlone() throws {
        // The server says something of the first line and nothing of
        // the second.
        let replies = "{\"textDocument/hover\": [{\"result\": {\"contents\": \"a thing\"}}, {\"result\": null}]}"
        let (controller, folder) = try window(capabilities: "{\"hoverProvider\": true}", replies: replies)
        controller.goTo(TextPosition(line: 0, column: 5))
        controller.showHover(nil)
        try answered(controller)
        #expect(controller.tipText == "a thing")
        controller.pointerRested(at: TextPosition(line: 1, column: 2), in: controller.editor)
        #expect(controller.pendingAssist == nil, "nothing is asked while something asked for is showing")
        #expect(controller.tipText == "a thing")
        #expect(asked("textDocument/hover", of: folder).count == 1)
    }

    // MARK: Signatures

    private var signatures: String {
        """
        {"textDocument/signatureHelp": {"result": {"signatures": [
            {"label": "print(value, sep)", "parameters": [{"label": "value"}, {"label": "sep"}]}
        ], "activeSignature": 0, "activeParameter": 0}}}
        """
    }

    @Test("An opening bracket asks how the function is called, and shows it with the parameter being typed picked out")
    func signature() throws {
        let (controller, folder) = try window(capabilities: "{\"signatureHelpProvider\": {}}", replies: signatures)
        type("print(", in: controller)
        try answered(controller)
        #expect(controller.isShowingTip)
        #expect(controller.tipText == "print(value, sep)")
        #expect(controller.tipEmphasis == NSRange(location: 6, length: 5))
        let sent = asked("textDocument/signatureHelp", of: folder)
        #expect(sent.count == 1, "asked at the bracket, not at each letter before it")
        #expect((sent.last?["params"] as? [String: Any])?["position"] as? [String: Int] == ["line": 2, "character": 6])
    }

    @Test("A comma asks again, and the closing bracket puts it away")
    func signatureThroughACall() throws {
        let (controller, folder) = try window(capabilities: "{\"signatureHelpProvider\": {}}", replies: signatures)
        type("print(", in: controller)
        try answered(controller)
        type("a", in: controller)
        #expect(controller.isShowingTip, "typing an argument leaves it up")
        type(",", in: controller)
        try answered(controller)
        #expect(asked("textDocument/signatureHelp", of: folder).count == 2)
        #expect(controller.isShowingTip)
        type(")", in: controller)
        #expect(!controller.isShowingTip)
    }

    @Test("A server's own keys ask it, and the usual ones then do not")
    func serversOwnKeys() throws {
        let (controller, folder) = try window(
            capabilities: """
            {"completionProvider": {"triggerCharacters": [":"]},
             "signatureHelpProvider": {"triggerCharacters": ["<"], "retriggerCharacters": [";"]}}
            """,
            replies: """
            {"textDocument/signatureHelp": {"result": {"signatures": [{"label": "f<a; b>"}]}},
             "textDocument/completion": {"result": [{"label": "thing"}]}}
            """
        )
        type("(", in: controller)
        type(";", in: controller)
        #expect(asked("textDocument/signatureHelp", of: folder).isEmpty, "not the server's keys, and nothing shown to ask again")
        type("<", in: controller)
        try answered(controller)
        #expect(controller.isShowingTip)
        type(";", in: controller)
        try answered(controller)
        #expect(asked("textDocument/signatureHelp", of: folder).count == 2, "asked again while it is shown")

        type(".", in: controller)
        type(":", in: controller)
        try answered(controller)
        let sent = asked("textDocument/completion", of: folder)
        #expect(sent.count == 1, "only the server's key asked")
        let context = (sent.last?["params"] as? [String: Any])?["context"] as? [String: Any]
        #expect(context?["triggerCharacter"] as? String == ":")
    }

    @Test("A server that cannot say how functions are called is not asked")
    func noSignatures() throws {
        let (controller, folder) = try window(capabilities: "{}")
        type("print(", in: controller)
        #expect(controller.pendingAssist == nil)
        #expect(asked("textDocument/signatureHelp", of: folder).isEmpty)
    }

    // MARK: Completion

    private func completing(_ items: String, incomplete: Bool = false) -> String {
        "{\"textDocument/completion\": {\"result\": {\"isIncomplete\": \(incomplete), \"items\": [\(items)]}}}"
    }

    private var three: String {
        "{\"label\": \"print\", \"kind\": 3, \"detail\": \"builtin\"}, {\"label\": \"private\", \"kind\": 14}, {\"label\": \"total\", \"kind\": 6}"
    }

    @Test("Typing a name asks what it could be, and lists what fits by the caret")
    func completion() throws {
        let (controller, folder) = try window(capabilities: "{\"completionProvider\": {}}", replies: completing(three))
        type("p", in: controller)
        try answered(controller)
        #expect(controller.isShowingCompletions)
        #expect(controller.completionRows.map(\.label) == ["print", "private"])
        #expect(controller.completionRows.map(\.detail) == ["function   builtin", "keyword"])
        #expect(controller.completionSelection == 0)
        let sent = asked("textDocument/completion", of: folder)
        #expect((sent.last?["params"] as? [String: Any])?["position"] as? [String: Int] == ["line": 2, "character": 1])
    }

    @Test("Typing more narrows the list without asking again, and to nothing puts it away")
    func narrowing() throws {
        let (controller, folder) = try window(capabilities: "{\"completionProvider\": {}}", replies: completing(three))
        type("p", in: controller)
        try answered(controller)
        type("ri", in: controller)
        #expect(controller.completionRows.map(\.label) == ["print", "private"])
        type("n", in: controller)
        #expect(controller.completionRows.map(\.label) == ["print"])
        #expect(asked("textDocument/completion", of: folder).count == 1)
        type("x", in: controller)
        #expect(!controller.isShowingCompletions)
    }

    @Test("A list the server says is not all of it is asked for again as more is typed")
    func incompleteList() throws {
        let (controller, folder) = try window(
            capabilities: "{\"completionProvider\": {}}", replies: completing(three, incomplete: true)
        )
        type("p", in: controller)
        try answered(controller)
        type("r", in: controller)
        try answered(controller)
        #expect(asked("textDocument/completion", of: folder).count == 2)
        #expect(controller.completionRows.map(\.label) == ["print", "private"])
    }

    @Test("Return puts the one selected in place of what was typed of it, as one step to undo")
    func accepting() throws {
        let (controller, _) = try window(capabilities: "{\"completionProvider\": {}}", replies: completing(three))
        type("pr", in: controller)
        try answered(controller)
        press(#selector(NSResponder.moveDown(_:)), in: controller)
        #expect(controller.completionSelection == 1)
        press(#selector(NSResponder.insertNewline(_:)), in: controller)
        #expect(try shown(controller) == text + "private")
        #expect(try controller.editorDocument.info().caret == TextPosition(line: 2, column: 7))
        #expect(!controller.isShowingCompletions)
        #expect(controller.editor.document.state?.revision == (try controller.editorDocument.info().revision), "the pane knows")
        controller.editor.undo(nil)
        #expect(try shown(controller) == text + "pr")
    }

    @Test("Tab takes it too; the arrows stop at the ends; Escape puts the list away and types nothing")
    func keys() throws {
        let (controller, _) = try window(capabilities: "{\"completionProvider\": {}}", replies: completing(three))
        type("p", in: controller)
        try answered(controller)
        press(#selector(NSResponder.moveUp(_:)), in: controller)
        #expect(controller.completionSelection == 0)
        #expect(try controller.editorDocument.info().caret == TextPosition(line: 2, column: 1), "the caret did not go up a line")
        press(#selector(NSResponder.moveDown(_:)), in: controller)
        press(#selector(NSResponder.moveDown(_:)), in: controller)
        #expect(controller.completionSelection == 1)
        press(#selector(NSResponder.cancelOperation(_:)), in: controller)
        #expect(!controller.isShowingCompletions)
        #expect(try shown(controller) == text + "p")
        // With no list, the keys are the keys they always were.
        press(#selector(NSResponder.insertNewline(_:)), in: controller)
        #expect(try shown(controller) == text + "p\n")
        type("p", in: controller)
        try answered(controller)
        press(#selector(NSResponder.insertTab(_:)), in: controller)
        #expect(try shown(controller) == text + "p\nprint")
    }

    @Test("One that says what it replaces replaces that, and brings its other changes with it")
    func acceptingWithEdits() throws {
        let item = """
        {"label": "total.count", "textEdit": {"range": \(range(2, 0, 2, 2)), "newText": "total.count"},
         "additionalTextEdits": [{"range": \(range(0, 0, 0, 0)), "newText": "import counts\\n"}]}
        """
        let (controller, _) = try window(capabilities: "{\"completionProvider\": {}}", replies: completing(item))
        type("to", in: controller)
        try answered(controller)
        press(#selector(NSResponder.insertNewline(_:)), in: controller)
        #expect(try shown(controller) == "import counts\n" + text + "total.count")
        #expect(try controller.editorDocument.info().caret == TextPosition(line: 3, column: 11))
    }

    @Test("A full stop asks as a key the server wants to hear of, and lists everything it offers")
    func triggerCharacter() throws {
        let (controller, folder) = try window(
            capabilities: "{\"completionProvider\": {\"triggerCharacters\": [\".\"]}}", replies: completing(three)
        )
        type("total.", in: controller)
        try answered(controller)
        #expect(controller.completionRows.map(\.label) == ["print", "private", "total"])
        let sent = asked("textDocument/completion", of: folder)
        let context = (sent.last?["params"] as? [String: Any])?["context"] as? [String: Any]
        #expect(context?["triggerCharacter"] as? String == ".")
    }

    @Test("Complete asks with nothing typed")
    func asking() throws {
        let (controller, _) = try window(capabilities: "{\"completionProvider\": {}}", replies: completing(three))
        controller.askForCompletions(nil)
        try answered(controller)
        #expect(controller.completionRows.map(\.label) == ["print", "private", "total"])
    }

    @Test("The selected completion's documentation is shown beside the list, drawn as Markdown")
    func completionDocumentation() throws {
        let items = """
        {"label": "print", "kind": 3, "documentation": {"kind": "markdown", "value": "Prints **x**."}},
        {"label": "private", "kind": 14},
        {"label": "printf", "documentation": "Formats *as* it is told."}
        """
        let (controller, folder) = try window(capabilities: "{\"completionProvider\": {}}", replies: completing(items))
        type("p", in: controller)
        try answered(controller)
        #expect(controller.completionDocText == "Prints x.")
        let drawn = try #require(controller.completionDoc.attributedText)
        let bold = (drawn.attribute(.font, at: 7, effectiveRange: nil) as? NSFont)?.fontDescriptor.symbolicTraits
        #expect(bold?.contains(.bold) == true)
        // Beside the list, not over it.
        let list = try #require(controller.completionPanel.frame)
        let beside = try #require(controller.completionDoc.frame)
        #expect(beside.minX >= list.maxX || beside.maxX <= list.minX, "\(beside) \(list)")
        // The list is in the server's order to sort by: print, printf,
        // private. Plain text is not read as Markdown; one with none
        // says none.
        press(#selector(NSResponder.moveDown(_:)), in: controller)
        #expect(controller.completionDocText == "Formats *as* it is told.")
        press(#selector(NSResponder.moveDown(_:)), in: controller)
        #expect(controller.completionDocText == nil)
        // A server that cannot say more was not asked to.
        #expect(asked("completionItem/resolve", of: folder).isEmpty)
        press(#selector(NSResponder.cancelOperation(_:)), in: controller)
        #expect(controller.completionDocText == nil, "it goes with the list")
    }

    @Test("Documentation a list left out is asked for when the completion is selected, once, and shown when it comes")
    func resolvingDocumentation() throws {
        let replies = """
        {"textDocument/completion": {"result": [{"label": "print", "data": 1}, {"label": "private", "data": 2}]},
         "completionItem/resolve": [
            {"result": {"label": "print", "documentation": {"kind": "markdown", "value": "Prints `x`."}}},
            {"result": {"label": "private"}}
         ]}
        """
        let (controller, folder) = try window(
            capabilities: "{\"completionProvider\": {\"resolveProvider\": true}}", replies: replies
        )
        type("p", in: controller)
        try answered(controller)
        #expect(controller.isShowingCompletions)
        #expect(controller.completionDocText == nil, "not until it is said")
        try answered(controller)
        #expect(controller.completionDocText == "Prints x.")
        let first = asked("completionItem/resolve", of: folder)
        #expect(first.count == 1)
        #expect((first.first?["params"] as? [String: Any])?["data"] as? Int == 1)
        press(#selector(NSResponder.moveDown(_:)), in: controller)
        try answered(controller)
        #expect(controller.completionDocText == nil, "it had nothing more to say")
        press(#selector(NSResponder.moveUp(_:)), in: controller)
        #expect(controller.completionDocText == "Prints x.", "what was said is kept")
        press(#selector(NSResponder.moveDown(_:)), in: controller)
        #expect(controller.pendingAssist == nil, "nor asked again")
        #expect(asked("completionItem/resolve", of: folder).count == 2)
    }

    @Test("Moving the caret puts the list away, and an answer about where the caret was is not shown")
    func caretMoves() throws {
        let slow = "{\"textDocument/completion\": {\"delay_ms\": 60, \"result\": [{\"label\": \"print\"}]}}"
        let (controller, _) = try window(capabilities: "{\"completionProvider\": {}}", replies: completing(three))
        type("p", in: controller)
        try answered(controller)
        press(#selector(NSResponder.moveLeft(_:)), in: controller)
        #expect(!controller.isShowingCompletions)

        let (late, _) = try window(capabilities: "{\"completionProvider\": {}}", replies: slow)
        type("p", in: late)
        let request = try #require(late.pendingAssist)
        late.goTo(TextPosition(line: 0, column: 0))
        try late.servers.wait(for: request, timeout: 10)
        #expect(!late.isShowingCompletions)
    }

    @Test("Where no server offers completions, typing asks nothing")
    func noCompletions() throws {
        let (controller, folder) = try window(capabilities: "{}")
        type("pr", in: controller)
        #expect(controller.pendingAssist == nil)
        #expect(asked("textDocument/completion", of: folder).isEmpty)
        let item = NSMenuItem(title: "", action: #selector(EditorWindowController.askForCompletions(_:)), keyEquivalent: "")
        #expect(!controller.validateMenuItem(item))
    }
}
