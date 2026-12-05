import AppKit
import DriftCore
import Testing
@testable import DriftUI

/// drift's listening end, for a window's tests: the real socket, with
/// what comes down it done here, on the main thread, when a test says.
/// The app does the same work on the same thread, when it comes.
@MainActor
final class WindowDrift {
    /// What the socket's threads have handed over and nobody has done yet.
    private final class Inbox: @unchecked Sendable {
        private let lock = NSLock()
        private var waiting: [@Sendable () -> Void] = []

        func put(_ work: @escaping @Sendable () -> Void) {
            lock.lock()
            waiting.append(work)
            lock.unlock()
        }

        func take() -> [@Sendable () -> Void] {
            lock.lock()
            defer { lock.unlock() }
            let all = waiting
            waiting = []
            return all
        }
    }

    struct NeverAnswered: Error {
        let what: String
    }

    let folder: URL
    let path: String
    let server: ControlServer
    private let inbox = Inbox()
    /// What programs were told while they waited for an answer.
    private var kept: [[String: Any]] = []

    /// Listens with `session` behind it: a window's own engine, when a
    /// test is of what a program does to that window's documents.
    init(session: EngineSession? = nil) throws {
        // Short: a socket's path has little room.
        folder = URL(fileURLWithPath: "/tmp/drift-ui-\(UUID().uuidString.prefix(8))")
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        path = folder.appendingPathComponent("ctl.sock").path
        let shell = ControlShell(say: { _ in }, commands: { [] }, run: { _, _ in .noSuchCommand }, showPanel: { _ in })
        server = try ControlServer(path: path, session: try session ?? EngineSession(), shell: shell, deliver: { [inbox] in inbox.put($0) })
    }

    /// Does what has come down the socket.
    func pump() {
        for work in inbox.take() { work() }
    }

    func client() throws -> ControlClient {
        try ControlClient(path: path)
    }

    private func read(_ line: Data) throws -> [String: Any] {
        guard let object = try JSONSerialization.jsonObject(with: line) as? [String: Any] else {
            throw NeverAnswered(what: String(decoding: line, as: UTF8.self))
        }
        return object
    }

    /// The next line that comes to `client`, with drift's work done
    /// meanwhile.
    private func line(to client: ControlClient, _ what: String) throws -> [String: Any] {
        let deadline = Date().addingTimeInterval(10)
        while Date() < deadline {
            pump()
            do {
                return try read(try client.receive(timeout: 0.01))
            } catch ControlSocketError.timedOut {
                continue
            }
        }
        throw NeverAnswered(what: what)
    }

    /// A program's request, and drift's answer to it.
    @discardableResult
    func ask(_ client: ControlClient, _ cmd: String, _ args: [String: Any] = [:]) throws -> [String: Any] {
        try client.send(JSONSerialization.data(withJSONObject: ["id": 1, "cmd": cmd, "args": args]))
        while true {
            let object = try line(to: client, cmd)
            if object["event"] != nil {
                kept.append(object)
            } else {
                #expect(object["ok"] as? Bool == true, "\(cmd): \(object)")
                return object
            }
        }
    }

    /// The next thing `client` is told.
    func event(_ client: ControlClient) throws -> [String: String] {
        let told = kept.isEmpty ? try line(to: client, "an event") : kept.removeFirst()
        return told.compactMapValues { $0 as? String }
    }

    /// The next thing `client` is told, numbers and all.
    func told(_ client: ControlClient) throws -> [String: Any] {
        kept.isEmpty ? try line(to: client, "an event") : kept.removeFirst()
    }

    /// Whether `client` has been told anything it has not been asked
    /// about here: found out by asking drift something else, which is
    /// answered after anything it had to tell.
    func hasToldNothing(_ client: ControlClient) throws -> Bool {
        try ask(client, "app.commands")
        return kept.isEmpty
    }

    /// Does drift's work until `holds`.
    func wait(_ what: String, until holds: () -> Bool) {
        let deadline = Date().addingTimeInterval(10)
        while Date() < deadline {
            pump()
            if holds() { return }
            Thread.sleep(forTimeInterval: 0.005)
        }
        Issue.record("never came about: \(what)")
    }

    isolated deinit {
        server.stop()
        try? FileManager.default.removeItem(at: folder)
    }
}

/// What programs outside drift have added, in a window: their commands
/// in a menu and the palette, and their panels down the side.
@MainActor
@Suite("Features in a window")
struct FeaturesWindowTests {
    private final class Kept {
        var folders: [FlowFolder] = []
    }

    private let kept = Kept()

    private func keymap(_ file: String? = nil) -> Keymap {
        Keymap(defaults: MainMenu.keymapDefaults, file: file.map(TOMLDocument.parse))
    }

    /// A window on no folder.
    private func window(_ text: String = "") throws -> EditorWindowController {
        _ = NSApplication.shared
        let controller = EditorWindowController(
            document: try EditorDocument.untitled(in: try EngineSession(), text: text), contentSize: NSSize(width: 1000, height: 600)
        )
        controller.grid.animation = .off
        controller.usesGit = false
        controller.askToSave = { info in
            Issue.record("asked about \(info.name), which no test said to expect")
            return .cancel
        }
        controller.window?.layoutIfNeeded()
        return controller
    }

    /// A window on a folder.
    private func folderWindow() throws -> EditorWindowController {
        let folder = try FlowFolder(["a.txt": "one\n", "b.txt": "two\n"])
        kept.folders.append(folder)
        return try folder.window()
    }

    /// The todo feature, as its program would add it.
    private static let todo: [String: Any] = [
        "id": "todo", "title": "Todo",
        "commands": [["id": "todo.clear", "title": "Clear Todo"], ["id": "todo.add", "title": "Add to Todo"]],
        "panels": [["id": "todo.list", "title": "Todo", "kind": "list"]],
    ]

    private func titles(_ menuBar: NSMenu) -> [String] {
        menuBar.items.map { $0.submenu?.title ?? "" }
    }

    private func features(_ menuBar: NSMenu) -> NSMenu? {
        menuBar.items.first { $0.submenu?.title == "Features" }?.submenu
    }

    /// drift with a menu bar and, if one is given, a window, wired as
    /// the app wires them: what features add shows at once.
    private func drift(_ controller: EditorWindowController? = nil) throws -> (WindowDrift, NSMenu, FeaturesMenu) {
        // There is an application whichever test is first: tests are
        // run in no order, and one that makes no window is as likely
        // to be first as any.
        _ = NSApplication.shared
        let drift = try WindowDrift()
        let menuBar = MainMenu.build(keymap: keymap())
        let menu = FeaturesMenu(server: drift.server)
        controller?.control = drift.server
        drift.server.features.onChange = { [weak controller] in
            menu.update(menuBar)
            controller?.featuresChanged()
        }
        return (drift, menuBar, menu)
    }

    // MARK: The menu

    @Test("What programs have added is a Features menu before Window, and there is none while nothing is added")
    func menu() throws {
        let (drift, menuBar, menu) = try drift()
        let plain = titles(menuBar)
        menu.update(menuBar)
        #expect(titles(menuBar) == plain, "nothing added, no menu")

        let program = try drift.client()
        try drift.ask(program, "feature.register", Self.todo)
        #expect(titles(menuBar) == ["drift", "File", "Edit", "Selection", "View", "Go", "Project", "Git", "Flow", "Features", "Window"])
        var items = try #require(features(menuBar)).items
        // Its commands in order of name, a line, and its panels.
        #expect(items.map { $0.isSeparatorItem ? "-" : $0.title } == ["Add to Todo", "Clear Todo", "-", "Show Todo"])
        #expect(items.map { $0.representedObject as? String } == ["todo.add", "todo.clear", nil, "todo.list"])
        #expect(items[0].target === menu, "a feature's command is run by the menu, window or none")
        #expect(items[3].target == nil, "a panel is shown by the window in front")
        #expect(items[3].action == #selector(EditorWindowController.showFeaturePanel(_:)))

        // Said again, it is not there twice.
        menu.update(menuBar)
        #expect(titles(menuBar).filter { $0 == "Features" }.count == 1)
        #expect(try #require(features(menuBar)).items.count == 4)

        // Another program's feature is in the same menu.
        let other = try drift.client()
        try drift.ask(other, "feature.register", ["id": "notes", "commands": [["id": "notes.new", "title": "New Note"]]])
        items = try #require(features(menuBar)).items
        #expect(items.map { $0.isSeparatorItem ? "-" : $0.title } == ["New Note", "Add to Todo", "Clear Todo", "-", "Show Todo"])

        // One with commands and no panels has no line under them.
        try drift.ask(program, "feature.unregister", ["id": "todo"])
        #expect(try #require(features(menuBar)).items.map(\.title) == ["New Note"])

        // And when the last goes, so does the menu.
        other.close()
        drift.wait("the menu going") { features(menuBar) == nil }
        #expect(titles(menuBar) == plain)
    }

    @Test("Choosing a feature's command, from the menu or the palette, tells the program that added it")
    func running() throws {
        let (drift, menuBar, _) = try drift()
        let program = try drift.client()
        try drift.ask(program, "feature.register", Self.todo)
        let item = try #require(features(menuBar)?.items.first { $0.title == "Add to Todo" })
        #expect(NSApplication.shared.sendAction(try #require(item.action), to: item.target, from: item))
        #expect(try drift.event(program) == ["event": "command", "command": "todo.add"])

        // The palette is made from the menus, so it is there too, with
        // no window: the menu answers for it.
        let palette = PaletteItem.items(from: menuBar, skipping: [])
        let listed = try #require(palette.first { $0.title == "Clear Todo" })
        #expect(listed.detail == "Features")
        listed.run()
        #expect(try drift.event(program) == ["event": "command", "command": "todo.clear"])

        // An item left from a feature that has gone does nothing.
        try drift.ask(program, "feature.unregister", ["id": "todo"])
        #expect(NSApplication.shared.sendAction(try #require(item.action), to: item.target, from: item))
        #expect(try drift.hasToldNothing(program))
    }

    @Test("A feature's command has the key the keys file gives it by its id, and pressing the key runs it")
    func keys() throws {
        let (drift, menuBar, menu) = try drift()
        menu.keymap = keymap("todo.add = \"cmd+ctrl+t\"")
        let program = try drift.client()
        try drift.ask(program, "feature.register", Self.todo)
        let items = try #require(features(menuBar)).items
        let add = try #require(items.first { $0.title == "Add to Todo" })
        #expect(add.keyEquivalent == "t")
        #expect(add.keyEquivalentModifierMask == [.command, .control])
        #expect(try #require(items.first { $0.title == "Clear Todo" }).keyEquivalent.isEmpty, "a command the file names not has no key")

        // Command+Control+T, as a US keyboard sends it.
        let made = try #require(CGEvent(keyboardEventSource: nil, virtualKey: 17, keyDown: true))
        made.flags = [.maskCommand, .maskControl]
        #expect(menuBar.performKeyEquivalent(with: try #require(NSEvent(cgEvent: made))))
        #expect(try drift.event(program) == ["event": "command", "command": "todo.add"])

        // The file read again, without the key, takes it away.
        menu.keymap = keymap()
        menu.update(menuBar)
        #expect(try #require(features(menuBar)?.items.first { $0.title == "Add to Todo" }).keyEquivalent.isEmpty)
    }

    @Test("A window tells a program that asks when it opens, saves, or closes a document, and where its caret comes to rest")
    func happenings() throws {
        let controller = try window("one\ntwo\n")
        let (drift, _, _) = try drift(controller)
        let (documents, caret) = (try drift.client(), try drift.client())
        try drift.ask(documents, "events.subscribe", ["events": ["doc.opened", "doc.saved", "doc.closed"]])
        try drift.ask(caret, "events.subscribe", ["events": ["caret.moved"]])
        let first = controller.editorDocument.id

        try controller.editorDocument.setCursor(TextPosition(line: 1, column: 2))
        controller.refresh()
        var told = try drift.told(caret)
        #expect(told["event"] as? String == "caret.moved")
        #expect(told["doc"] as? UInt64 == first)
        #expect(told["line"] as? Int == 1)
        #expect(told["column"] as? Int == 2)

        let opened = try EditorDocument.untitled(in: controller.editorDocument.session, text: "x")
        controller.open(opened)
        told = try drift.told(documents)
        #expect(told["event"] as? String == "doc.opened")
        #expect(told["doc"] as? UInt64 == opened.id)

        let folder = FileManager.default.temporaryDirectory.appendingPathComponent("drift-saved-\(UUID().uuidString)")
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        defer { try? FileManager.default.removeItem(at: folder) }
        let file = folder.appendingPathComponent("saved.txt").path
        #expect(controller.write(to: file))
        told = try drift.told(documents)
        #expect(told["event"] as? String == "doc.saved")
        #expect(told["doc"] as? UInt64 == opened.id)
        #expect(told["path"] as? String == controller.currentTab.path)
        #expect((told["path"] as? String)?.hasSuffix("/saved.txt") == true)

        #expect(controller.close(controller.currentTab))
        told = try drift.told(documents)
        #expect(told["event"] as? String == "doc.closed")
        #expect(told["doc"] as? UInt64 == opened.id)

        // A window that closes closes what it showed.
        controller.window?.close()
        told = try drift.told(documents)
        #expect(told["event"] as? String == "doc.closed")
        #expect(told["doc"] as? UInt64 == first)
    }

    // MARK: A panel

    @Test("A feature's panel is shown down the side of a window, on a folder or not, with what the feature gave it")
    func panel() throws {
        for onFolder in [false, true] {
            let controller = onFolder ? try folderWindow() : try window()
            let (drift, menuBar, _) = try drift(controller)
            let program = try drift.client()
            try drift.ask(program, "feature.register", Self.todo)
            try drift.ask(program, "panel.set", ["panel": "todo.list", "items": [
                ["id": "a", "title": "Buy milk"], ["id": "b", "title": "Write home", "detail": "done"],
            ]])
            // Nothing is shown until it is asked for.
            #expect(controller.featurePanel.isHidden)
            #expect(controller.featurePanelShown == nil)

            #expect(controller.showFeaturePanel(id: "todo.list"))
            controller.window?.layoutIfNeeded()
            #expect(controller.sideMode == .feature, "folder: \(onFolder)")
            #expect(controller.featurePanelShown == "todo.list")
            #expect(!controller.featurePanel.isHidden, "folder: \(onFolder)")
            #expect(controller.sidebar.isHidden, "the tree gives it its place")
            #expect(controller.featurePanel.frame.width == EditorWindowController.featureWidth, "folder: \(onFolder)")
            #expect(controller.featurePanel.titleLabel.stringValue == "Todo")
            let list = controller.featurePanel.list
            #expect(list.shown.items.map(\.title) == ["Buy milk", "Write home"])
            #expect(list.shown.items.map(\.detail) == ["", "done"])
            #expect(controller.window?.firstResponder === list, "the keyboard goes to what was asked for")
            // The rows are one under another, each the width of the panel.
            #expect(list.lineFrame(0).height == FeatureListView.rowHeight)
            #expect(list.lineFrame(1).minY == list.lineFrame(0).maxY)
            #expect(list.lineFrame(0).width == list.bounds.width)
            #expect(list.bounds.width > 200)

            // What the feature shows next is shown at once.
            try drift.ask(program, "panel.set", ["panel": "todo.list", "items": [["id": "c", "title": "Sleep"]]])
            #expect(list.shown.items.map(\.title) == ["Sleep"])
            // More rows than the side is tall: the list is as tall as
            // its rows, to be scrolled through.
            try drift.ask(program, "panel.set", ["panel": "todo.list", "items": (0..<60).map { ["title": "Row \($0)"] }])
            #expect(list.lineFrame(59).maxY > 1000)
            #expect(list.frame.height >= list.lineFrame(59).maxY)

            // A panel there is none of is not shown, and nothing changes.
            #expect(!controller.showFeaturePanel(id: "todo.nothing"))
            #expect(controller.featurePanelShown == "todo.list")

            // The side can be put away, folder or none.
            let toggle = NSMenuItem(title: "", action: #selector(EditorWindowController.toggleSidebar(_:)), keyEquivalent: "")
            #expect(controller.validateMenuItem(toggle), "folder: \(onFolder)")
            #expect(toggle.state == .on)

            // The menu's item shows it too, and is offered only for a
            // panel there is.
            controller.toggleSidebar(nil)
            #expect(controller.featurePanel.isHidden)
            let item = try #require(features(menuBar)?.items.first { $0.title == "Show Todo" })
            #expect(controller.validateMenuItem(item))
            controller.showFeaturePanel(item)
            #expect(!controller.featurePanel.isHidden, "folder: \(onFolder)")
            let stale = NSMenuItem(title: "Show Gone", action: #selector(EditorWindowController.showFeaturePanel(_:)), keyEquivalent: "")
            stale.representedObject = "gone.list"
            #expect(!controller.validateMenuItem(stale))
        }
    }

    @Test("A panel shown because its program asked leaves the keyboard where it was; one a person asked for is given it")
    func keyboard() throws {
        let controller = try window()
        let (drift, menuBar, _) = try drift(controller)
        let program = try drift.client()
        try drift.ask(program, "feature.register", Self.todo)
        #expect(controller.window?.makeFirstResponder(controller.editor) == true)
        // As the app shows it when a program says `panel.show`.
        #expect(controller.showFeaturePanel(id: "todo.list", takingKeyboard: false))
        #expect(!controller.featurePanel.isHidden)
        #expect(controller.window?.firstResponder === controller.editor, "nobody's typing is taken from them")
        // As the menu shows it.
        let item = try #require(features(menuBar)?.items.first { $0.title == "Show Todo" })
        controller.showFeaturePanel(item)
        #expect(controller.window?.firstResponder === controller.featurePanel.list)
    }

    @Test("The arrows move through a panel's rows, a click selects one, and Return or a double click chooses it: the program is told which")
    func choosing() throws {
        let controller = try window()
        let (drift, _, _) = try drift(controller)
        let program = try drift.client()
        try drift.ask(program, "feature.register", Self.todo)
        try drift.ask(program, "panel.set", ["panel": "todo.list", "items": [
            ["id": "milk", "title": "Buy milk"], ["id": "home", "title": "Write home"], ["title": "Sleep"],
        ]])
        #expect(controller.showFeaturePanel(id: "todo.list"))
        controller.window?.layoutIfNeeded()
        let list = controller.featurePanel.list

        func key(_ characters: String, _ code: UInt16) throws -> NSEvent {
            try #require(NSEvent.keyEvent(
                with: .keyDown, location: .zero, modifierFlags: [], timestamp: 0, windowNumber: 0, context: nil,
                characters: characters, charactersIgnoringModifiers: characters, isARepeat: false, keyCode: code
            ))
        }
        let (down, up) = (try key("\u{F701}", 125), try key("\u{F700}", 126))
        let (enter, escape) = (try key("\r", 36), try key("\u{1B}", 53))

        // Moving and clicking tell the program nothing.
        list.keyDown(with: down)
        #expect(list.shown.selection == 1)
        list.keyDown(with: down)
        list.keyDown(with: down)
        #expect(list.shown.selection == 2, "and stops at the last")
        list.keyDown(with: up)
        #expect(list.shown.selection == 1)
        list.click(at: CGPoint(x: 40, y: list.lineFrame(0).midY))
        #expect(list.shown.selection == 0)
        list.click(at: CGPoint(x: 40, y: list.lineFrame(2).maxY + 50))
        #expect(list.shown.selection == 0, "a click under the rows is on none of them")
        #expect(try drift.hasToldNothing(program))

        // The mouse itself: one click selects and tells nothing, two
        // choose, and two under the rows choose nothing.
        func mouse(_ point: CGPoint, clicks: Int) throws -> NSEvent {
            try #require(NSEvent.mouseEvent(
                with: .leftMouseDown, location: list.convert(point, to: nil), modifierFlags: [], timestamp: 0,
                windowNumber: controller.window?.windowNumber ?? 0, context: nil, eventNumber: 0, clickCount: clicks, pressure: 1
            ))
        }
        list.mouseDown(with: try mouse(CGPoint(x: 40, y: list.lineFrame(1).midY), clicks: 1))
        #expect(list.shown.selection == 1)
        #expect(try drift.hasToldNothing(program))
        list.mouseDown(with: try mouse(CGPoint(x: 40, y: list.lineFrame(0).midY), clicks: 2))
        #expect(list.shown.selection == 0)
        #expect(try drift.event(program) == ["event": "panel.chosen", "panel": "todo.list", "item": "milk"])
        list.mouseDown(with: try mouse(CGPoint(x: 40, y: list.lineFrame(2).maxY + 50), clicks: 2))
        #expect(try drift.hasToldNothing(program))

        // Return chooses the row the selection is on.
        list.keyDown(with: enter)
        #expect(try drift.event(program) == ["event": "panel.chosen", "panel": "todo.list", "item": "milk"])
        list.select(1)
        list.chooseSelected()
        #expect(try drift.event(program) == ["event": "panel.chosen", "panel": "todo.list", "item": "home"])
        // An item the feature gave no id is known by its place.
        list.select(2)
        list.chooseSelected()
        #expect(try drift.event(program) == ["event": "panel.chosen", "panel": "todo.list", "item": "2"])

        // The feature answers by showing the list again, as features
        // do: the selection is where it was.
        try drift.ask(program, "panel.set", ["panel": "todo.list", "items": [
            ["id": "new", "title": "First of all"], ["id": "milk", "title": "Buy milk"], ["id": "home", "title": "Write home", "detail": "done"],
        ]])
        list.select(2)
        try drift.ask(program, "panel.set", ["panel": "todo.list", "items": [
            ["id": "home", "title": "Write home", "detail": "done"], ["id": "milk", "title": "Buy milk"],
        ]])
        #expect(list.shown.selected?.id == "home")
        #expect(list.shown.selection == 0)

        // Escape gives the editor the keyboard, and the panel stays.
        #expect(controller.window?.makeFirstResponder(list) == true)
        list.keyDown(with: escape)
        #expect(controller.window?.firstResponder === controller.editor)
        #expect(!controller.featurePanel.isHidden)

        // With no rows, Return chooses nothing.
        try drift.ask(program, "panel.set", ["panel": "todo.list", "items": [Any]()])
        list.keyDown(with: enter)
        #expect(try drift.hasToldNothing(program))
    }

    @Test("The selected row is drawn as the selected one, and the rows' words are drawn")
    func drawn() throws {
        let controller = try window()
        // A color no theme of drift's own has, to know it by.
        var theme = EditorTheme.standard
        theme.text = NSColor(srgbRed: 1, green: 0, blue: 0, alpha: 1)
        controller.theme = theme
        let (drift, _, _) = try drift(controller)
        let program = try drift.client()
        try drift.ask(program, "feature.register", Self.todo)
        try drift.ask(program, "panel.set", ["panel": "todo.list", "items": [
            ["id": "a", "title": "MMMMMMMMMMMMMMMM"], ["id": "b", "title": "MMMMMMMMMMMMMMMM"], ["id": "c", "title": ""],
        ]])
        #expect(controller.showFeaturePanel(id: "todo.list"))
        controller.window?.layoutIfNeeded()
        let list = controller.featurePanel.list
        list.select(1)

        /// The point of a part of the list that is covered most, as
        /// it was drawn.
        func most(_ part: CGRect) throws -> NSColor {
            let bitmap = try #require(list.bitmapImageRepForCachingDisplay(in: list.bounds))
            list.cacheDisplay(in: list.bounds, to: bitmap)
            let scale = CGFloat(bitmap.pixelsWide) / bitmap.size.width
            var most = NSColor.clear
            for x in stride(from: Int(part.minX * scale), to: Int(part.maxX * scale), by: 1) {
                for y in stride(from: Int(part.minY * scale), to: Int(part.maxY * scale), by: 1) {
                    guard let color = bitmap.colorAt(x: x, y: y)?.usingColorSpace(.sRGB) else { continue }
                    if color.alphaComponent > most.alphaComponent { most = color }
                }
            }
            return most
        }
        /// How much is drawn in a part of the list: the most any point
        /// in it is covered.
        func covered(_ part: CGRect) throws -> CGFloat {
            try most(part).alphaComponent
        }
        // The far end of each row, past its words: only the selected
        // row has anything there.
        func end(_ row: Int) -> CGRect {
            let frame = list.lineFrame(row)
            return CGRect(x: frame.maxX - 40, y: frame.midY - 2, width: 20, height: 4)
        }
        #expect(try covered(end(0)) < 0.02)
        #expect(try covered(end(1)) > 0.05, "the selected row has a mark of its own")
        #expect(try covered(end(2)) < 0.02)
        // Where the words are: a row with words has them drawn, and a
        // row with none has nothing.
        func words(_ row: Int) -> CGRect {
            let frame = list.lineFrame(row)
            return CGRect(x: 12, y: frame.minY + 4, width: 100, height: frame.height - 8)
        }
        #expect(try covered(words(0)) > 0.3)
        #expect(try covered(words(2)) < 0.02)
        // And in the theme's color for text: the window's theme is the
        // panel's.
        let ink = try most(words(0))
        #expect(ink.redComponent > 0.5 && ink.redComponent > 2 * ink.greenComponent && ink.redComponent > 2 * ink.blueComponent, "\(ink)")
    }

    @Test("A text panel shows what the feature wrote, as tall as it is, and what it writes next")
    func text() throws {
        let controller = try window()
        let (drift, _, _) = try drift(controller)
        let program = try drift.client()
        try drift.ask(program, "feature.register", [
            "id": "notes", "title": "Notes", "panels": [["id": "notes.text", "title": "Notes", "kind": "text"]],
        ])
        try drift.ask(program, "panel.set", ["panel": "notes.text", "text": "one line"])
        #expect(controller.showFeaturePanel(id: "notes.text"))
        controller.window?.layoutIfNeeded()
        let list = controller.featurePanel.list
        #expect(controller.featurePanel.titleLabel.stringValue == "Notes")
        #expect(list.shown.text == "one line")
        #expect(list.shown.items.isEmpty)
        let short = list.textHeight
        #expect(short > 10)
        // Longer than the panel is wide, and of several lines: taller.
        let line = "words that go on past the edge of a panel this narrow, and so wrap, and then wrap again before they are done"
        let long = Array(repeating: line, count: 3).joined(separator: "\n")
        try drift.ask(program, "panel.set", ["panel": "notes.text", "text": long])
        #expect(list.shown.text == long)
        #expect(list.textHeight > short * 5, "three lines, each wrapped: \(list.textHeight) against \(short)")
        #expect(list.frame.height >= list.textHeight)
        // Taller than the side: the view is as tall as the text, to be
        // scrolled through.
        try drift.ask(program, "panel.set", ["panel": "notes.text", "text": Array(repeating: "a line", count: 120).joined(separator: "\n")])
        #expect(list.textHeight > 1000)
        #expect(list.frame.height >= list.textHeight)
        // Return has nothing to choose.
        list.chooseSelected()
        #expect(try drift.hasToldNothing(program))
    }

    @Test("When its program goes, a panel leaves the window: the tree comes back, or on no folder the side closes")
    func going() throws {
        for onFolder in [false, true] {
            let controller = onFolder ? try folderWindow() : try window()
            let (drift, _, _) = try drift(controller)
            let program = try drift.client()
            try drift.ask(program, "feature.register", Self.todo)
            #expect(controller.showFeaturePanel(id: "todo.list"))
            controller.window?.layoutIfNeeded()
            #expect(controller.window?.firstResponder === controller.featurePanel.list)

            program.close()
            drift.wait("the feature going") { drift.server.features.panels.isEmpty }
            controller.window?.layoutIfNeeded()
            #expect(controller.featurePanelShown == nil)
            #expect(controller.featurePanel.isHidden, "folder: \(onFolder)")
            #expect(controller.featurePanel.list.shown.panel == nil)
            #expect(controller.sideMode == .files)
            #expect(controller.sidebar.isHidden == !onFolder, "folder: \(onFolder)")
            #expect(controller.sidebar.frame.width == (onFolder ? EditorWindowController.sidebarWidth : 0), "folder: \(onFolder)")
            #expect(controller.window?.firstResponder === controller.editor, "the keyboard is not left in what has gone")
        }
    }

    @Test("A side that was put away while it held a panel stays away when the panel goes, and is the tree's when it is brought back")
    func goingWhilePutAway() throws {
        let controller = try folderWindow()
        let (drift, _, _) = try drift(controller)
        let program = try drift.client()
        try drift.ask(program, "feature.register", Self.todo)
        #expect(controller.showFeaturePanel(id: "todo.list"))
        controller.toggleSidebar(nil)
        program.close()
        drift.wait("the feature going") { drift.server.features.panels.isEmpty }
        controller.window?.layoutIfNeeded()
        #expect(controller.sidebar.isHidden, "nothing opens that was not asked for")
        #expect(controller.featurePanel.isHidden)
        #expect(controller.sidebar.frame.width == 0)
        controller.toggleSidebar(nil)
        controller.window?.layoutIfNeeded()
        #expect(controller.sideMode == .files)
        #expect(!controller.sidebar.isHidden)
        #expect(controller.featurePanel.isHidden)
    }

    @Test("A side that has since been given to something else is left as it is when the panel goes")
    func goingWhileElsewhere() throws {
        let controller = try folderWindow()
        let (drift, _, _) = try drift(controller)
        let program = try drift.client()
        try drift.ask(program, "feature.register", Self.todo)
        #expect(controller.showFeaturePanel(id: "todo.list"))
        controller.showSide(.search)
        program.close()
        drift.wait("the feature going") { drift.server.features.panels.isEmpty }
        #expect(controller.sideMode == .search)
        #expect(!controller.searchPanel.isHidden)
        #expect(controller.featurePanelShown == nil)
    }

    @Test("When drift stops listening, a window lets go of the panel it showed; and a panel of another feature is untouched by one going")
    func stopping() throws {
        let controller = try window()
        let (drift, _, _) = try drift(controller)
        let (program, other) = (try drift.client(), try drift.client())
        try drift.ask(program, "feature.register", Self.todo)
        try drift.ask(other, "feature.register", ["id": "notes", "panels": [["id": "notes.text", "title": "Notes", "kind": "text"]]])
        #expect(controller.showFeaturePanel(id: "todo.list"))
        other.close()
        drift.wait("the other going") { drift.server.features.panels.count == 1 }
        #expect(controller.featurePanelShown == "todo.list")
        #expect(!controller.featurePanel.isHidden)
        // The app takes the channel from its windows when it stops.
        controller.control = nil
        #expect(controller.featurePanelShown == nil)
        #expect(controller.featurePanel.isHidden)
        #expect(!controller.showFeaturePanel(id: "todo.list"), "nothing to ask")
    }

    // MARK: A window, from outside

    @Test("A window says what it is to a program outside: its folder, and its tabs by their documents' numbers")
    func describing() throws {
        let controller = try folderWindow()
        let folder = try #require(kept.folders.last)
        controller.openFile("a.txt")
        controller.newTab(nil)
        controller.editor.insertText("not saved", replacementRange: NSRange(location: NSNotFound, length: 0))
        let told = controller.described(front: true)
        #expect(told.front)
        #expect(told.folder == folder.top.path)
        #expect(told.workspace == controller.workspace?.id)
        #expect(told.tabs.map(\.document) == controller.tabs.map(\.id))
        #expect(told.tabs.map(\.title) == ["a.txt", "untitled"])
        #expect(told.tabs.map(\.path) == [folder.top.appendingPathComponent("a.txt").path, nil])
        #expect(told.tabs.map(\.current) == [false, true])
        #expect(told.tabs.map(\.edited) == [false, true])

        let alone = try window()
        let other = alone.described(front: false)
        #expect(!other.front)
        #expect(other.folder == nil)
        #expect(other.workspace == nil)
        #expect(other.tabs == [ControlShell.Tab(document: alone.editorDocument.id, title: "untitled", path: nil, current: true, edited: false)])
    }

    @Test("What a program changes in the engine is shown at once: the text, the title's dot, and the status line; and a view that was scrolled away from the caret stays where it was")
    func changedFromOutside() throws {
        let lines = (1...200).map { "line \($0)" }.joined(separator: "\n")
        let controller = try window(lines)
        let drift = try WindowDrift(session: controller.editorDocument.session)
        let program = try drift.client()
        let id = Int(controller.editorDocument.id)
        // The person has scrolled away from the caret, to read further
        // down.
        controller.editor.scrollOffset = CGPoint(x: 0, y: 1500)
        let before = controller.editor.scrollOffset
        #expect(before.y > 1000)

        // A program writes at the caret, which is at the top.
        try drift.ask(program, "edit.insert", ["doc": id, "text": "written from outside "])
        #expect(!controller.statusShown.contains("Col 22"), "nothing has told the window yet")
        #expect(controller.editor.caret == TextPosition(line: 0, column: 0))
        controller.engineWasAskedFromOutside()
        #expect(controller.statusShown.contains("Ln 1, Col 22"), "\(controller.statusShown)")
        #expect(controller.editor.caret == TextPosition(line: 0, column: 21))
        // A program's writing does not move what a person is reading.
        #expect(controller.editor.scrollOffset == before)
    }

    @Test("A file a program writes in is shown as edited at once, in the window's title and, for a tab that is not showing, in its tab")
    func editedFromOutside() throws {
        // Files, which are as they were saved until something writes in
        // them: a document made with text is unsaved from the start.
        let controller = try folderWindow()
        controller.openFile("a.txt")
        controller.openFile("b.txt")
        try #require(controller.tabs.count == 2)
        let (hidden, showing) = (controller.tabs[0], controller.tabs[1])
        #expect(controller.currentTab === showing)
        let drift = try WindowDrift(session: controller.editorDocument.session)
        let program = try drift.client()
        #expect(controller.window?.isDocumentEdited == false)

        try drift.ask(program, "edit.insert", ["doc": Int(showing.id), "text": "x"])
        try drift.ask(program, "edit.insert", ["doc": Int(hidden.id), "text": "y"])
        #expect(controller.window?.isDocumentEdited == false, "nothing has told the window yet")
        #expect(!hidden.isDirty, "nothing has told the window yet")
        controller.engineWasAskedFromOutside()
        #expect(controller.window?.isDocumentEdited == true)
        // The tab bar's dot is the engine's word, not the window's
        // memory.
        #expect(hidden.isDirty)
        #expect(controller.tabBar.items.map(\.isDirty) == [true, true])
    }

    // MARK: The menus' own commands, from outside

    @Test("Each item of the menus is known by its command's id, and the commands are told with the keys they have now")
    func described() throws {
        let menuBar = MainMenu.build(keymap: keymap())
        for command in MainMenu.commands {
            let item = try #require(MainMenu.item(for: command.id, in: menuBar), "\(command.id)")
            #expect(item.title == command.title)
            #expect(item.action == command.action)
        }
        #expect(MainMenu.item(for: "no.such", in: menuBar) == nil)

        let told = MainMenu.described(keymap: keymap())
        #expect(told.map(\.id) == MainMenu.commands.map(\.id))
        #expect(told.first { $0.id == "file.save" } == ControlShell.Command(id: "file.save", title: "Save", key: "cmd+s"))
        #expect(told.first { $0.id == "file.revert" }?.key == nil, "a command with no key has none")
        let rebound = MainMenu.described(keymap: keymap("app.quit = \"cmd+shift+q\"\nfile.save = \"\""))
        #expect(rebound.first { $0.id == "app.quit" }?.key == "shift+cmd+q")
        #expect(rebound.first { $0.id == "file.save" }?.key == nil)
    }

    @Test("A command of the menus is run by its id, by whoever answers it from the view with the keyboard up, if it has something to act on")
    func runningACommand() throws {
        let controller = try window("zero one")
        let menuBar = MainMenu.build(keymap: keymap())
        let start = controller.editor

        // The window's own.
        #expect(MainMenu.run("file.new_tab", in: menuBar, from: start) == .ran)
        #expect(controller.tabs.count == 2)
        // The view's, which is asked first.
        #expect(MainMenu.run("tab.previous", in: menuBar, from: controller.editor) == .ran)
        #expect(MainMenu.run("edit.select_all", in: menuBar, from: controller.editor) == .ran)
        #expect(controller.editor.selectedRange() == NSRange(location: 0, length: 8))

        // One that has nothing to act on now is not run.
        let alone = try window()
        #expect(MainMenu.run("tab.next", in: menuBar, from: alone.editor) == .notNow)
        // One that nobody here answers (the app delegate's, and there
        // is none in a test).
        #expect(MainMenu.run("file.open", in: menuBar, from: alone.editor) == .notNow)
        // With no window at all, a window's command has nobody.
        #expect(MainMenu.run("file.new_tab", in: menuBar, from: nil) == .notNow)
        // And one there is none of.
        #expect(MainMenu.run("no.such", in: menuBar, from: start) == .noSuchCommand)
        #expect(MainMenu.run("todo.add", in: menuBar, from: start) == .noSuchCommand, "a feature's is not the menus'")

        // Whoever asks can have it done a little later: it is said to
        // be run once it is known that it can be.
        var later: [@MainActor () -> Void] = []
        #expect(MainMenu.run("file.new_tab", in: menuBar, from: alone.editor) { later.append($0) } == .ran)
        #expect(alone.tabs.count == 1)
        #expect(later.count == 1)
        later.first?()
        #expect(alone.tabs.count == 2)
        // And nothing is kept to do of what is refused.
        later = []
        #expect(MainMenu.run("no.such", in: menuBar, from: start) { later.append($0) } == .noSuchCommand)
        #expect(MainMenu.run("file.open", in: menuBar, from: start) { later.append($0) } == .notNow)
        #expect(later.isEmpty)
    }
}
