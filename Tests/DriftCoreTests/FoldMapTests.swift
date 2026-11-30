import Testing
@testable import DriftCore

/// Which row each line of a document is on when some lines are folded
/// away, and which line is on each row; and folding a document through
/// the engine.
@Suite("FoldMap")
struct FoldMapTests {
    /// Lines 2 and 3 hidden under line 1, and 7 through 9 under line 6.
    private let two = FoldMap(hidden: [2...3, 7...9])

    @Test("With nothing folded, a line is on the row of its own number")
    func nothing() {
        let map = FoldMap.none
        #expect(map.isEmpty)
        #expect(map.row(of: 0) == 0)
        #expect(map.row(of: 41) == 41)
        #expect(map.line(atRow: 41) == 41)
        #expect(!map.isHidden(3))
        #expect(map.shown(of: 100) == 100)
    }

    @Test("Lines after a fold are on rows that many higher up")
    func rows() {
        #expect(!two.isEmpty)
        #expect((0...11).map { two.row(of: $0) } == [0, 1, 1, 1, 2, 3, 4, 4, 4, 4, 5, 6])
    }

    @Test("A hidden line is on the row of the line it is folded under")
    func hiddenRows() {
        #expect(two.row(of: 2) == two.row(of: 1))
        #expect(two.row(of: 9) == two.row(of: 6))
        #expect([1, 2, 3, 4, 6, 7, 9, 10].map { two.isHidden($0) } == [false, true, true, false, false, true, true, false])
    }

    @Test("Each row has the line that is in view on it")
    func lines() {
        #expect((0...6).map { two.line(atRow: $0) } == [0, 1, 4, 5, 6, 10, 11])
        // Rows and lines go back and forth for every line in view.
        for line in [0, 1, 4, 5, 6, 10, 11, 250] as [UInt64] {
            #expect(two.line(atRow: two.row(of: line)) == line)
        }
    }

    @Test("A document shows its lines less the hidden ones")
    func shown() {
        #expect(two.shown(of: 12) == 7)
        #expect(two.shown(of: 0) == 0)
        // A fold that runs to the last line.
        #expect(FoldMap(hidden: [1...4]).shown(of: 5) == 1)
    }

    @Test("Stretches given out of order, touching, or overlapping are put right")
    func untidy() {
        let map = FoldMap(hidden: [7...9, 2...3, 4...4, 8...10])
        #expect(map.hidden == [2...4, 7...10])
        #expect(map.row(of: 5) == 2)
        #expect(map.line(atRow: 4) == 11)
    }

    @Test("A place between rows keeps how far between it is")
    func fractions() {
        // Half way down row 2, which is line 4, is half way down line 4.
        #expect(two.line(atRowOffset: 2.5) == 4.5)
        #expect(two.rowOffset(ofLine: 4.5) == 2.5)
        #expect(two.line(atRowOffset: 0.25) == 0.25)
        #expect(two.rowOffset(ofLine: 10) == 5)
        // A place in a hidden line is the end of the row above it.
        #expect(two.rowOffset(ofLine: 2.5) == 2)
        #expect(two.rowOffset(ofLine: -3) == -3, "space above the text is itself")
    }

    // MARK: Through the engine

    private let source = "class A:\n    def f(self):\n        x = 1\n        return x\n\n    def g(self):\n        pass\n\ny = 3\n"

    @Test("A document folds at a line, and every answer says what is hidden")
    func folding() throws {
        let document = try EditorDocument.untitled(in: EngineSession(), text: source)
        #expect(try document.refresh().folds == FoldMap.none)
        let folded = try document.fold(at: 1)
        #expect(folded.folds == FoldMap(hidden: [2...3]))
        #expect(document.state?.folds == FoldMap(hidden: [2...3]), "and the document keeps it")
        #expect(try document.unfold(at: 1).folds.isEmpty)
        #expect(try document.toggleFold(at: 5).folds == FoldMap(hidden: [6...6]))
        #expect(try document.toggleFold(at: 5).folds.isEmpty)
        #expect(try document.foldAll().folds == FoldMap(hidden: [1...6]))
        #expect(try document.unfoldAll().folds.isEmpty)
    }

    @Test("With no line named, a document folds where its cursors are")
    func foldingAtTheCaret() throws {
        let document = try EditorDocument.untitled(in: EngineSession(), text: source)
        try document.setCursor(TextPosition(line: 3, column: 9))
        let folded = try document.fold()
        #expect(folded.folds == FoldMap(hidden: [2...3]))
        #expect(folded.caret == TextPosition(line: 1, column: 16), "the caret is moved out of what went")
        #expect(try document.unfold().folds.isEmpty)
    }

    @Test("A view's lines say which they are and whether a fold starts on them")
    func viewport() throws {
        let document = try EditorDocument.untitled(in: EngineSession(), text: source)
        try document.fold(at: 1)
        let seen = document.session.withViewport(view: document.view, firstLine: 0, count: 4) { viewport in
            (0..<Int(viewport.line_count)).map { [Int(viewport.lines[$0].number), Int(viewport.lines[$0].fold)] }
        }
        #expect(seen == [[0, 1], [1, 2], [4, 0], [5, 1]])
    }
}
