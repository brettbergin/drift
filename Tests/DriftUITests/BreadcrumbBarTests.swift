import AppKit
import DriftCore
import Testing
@testable import DriftUI

/// The breadcrumbs: a bar over the panes that says where the caret is,
/// as the folders down to its file, the file, and the things in it the
/// caret is inside. It follows the caret; clicking a thing goes to it,
/// and clicking a folder or the file lists what is beside it.
///
/// These need the packs' grammars built: `make grammars`.
@MainActor
@Suite("Breadcrumbs")
struct BreadcrumbBarTests {
    private static let root = URL(fileURLWithPath: #filePath)
        .deletingLastPathComponent().deletingLastPathComponent().deletingLastPathComponent()

    /// Lines: 0 `class Greeter:`, 1 `def greet`, 2 `def inner`, 3
    /// `pass`, 4 `return inner`, 5 empty, 6 `def farewell`, 7 `pass`, 8
    /// empty, 9 `def main`, 10 `pass`.
    private let greeter = """
    class Greeter:
        def greet(self):
            def inner():
                pass
            return inner

        def farewell(self):
            pass

    def main():
        pass

    """

    private var files: [String: String] {
        [
            "src/hello/greeter.py": greeter,
            "src/hello/other.py": "def other():\n    pass\n",
            "src/util.rs": "fn util() {}\n",
            "notes.md": "# Notes\n\ntext\n",
        ]
    }

    /// The folders the test's windows are on, kept until it is over.
    private final class Kept {
        var folders: [TestFolder] = []
    }

    private let kept = Kept()

    private func session() throws -> EngineSession {
        let session = try EngineSession()
        try session.configureSyntax(
            packs: Self.root.appendingPathComponent("packs"), grammars: Self.root.appendingPathComponent("build/grammars")
        )
        return session
    }

    /// A window on a folder holding `files`, as big as `width`.
    private func window(_ files: [String: String], width: CGFloat = 1000) throws -> EditorWindowController {
        _ = NSApplication.shared
        let folder = try TestFolder(files)
        kept.folders.append(folder)
        let session = try session()
        let controller = EditorWindowController(
            document: try EditorDocument.untitled(in: session), contentSize: NSSize(width: width, height: 500)
        )
        controller.grid.animation = .off
        controller.askToSave = { info in
            Issue.record("asked about \(info.name), which no test said to expect")
            return .cancel
        }
        let workspace = try Workspace.open(path: folder.path, in: session)
        try workspace.finishIndexing()
        controller.openFolder(workspace)
        controller.window?.layoutIfNeeded()
        return controller
    }

    /// Opens `path` in the window, parsed, and puts the caret at `line`,
    /// `column`.
    private func open(_ path: String, at line: UInt64, _ column: UInt64, in controller: EditorWindowController) throws {
        controller.openFile(path)
        try controller.editorDocument.finishParsing()
        controller.goTo(TextPosition(line: line, column: column))
        controller.window?.layoutIfNeeded()
    }

    private func titles(_ controller: EditorWindowController) -> [String] {
        controller.breadcrumbBar.crumbs.map(\.title)
    }

    private func caret(_ controller: EditorWindowController) throws -> TextPosition {
        try controller.editorDocument.info().caret
    }

    private func middle(_ rect: CGRect) -> CGPoint {
        CGPoint(x: rect.midX, y: rect.midY)
    }

    /// Clicks the crumb called `title`, where the bar draws it.
    private func click(_ title: String, in controller: EditorWindowController) throws {
        let bar = controller.breadcrumbBar
        let index = try #require(bar.crumbs.firstIndex { $0.title == title }, "no crumb \(title) in \(titles(controller))")
        let frame = bar.crumbFrames()[index]
        try #require(frame != .zero, "\(title) is not drawn")
        bar.click(at: middle(frame))
    }

    @Test("A file in a folder shows its folders, its name, and the things the caret is in")
    func shows() throws {
        let controller = try window(files)
        try open("src/hello/greeter.py", at: 3, 14, in: controller)
        #expect(!controller.breadcrumbBar.isHidden)
        #expect(titles(controller) == ["src", "hello", "greeter.py", "Greeter", "greet", "inner"])
    }

    @Test("The crumbs follow the caret")
    func follows() throws {
        let controller = try window(files)
        try open("src/hello/greeter.py", at: 3, 14, in: controller)
        controller.goTo(TextPosition(line: 7, column: 9))
        #expect(titles(controller) == ["src", "hello", "greeter.py", "Greeter", "farewell"])
        controller.goTo(TextPosition(line: 5, column: 0))
        #expect(titles(controller) == ["src", "hello", "greeter.py", "Greeter"])
        controller.goTo(TextPosition(line: 8, column: 0))
        #expect(titles(controller) == ["src", "hello", "greeter.py"], "outside everything")
        // The arrow keys move the caret as goTo does.
        controller.goTo(TextPosition(line: 9, column: 0))
        controller.editor.doCommand(by: #selector(NSResponder.moveDown(_:)))
        #expect(titles(controller) == ["src", "hello", "greeter.py", "main"])
    }

    @Test("They follow the tab in front")
    func followsTabs() throws {
        let controller = try window(files)
        try open("src/hello/greeter.py", at: 3, 14, in: controller)
        try open("notes.md", at: 2, 0, in: controller)
        #expect(titles(controller) == ["notes.md", "Notes"])
        controller.select(controller.tabs[0])
        #expect(titles(controller) == ["src", "hello", "greeter.py", "Greeter", "greet", "inner"])
    }

    @Test("What is typed is in the crumbs once the outline is asked again, a moment after the typing")
    func typing() throws {
        let controller = try window(files)
        try open("src/hello/greeter.py", at: 10, 8, in: controller)
        controller.editor.insertText("\n\ndef added():\n    x", replacementRange: NSRange(location: NSNotFound, length: 0))
        try controller.editorDocument.finishParsing()
        let timer = try #require(controller.breadcrumbTimer, "the outline is asked again after a pause")
        timer.fire()
        #expect(titles(controller) == ["src", "hello", "greeter.py", "added"])
    }

    @Test("Clicking a thing's crumb goes to its name, and Back comes back")
    func clickSymbol() throws {
        let controller = try window(files)
        try open("src/hello/greeter.py", at: 3, 14, in: controller)
        try click("Greeter", in: controller)
        #expect(try caret(controller) == TextPosition(line: 0, column: 6))
        #expect(titles(controller) == ["src", "hello", "greeter.py", "Greeter"])
        controller.goBack(nil)
        #expect(try caret(controller) == TextPosition(line: 3, column: 14))
    }

    @Test("Clicking the file's crumb lists the files beside it, and choosing one opens it")
    func clickFile() throws {
        let controller = try window(files)
        try open("src/hello/greeter.py", at: 3, 14, in: controller)
        try click("greeter.py", in: controller)
        #expect(controller.isShowingPalette)
        #expect(controller.breadcrumbChoices.map(\.title) == ["greeter.py", "other.py"])
        let other = try #require(controller.breadcrumbChoices.last)
        controller.dismissPalette()
        other.run()
        #expect(controller.currentTab.title == "other.py")
        #expect(titles(controller) == ["src", "hello", "other.py", "other"], "the caret is on its first word")
    }

    @Test("Clicking a folder's crumb lists what is beside it, and choosing a folder lists what is in it")
    func clickFolder() throws {
        let controller = try window(files)
        try open("src/hello/greeter.py", at: 3, 14, in: controller)
        try click("hello", in: controller)
        #expect(controller.isShowingPalette)
        #expect(controller.breadcrumbChoices.map(\.title) == ["hello", "util.rs"])
        let hello = try #require(controller.breadcrumbChoices.first)
        controller.dismissPalette()
        hello.run()
        #expect(controller.isShowingPalette)
        #expect(controller.breadcrumbChoices.map(\.title) == ["greeter.py", "other.py"])
        controller.dismissPalette()
        try click("src", in: controller)
        #expect(controller.breadcrumbChoices.map(\.title) == ["src", "notes.md"], "the folder's own top")
        controller.dismissPalette()
    }

    @Test("The bar is under the tabs and over the panes, and takes its room from the panes")
    func room() throws {
        let controller = try window(files)
        let window = try #require(controller.window)
        let before = controller.grid.frame
        try open("src/hello/greeter.py", at: 3, 14, in: controller)
        let bar = controller.breadcrumbBar
        #expect(bar.frame.height == 22)
        #expect(bar.barHeight == 22)
        #expect(controller.grid.frame.maxY == bar.frame.minY, "the panes start under it")
        // The one file has its tab, so the row of tabs is over the bar.
        #expect(!controller.tabBar.isHidden)
        #expect(controller.tabBar.frame.minY == bar.frame.maxY)
        #expect(controller.grid.frame.height == before.height - 22 - TabBarView.height)
        #expect(bar.frame.minX == controller.grid.frame.minX)
        #expect(bar.frame.maxX == controller.grid.frame.maxX)

        // With a second tab, the tabs are still above it.
        try open("notes.md", at: 0, 0, in: controller)
        window.layoutIfNeeded()
        #expect(!controller.tabBar.isHidden)
        #expect(controller.tabBar.frame.minY == bar.frame.maxY)
        #expect(controller.grid.frame.maxY == bar.frame.minY)
    }

    @Test("A document that is no file has no bar, and the panes have its room")
    func untitled() throws {
        let controller = try window(files)
        let window = try #require(controller.window)
        #expect(controller.breadcrumbBar.isHidden)
        #expect(controller.breadcrumbBar.frame.height == 0)
        let top = controller.grid.frame.maxY
        try open("notes.md", at: 0, 0, in: controller)
        // The file's crumbs, and its tab over them.
        #expect(controller.grid.frame.maxY == top - 22 - TabBarView.height)
        controller.newTab(nil)
        window.layoutIfNeeded()
        #expect(controller.breadcrumbBar.isHidden)
        #expect(controller.grid.frame.maxY == top - controller.tabBar.frame.height, "only the tabs are over the panes")
    }

    @Test("A file not in the window's folder is its name alone")
    func notInTheFolder() throws {
        let controller = try window(files)
        let elsewhere = try TestFolder(["away.py": "def away():\n    pass\n"])
        kept.folders.append(elsewhere)
        let session = controller.editorDocument.session
        controller.openInPlaceOfBlank(try EditorDocument.open(path: elsewhere.path + "/away.py", in: session))
        try controller.editorDocument.finishParsing()
        controller.goTo(TextPosition(line: 1, column: 4))
        #expect(titles(controller) == ["away.py", "away"])
        try click("away.py", in: controller)
        #expect(!controller.isShowingPalette, "there is nothing beside it to list")
    }

    @Test("A Quick Edit window has no bar")
    func quickEdit() throws {
        let controller = try window(files)
        try open("src/hello/greeter.py", at: 3, 14, in: controller)
        controller.beQuickEdit()
        controller.window?.layoutIfNeeded()
        #expect(controller.breadcrumbBar.isHidden)
        #expect(controller.breadcrumbBar.frame.height == 0)
    }

    @Test("In a narrow window the crumbs at the start give way: the things the caret is in stay")
    func narrow() throws {
        let controller = try window(files, width: 600)
        try open("src/hello/greeter.py", at: 3, 14, in: controller)
        controller.toggleSidebar(nil)
        controller.window?.setContentSize(NSSize(width: 330, height: 500))
        controller.window?.layoutIfNeeded()
        let bar = controller.breadcrumbBar
        let frames = bar.crumbFrames()
        #expect(frames.count == bar.crumbs.count)
        #expect(frames.first == .zero, "src is not drawn")
        #expect(frames.last != .zero, "inner is")
        #expect(frames.filter { $0 != .zero }.allSatisfy { $0.maxX <= bar.bounds.maxX }, "\(frames)")
    }
}
