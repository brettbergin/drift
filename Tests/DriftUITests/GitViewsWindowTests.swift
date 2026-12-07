import AppKit
import DriftCore
import Testing
@testable import DriftUI

/// What git shows in views of their own beside a window: a file's
/// changes, staged and not, a hunk at a time; the log drawn as a graph,
/// with a chosen commit's message and files; and a file's lines with
/// who last changed each.
@MainActor
@Suite("Git views in a window")
struct GitViewsWindowTests {
    private final class Kept {
        var folders: [RepoFolder] = []
        var controllers: [EditorWindowController] = []
    }

    private let kept = Kept()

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

    /// The rows of the diff view, as a test reads them.
    private func rows(_ controller: EditorWindowController) -> [String] {
        (controller.gitViews.diffView?.sheet.rows ?? []).map { "\($0.kind) \($0.text)" }
    }

    /// Ten lines, so that changes at the top and the bottom are hunks
    /// of their own.
    private static let ten = (1...10).map { "line \($0)\n" }.joined()

    private static func ten(_ changes: [Int: String]) -> String {
        (1...10).map { "\(changes[$0] ?? "line \($0)")\n" }.joined()
    }

    /// A file with a change at its top that is staged, and one at its
    /// bottom that is not.
    private func stagedAndNot(_ folder: RepoFolder) throws {
        try folder.write("a.txt", Self.ten)
        try folder.commit("ten lines")
        try folder.write("a.txt", Self.ten([1: "line one"]))
        try folder.git("add", "a.txt")
        try folder.write("a.txt", Self.ten([1: "line one", 10: "line ten"]))
    }

    // MARK: A file's changes

    @Test("Show File Changes shows what is staged of the file in front and what is not, with what changed inside each line")
    func fileChanges() throws {
        let (controller, _) = try window(stagedAndNot)
        controller.openFile("a.txt")
        try settle(controller)
        #expect(controller.validateMenuItem(NSMenuItem(title: "", action: #selector(EditorWindowController.showFileChanges(_:)), keyEquivalent: "")))
        controller.showFileChanges(nil)
        try settle(controller)
        #expect(controller.gitViews.diffPanel?.isVisible == true)
        #expect(controller.gitViews.diffPanel?.title == "Changes to a.txt")
        #expect(rows(controller) == [
            "heading Staged", "hunk @@ -1,4 +1,4 @@", "removed line 1", "added line one", "context line 2", "context line 3",
            "context line 4",
            // git says what the hunk is inside of, as it guesses it.
            "heading Changes", "hunk @@ -7,4 +7,4 @@ line 6", "context line 7", "context line 8", "context line 9", "removed line 10",
            "added line ten",
        ])
        let view = try #require(controller.gitViews.diffView)
        let added = try #require(view.sheet.rows.last)
        #expect(added.marks.map { (added.text as NSString).substring(with: NSRange($0)) } == ["ten"])
        #expect(view.sheet.selected == DiffSheet.HunkID(part: .staged, index: 0), "the first hunk is selected")
        #expect(controller.gitViews.diffPanel?.firstResponder === view, "the keyboard is in the view")
    }

    @Test("A hunk is staged, unstaged, and discarded from the view, discarding only once that has been agreed to")
    func hunks() throws {
        let (controller, folder) = try window(stagedAndNot)
        controller.openFile("a.txt")
        try settle(controller)
        controller.showFileChanges(nil)
        try settle(controller)
        let view = try #require(controller.gitViews.diffView)

        // Unstage the staged one, by its button.
        let unstage = try #require(view.buttons(of: DiffSheet.HunkID(part: .staged, index: 0)).first)
        #expect(unstage.action == .unstage)
        view.click(at: CGPoint(x: unstage.frame.midX, y: unstage.frame.midY))
        try settle(controller)
        #expect(try folder.git("diff", "--cached", "--name-only").isEmpty, "nothing is staged")
        #expect(rows(controller).first == "heading Changes")
        #expect(view.sheet.hunks.count == 2, "both changes are not staged now")

        // Stage the second, with the keyboard: it goes to Staged.
        view.sheet.select(DiffSheet.HunkID(part: .notStaged, index: 1))
        view.keyDown(with: try key(" "))
        try settle(controller)
        #expect(try folder.git("diff", "--cached").contains("+line ten"))
        #expect(try !folder.git("diff", "--cached").contains("+line one"))
        #expect(view.sheet.selected?.part == .notStaged, "the selection stays in its part")

        // Discard the one that is left: asked first, and not done if
        // not agreed to.
        folder.agree = false
        view.keyDown(with: try key("\u{7f}"))
        try settle(controller)
        #expect(folder.questions.map(\.message) == ["Discard this change to a.txt?"])
        #expect(try folder.read("a.txt").hasPrefix("line one\n"))
        folder.agree = true
        view.keyDown(with: try key("\u{7f}"))
        try settle(controller)
        #expect(try folder.read("a.txt") == Self.ten([10: "line ten"]))
        #expect(rows(controller).first == "heading Staged")
        #expect(view.sheet.hunks == [DiffSheet.HunkID(part: .staged, index: 0)])
    }

    @Test("A file git does not know yet is staged whole from its one hunk")
    func newFile() throws {
        let (controller, folder) = try window { try $0.write("new.txt", "one\ntwo\n") }
        controller.openFile("new.txt")
        try settle(controller)
        controller.showFileChanges(nil)
        try settle(controller)
        let view = try #require(controller.gitViews.diffView)
        #expect(rows(controller) == ["heading Changes", "hunk @@ -0,0 +1,2 @@", "added one", "added two"])
        view.keyDown(with: try key(" "))
        try settle(controller)
        #expect(try folder.short().contains("A  new.txt"))
    }

    @Test("In the list of changes, the right arrow shows the selected file's changes")
    func fromTheList() throws {
        let (controller, _) = try window(stagedAndNot)
        controller.showChanges(nil)
        let list = controller.changesPanel.list
        let index = try #require(list.changes.rows.firstIndex { $0.path == "a.txt" && $0.section == .staged })
        list.changes.select(index)
        list.keyDown(with: try key(String(UnicodeScalar(UInt16(NSRightArrowFunctionKey))!), code: 124))
        try settle(controller)
        #expect(controller.gitViews.diffPanel?.title == "Changes to a.txt")
        #expect(rows(controller).first == "heading Staged")
    }

    @Test("Return in the view opens the file at the hunk's first line")
    func openingAtAHunk() throws {
        let (controller, _) = try window(stagedAndNot)
        controller.showFileChanges(nil)
        #expect(controller.statusText.hasPrefix("There is no file here to show the changes of   "), "\(controller.statusText)")
        controller.openFile("b.txt")
        controller.openFile("a.txt")
        try settle(controller)
        controller.showFileChanges(nil)
        try settle(controller)
        let view = try #require(controller.gitViews.diffView)
        view.sheet.select(DiffSheet.HunkID(part: .notStaged, index: 0))
        controller.select(controller.tabs[0])
        view.keyDown(with: try key("\r"))
        #expect(controller.currentTab.title == "a.txt")
        #expect(try controller.editorDocument.info().caret.line == 9, "the first changed line, line ten")
    }

    // MARK: The log, drawn

    /// A branch merged back: two lines of history that meet.
    private func merged(_ folder: RepoFolder) throws {
        try folder.git("switch", "-q", "-c", "side")
        try folder.write("side.txt", "side\n")
        try folder.commit("on the side")
        try folder.git("switch", "-q", "main")
        try folder.write("a.txt", "a, on main\n")
        try folder.commit("on main")
        try folder.git("merge", "-q", "--no-ff", "-m", "merge side\n\nBringing in what was on the side.", "side")
    }

    @Test("Show History draws the graph beside the log; a chosen commit shows its message and files, each of which opens in the diff view")
    func history() throws {
        let (controller, folder) = try window(merged)
        let merge = try folder.head()
        controller.showHistory(nil)
        try settle(controller)
        let views = controller.gitViews
        #expect(views.logPanel?.isVisible == true)
        let log = try #require(views.logView)
        // Every commit before its parents; the two between, which
        // were made at one moment, in git's order.
        #expect(log.log.commits.map(\.subject).first == "merge side")
        #expect(log.log.commits.map(\.subject).last == "first")
        #expect(Set(log.log.commits.map(\.subject)) == ["merge side", "on main", "on the side", "first"])
        #expect(log.showsGraph)
        #expect(log.columns == 2, "two lines of history")
        #expect(log.log.graph.first?.strokes.count == 2, "the merge goes on down in two lines")
        // The first is chosen at once.
        #expect(log.selection == 0)
        #expect(views.messageView?.string == "merge side\n\nBringing in what was on the side.")
        #expect(views.filesView?.files.map(\.path) == ["side.txt"])
        #expect(views.shown?.commit.id == merge)

        // The arrow chooses the next.
        log.keyDown(with: try key(String(UnicodeScalar(UInt16(NSDownArrowFunctionKey))!), code: 125))
        try settle(controller)
        #expect(log.selection == 1)
        #expect(views.messageView?.string == log.log.commits[1].subject)
        log.choose(try #require(log.log.commits.firstIndex { $0.subject == "on main" }))
        try settle(controller)
        #expect(views.messageView?.string == "on main")
        #expect(views.filesView?.files.map { "\($0.change) \($0.path)" } == ["modified a.txt"])

        // A file of it opens in the diff view, as what the commit did.
        let files = try #require(views.filesView)
        files.keyDown(with: try key("\r"))
        try settle(controller)
        #expect(views.diffPanel?.title == "\(views.shown?.commit.id.prefix(7) ?? ""): a.txt")
        #expect(rows(controller) == ["heading \(views.shown?.commit.id.prefix(7) ?? "")", "hunk @@ -1 +1 @@", "removed a", "added a, on main"])
        let view = try #require(views.diffView)
        #expect(view.buttons(of: DiffSheet.HunkID(part: .commit, index: 0)).isEmpty, "what a commit did is only looked at")
    }

    @Test("Choosing a commit in Show Log says it and shows it")
    func choosingFromTheLog() throws {
        let (controller, _) = try window(merged)
        controller.gitChoices = []
        controller.showLog(nil)
        try settle(controller)
        if controller.isShowingPalette { controller.dismissPalette() }
        let chosen = try #require(controller.gitChoices.first { $0.title == "on main" })
        chosen.run()
        try settle(controller)
        #expect(controller.statusText.contains(": on main (Ada, "), "\(controller.statusText)")
        #expect(controller.gitViews.logView?.selectedCommit?.subject == "on main")
        #expect(controller.gitViews.messageView?.string == "on main")
    }

    // MARK: Blame

    @Test("Blame File shows the file's lines beside who last changed them, in runs; the command again puts it away")
    func blame() throws {
        let (controller, folder) = try window { folder in
            try folder.write("a.txt", "one\ntwo\nthree\n")
            try folder.commit("three lines")
            try folder.write("a.txt", "one\n2\nthree\n")
            try folder.commit("the second, as a number")
        }
        let head = try folder.head()
        controller.openFile("a.txt")
        try settle(controller)
        let item = NSMenuItem(title: "", action: #selector(EditorWindowController.toggleBlame(_:)), keyEquivalent: "")
        #expect(controller.validateMenuItem(item) && item.state == .off)
        controller.toggleBlame(nil)
        try settle(controller)
        let views = controller.gitViews
        #expect(views.blamePanel?.isVisible == true)
        #expect(views.blamePanel?.title == "Blame: a.txt")
        let view = try #require(views.blameView)
        #expect(view.lines == ["one", "2", "three"])
        #expect(view.sheet.runs.map(\.lines) == [0..<1, 1..<2, 2..<3])
        #expect(view.sheet.runs.map(\.summary) == ["three lines", "the second, as a number", "three lines"])
        #expect(view.sheet.gutter(at: 1) == "\(head.prefix(7))  Ada  \(Git.day(1_767_323_045))")
        #expect(controller.validateMenuItem(item) && item.state == .on)

        // Return goes to the line in the editor.
        view.selection = 2
        view.keyDown(with: try key("\r"))
        #expect(try controller.editorDocument.info().caret.line == 2)
        // Space shows the line's commit.
        view.selection = 1
        view.keyDown(with: try key(" "))
        try settle(controller)
        #expect(views.shown?.commit.id == head)
        #expect(views.messageView?.string == "the second, as a number")

        controller.toggleBlame(nil)
        #expect(views.blamePanel == nil)
    }

    @Test("Blame opens on the line the caret is on, in sight")
    func blameAtTheCaret() throws {
        let (controller, folder) = try window { folder in
            try folder.write("long.txt", (1...300).map { "line \($0)" }.joined(separator: "\n") + "\n")
            try folder.commit("three hundred lines")
        }
        _ = folder
        controller.openFile("long.txt")
        try settle(controller)
        _ = try controller.editorDocument.setCursor(TextPosition(line: 250, column: 2))
        controller.toggleBlame(nil)
        try settle(controller)
        let view = try #require(controller.gitViews.blameView)
        #expect(view.selection == 250)
        #expect(view.visibleRect.intersects(view.rowFrame(250)), "the line is in sight")
        controller.toggleBlame(nil)
    }

    @Test("Blame is of the text in the window, saved or not")
    func blameUnsaved() throws {
        let (controller, _) = try window()
        controller.openFile("a.txt")
        try settle(controller)
        controller.editor.insertText("typed\n", replacementRange: NSRange(location: NSNotFound, length: 0))
        controller.toggleBlame(nil)
        try settle(controller)
        let view = try #require(controller.gitViews.blameView)
        #expect(view.lines == ["typed", "a"])
        #expect(view.sheet.gutter(at: 0) == "Not committed yet")
    }

    // MARK: When there is nothing to show

    @Test("In a folder that is in no repository, the views are off")
    func off() throws {
        let folder = try RepoFolder(repository: false)
        kept.folders.append(folder)
        let controller = try folder.window()
        try settle(controller)
        for action in [
            #selector(EditorWindowController.showFileChanges(_:)), #selector(EditorWindowController.showHistory(_:)),
            #selector(EditorWindowController.toggleBlame(_:)),
        ] {
            #expect(!controller.validateMenuItem(NSMenuItem(title: "", action: action, keyEquivalent: "")), "\(action)")
        }
    }

    @Test("Closing the window puts its views away")
    func closing() throws {
        let (controller, _) = try window(merged)
        controller.showHistory(nil)
        try settle(controller)
        #expect(controller.gitViews.logPanel != nil)
        controller.stopHearingGit()
        #expect(controller.gitViews.logPanel == nil)
    }

    /// A key press, as AppKit would hand it to a view.
    private func key(_ characters: String, code: UInt16 = 0) throws -> NSEvent {
        try #require(NSEvent.keyEvent(
            with: .keyDown, location: .zero, modifierFlags: [], timestamp: 0, windowNumber: 0, context: nil,
            characters: characters, charactersIgnoringModifiers: characters, isARepeat: false, keyCode: code
        ))
    }
}
