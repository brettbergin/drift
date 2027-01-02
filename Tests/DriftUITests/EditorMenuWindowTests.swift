import AppKit
import DriftCore
import Testing
@testable import DriftUI

/// A right click in the text: the caret goes where it was clicked
/// (unless that is in what is selected), and a menu of drift's commands
/// that act there comes up, each with its key, showing only what
/// applies.
@MainActor
@Suite("The editor's right-click menu")
struct EditorMenuWindowTests {
    @Test("Recent work keeps failures across status updates until cleared")
    func activityHistory() {
        var history = WorkHistory()
        history.record("Check failed on lib.py")
        for n in 0..<60 { history.record("Read \(n)") }
        history.record("Read 59")
        #expect(history.entries.contains("Check failed on lib.py"))
        #expect(history.entries.count <= 24)
        history.clear()
        #expect(history.entries.isEmpty)
    }

    private final class Kept {
        var repositories: [RepoFolder] = []
        var served: [ServedFolder] = []
    }

    private let kept = Kept()

    /// A window on text with no folder, its tabs holding `texts`, the
    /// first in front.
    private func window(_ texts: [String] = ["let total = 1\n\nprint(total)\n"]) throws -> EditorWindowController {
        _ = NSApplication.shared
        let session = try EngineSession()
        let controller = EditorWindowController(
            document: try EditorDocument.untitled(in: session, text: texts[0]), contentSize: NSSize(width: 800, height: 400)
        )
        controller.grid.animation = .off
        controller.askToSave = { info in
            Issue.record("asked about \(info.name), which no test said to expect")
            return .cancel
        }
        for text in texts.dropFirst() {
            controller.open(try EditorDocument.untitled(in: session, text: text))
        }
        controller.select(controller.tabs[0])
        controller.window?.layoutIfNeeded()
        return controller
    }

    /// Just inside the left of the character at `line`, `column` of `view`, as
    /// nothing is scrolled.
    private func point(_ view: EditorView, _ line: Int, _ column: Int) -> CGPoint {
        CGPoint(
            x: view.textOrigin.x + (CGFloat(column) + 0.25) * view.characterWidth,
            y: view.textOrigin.y + (CGFloat(line) + 0.5) * view.lineHeight
        )
    }

    /// The menu a right click at `line`, `column` of the pane in front
    /// shows.
    private func menu(_ controller: EditorWindowController, _ line: Int, _ column: Int) throws -> NSMenu {
        let view = controller.editor
        return try #require(view.contextMenu(at: point(view, line, column)), "no menu")
    }

    private func titles(_ menu: NSMenu) -> [String] {
        menu.items.map { $0.isSeparatorItem ? "-" : $0.title }
    }

    @Test("Desktop commands are discoverable and contextual menus preserve their target")
    func desktopActions() throws {
        for id in ["flow.ask_selection", "flow.edit_file", "tab.pin", "tab.list", "tab.copy_path", "tab.copy_relative", "tab.reveal", "tab.close_saved", "tab.close_others", "tree.copy_path", "tree.copy_relative", "tree.open_side", "go.context_menu"] {
            #expect(MainMenu.command(id) != nil, "Missing desktop command \(id)")
        }
        let controller = try window(["one", "two"])
        let tabMenu = try #require(controller.tabMenu(for: 1))
        let pin = try #require(tabMenu.item(withTitle: "Pin Tab"))
        tabMenu.performActionForItem(at: tabMenu.index(of: pin))
        #expect(controller.tabMenu(for: 1)?.item(withTitle: "Unpin Tab") != nil)
        #expect(controller.tabMenu(for: 0)?.item(withTitle: "Pin Tab") != nil)
        let edit = try menu(controller, 0, 1)
        #expect(edit.item(withTitle: "Ask About Selection...") == nil)
        #expect(edit.items.filter { !$0.isSeparatorItem }.count <= 12)
    }

    @Test("Every command the menu can offer is one of the menu bar's")
    func commandsAreTheMenuBars() {
        for id in EditorMenu.commandIDs {
            #expect(MainMenu.command(id) != nil, "\(id) is not a command")
        }
    }

    @Test("A right click on a name puts the caret there and offers going to it, with its key")
    func onAName() throws {
        let controller = try window()
        let menu = try menu(controller, 2, 8)
        let caret = try controller.editorDocument.info().caret
        #expect(caret == TextPosition(line: 2, column: 8))
        let definition = try #require(menu.item(withTitle: "Go to Definition"))
        #expect(definition.isEnabled)
        #expect(definition.keyEquivalent == String(UnicodeScalar(UInt16(NSF12FunctionKey)).map(Character.init)!))
        #expect(menu.item(withTitle: "Paste") != nil)
        // Nothing is selected, to cut or copy; there is no folder to find
        // references in, no language server, and no git.
        for gone in ["Cut", "Copy", "Find References", "Rename Symbol...", "Quick Fix...", "Blame Line", "Mark as a Source"] {
            #expect(menu.item(withTitle: gone) == nil, "\(gone) is offered")
        }
        // Groups are kept apart, with no separator to start or end.
        #expect(titles(menu).first != "-")
        #expect(titles(menu).last != "-")
    }

    @Test("A right click on no name offers nothing that needs one")
    func onNothing() throws {
        let controller = try window()
        let menu = try menu(controller, 1, 0)
        #expect(menu.item(withTitle: "Go to Definition") == nil)
        #expect(menu.item(withTitle: "Paste") != nil)
    }

    @Test("A right click in what is selected keeps it, to cut or copy, which the text does")
    func inASelection() throws {
        let controller = try window()
        try controller.editorDocument.setSelection(TextRange(start: 4, end: 9))
        controller.editor.documentDidChangeElsewhere()
        let menu = try menu(controller, 0, 6)
        #expect(try controller.editorDocument.selectedText() == ["total"])
        #expect(menu.item(withTitle: "Cut") != nil)
        // Not chosen here: the window's text copies to the clipboard
        // everyone has.
        let copy = try #require(menu.item(withTitle: "Copy"))
        #expect(copy.target === controller.editor)
        #expect(copy.action == #selector(EditorView.copy(_:)))
        #expect(copy.keyEquivalent == "c")
        #expect(copy.keyEquivalentModifierMask == .command)
    }

    @Test("A right click outside what is selected moves the caret, and the selection goes")
    func outsideASelection() throws {
        let controller = try window()
        try controller.editorDocument.setSelection(TextRange(start: 4, end: 9))
        controller.editor.documentDidChangeElsewhere()
        let menu = try menu(controller, 2, 2)
        #expect(try controller.editorDocument.selectedText() == [""])
        #expect(menu.item(withTitle: "Copy") == nil)
    }

    @Test("A tab with another beside it can go to the split screen from here, and back")
    func splitScreen() throws {
        let controller = try window(["one\n", "two\n"])
        let menu = try menu(controller, 0, 1)
        let add = try #require(menu.item(withTitle: "Add to Split Screen"))
        menu.performActionForItem(at: menu.index(of: add))
        controller.window?.layoutIfNeeded()
        #expect(controller.editors.count == 2)
        let back = try self.menu(controller, 0, 1)
        #expect(back.item(withTitle: "Add to Split Screen") == nil)
        let exit = try #require(back.item(withTitle: "Exit Split Screen"))
        back.performActionForItem(at: back.index(of: exit))
        controller.window?.layoutIfNeeded()
        #expect(controller.editors.count == 1)
    }

    @Test("The only tab is not offered the split screen")
    func onlyTab() throws {
        let controller = try window()
        #expect(try menu(controller, 0, 1).item(withTitle: "Add to Split Screen") == nil)
    }

    @Test("In a repository, the line's blame and history; a changed line's change, to stage or discard")
    func git() throws {
        let folder = try RepoFolder()
        kept.repositories.append(folder)
        try folder.write("a.txt", "one\ntwo\nthree\n")
        try folder.commit("three lines")
        try folder.write("a.txt", "one\nTWO\nthree\n")
        let controller = try folder.window()
        controller.openFile("a.txt")
        try settle(controller)
        let changed = try menu(controller, 1, 1)
        for title in ["Blame Line", "Show Function History", "Stage Change", "Discard Change..."] {
            #expect(changed.item(withTitle: title) != nil, "\(title) is not offered")
        }
        let unchanged = try menu(controller, 0, 1)
        #expect(unchanged.item(withTitle: "Blame Line") != nil)
        #expect(unchanged.item(withTitle: "Stage Change") == nil)
        // In a folder, a name is marked for flow and its references found.
        #expect(unchanged.item(withTitle: "Mark as a Source") != nil)
        #expect(unchanged.item(withTitle: "Find References") != nil)
    }

    @Test("With a language server that can rename, Rename is offered")
    func server() throws {
        let folder = try ServedFolder(
            script: "{\"capabilities\": {\"renameProvider\": true}, \"replies\": {}}", files: ["a.demo": "let total = 1\n"]
        )
        kept.served.append(folder)
        let controller = try folder.window()
        controller.openFile("a.demo")
        #expect(try controller.servers.waitForEvents(timeout: 10) { events in
            events.contains { if case .server(_, _, .running, _) = $0 { true } else { false } }
        })
        let menu = try menu(controller, 0, 6)
        #expect(menu.item(withTitle: "Rename Symbol...") != nil)
        #expect(menu.item(withTitle: "Format Document") == nil, "the server cannot format")
    }

    /// Waits until git has answered everything the window has asked,
    /// and every document it has open has been compared as it is.
    private func settle(_ controller: EditorWindowController) throws {
        let deadline = Date().addingTimeInterval(30)
        while Date() < deadline {
            if let asked = controller.gitAsked.first {
                try controller.git.wait(for: asked, timeout: 30)
                continue
            }
            let behind = try controller.tabs.map(\.document).first { try !controller.git.lines(of: $0).current }
            guard let behind else { return }
            try controller.git.wait(forLinesOf: behind, timeout: 0.1)
        }
        Issue.record("git never caught up")
    }
}
