import AppKit
import DriftCore
import Testing
@testable import DriftUI

/// The row of tabs across the top of a window with a document to
/// close: what it says, and what clicking in it does.
@MainActor
@Suite("Tab bar")
struct TabBarTests {
    private func window(_ text: String = "") throws -> (EditorWindowController, EngineSession) {
        _ = NSApplication.shared
        let session = try EngineSession()
        let controller = EditorWindowController(
            document: try EditorDocument.untitled(in: session, text: text), contentSize: NSSize(width: 700, height: 400)
        )
        controller.window?.layoutIfNeeded()
        // No test may put the real alert up.
        controller.askToSave = { info in
            Issue.record("asked about \(info.name), which no test said to expect")
            return .cancel
        }
        return (controller, session)
    }

    @Test func accessibleSplitText() throws {
        let (controller, _) = try window("one\n😀 two")
        let first = controller.editor
        let editor = try #require(controller.split(toward: .right))
        #expect(editor.accessibilityRole() == .textArea)
        #expect(editor.accessibilityLabel()?.isEmpty == false)
        #expect(editor.accessibilityNumberOfCharacters() == 10)
        #expect(editor.accessibilityRange(forLine: 1) == NSRange(location: 4, length: 6))
        #expect(editor.accessibilityLine(for: 4) == 1)
        #expect(editor.accessibilityVisibleCharacterRange().length > 0)
        editor.setAccessibilitySelectedTextRange(NSRange(location: 4, length: 2))
        #expect(editor.accessibilitySelectedText() == "😀")
        #expect(editor.accessibilityInsertionPointLineNumber() == 1)
        editor.setAccessibilitySelectedText("part")
        #expect(first.accessibilityValue() as? String == "one\npart two")
    }

    @Test func accessibleTreeAndOverflow() throws {
        _ = NSApplication.shared
        let tree = FileTreeView(theme: .standard)
        tree.tree = FileTree { path in
            path.isEmpty ? [.init(name: "src", path: "src", kind: .folder, ignored: false)] :
                [.init(name: "app", path: "src/app", kind: .file, ignored: false)]
        }
        let folder = try #require(tree.accessibilityChildren()?.first as? AccessibleItem)
        #expect(folder.accessibilityPerformPress())
        let rows = try #require(tree.accessibilityRows() as? [AccessibleItem])
        #expect(rows.first === folder)
        #expect(folder.isAccessibilityExpanded())
        var opened = ""
        tree.onOpen = { opened = $0.path }
        #expect(rows.last?.accessibilityPerformPress() == true)
        #expect(opened == "src/app")

        let bar = TabBarView(theme: .standard)
        bar.frame = CGRect(x: 0, y: 0, width: 380, height: 28)
        bar.items = (0..<40).map { .init(title: "doc\($0)", isDirty: $0 == 0, isCurrent: $0 == 39) }
        let frames = bar.tabFrames()
        #expect(frames.allSatisfy { $0.width >= 110 })
        #expect(bar.bounds.contains(frames[39]))
        let tab = try #require(bar.accessibilityTabs()?.first as? AccessibleItem)
        #expect(tab.accessibilityLabel()?.contains("unsaved") == true)
        bar.onSelect = { [weak bar] index in
            bar?.items[39].isCurrent = false
            bar?.items[index].isCurrent = true
        }
        #expect(tab.accessibilityPerformPress())
        #expect(bar.bounds.contains(bar.tabFrames()[0]))
        #expect(bar.gapAlong(bar.tabFrames()[1].minX) == 1)
        var closed: Int?
        bar.onClose = { closed = $0 }
        bar.click(at: middle(bar.closeFrame(1)))
        #expect(closed == 1)
    }

    private func type(_ text: String, in view: EditorView) {
        view.insertText(text, replacementRange: NSRange(location: NSNotFound, length: 0))
    }

    private func middle(_ rect: CGRect) -> CGPoint {
        CGPoint(x: rect.midX, y: rect.midY)
    }

    @Test("A window with one untitled document has no tab bar")
    func oneDocument() throws {
        let (controller, _) = try window()
        #expect(controller.tabBar.isHidden)
        #expect(controller.tabBar.items.map(\.title) == ["untitled"])
    }

    @Test("A second document brings the bar, with a tab for each and the shown one marked")
    func twoDocuments() throws {
        let (controller, session) = try window()
        controller.open(try EditorDocument.untitled(in: session))
        #expect(!controller.tabBar.isHidden)
        #expect(controller.tabBar.items == [
            TabBarView.Item(title: "untitled", isDirty: false, isCurrent: false),
            TabBarView.Item(title: "untitled", isDirty: false, isCurrent: true),
        ])
        controller.select(controller.tabs[0])
        #expect(controller.tabBar.items.map(\.isCurrent) == [true, false])
    }

    @Test("The bar takes its room from the panes, and gives it back")
    func room() throws {
        let (controller, session) = try window()
        let window = try #require(controller.window)
        window.layoutIfNeeded()
        let before = controller.grid.frame
        controller.open(try EditorDocument.untitled(in: session))
        window.layoutIfNeeded()
        #expect(controller.tabBar.frame.height == TabBarView.height)
        #expect(controller.grid.frame.height == before.height - TabBarView.height)
        #expect(controller.tabBar.frame.minY >= controller.grid.frame.maxY, "the bar is above the panes")
        #expect(controller.close(controller.tabs[1]))
        window.layoutIfNeeded()
        #expect(controller.tabBar.isHidden)
        #expect(controller.grid.frame == before)
    }

    @Test("Clicking a tab shows its document")
    func clicking() throws {
        let (controller, session) = try window()
        let first = controller.editorDocument.id
        controller.open(try EditorDocument.untitled(in: session))
        controller.window?.layoutIfNeeded()
        let frames = controller.tabBar.tabFrames()
        try #require(frames.count == 2)
        controller.tabBar.click(at: middle(frames[0]))
        #expect(controller.editorDocument.id == first)
        controller.tabBar.click(at: middle(frames[1]))
        #expect(controller.editorDocument.id == controller.tabs[1].id)
        // Past the last tab is nothing.
        controller.tabBar.click(at: CGPoint(x: controller.tabBar.bounds.maxX - 2, y: 5))
        #expect(controller.editorDocument.id == controller.tabs[1].id)
    }

    @Test("Clicking a tab's close mark closes that tab, shown or not")
    func closing() throws {
        let (controller, session) = try window()
        let first = controller.editorDocument.id
        controller.open(try EditorDocument.untitled(in: session))
        controller.open(try EditorDocument.untitled(in: session))
        controller.window?.layoutIfNeeded()
        // The middle one, while the last is shown.
        controller.tabBar.click(at: middle(controller.tabBar.closeFrame(1)))
        #expect(controller.tabs.count == 2)
        #expect(controller.tabs[0].id == first)
        #expect(controller.editorDocument.id == controller.tabs[1].id, "what was shown still is")
        controller.tabBar.click(at: middle(controller.tabBar.closeFrame(1)))
        #expect(controller.tabs.map(\.id) == [first])
    }

    @Test("Tabs share the bar, each no wider than a tab needs to be")
    func widths() throws {
        let (controller, session) = try window()
        controller.open(try EditorDocument.untitled(in: session))
        controller.window?.layoutIfNeeded()
        let few = controller.tabBar.tabFrames()
        try #require(few.count == 2)
        #expect(few.allSatisfy { $0.width == TabBarView.widestTab })
        #expect(few[1].minX == few[0].maxX)
        for _ in 0..<20 {
            controller.open(try EditorDocument.untitled(in: session))
        }
        controller.window?.layoutIfNeeded()
        let many = controller.tabBar.tabFrames()
        #expect(many.count == 22)
        #expect(many.allSatisfy { $0.width < TabBarView.widestTab })
        #expect(many.last.map { $0.maxX <= controller.tabBar.bounds.maxX + 0.5 } == true, "all of them fit")
        #expect(Set(many.map { ($0.width * 10).rounded() }).count == 1, "and are one width")
    }

    @Test("Files of one name say where each is")
    func sameNames() throws {
        let directory = FileManager.default.temporaryDirectory.appendingPathComponent("drift-tabbar-\(UUID().uuidString)")
        defer { try? FileManager.default.removeItem(at: directory) }
        for folder in ["src", "lib"] {
            let file = directory.appendingPathComponent(folder).appendingPathComponent("index.ts")
            try FileManager.default.createDirectory(at: file.deletingLastPathComponent(), withIntermediateDirectories: true)
            try Data("x\n".utf8).write(to: file)
        }
        let (controller, session) = try window()
        controller.open(try EditorDocument.open(path: directory.appendingPathComponent("src/index.ts").path, in: session))
        controller.open(try EditorDocument.open(path: directory.appendingPathComponent("lib/index.ts").path, in: session))
        #expect(controller.tabBar.items.map(\.title) == ["untitled", "index.ts - src", "index.ts - lib"])
    }

    @Test("Typing marks the tab as having unsaved changes")
    func dirty() throws {
        let (controller, session) = try window()
        controller.open(try EditorDocument.untitled(in: session))
        #expect(controller.tabBar.items.map(\.isDirty) == [false, false])
        type("x", in: controller.editor)
        #expect(controller.tabBar.items.map(\.isDirty) == [false, true])
    }
}
