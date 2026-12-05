import Foundation
import Testing
@testable import DriftCore

/// What a language server says about a place, made ready to show: a
/// hover's text, a call's signature, what is wrong there, and a list
/// of completions that narrows as more is typed.
@Suite("Assist")
struct AssistTests {
    typealias Servers = LanguageServers

    private func hover(_ text: String, markdown: Bool = true) -> Servers.Hover {
        Servers.Hover(text: text, markdown: markdown, span: nil)
    }

    // MARK: A hover's text

    @Test("Markdown's fences are taken off, and what was in them stays")
    func fences() {
        #expect(HoverText.shown(hover("```python\ndef f(x) -> int\n```\n\nDoes f.")) == "def f(x) -> int\n\nDoes f.")
        #expect(HoverText.shown(hover("~~~\ncode\n~~~")) == "code")
        #expect(HoverText.shown(hover("a\n```\nb\n```\nc")) == "a\nb\nc")
    }

    @Test("Outside code, Markdown's marks are taken off: a heading's hashes, a rule, the ticks round a name, an escape")
    func marks() {
        // What clangd says of a function.
        let said = "### function `twice`  \n\n---\n\u{2192} `int`  \nParameters:  \n- `int value`\n\n---\n```cpp\nstatic int twice(int value)\n```"
        #expect(HoverText.shown(hover(said)) == """
        function twice

        \u{2192} int
        Parameters:
        \u{2022} int value

        static int twice(int value)
        """)
        #expect(HoverText.shown(hover("a\\_name and 2 \\* 3")) == "a_name and 2 * 3")
        #expect(HoverText.shown(hover("***\n# Title\n___")) == "Title")
    }

    @Test("Inside code, nothing is taken for a mark")
    func marksInCode() {
        #expect(HoverText.shown(hover("```c\n# define X `y`\n---\nint \\_a;\n```")) == "# define X `y`\n---\nint \\_a;")
    }

    @Test("Text that is not Markdown is shown as it is")
    func plain() {
        #expect(HoverText.shown(hover("```not a fence", markdown: false)) == "```not a fence")
    }

    @Test("Space around it goes, and a run of empty lines is one")
    func space() {
        #expect(HoverText.shown(hover("\n\n  f(x)  \n\n\n\nDoes f.\n\n")) == "f(x)\n\nDoes f.")
    }

    @Test("Very long text is cut, and says that it was")
    func long() {
        let text = (1...100).map { "line \($0)" }.joined(separator: "\n")
        let shown = HoverText.shown(hover(text, markdown: false), lines: 5)
        #expect(shown == "line 1\nline 2\nline 3\nline 4\nline 5\n...")
        #expect(HoverText.shown(hover("one\ntwo", markdown: false), lines: 2) == "one\ntwo", "what fits is not cut")
    }

    // MARK: A hover's Markdown, rendered

    private typealias Run = StyledText.Run

    private func runs(_ styled: StyledText) -> Set<Run> { Set(styled.runs) }

    @Test("Bold and italics are kept as what they are, and their marks taken off")
    func emphasis() {
        let styled = HoverText.styled(hover("Returns **the sum** of *all* values, or _none_, or __both__."))
        #expect(styled.text == "Returns the sum of all values, or none, or both.")
        #expect(runs(styled) == [
            Run(range: 8..<15, style: .strong), Run(range: 19..<22, style: .emphasis),
            Run(range: 34..<38, style: .emphasis), Run(range: 43..<47, style: .strong),
        ])
        let both = HoverText.styled(hover("***very***"))
        #expect(both.text == "very")
        #expect(runs(both) == [Run(range: 0..<4, style: .strong), Run(range: 0..<4, style: .emphasis)])
    }

    @Test("A star or an underscore that marks nothing is left as it is")
    func notEmphasis() {
        for text in ["a_name_here and 2 * 3 * 4", "snake_case_name", "x ** y", "an *unclosed one"] {
            let styled = HoverText.styled(hover(text))
            #expect(styled.text == text, "\(text)")
            #expect(styled.runs.isEmpty, "\(text): \(styled.runs)")
        }
    }

    @Test("Code in a line is code, ticks and all taken off")
    func inlineCode() {
        let styled = HoverText.styled(hover("Call `f(x)` first, then ``a`b``; but ` alone stays"))
        #expect(styled.text == "Call f(x) first, then a`b; but ` alone stays")
        #expect(runs(styled) == [Run(range: 5..<9, style: .code), Run(range: 22..<25, style: .code)])
        // Nothing in code is a mark.
        let marked = HoverText.styled(hover("`*not* [a](https://x.org)`"))
        #expect(marked.text == "*not* [a](https://x.org)")
        #expect(runs(marked) == [Run(range: 0..<24, style: .code)])
    }

    @Test("A fenced block is code in the language its fence names")
    func fencedBlock() {
        let styled = HoverText.styled(hover("```python\ndef f(x):\n\n    return x\n```\n\nDoes **f**."))
        #expect(styled.text == "def f(x):\n\n    return x\n\nDoes f.")
        #expect(runs(styled) == [
            Run(range: 0..<23, style: .block(language: "python")), Run(range: 30..<31, style: .strong),
        ])
        let bare = HoverText.styled(hover("~~~\ncode\n~~~"))
        #expect(runs(bare) == [Run(range: 0..<4, style: .block(language: nil))])
    }

    @Test("A link to a web page is its text, linked; any other link is its text alone")
    func links() throws {
        let styled = HoverText.styled(hover("See [the `docs`](https://example.com/a?b=1) and <https://x.org>."))
        #expect(styled.text == "See the docs and https://x.org.")
        let page = try #require(URL(string: "https://example.com/a?b=1"))
        let other = try #require(URL(string: "https://x.org"))
        #expect(runs(styled) == [
            Run(range: 4..<12, style: .link(page)), Run(range: 8..<12, style: .code), Run(range: 17..<30, style: .link(other)),
        ])
        for unsafe in ["[here](file:///etc/hosts)", "[here](command:do.it)", "[here](javascript:alert)"] {
            let shown = HoverText.styled(hover(unsafe))
            #expect(shown.text == "here", "\(unsafe)")
            #expect(shown.runs.isEmpty, "\(unsafe): \(shown.runs)")
        }
    }

    @Test("A heading is set apart, without its hashes; what is escaped, and HTML's few entities, are themselves")
    func headingsAndEscapes() {
        let styled = HoverText.styled(hover("## The *title*\n\\*a\\* &lt;T&gt; &amp;&nbsp;x"))
        #expect(styled.text == "The title\n*a* <T> & x")
        #expect(runs(styled) == [Run(range: 0..<9, style: .heading), Run(range: 4..<9, style: .emphasis)])
    }

    // MARK: Paragraphs, lists, and tables

    @Test("A paragraph written over several lines is one line, which the panel wraps; an empty line parts two")
    func paragraphs() {
        let styled = HoverText.styled(hover("Returns the total\nof **every\nitem** given.\n\nNever fails."))
        #expect(styled.text == "Returns the total of every item given.\n\nNever fails.")
        // What is marked across the lines is marked across the join.
        #expect(runs(styled) == [Run(range: 21..<31, style: .strong)])
        // Space at the ends of the lines does not pile up in the join.
        #expect(HoverText.shown(hover("one \n  two\n\tthree")) == "one two three")
        // Text that is not Markdown keeps its lines.
        #expect(HoverText.shown(hover("one\ntwo", markdown: false)) == "one\ntwo")
    }

    @Test("A line that ends in two spaces or a backslash ends there")
    func hardBreaks() {
        #expect(HoverText.shown(hover("one  \ntwo\\\nthree\nfour")) == "one\ntwo\nthree four")
    }

    @Test("A heading, a rule, and a fenced block each end the paragraph before them")
    func paragraphEnds() {
        #expect(HoverText.shown(hover("some\ntext\n# Title\nmore\ntext")) == "some text\nTitle\nmore text")
        #expect(HoverText.shown(hover("some\ntext\n---\nmore")) == "some text\n\nmore")
        #expect(HoverText.shown(hover("some\ntext\n```\ncode\n  here\n```\nmore\ntext")) == "some text\ncode\n  here\nmore text")
    }

    @Test("A list's items are a line each behind a bullet or their number, an item's own lines joined, one inside another set in")
    func lists() {
        let styled = HoverText.styled(hover("""
        Options:
        - `first`, which
          goes on
        * second
          - inner one
            still inner
        + third

        1. one
        2) two
        """))
        #expect(styled.text == """
        Options:
        \u{2022} first, which goes on
        \u{2022} second
          \u{2022} inner one still inner
        \u{2022} third

        1. one
        2) two
        """)
        // Each item says how much of its line is its mark, so that a
        // line the panel wraps is set in under its words; and what is
        // marked in an item is marked.
        let items = styled.runs.compactMap { run -> Int? in
            if case let .item(mark) = run.style { mark } else { nil }
        }
        #expect(items == [2, 2, 4, 2, 3, 3])
        #expect(runs(styled).contains(Run(range: 9..<31, style: .item(mark: 2))))
        #expect(runs(styled).contains(Run(range: 11..<16, style: .code)))
    }

    @Test("A star or a dash that is not followed by a space, or a number that is a year, starts no list")
    func notLists() {
        for text in ["-x and *y", "2024 was the year", "3.14 is near", "**bold** start"] {
            #expect(HoverText.shown(hover(text)) == text.replacingOccurrences(of: "**", with: ""), "\(text)")
            #expect(!HoverText.styled(hover(text)).runs.contains { if case .item = $0.style { true } else { false } }, "\(text)")
        }
    }

    @Test("A table is drawn in columns as wide as their widest cell, each set to the side its column says, its heading bold")
    func tables() {
        let styled = HoverText.styled(hover("""
        Fields:

        | Name | Type | Notes |
        |:-----|-----:|:-----:|
        | `x` | int | a |
        | long_name | str | **two** words |
        After it.
        """))
        #expect(styled.text == """
        Fields:

        Name       Type    Notes
        x           int      a
        long_name   str  two words
        After it.
        """)
        let all = runs(styled)
        // Each row is a row of a table: set in the editor's font, so
        // that its columns line up.
        #expect(all.contains(Run(range: 9..<33, style: .table)))
        #expect(all.contains(Run(range: 34..<56, style: .table)))
        #expect(all.contains(Run(range: 57..<83, style: .table)))
        // Its heading is bold, and what is marked in a cell is marked.
        #expect(all.contains(Run(range: 9..<33, style: .strong)))
        #expect(all.contains(Run(range: 34..<35, style: .code)))
        #expect(all.contains(Run(range: 74..<77, style: .strong)))
    }

    @Test("A table need not have bars at its edges, and a bar that is escaped or in code is not the end of a cell")
    func tableCells() {
        #expect(HoverText.shown(hover("a | b\n--|--\n`x|y` | 1 \\| 2")) == "a    b\nx|y  1 | 2")
    }

    @Test("Lines with bars in them and no row of dashes under the first are text")
    func notTables() {
        #expect(HoverText.shown(hover("a | b\nc | d")) == "a | b c | d")
        #expect(HoverText.shown(hover("| a |\n| b |")) == "| a | | b |")
    }

    @Test("Text that is not Markdown has no styles, and what is cut keeps its styles within what is left")
    func plainAndCut() {
        let plain = HoverText.styled(hover("**not** bold", markdown: false))
        #expect(plain.text == "**not** bold")
        #expect(plain.runs.isEmpty)
        let cut = HoverText.styled(hover("```c\na\nb\nc\nd\n```"), lines: 2)
        #expect(cut.text == "a\nb\n...")
        #expect(runs(cut) == [Run(range: 0..<3, style: .block(language: "c"))])
    }

    @Test("A fence's language is colored by the pack of that name, or one of its usual short names")
    func fencePacks() {
        let packs = ["python", "rust", "typescript", "bash", "c"]
        #expect(HoverText.pack(forFence: "python", among: packs) == "python")
        #expect(HoverText.pack(forFence: "Python", among: packs) == "python")
        #expect(HoverText.pack(forFence: "py", among: packs) == "python")
        #expect(HoverText.pack(forFence: "rs", among: packs) == "rust")
        #expect(HoverText.pack(forFence: "ts", among: packs) == "typescript")
        #expect(HoverText.pack(forFence: "sh", among: packs) == "bash")
        // No pack, or no language named: plain.
        #expect(HoverText.pack(forFence: "cpp", among: packs) == nil)
        #expect(HoverText.pack(forFence: "go", among: packs) == nil)
        #expect(HoverText.pack(forFence: nil, among: packs) == nil)
    }

    @Test("A fence is colored by the pack that answers to its name, in any case: cpp is the C pack's")
    func fenceNamesOfPacks() {
        let languages = [
            LanguageNames(name: "c", names: ["c", "cpp", "c++", "cxx", "cc", "h"]),
            LanguageNames(name: "python", names: ["python", "py3", "py", "python3"]),
        ]
        #expect(HoverText.pack(forFence: "cpp", among: languages) == "c")
        #expect(HoverText.pack(forFence: "C++", among: languages) == "c")
        #expect(HoverText.pack(forFence: "CPP", among: languages) == "c")
        #expect(HoverText.pack(forFence: "c", among: languages) == "c")
        #expect(HoverText.pack(forFence: "py3", among: languages) == "python")
        #expect(HoverText.pack(forFence: "Python", among: languages) == "python")
        // No pack answers to it, or no language named: plain.
        #expect(HoverText.pack(forFence: "cobol", among: languages) == nil)
        #expect(HoverText.pack(forFence: "", among: languages) == nil)
        #expect(HoverText.pack(forFence: nil, among: languages) == nil)
    }

    @Test("A pack's own name comes before a name another pack answers to, and the first pack to answer wins")
    func fenceNamesInOrder() {
        let languages = [
            LanguageNames(name: "c", names: ["c", "go", "h"]),
            LanguageNames(name: "go", names: ["go", "golang"]),
            LanguageNames(name: "objc", names: ["objc", "h"]),
        ]
        #expect(HoverText.pack(forFence: "go", among: languages) == "go")
        #expect(HoverText.pack(forFence: "h", among: languages) == "c")
        #expect(HoverText.pack(forFence: "golang", among: languages) == "go")
    }

    @Test("A pack that lists no names is still found by its own, and by the usual short names")
    func fenceNamesNotListed() {
        let languages = [LanguageNames(name: "python", names: []), LanguageNames(name: "rust", names: [])]
        #expect(HoverText.pack(forFence: "python", among: languages) == "python")
        #expect(HoverText.pack(forFence: "py", among: languages) == "python")
        #expect(HoverText.pack(forFence: "rs", among: languages) == "rust")
        #expect(HoverText.pack(forFence: "cpp", among: languages) == nil)
    }

    // MARK: A signature

    private func help(_ signatures: [Servers.Signature], active: Int = 0, parameter: Int? = nil) -> Servers.SignatureHelp {
        Servers.SignatureHelp(signatures: signatures, active: active, activeParameter: parameter)
    }

    @Test("A signature is shown as the call is written, with where the parameter being typed is")
    func signature() {
        let print = Servers.Signature(label: "print(value, sep)", documentation: nil, parameters: [[6, 11], [13, 16]])
        #expect(HoverText.signature(help([print], parameter: 1)) == HoverText.Signature(text: "print(value, sep)", parameter: 13..<16))
        #expect(HoverText.signature(help([print], parameter: 0))?.parameter == 6..<11)
        #expect(HoverText.signature(help([print]))?.parameter == nil, "not known")
        #expect(HoverText.signature(help([print], parameter: 7))?.parameter == nil, "past the last one")
    }

    @Test("Of several signatures, the one that fits what has been typed is shown")
    func activeSignature() {
        let one = Servers.Signature(label: "f(a)", documentation: nil, parameters: [[2, 3]])
        let two = Servers.Signature(label: "f(a, b)", documentation: nil, parameters: [[2, 3], [5, 6]])
        #expect(HoverText.signature(help([one, two], active: 1, parameter: 1))?.text == "f(a, b)")
        #expect(HoverText.signature(help([one, two], active: 9))?.text == "f(a)", "one that is not there is the first")
        #expect(HoverText.signature(help([])) == nil)
    }

    // MARK: What is wrong at a place

    private func problem(
        _ line: UInt64, _ column: UInt64, _ endColumn: UInt64, _ severity: Servers.Severity, _ message: String,
        source: String? = nil, code: String? = nil
    ) -> Servers.Diagnostic {
        Servers.Diagnostic(
            line: line, column: column, endLine: line, endColumn: endColumn, severity: severity, message: message,
            source: source, code: code
        )
    }

    @Test("Something wrong is said in a line: how bad, what, and who says")
    func said() {
        #expect(problem(0, 0, 3, .error, "undefined name", source: "demo", code: "E1").said == "error: undefined name (demo E1)")
        #expect(problem(0, 0, 3, .warning, "unused", source: "demo").said == "warning: unused (demo)")
        #expect(problem(0, 0, 3, .hint, "could be shorter").said == "hint: could be shorter")
        #expect(problem(0, 0, 3, .info, "first line\nand more").said == "info: first line")
    }

    @Test("What is wrong at a place is whatever that place is in, or at either end of")
    func problemsAtAPlace() {
        let all = [
            problem(1, 6, 11, .error, "one"),
            problem(1, 0, 20, .warning, "whole line"),
            problem(2, 0, 3, .error, "elsewhere"),
        ]
        func at(_ line: UInt64, _ column: UInt64) -> [String] {
            all.filter { $0.contains(TextPosition(line: line, column: column)) }.map(\.message)
        }
        #expect(at(1, 8) == ["one", "whole line"])
        #expect(at(1, 6) == ["one", "whole line"], "at its start")
        #expect(at(1, 11) == ["one", "whole line"], "at its end")
        #expect(at(1, 12) == ["whole line"])
        #expect(at(0, 8) == [])
        // One over several lines holds every place between its ends.
        let wide = Servers.Diagnostic(
            line: 1, column: 5, endLine: 3, endColumn: 2, severity: .error, message: "wide", source: nil, code: nil
        )
        #expect(wide.contains(TextPosition(line: 2, column: 0)))
        #expect(!wide.contains(TextPosition(line: 1, column: 4)))
        #expect(!wide.contains(TextPosition(line: 3, column: 3)))
    }

    // MARK: Completions

    private func item(
        _ label: String, sort: String? = nil, filter: String? = nil, insert: String? = nil, replace: Servers.Span? = nil,
        extra: [Servers.TextEdit] = [], preselect: Bool = false
    ) -> Servers.CompletionItem {
        Servers.CompletionItem(
            label: label, kind: nil, detail: nil, documentation: nil, insert: insert ?? label, replace: replace,
            sort: sort ?? label, filter: filter ?? label, extra: extra, preselect: preselect
        )
    }

    private func list(_ items: [Servers.CompletionItem], prefix: String = "", incomplete: Bool = false) -> CompletionList {
        CompletionList(
            Servers.Completions(items: items, incomplete: incomplete), anchor: TextPosition(line: 4, column: 2), prefix: prefix
        )
    }

    @Test("With nothing typed, everything is offered in the order the server sorts by")
    func everything() {
        let offered = list([item("zeta", sort: "1"), item("alpha", sort: "2"), item("beta", sort: "2")])
        #expect(offered.shown.map(\.label) == ["zeta", "alpha", "beta"])
        #expect(offered.selection == 0)
        #expect(offered.selected?.label == "zeta")
        #expect(!offered.isEmpty)
    }

    @Test("What is typed narrows the list: what starts with it first, then what holds its letters in order")
    func narrowing() {
        var offered = list([item("append"), item("clear"), item("pop"), item("copy"), item("PREPEND")])
        offered.narrow(to: "p")
        #expect(offered.shown.map(\.label) == ["pop", "PREPEND", "append", "copy"])
        offered.narrow(to: "pe")
        #expect(offered.shown.map(\.label) == ["PREPEND", "append"], "capitals do not matter; `copy` has no e after its p")
        offered.narrow(to: "pex")
        #expect(offered.isEmpty)
        #expect(offered.selected == nil)
        // Less typed (a letter deleted) widens it again.
        offered.narrow(to: "p")
        #expect(offered.shown.count == 4)
    }

    @Test("A list made with something already typed starts narrowed")
    func startsNarrowed() {
        #expect(list([item("append"), item("clear")], prefix: "cl").shown.map(\.label) == ["clear"])
    }

    @Test("What typing is matched against is what the server says, not what the list shows")
    func filterText() {
        var offered = list([item("to_string()", filter: "to_string"), item("total")])
        offered.narrow(to: "to_s")
        #expect(offered.shown.map(\.label) == ["to_string()"])
    }

    @Test("The selection starts on what the server would pick, moves, and stops at the ends")
    func selecting() {
        var offered = list([item("a"), item("b", preselect: true), item("c")])
        #expect(offered.selected?.label == "b")
        offered.move(by: 1)
        #expect(offered.selected?.label == "c")
        offered.move(by: 5)
        #expect(offered.selected?.label == "c")
        offered.move(by: -9)
        #expect(offered.selected?.label == "a")
    }

    @Test("Narrowing keeps what is selected selected while it is still offered")
    func selectionThroughNarrowing() {
        var offered = list([item("pop"), item("push"), item("append")])
        #expect(offered.shown.map(\.label) == ["append", "pop", "push"])
        offered.move(by: 2)
        #expect(offered.selected?.label == "push")
        offered.narrow(to: "p")
        #expect(offered.selected?.label == "push")
        offered.narrow(to: "po")
        #expect(offered.selected?.label == "pop", "gone, so the first")
    }

    @Test("Choosing one replaces what has been typed of the word with what it inserts")
    func choosing() {
        let offered = list([item("append(object)", insert: "append")], prefix: "ap")
        let edits = offered.edits(for: offered.shown[0], caret: TextPosition(line: 4, column: 4))
        #expect(edits == [Servers.TextEdit(line: 4, column: 2, endLine: 4, endColumn: 4, text: "append")])
    }

    @Test("One that says what it replaces replaces that, up to the caret, and brings its other changes")
    func choosingWithARange() {
        let also = Servers.TextEdit(line: 0, column: 0, endLine: 0, endColumn: 0, text: "import x\n")
        let ranged = item(
            "x.append", replace: Servers.Span(line: 4, column: 0, endLine: 4, endColumn: 3), extra: [also]
        )
        let offered = list([ranged], prefix: "a")
        // More has been typed since the server answered: the caret is
        // past where its range ended.
        let edits = offered.edits(for: ranged, caret: TextPosition(line: 4, column: 5))
        #expect(edits == [Servers.TextEdit(line: 4, column: 0, endLine: 4, endColumn: 5, text: "x.append"), also])
    }

    @Test("Whether typing more should ask the server again")
    func incomplete() {
        #expect(list([item("a")], incomplete: true).incomplete)
        #expect(!list([item("a")]).incomplete)
    }

    // MARK: Which keys set things off

    @Test("Until a server says which keys it wants to hear of, or if it names none, the usual ones")
    func usualKeys() {
        #expect(AssistKeys(nil) == .usual)
        #expect(AssistKeys(Servers.Triggers(completion: [], signature: [], signatureAgain: [])) == .usual)
        let keys = AssistKeys.usual
        #expect(keys.asksCompletion("."))
        #expect(!keys.asksCompletion(":"))
        #expect(keys.asksSignature("(", showing: false))
        #expect(keys.asksSignature(",", showing: false))
        #expect(!keys.asksSignature(")", showing: true))
    }

    @Test("A server's own keys are the ones that ask it, and a key to ask again asks only while a signature is shown")
    func serversKeys() {
        let keys = AssistKeys(Servers.Triggers(completion: [":", "::"], signature: ["<"], signatureAgain: [";"]))
        #expect(keys.asksCompletion(":"))
        #expect(!keys.asksCompletion("."), "the usual key is not the server's")
        #expect(keys.asksSignature("<", showing: false))
        #expect(!keys.asksSignature("(", showing: false))
        #expect(!keys.asksSignature(";", showing: false))
        #expect(keys.asksSignature(";", showing: true))
        #expect(keys.asksSignature("<", showing: true))
        // A server that names keys for one thing and not another has the
        // usual keys for the other.
        let some = AssistKeys(Servers.Triggers(completion: ["@"], signature: [], signatureAgain: []))
        #expect(some.asksCompletion("@") && !some.asksCompletion("."))
        #expect(some.asksSignature("(", showing: false) && some.asksSignature(",", showing: false))
    }

    @Test("A server's keys are read as the engine writes them")
    func readingKeys() throws {
        let said = """
        {"id": 1, "name": "fake", "root": "/p", "state": "running", "can": ["completion"],
         "triggers": {"completion": ["."], "signature": ["("], "signature_again": [","]}}
        """
        let decoder = JSONDecoder()
        decoder.keyDecodingStrategy = .convertFromSnakeCase
        let server = try decoder.decode(Servers.Server.self, from: Data(said.utf8))
        #expect(server.triggers == Servers.Triggers(completion: ["."], signature: ["("], signatureAgain: [","]))
        let unknown = try decoder.decode(
            Servers.Server.self, from: Data("{\"id\": 1, \"name\": \"f\", \"root\": \"/p\", \"state\": \"starting\"}".utf8)
        )
        #expect(unknown.triggers == nil)
    }
}
