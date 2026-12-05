import AppKit
import DriftCore
import Testing
@testable import DriftUI

/// More of git's views beside a window: a file's changes colored as
/// its language, some lines of a hunk staged, unstaged, and discarded,
/// the log read a page at a time, blame kept to the text as it is
/// typed, and a file in conflict settled a place at a time.
@MainActor
@Suite("Git views in a window, further")
struct GitViewsDepthWindowTests {
    private final class Kept {
        var folders: [RepoFolder] = []
        var controllers: [EditorWindowController] = []
    }

    private let kept = Kept()

    private static let root = URL(fileURLWithPath: #filePath)
        .deletingLastPathComponent().deletingLastPathComponent().deletingLastPathComponent()

    private func window(_ prepare: (RepoFolder) throws -> Void = { _ in }) throws -> (EditorWindowController, RepoFolder) {
        let folder = try RepoFolder()
        try prepare(folder)
        kept.folders.append(folder)
        let controller = try folder.window()
        kept.controllers.append(controller)
        try settle(controller)
        return (controller, folder)
    }

    /// Waits until git has answered everything the window has asked,
    /// and whatever those answers made it ask.
    private func settle(_ controller: EditorWindowController) throws {
        let deadline = Date().addingTimeInterval(30)
        while let asked = controller.gitAsked.first, Date() < deadline {
            try controller.git.wait(for: asked, timeout: 30)
        }
        #expect(controller.gitAsked.isEmpty, "git never answered")
    }

    /// Waits, for as long as a busy machine needs, until `done`.
    private func wait(_ controller: EditorWindowController, until done: () -> Bool) throws {
        let deadline = Date().addingTimeInterval(30)
        while !done(), Date() < deadline {
            RunLoop.current.run(until: Date().addingTimeInterval(0.02))
            try settle(controller)
        }
    }

    private func rows(_ controller: EditorWindowController) -> [String] {
        (controller.gitViews.diffView?.sheet.rows ?? []).map { "\($0.kind) \($0.text)" }
    }

    private func key(_ characters: String, code: UInt16 = 0, shift: Bool = false) throws -> NSEvent {
        try #require(NSEvent.keyEvent(
            with: .keyDown, location: .zero, modifierFlags: shift ? [.shift] : [], timestamp: 0, windowNumber: 0, context: nil,
            characters: characters, charactersIgnoringModifiers: characters, isARepeat: false, keyCode: code
        ))
    }

    private func arrow(_ key: Int, shift: Bool = false) throws -> NSEvent {
        try self.key(String(UnicodeScalar(UInt16(key))!), shift: shift)
    }

    /// The middle of row `index` of the diff view, in its text.
    private func middle(of index: Int, in view: DiffView) -> CGPoint {
        let frame = view.rowFrame(index)
        return CGPoint(x: frame.minX + 200, y: frame.midY)
    }

    // MARK: Color

    @Test("A file's changes are colored as the file's language, each side as its own text")
    func color() throws {
        let (controller, folder) = try window { folder in
            try folder.write("m.py", "def area(width):\n    return width * width\n")
            try folder.commit("a function")
            try folder.write("m.py", "def area(side):\n    return side * side\n")
        }
        try controller.editorDocument.session.configureSyntax(
            packs: Self.root.appendingPathComponent("packs"), grammars: Self.root.appendingPathComponent("build/grammars")
        )
        _ = folder
        controller.showChanges(of: "m.py")
        try settle(controller)
        let sheet = try #require(controller.gitViews.diffView?.sheet)
        #expect(rows(controller) == [
            "heading Changes", "hunk @@ -1,2 +1,2 @@", "removed def area(width):", "removed     return width * width",
            "added def area(side):", "added     return side * side",
        ])
        let keyword = SyntaxStretch(range: 0..<3, role: .keyword)
        #expect(sheet.rows[2].colors.contains(keyword), "def, on the old side: \(sheet.rows[2].colors)")
        #expect(sheet.rows[4].colors.contains(keyword), "and on the new: \(sheet.rows[4].colors)")
        #expect(sheet.rows[5].colors.contains(SyntaxStretch(range: 4..<10, role: .keyword)), "return: \(sheet.rows[5].colors)")
        #expect(sheet.rows[1].colors.isEmpty)

        // A file that is not Python is not colored as Python.
        try folder.write("a.txt", "def area(side):\n")
        controller.showChanges(of: "a.txt")
        try settle(controller)
        #expect(rows(controller).last == "added def area(side):")
        #expect(controller.gitViews.diffView?.sheet.rows.last?.colors.contains(keyword) == false)
    }

    // MARK: Some lines of a hunk

    /// A committed file of five lines, of which the second has since
    /// been replaced by two and the fourth removed, all one hunk:
    /// ` a`, `-b`, `+B1`, `+B2`, ` c`, `-d`, ` e`.
    private func oneHunkOfSeveralChanges(_ folder: RepoFolder) throws {
        try folder.write("f.txt", "a\nb\nc\nd\ne\n")
        try folder.commit("five lines")
        try folder.write("f.txt", "a\nB1\nB2\nc\ne\n")
    }

    @Test("Lines chosen in a hunk are staged, unstaged, and discarded by themselves, discarding only once that has been agreed to")
    func someLines() throws {
        let (controller, folder) = try window(oneHunkOfSeveralChanges)
        controller.showChanges(of: "f.txt")
        try settle(controller)
        let view = try #require(controller.gitViews.diffView)
        #expect(rows(controller) == [
            "heading Changes", "hunk @@ -1,5 +1,5 @@", "context a", "removed b", "added B1", "added B2", "context c", "removed d", "context e",
        ])
        let hunk = DiffSheet.HunkID(part: .notStaged, index: 0)
        #expect(view.buttons(of: hunk).map { view.title(of: $0.action) } == ["Stage", "Discard"])

        // `+B2` clicked, and the choice taken on to `-d` with Shift.
        view.click(at: middle(of: 5, in: view))
        #expect(view.sheet.lines == 5...5)
        view.click(at: middle(of: 7, in: view), extending: true)
        #expect(view.sheet.chosenLines == [3, 5])
        #expect(view.buttons(of: hunk).map { view.title(of: $0.action) } == ["Stage Lines", "Discard Lines"])
        view.keyDown(with: try key(" "))
        try settle(controller)
        #expect(try folder.git("show", ":f.txt") == "a\nb\nB2\nc\ne\n", "the index gains B2 and loses d, and nothing else")
        #expect(try folder.read("f.txt") == "a\nB1\nB2\nc\ne\n")
        #expect(controller.notice == "Staged 2 lines of f.txt")
        #expect(view.sheet.lines == nil, "read again, the hunk is whole")
        #expect(rows(controller) == [
            "heading Staged", "hunk @@ -1,5 +1,5 @@", "context a", "context b", "added B2", "context c", "removed d", "context e",
            "heading Changes", "hunk @@ -1,5 +1,5 @@", "context a", "removed b", "added B1", "context B2", "context c", "context e",
        ])

        // Of what is staged, `-d` taken back, with the keyboard: into
        // the hunk at its first change, down two, and Space.
        view.sheet.select(DiffSheet.HunkID(part: .staged, index: 0))
        view.keyDown(with: try arrow(NSRightArrowFunctionKey))
        #expect(view.sheet.lines == 4...4)
        view.keyDown(with: try arrow(NSDownArrowFunctionKey))
        view.keyDown(with: try arrow(NSDownArrowFunctionKey))
        #expect(view.sheet.lines == 6...6)
        view.keyDown(with: try key(" "))
        try settle(controller)
        #expect(try folder.git("show", ":f.txt") == "a\nb\nB2\nc\nd\ne\n")
        #expect(controller.notice == "Unstaged 1 line of f.txt")

        // Of what is not staged, `+B1` discarded: asked first.
        let row = try #require(view.sheet.rows.firstIndex { $0.kind == .added && $0.text == "B1" })
        view.click(at: middle(of: row, in: view))
        folder.agree = false
        view.keyDown(with: try key("\u{7f}"))
        try settle(controller)
        #expect(folder.questions.count == 1)
        #expect(try folder.read("f.txt") == "a\nB1\nB2\nc\ne\n")
        folder.agree = true
        view.keyDown(with: try key("\u{7f}"))
        try settle(controller)
        #expect(try folder.read("f.txt") == "a\nB2\nc\ne\n")

        // The left arrow comes out to the hunk whole.
        view.keyDown(with: try arrow(NSRightArrowFunctionKey))
        #expect(view.sheet.lines != nil)
        view.keyDown(with: try arrow(NSLeftArrowFunctionKey))
        #expect(view.sheet.lines == nil)
    }

    // MARK: The log, a page at a time

    @Test("The drawn log reads its next page when its end comes into view, and the graph's lines go on across pages")
    func pages() throws {
        let (controller, folder) = try window { folder in
            // A side line that leaves the first commit and is merged
            // five commits later: its line passes every page.
            try folder.git("switch", "-q", "-c", "side")
            try folder.write("side.txt", "side\n")
            try folder.commit("on the side")
            try folder.git("switch", "-q", "main")
            for number in 1...5 {
                try folder.write("a.txt", "a \(number)\n")
                try folder.commit("main \(number)")
            }
            try folder.git("merge", "-q", "--no-ff", "-m", "merge side", "side")
        }
        _ = folder
        let views = controller.gitViews
        views.logPage = 3
        controller.showHistory(nil)
        try settle(controller)
        let log = try #require(views.logView)
        #expect(log.log.commits.count == 3, "the first page")
        #expect(log.log.waiting.count == 2, "two lines go on under it")

        // Choosing a commit near the end reads the next page.
        log.choose(2)
        try settle(controller)
        #expect(log.log.commits.count == 6)
        #expect(log.selection == 2, "what was chosen stays chosen")
        // So does its end coming into view.
        log.scrolled()
        try settle(controller)
        #expect(log.log.commits.count == 8, "all of them: a page that is not full is the last")
        log.scrolled()
        try settle(controller)
        #expect(log.log.commits.count == 8)
        #expect(controller.gitAsked.isEmpty, "and no more is asked for")

        // Drawn as it would be read at once.
        var whole: Git.Log?
        let workspace = try #require(controller.workspace)
        let asked = try controller.git.log(in: workspace, count: 50, all: true) { whole = try? $0.get() }
        try controller.git.wait(for: asked, timeout: 30)
        #expect(log.log.commits.map(\.id) == whole?.commits.map(\.id))
        #expect(log.log.graph == whole?.graph)
        #expect(log.columns == 2)
        #expect(log.log.graph[3].through == [1], "the side's line passes a commit of the second page")
    }

    // MARK: Blame as the text changes

    @Test("Blame is read again a moment after the text changes")
    func blameFollowsText() throws {
        let (controller, _) = try window { folder in
            try folder.write("a.txt", "one\ntwo\n")
            try folder.commit("two lines")
        }
        controller.gitViews.blameDelay = 0.05
        controller.openFile("a.txt")
        try settle(controller)
        controller.toggleBlame(nil)
        try settle(controller)
        let view = try #require(controller.gitViews.blameView)
        #expect(view.lines == ["one", "two"])
        view.selection = 1

        controller.window?.makeFirstResponder(controller.editor)
        controller.editor.insertText("typed\n", replacementRange: NSRange(location: NSNotFound, length: 0))
        #expect(view.lines == ["one", "two"], "not at once: a moment after the typing stops")
        try wait(controller) { view.lines.count == 3 }
        #expect(controller.gitViews.blameView === view, "the same view, shown again")
        #expect(view.lines == ["typed", "one", "two"])
        #expect(view.sheet.gutter(at: 0) == "Not committed yet")
        #expect(view.sheet.runs.map(\.lines) == [0..<1, 1..<3])
        #expect(view.selection == 1, "the selection stays where it was")

        // Typing in another file does not ask about this one.
        controller.openFile("b.txt")
        try settle(controller)
        controller.editor.insertText("x", replacementRange: NSRange(location: NSNotFound, length: 0))
        RunLoop.current.run(until: Date().addingTimeInterval(0.3))
        try settle(controller)
        #expect(view.lines == ["typed", "one", "two"])
    }

    // MARK: A conflict

    /// `a.txt` changed in two places on `main` and on `topic`, and
    /// `topic` merged into `main`: in conflict in both places.
    private func inConflict(_ folder: RepoFolder) throws {
        let lines = { (changes: [Int: String]) in (1...9).map { "\(changes[$0] ?? "line \($0)")\n" }.joined() }
        try folder.write("a.txt", lines([:]))
        try folder.commit("nine lines")
        try folder.git("switch", "-q", "-c", "topic")
        try folder.write("a.txt", lines([2: "two, theirs", 8: "eight, theirs"]))
        try folder.commit("theirs")
        try folder.git("switch", "-q", "main")
        try folder.write("a.txt", lines([2: "two, ours", 8: "eight, ours"]))
        try folder.commit("ours")
        #expect(throws: RepoFolder.Refused.self) { try folder.git("merge", "-q", "topic") }
    }

    @Test("A file in conflict is shown a place at a time, and each is settled by itself in the file")
    func conflict() throws {
        let (controller, folder) = try window(inConflict)
        controller.showChanges(of: "a.txt")
        try settle(controller)
        let view = try #require(controller.gitViews.diffView)
        #expect(controller.gitViews.diffPanel?.title == "Conflicts in a.txt")
        #expect(rows(controller) == [
            "heading Conflicts",
            "hunk Conflict 1 of 2, lines 2 to 6", "note Ours: HEAD", "ours two, ours", "note Theirs: topic", "theirs two, theirs",
            "hunk Conflict 2 of 2, lines 12 to 16", "note Ours: HEAD", "ours eight, ours", "note Theirs: topic", "theirs eight, theirs",
        ])
        let first = DiffSheet.HunkID(part: .conflict, index: 0)
        #expect(view.buttons(of: first).map { view.title(of: $0.action) } == ["Ours", "Theirs", "Both"])

        // The first settled with their side, by its button: the file
        // on disk has it, and the other place is still in conflict.
        let theirs = try #require(view.buttons(of: first).first { $0.action == .takeTheirs })
        view.click(at: CGPoint(x: theirs.frame.midX, y: theirs.frame.midY))
        try settle(controller)
        let text = try folder.read("a.txt")
        #expect(text.hasPrefix("line 1\ntwo, theirs\nline 3\n"))
        #expect(text.contains("<<<<<<< HEAD\neight, ours\n"))
        #expect(rows(controller) == [
            "heading Conflicts",
            "hunk Conflict 1 of 1, lines 8 to 12", "note Ours: HEAD", "ours eight, ours", "note Theirs: topic", "theirs eight, theirs",
        ])
        #expect(controller.notice == "Took their side of a conflict in a.txt")
        #expect(try folder.git("status", "--porcelain").hasPrefix("UU a.txt"), "git is told nothing until the file is staged")

        // The second with both, by the keyboard.
        view.keyDown(with: try key("b"))
        try settle(controller)
        #expect(try folder.read("a.txt") == "line 1\ntwo, theirs\nline 3\nline 4\nline 5\nline 6\nline 7\neight, ours\neight, theirs\nline 9\n")
        #expect(rows(controller) == ["heading Conflicts", "note No conflict marks are left: stage the file to settle it"])
        #expect(controller.notice == "Took both sides of the last conflict in a.txt: stage it to settle it")

        // Staged, it is in conflict no longer, and its changes are
        // what the view shows.
        let workspace = try #require(controller.workspace)
        let staged = try controller.git.stage(["a.txt"], in: workspace) { _ in }
        try controller.git.wait(for: staged, timeout: 30)
        try wait(controller) { rows(controller).first == "heading Staged" }
        #expect(rows(controller).first == "heading Staged", "\(rows(controller))")
        #expect(controller.gitViews.diffPanel?.title == "Changes to a.txt")
    }

    @Test("A place in conflict in a file that is open is settled in the window's text, where it can be undone")
    func conflictInAnOpenFile() throws {
        let (controller, folder) = try window(inConflict)
        controller.openFile("a.txt")
        try settle(controller)
        let before = try folder.read("a.txt")
        controller.showChanges(of: "a.txt")
        try settle(controller)
        let view = try #require(controller.gitViews.diffView)
        view.keyDown(with: try key("o"))
        try settle(controller)
        let info = try controller.editorDocument.info()
        let text = try controller.editorDocument.text(in: TextRange(start: 0, end: info.length))
        #expect(text.hasPrefix("line 1\ntwo, ours\nline 3\n"))
        #expect(info.dirty, "the window's text, not yet the file's")
        #expect(try folder.read("a.txt") == before)
        #expect(view.sheet.hunks.count == 1, "the view shows the window's text")
        try controller.editorDocument.undo()
        #expect(try controller.editorDocument.text(in: TextRange(start: 0, end: controller.editorDocument.info().length)) == before)
    }
}
