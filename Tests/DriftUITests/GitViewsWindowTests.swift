import AppKit
import DriftCore
import Testing
@testable import DriftUI

/// What Git shows inside the editor: a file's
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
        #expect(controller.gitViews.diffView?.window === controller.window)
        #expect(controller.gitViews.surface?.title == "Changes to a.txt")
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
        #expect(controller.window?.firstResponder === view, "the keyboard is in the view")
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
        #expect(controller.gitViews.surface?.title == "Changes to a.txt")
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
        #expect(views.logView?.window === controller.window)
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
        #expect(views.diffView?.window === controller.window)
        #expect(views.diffView?.sheet.path == "a.txt")
        #expect(controller.window?.firstResponder === views.diffView)
        #expect(rows(controller) == ["heading \(views.shown?.commit.id.prefix(7) ?? "")", "hunk @@ -1 +1 @@", "removed a", "added a, on main"])
        let view = try #require(views.diffView)
        #expect(view.buttons(of: DiffSheet.HunkID(part: .commit, index: 0)).isEmpty, "what a commit did is only looked at")
    }

    @Test("Choosing a commit in Show Log shows its author and message inline")
    func choosingFromTheLog() throws {
        let (controller, _) = try window(merged)
        controller.gitChoices = []
        controller.showLog(nil)
        try settle(controller)
        #expect(!controller.isShowingPalette)
        let log = try #require(controller.gitViews.logView)
        log.choose(try #require(log.log.commits.firstIndex { $0.subject == "on main" }))
        try settle(controller)
        #expect(controller.gitViews.history?.browser.author.stringValue.hasPrefix("Ada") == true)
        #expect(controller.gitViews.logView?.selectedCommit?.subject == "on main")
        #expect(controller.gitViews.messageView?.string == "on main")
    }

    @Test("Show Log opens in place, previews the first patch, and reuses a commit without another request")
    func inlineLog() throws {
        let (controller, _) = try window(merged)
        let document = controller.editorDocument
        controller.showLog(nil)
        #expect(controller.gitViews.logView?.window === controller.window, "show the workspace before Git replies")
        try settle(controller)
        #expect(!controller.isShowingPalette)
        let views = controller.gitViews
        let log = try #require(views.logView)
        #expect(log.window === controller.window)
        #expect(views.filesView?.window === controller.window)
        #expect(views.diffView?.window === controller.window)
        #expect(rows(controller).contains("added side"))
        log.choose(0)
        #expect(controller.gitAsked.isEmpty)
        log.choose(1)
        log.choose(2)
        log.choose(3)
        #expect(controller.gitAsked.count <= 1, "arrowing through rows must not enqueue a request for every commit")
        try settle(controller)
        #expect(views.shown?.commit.subject == "first")
        log.choose(0)
        #expect(controller.gitAsked.isEmpty, "the detail and patch were already read")
        #expect(rows(controller).contains("added side"))
        log.keyDown(with: try key("\u{1b}", code: 53))
        #expect(controller.window?.firstResponder === controller.editor)
        #expect(log.isHiddenOrHasHiddenAncestor || log.window == nil)
        controller.showLog(nil)
        #expect(controller.gitAsked.isEmpty)
        #expect(controller.gitViews.logView === log)
        #expect(controller.editorDocument === document)
    }

    @Test("A history query cannot bring the UI back after the user leaves")
    func leavingHistory() throws {
        let (controller, _) = try window(merged)
        controller.showHistory(nil)
        let log = try #require(controller.gitViews.logView)
        log.keyDown(with: try key("\u{1b}", code: 53))
        try settle(controller)
        #expect(log.isHiddenOrHasHiddenAncestor || log.window == nil)
        #expect(controller.window?.firstResponder === controller.editor)
    }

    @Test("History from Changes, branch log and file scope share the editor and remember each selection")
    func switchingHistory() throws {
        let (controller, _) = try window(merged)
        controller.openFile("a.txt")
        try settle(controller)
        let window = try #require(controller.window)
        controller.showChanges(nil)
        controller.changesPanel.historyButton.performClick(nil)
        try settle(controller)
        let views = controller.gitViews
        let surface = try #require(views.surface)
        let all = try #require(views.history?.browser)
        #expect(surface.window === window)
        #expect(views.history?.scope == .all)
        all.log.choose(2)
        try settle(controller)
        let id = all.log.selectedCommit?.id
        controller.showFind(nil)
        #expect(window.firstResponder === all.search.currentEditor())
        #expect(controller.findBar.isHidden)
        controller.filterHistory("not-in-this-history")
        #expect(all.log.rowCount == 0)
        #expect(views.shown == nil && all.files.files.isEmpty)
        #expect(all.diff.isHiddenOrHasHiddenAncestor)
        controller.filterHistory("mAiN Ada")
        try settle(controller)
        #expect(all.log.rowCount == 2)
        #expect(all.log.columns == 0)
        controller.filterHistory("")
        all.log.choose(2)
        try settle(controller)
        controller.showLog(nil)
        try settle(controller)
        #expect(views.history?.scope == .branch)
        controller.showFileHistory(nil)
        try settle(controller)
        #expect(views.history?.scope == .file("a.txt"))
        #expect(views.filesView?.window === window)
        #expect(views.history?.selectedFile?.path == "a.txt")
        controller.showHistory(nil)
        #expect(views.history?.browser === all)
        #expect(controller.gitAsked.isEmpty)
        #expect(views.shown?.commit.id == id)
        controller.closeTab(nil)
        #expect(views.surface?.page == nil)
        #expect(controller.currentTab.title == "a.txt")
        #expect(window.firstResponder === controller.editor)
    }

    @Test("A filter can find an older page and keeps pending responses in their own scope")
    func olderMatches() throws {
        let (controller, _) = try window(merged)
        controller.gitViews.logPage = 2
        controller.showHistory(nil)
        controller.showLog(nil)
        try settle(controller)
        let browser = try #require(controller.gitViews.history?.browser)
        #expect(controller.gitViews.history?.scope == .branch)
        controller.filterHistory("first")
        #expect(browser.log.rowCount == 0)
        #expect(browser.earlier.isEnabled)
        browser.earlier.performClick(nil)
        try settle(controller)
        #expect(browser.log.rowCount == 1)
        #expect(controller.gitViews.shown?.commit.subject == "first")
        controller.filterHistory("")
        #expect(browser.log.selection == 3)
        browser.files.choose(2)
        browser.files.choose(1)
        try settle(controller)
        #expect(browser.diff.sheet.path == browser.files.files[1].path)
        #expect(browser.diff.sheet.commit != nil)
        #expect(browser.diff.sheet.actions(for: .init(part: .commit, index: 0)).isEmpty)
        browser.setExpanded(true)
        controller.window?.layoutIfNeeded()
        #expect(browser.diff.visibleRect.width > browser.bounds.width - 2)
        browser.diff.keyDown(with: try key("\u{1b}", code: 53))
        #expect(!browser.expanded)
        #expect(controller.window?.firstResponder === browser.files)
        #expect(browser.diff.sheet.path == browser.files.files[1].path)
    }

    @Test("Git controls stay readable when the editor theme differs from the system appearance")
    func historyAppearance() throws {
        let window = NSWindow()
        window.appearance = NSAppearance(named: .aqua)
        let surface = GitWorkspaceView(theme: .standard)
        window.contentView = surface
        #expect(surface.scope.effectiveAppearance.bestMatch(from: [.aqua, .darkAqua]) == .darkAqua)
        window.appearance = NSAppearance(named: .darkAqua)
        surface.theme.background = .white
        #expect(surface.scope.effectiveAppearance.bestMatch(from: [.aqua, .darkAqua]) == .aqua)
    }

    @Test("Moving HEAD refreshes cached scopes and keeps the selected commit on screen")
    func refreshHistory() throws {
        let (controller, folder) = try window(merged)
        controller.showHistory(nil)
        try settle(controller)
        let oldHead = try folder.head()
        controller.showFind(nil)
        let search = try #require(controller.gitViews.history?.browser.search)
        #expect(search.currentEditor() === controller.window?.firstResponder)
        try folder.write("a.txt", "changed again\n")
        let head = try folder.commit("new commit")
        controller.refreshGit()
        try settle(controller)
        let views = controller.gitViews
        #expect(views.logView?.log.commits.first?.id == head)
        #expect(views.shown?.commit.id == oldHead)
        #expect(views.history?.browser.search.currentEditor() === controller.window?.firstResponder)
        controller.leaveGit()
        try folder.write("a.txt", "changed once more\n")
        let newer = try folder.commit("latest")
        controller.refreshGit()
        try settle(controller)
        #expect(views.surface?.page == nil)
        controller.showHistory(nil)
        try settle(controller)
        #expect(views.logView?.log.commits.first?.id == newer)
    }

    @Test("Refreshing history in the background leaves the commit message editor alone")
    func sidebarWhileBrowsing() throws {
        let (controller, _) = try window(merged)
        controller.showChanges(nil)
        controller.showHistory(nil)
        try settle(controller)
        let field = controller.changesPanel.messageField
        let window = try #require(controller.window)
        window.makeFirstResponder(field)
        let writer = try #require(field.currentEditor())
        #expect(window.firstResponder === writer)
        controller.historyHeadChanged()
        try settle(controller)
        #expect(window.firstResponder === writer)
        #expect(field.currentEditor() === writer)
    }

    @Test("Closing Git stops tracking blame for edits in the background")
    func closeBlame() throws {
        let (controller, _) = try window()
        controller.openFile("a.txt")
        try settle(controller)
        controller.toggleBlame(nil)
        try settle(controller)
        let views = controller.gitViews
        let blame = try #require(views.blameView)
        blame.keyDown(with: try key("\u{1b}", code: 53))
        #expect(views.surface?.page == nil)
        #expect(views.blameView == nil)
        #expect(views.blamePath == nil)
    }

    @Test("The dock adapts to a short window, expands a patch, and restores focus after returning from blame")
    func compactHistory() throws {
        let (controller, _) = try window(merged)
        controller.openFile("a.txt")
        try settle(controller)
        let window = try #require(controller.window)
        window.setContentSize(NSSize(width: 598, height: 360))
        controller.toggleBlame(nil)
        try settle(controller)
        let blame = try #require(controller.gitViews.blameView)
        blame.keyDown(with: try key(" "))
        try settle(controller)
        let browser = try #require(controller.gitViews.history?.browser)
        window.layoutIfNeeded()
        #expect(browser.bounds.width >= 300)
        let enter = try key("\r")
        browser.log.keyDown(with: enter)
        window.layoutIfNeeded()
        #expect(window.firstResponder === browser.files)
        #expect(browser.files.visibleRect.height >= browser.files.rowHeight)
        #expect(browser.diff.visibleRect.height >= 3 * browser.diff.rowHeight)
        browser.files.keyDown(with: try key(" "))
        window.layoutIfNeeded()
        #expect(browser.expanded && browser.diff.visibleRect.height >= browser.bounds.height - 36)
        let esc = try key("\u{1b}", code: 53)
        browser.diff.keyDown(with: esc)
        browser.files.keyDown(with: esc)
        #expect(window.firstResponder === browser.log)
        browser.log.keyDown(with: esc)
        #expect(window.firstResponder === blame)
        #expect(controller.gitViews.surface?.page == .blame)
        #expect(blame.window === window)
    }

    @Test("Visit the selected file and a parent commit, then go back to the same patch")
    func followCommit() throws {
        let (controller, _) = try window(merged)
        controller.showHistory(nil)
        try settle(controller)
        let views = controller.gitViews
        let browser = try #require(views.history?.browser)
        let merge = try #require(views.shown?.commit)
        browser.onParent?(merge.parents[0])
        try settle(controller)
        #expect(views.shown?.commit.id == merge.parents[0])
        views.surface?.goBack()
        try settle(controller)
        #expect(views.shown?.commit.id == merge.id)
        #expect(views.history?.selectedFile?.path == "side.txt")
        browser.fileHistory.performClick(nil)
        try settle(controller)
        #expect(views.history?.scope == .file("side.txt"))
        views.surface?.goBack()
        try settle(controller)
        #expect(views.history?.browser === browser)
        #expect(views.shown?.commit.id == merge.id)
        #expect(views.history?.selectedFile?.path == "side.txt")
        #expect(views.surface?.page == .history)
        #expect(controller.gitAsked.isEmpty)
    }

    @Test("Accessible history rows follow the filtered list and open the corresponding preview")
    func accessibleRows() throws {
        let (controller, _) = try window(merged)
        controller.showHistory(nil)
        try settle(controller)
        let browser = try #require(controller.gitViews.history?.browser)
        let rows = try #require(browser.log.accessibilityRows() as? [AccessibleItem])
        #expect(rows.count == 4)
        let first = try #require(rows.first { $0.accessibilityLabel()?.contains("first") == true })
        #expect(first.accessibilityPerformPress())
        try settle(controller)
        #expect(controller.gitViews.shown?.commit.subject == "first")
        controller.filterHistory("first")
        let filtered = try #require(browser.log.accessibilityRows() as? [AccessibleItem])
        #expect(filtered.count == 1 && filtered.first === first)
        let files = try #require(browser.files.accessibilityRows() as? [AccessibleItem])
        let file = try #require(files.first { $0.accessibilityLabel()?.contains("b.txt") == true })
        #expect(file.accessibilityPerformPress())
        try settle(controller)
        #expect(browser.diff.sheet.path == "b.txt")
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
        #expect(views.blameView?.window === controller.window)
        #expect(views.surface?.title == "Blame: a.txt")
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
        #expect(views.surface?.page != .blame)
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
        #expect(controller.gitViews.surface?.page == .history)
        controller.stopHearingGit()
        #expect(controller.gitViews.surface == nil)
    }

    /// A key press, as AppKit would hand it to a view.
    private func key(_ characters: String, code: UInt16 = 0) throws -> NSEvent {
        try #require(NSEvent.keyEvent(
            with: .keyDown, location: .zero, modifierFlags: [], timestamp: 0, windowNumber: 0, context: nil,
            characters: characters, charactersIgnoringModifiers: characters, isARepeat: false, keyCode: code
        ))
    }
}
