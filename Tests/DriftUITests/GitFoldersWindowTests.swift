import AppKit
import DriftCore
import Testing
@testable import DriftUI

/// git in a window of several folders (docs/workspaces.md, phase 3):
/// the changes panel by repository, committing to the one chosen, the
/// status line's branch that of the file in front, the tree's marks in
/// every folder, and the Git menu on the repository of the file in
/// front.
@MainActor
@Suite("Git in a window of several folders")
struct GitFoldersWindowTests {
    private final class Kept {
        var folders: [RepoFolder] = []
    }

    private let kept = Kept()

    /// Two repositories and a folder in none, prepared, and a window on
    /// the three in that order, once git has said how each stands.
    private func window(
        _ prepare: (_ a: RepoFolder, _ b: RepoFolder, _ none: RepoFolder) throws -> Void = { _, _, _ in }
    ) throws -> (EditorWindowController, RepoFolder, RepoFolder, RepoFolder) {
        let (a, b, none) = try (RepoFolder(), RepoFolder(), RepoFolder(repository: false))
        kept.folders += [a, b, none]
        try prepare(a, b, none)
        let controller = try a.window()
        #expect(controller.addFolder(path: b.root))
        #expect(controller.addFolder(path: none.root))
        #expect(controller.folders.count == 3)
        try settle(controller)
        return (controller, a, b, none)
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

    private func rows(_ controller: EditorWindowController) -> [String] {
        controller.changesPanel.list.changes.rows.map { "\($0.repository) \($0.section.title): \($0.letter) \($0.path)" }
    }

    /// Opens the file at `path`, a whole path, in a tab of the window.
    private func open(_ path: String, in controller: EditorWindowController) throws {
        controller.openInPlaceOfBlank(try EditorDocument.open(path: path, in: controller.editorDocument.session))
    }

    /// What a repository's section is called: as the tree calls the
    /// folder, since each of these is a folder of the window.
    private func titles(_ folders: RepoFolder...) -> [String] {
        WindowFolders.labels(for: folders.map(\.root)).map(\.text)
    }

    @Test("The changes panel has a section for each repository, with its branch, staged then not; a folder in no repository has none")
    func sections() throws {
        let (controller, a, b, _) = try window { a, b, none in
            try a.write("a.txt", "a, changed\n")
            try a.write("b.txt", "b, staged\n")
            try a.git("add", "b.txt")
            try b.git("switch", "-q", "-c", "topic")
            try b.write("src/c.txt", "c, changed\n")
            try none.write("a.txt", "in no repository\n")
        }
        controller.showChanges(nil)
        let changes = controller.changesPanel.list.changes
        #expect(changes.several)
        #expect(changes.repositories.map(\.root) == [a.root, b.root])
        #expect(changes.repositories.map(\.title) == titles(a, b))
        #expect(changes.repositories.map(\.summary) == ["main, 2 changed", "topic, 1 changed"])
        #expect(rows(controller) == ["0 Staged: M b.txt", "0 Changes: M a.txt", "1 Changes: M src/c.txt"])
        // Drawn: each repository's heading over its own parts.
        #expect(controller.changesPanel.list.lines == [
            .repository(0), .heading("Staged", 1), .file(0), .heading("Changes", 1), .file(1),
            .repository(1), .heading("Changes", 1), .file(2),
        ])
    }

    @Test("Same paths in different checkouts have separate previews, stage targets and commit drafts")
    func separateReviews() throws {
        let (controller, a, b, _) = try window { a, b, _ in
            try a.write("a.txt", "changes to a\n")
            try b.write("a.txt", "changes to b\n")
        }
        controller.showChanges(nil)
        let panel = controller.changesPanel
        panel.list.move(by: 1)
        panel.setMessage("For A")
        panel.list.move(by: 1)
        #expect(panel.messageField.stringValue == "")
        panel.setMessage("For B")
        try settle(controller)
        let preview = try #require(controller.gitViews.diffView)
        #expect(preview.sheet.rows.contains { $0.text == "changes to b" })
        let hunk = try #require(preview.sheet.selected)
        preview.onAction?(.stage, hunk, [])
        try settle(controller)
        #expect(try a.short() == [" M a.txt"])
        #expect(try b.short() == ["M  a.txt"])
        panel.list.move(by: -1)
        #expect(panel.messageField.stringValue == "For A")
        try settle(controller)
        #expect(preview.sheet.rows.contains { $0.text == "changes to a" })
        panel.list.move(by: 1)
        #expect(panel.messageField.stringValue == "For B")
        try settle(controller)
    }

    @Test("The file button moves the open preview to the checkout being staged")
    func stageBesidePreview() throws {
        let (controller, a, b, _) = try window { a, b, _ in
            try a.write("a.txt", "first checkout\n")
            try b.write("a.txt", "second checkout\n")
        }
        controller.showChanges(nil)
        let list = controller.changesPanel.list
        list.move(by: 1)
        try settle(controller)
        let line = try #require(list.lines.firstIndex(of: .file(1)))
        let button = list.actionRect(line)
        list.click(at: CGPoint(x: button.midX, y: button.midY))
        try settle(controller)
        #expect(controller.gitViews.surface?.page == .changes)
        #expect(controller.gitViews.changes?.sheet.selected?.part == .staged)
        #expect(controller.gitViews.changes?.sheet.rows.contains { $0.text == "second checkout" } == true)
        #expect(try a.short() == [" M a.txt"])
        #expect(try b.short() == ["M  a.txt"])
    }

    @Test("A commit goes to the repository chosen in the panel, and the panel says which that is")
    func commitToChosen() throws {
        let (controller, a, b, _) = try window { a, b, _ in
            for folder in [a, b] {
                try folder.write("a.txt", "a, staged\n")
                try folder.git("add", "a.txt")
            }
        }
        let (aHead, bHead) = try (a.head(), b.head())
        controller.showChanges(nil)
        let list = controller.changesPanel.list
        let theirs = try #require(list.changes.rows.firstIndex { $0.repository == 1 })
        list.changes.select(theirs)
        #expect(list.changes.chosen == 1)
        #expect(controller.changesPanel.summaryLabel.stringValue == "Commits go to \(titles(a, b)[1])")
        controller.changesPanel.setMessage("in the second")
        controller.commitChanges(nil)
        try settle(controller)
        #expect(try b.head() != bHead)
        #expect(try b.git("log", "-1", "--format=%s").trimmingCharacters(in: .whitespacesAndNewlines) == "in the second")
        #expect(try a.head() == aHead, "the other repository is left as it was")
        #expect(try a.short() == ["M  a.txt"])
        #expect(rows(controller) == ["0 Staged: M a.txt"])
        // The first, chosen by its heading.
        list.changes.choose(0)
        #expect(controller.changesPanel.summaryLabel.stringValue == "Commits go to \(titles(a, b)[0])")
        controller.changesPanel.setMessage("in the first")
        controller.commitChanges(nil)
        try settle(controller)
        #expect(try a.head() != aHead)
        #expect(try a.short().isEmpty)
    }

    @Test("Staging, unstaging, and discarding in the list act on the repository of the row")
    func rowsOfEach() throws {
        let (controller, a, b, _) = try window { a, b, _ in
            try a.write("a.txt", "a, changed\n")
            try b.write("a.txt", "a, changed too\n")
        }
        controller.showChanges(nil)
        let list = controller.changesPanel.list
        let beforeStage = try #require(list.changes.rows.firstIndex { $0.repository == 1 })
        list.changes.select(beforeStage)
        controller.window?.makeFirstResponder(list)
        controller.stageSelection(nil)
        try settle(controller)
        #expect(try b.short() == ["M  a.txt"])
        #expect(try a.short() == [" M a.txt"])
        list.toggleSelected()
        try settle(controller)
        #expect(try b.short() == [" M a.txt"], "unstaged again")
        let beforeDiscard = try #require(list.changes.rows.firstIndex { $0.repository == 1 })
        list.changes.select(beforeDiscard)
        a.agree = true
        list.discardSelected()
        try settle(controller)
        #expect(try b.short().isEmpty)
        #expect(try b.read("a.txt") == "a\n")
        #expect(try a.short() == [" M a.txt"], "the other repository is left as it was")
    }

    @Test("The status line shows the branch of the repository the file in front is in, and nothing for a file in none")
    func statusLineFollows() throws {
        let (controller, a, b, none) = try window { _, b, _ in
            try b.git("switch", "-q", "-c", "topic")
        }
        try open(a.path("a.txt"), in: controller)
        try settle(controller)
        #expect(controller.statusText.hasSuffix("   main"), "\(controller.statusText)")
        try open(b.path("a.txt"), in: controller)
        try settle(controller)
        #expect(controller.gitStatus?.root == b.root)
        #expect(controller.statusText.hasSuffix("   topic"), "\(controller.statusText)")
        try open(none.path("a.txt"), in: controller)
        try settle(controller)
        #expect(controller.gitStatus == nil)
        #expect(!controller.statusText.contains("main") && !controller.statusText.contains("topic"), "\(controller.statusText)")
        // Back to the first: its branch, as soon as it is in front.
        try open(a.path("b.txt"), in: controller)
        #expect(controller.statusText.hasSuffix("   main"), "\(controller.statusText)")
    }

    @Test("The tree marks what has changed in every folder, whichever is in front")
    func treeMarks() throws {
        let (controller, a, b, none) = try window { a, b, none in
            try a.write("a.txt", "a, changed\n")
            try b.write("src/c.txt", "c, changed\n")
            try none.write("a.txt", "in no repository\n")
        }
        func check() {
            let marks = controller.fileTree.marks
            #expect(marks.mark(of: "0/a.txt", folder: false) == .modified)
            #expect(marks.mark(of: "1/src/c.txt", folder: false) == .modified)
            #expect(marks.mark(of: "1/src", folder: true) == .modified)
            #expect(marks.mark(of: "1/a.txt", folder: false) == nil)
            #expect(marks.mark(of: "2/a.txt", folder: false) == nil)
        }
        check()
        try open(b.path("b.txt"), in: controller)
        try settle(controller)
        check()
        try open(none.path("b.txt"), in: controller)
        try settle(controller)
        check()
        _ = a
    }

    @Test("What the Git menu does is done to the repository of the file in front")
    func menuOnFront() throws {
        let (controller, a, b, _) = try window { a, b, _ in
            try a.write("a.txt", "a, changed\n")
            try b.write("a.txt", "a, changed too\n")
        }
        try open(b.path("b.txt"), in: controller)
        try settle(controller)
        controller.window?.makeFirstResponder(controller.editor)
        controller.stageAll(nil)
        try settle(controller)
        #expect(try b.short() == ["M  a.txt"])
        #expect(try a.short() == [" M a.txt"])
    }

    @Test("A window of one folder has its changes panel as it was: no repository headings")
    func oneFolder() throws {
        let a = try RepoFolder()
        kept.folders.append(a)
        try a.write("a.txt", "a, changed\n")
        let controller = try a.window()
        try settle(controller)
        controller.showChanges(nil)
        #expect(!controller.changesPanel.list.changes.several)
        #expect(controller.changesPanel.list.lines == [.heading("Changes", 1), .file(0)])
        #expect(controller.changesPanel.summaryLabel.stringValue == "main, 1 changed")
    }
}

extension GitFoldersWindowTests {
    @Test func workspaceIntegrityClosesDiffOnOwnerChange() throws {
        let (controller, a, b, _) = try window { a,b,_ in
            try a.write("a.txt","A changed\n")
            try b.write("a.txt","B changed\n")
        }
        try open(a.root + "/a.txt", in: controller)
        controller.showChanges(of: "a.txt")
        try settle(controller)
        #expect(controller.gitViews.diffPath == "a.txt")
        try open(b.root + "/a.txt", in: controller)
        #expect(controller.gitViews.diffPath == nil)
        try settle(controller)
        #expect(controller.gitViews.diffView == nil)
    }
}

extension GitFoldersWindowTests {
    @Test func workspaceIntegrityReferencesKeepOrigin() throws {
        let (controller,a,b,_) = try window()
        try open(a.path("a.txt"), in: controller)
        controller.search.show(places: [.init(path: a.path("a.txt"), line: 0, column: 0, endLine: 0, endColumn: 1, text: "a")], of: "a", by: "fixture")
        try open(b.path("a.txt"), in: controller)
        let hit = SearchHit(line: 0, column: 0, length: 1, text: "a", textColumn: 0, replaced: nil)
        controller.search.panel.list.onOpen?("a.txt",hit)
        #expect(try controller.editorDocument.info().path == a.path("a.txt"))
    }

    @Test func workspaceIntegrityLastOwner() throws {
        let repo = try RepoFolder()
        let session = try EngineSession()
        let a = try Workspace.open(path: repo.root, in: session)
        let b = try Workspace.open(path: repo.root, in: session)
        #expect(a.id == b.id)
        try a.close()
        _ = try b.status()
        try b.close()
        #expect(throws: EngineError.self) { try b.status() }
    }
}
