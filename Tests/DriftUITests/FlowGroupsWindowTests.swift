import AppKit
@testable import DriftCore
import Testing
@testable import DriftUI

/// Flow's paths put together in groups down the side: a row for each
/// kind (or sink, or file), which says how many paths it holds and
/// folds them away, and the Group By pull-down that picks the way.
@MainActor
@Suite("Flow's groups in a window")
struct FlowGroupsWindowTests {
    private final class Kept {
        var folders: [FlowFolder] = []
    }

    private let kept = Kept()

    private static let app = "from flask import request\n\nimport db\n\n\ndef search():\n    q = request.args.get('q')\n    return db.run_query(q)\n\n\ndef ping():\n    return eval(request.args['x'])\n"
    private static let db = "def run_query(q):\n    cursor.execute(q)\n"

    /// A window on a folder with a path of each of two kinds, looked
    /// through, its paths grouped by kind.
    private func found() throws -> EditorWindowController {
        let folder = try FlowFolder(["app.py": Self.app, "store/db.py": Self.db])
        kept.folders.append(folder)
        let controller = try folder.window(grouping: .kind)
        controller.findFlows(nil)
        try controller.finishLookingForFlows()
        return controller
    }

    private func key(_ list: FlowListView, _ special: Int, code: UInt16) throws {
        let characters = String(try #require(UnicodeScalar(special)))
        let event = try #require(NSEvent.keyEvent(
            with: .keyDown, location: .zero, modifierFlags: [], timestamp: 0, windowNumber: 0, context: nil,
            characters: characters, charactersIgnoringModifiers: characters, isARepeat: false, keyCode: code
        ))
        list.keyDown(with: event)
    }

    /// Defaults of their own, gone when the test is.
    private func defaults() throws -> (UserDefaults, String) {
        let name = "drift-test-flow-groups-\(UUID().uuidString)"
        return (try #require(UserDefaults(suiteName: name)), name)
    }

    @Test("Paths of two kinds go under a row each, the most trusted first, a step in; a click on a row folds it")
    func rowsAndClicks() throws {
        let controller = try found()
        let list = controller.flowPanel.list
        #expect(list.flows.groups.map(\.key) == ["Flask request data to Code evaluation", "Flask request data to SQL execution"])
        #expect(list.flows.rows == [.group(0), .path(0), .step(path: 0, step: 0), .step(path: 0, step: 1), .group(1), .path(1)])
        #expect(list.flows.selected == .path(0), "the first path is open and selected")
        #expect(list.lineFrame(0).height == list.theme.scaled(FlowListView.groupHeight))
        #expect(list.indent > 0, "paths are a step in under a group's row")
        // A click anywhere on a group's row folds it, and again unfolds it.
        list.click(at: CGPoint(x: 120, y: list.lineFrame(4).midY))
        #expect(list.flows.isFolded(1))
        #expect(list.flows.selected == .group(1))
        #expect(list.flows.rows.last == .group(1))
        list.click(at: CGPoint(x: 120, y: list.lineFrame(4).midY))
        #expect(!list.flows.isFolded(1))
        // A path's arrow is where its indented row puts it.
        list.click(at: CGPoint(x: 10 + list.indent, y: list.lineFrame(5).midY))
        #expect(list.flows.opened == [0, 1])
        // A group's row has no menu.
        #expect(list.menu(at: CGPoint(x: 40, y: list.lineFrame(0).midY)) == nil)
    }

    @Test("Right and Left fold and unfold a group, Left on a closed path goes to its group, and Space folds it")
    func keys() throws {
        let controller = try found()
        let list = controller.flowPanel.list
        let (left, right) = (NSLeftArrowFunctionKey, NSRightArrowFunctionKey)
        // On the open first path: Left closes it, then goes to its group.
        try key(list, left, code: 123)
        #expect(list.flows.opened.isEmpty)
        #expect(list.flows.selected == .path(0))
        try key(list, left, code: 123)
        #expect(list.flows.selected == .group(0))
        try key(list, left, code: 123)
        #expect(list.flows.isFolded(0))
        try key(list, right, code: 124)
        #expect(!list.flows.isFolded(0))
        // Space on a group's row folds it; Return unfolds it.
        list.keyDown(with: try #require(NSEvent.keyEvent(
            with: .keyDown, location: .zero, modifierFlags: [], timestamp: 0, windowNumber: 0, context: nil,
            characters: " ", charactersIgnoringModifiers: " ", isARepeat: false, keyCode: 49
        )))
        #expect(list.flows.isFolded(0))
        list.activateSelected()
        #expect(!list.flows.isFolded(0))
        // Right on a path opens it; Right on its row walks nothing.
        list.move(by: 1)
        try key(list, right, code: 124)
        #expect(list.flows.open == 0)
    }

    @Test("Collapse All folds every group, and finding a step unfolds its group")
    func collapseAll() throws {
        let controller = try found()
        let list = controller.flowPanel.list
        list.closeAll()
        #expect(list.flows.rows == [.group(0), .group(1)])
        #expect(list.go(path: 1, step: 1))
        #expect(!list.flows.isFolded(1) && list.flows.isFolded(0))
        #expect(list.flows.rows == [.group(0), .group(1), .path(1), .step(path: 1, step: 0), .step(path: 1, step: 1), .step(path: 1, step: 2)])
    }

    @Test("The Group By pull-down lists each way with the one in use checked, and the way chosen is remembered")
    func pullDown() throws {
        let (remembered, name) = try defaults()
        defer { UserDefaults.standard.removePersistentDomain(forName: name) }
        let panel = FlowPanelView(theme: .standard, remembered: remembered)
        let menu = try #require(panel.groupBy.menu)
        #expect(panel.groupBy.pullsDown)
        #expect(menu.items.compactMap { $0.representedObject as? String } == ["kind", "sink", "file", "none"])
        #expect(menu.items.first { $0.state == .on }?.title == "Kind", "by kind, at first")
        let file = try #require(menu.item(withTitle: "File"))
        menu.performActionForItem(at: menu.index(of: file))
        #expect(panel.list.flows.grouping == .file)
        #expect(file.state == .on)
        #expect(menu.items.filter { $0.state == .on }.count == 1)
        #expect(remembered.string(forKey: FlowPanelView.groupingKey) == "file")
        // A new panel starts the way that was chosen.
        let again = FlowPanelView(theme: .standard, remembered: remembered)
        #expect(again.list.flows.grouping == .file)
        #expect(again.groupBy.menu?.item(withTitle: "File")?.state == .on)
    }

    @Test("A grouped list draws: its rows, their counts and the pull-down")
    func drawn() throws {
        let (remembered, name) = try defaults()
        defer { UserDefaults.standard.removePersistentDomain(forName: name) }
        let theme = EditorTheme.standard
        let panel = FlowPanelView(theme: theme, remembered: remembered)
        panel.summaryLabel.stringValue = "23 paths, in 9 files"
        func end(_ rule: String, _ file: String, _ function: String, _ line: UInt64) -> Flow.End {
            Flow.End(
                rule: rule, kind: "k", file: file, function: function, functionAt: nil,
                at: Flow.Place(line: line, column: 4, endLine: line, endColumn: 9), text: "line \(line)"
            )
        }
        let sources = ["Flask request data", "Command line", "Environment variable"]
        let sinks = [("SQL execution", "store/db.py"), ("Command execution", "tools/run.py"), ("Code evaluation", "app.py")]
        var paths: [Flow.Path] = []
        for n in 0 ..< 23 {
            let sink: (String, String) = n % 3 == 0 ? sinks[0] : (n % 2 == 0 ? sinks[1] : sinks[2])
            let source: Flow.End = end(sources[n % 3], "app.py", "handler\(n)", UInt64(10 + n))
            let trust: Double = 1 - Double(n) / 40
            paths.append(Flow.Path(source: source, hops: [], sink: end(sink.0, sink.1, "run", UInt64(n)), confidence: trust))
        }
        panel.list.flows.update(paths)
        #expect(panel.list.flows.rows.allSatisfy { if case .group = $0 { true } else { false } }, "a big look starts folded")
        panel.list.flows.toggle(group: 0)
        panel.list.flows.toggle(group: 2)
        _ = panel.list.flows.select(path: panel.list.flows.groups[2].start, step: 0)
        let window = NSWindow(
            contentRect: NSRect(x: 0, y: 0, width: 320, height: 560), styleMask: [.borderless], backing: .buffered, defer: true
        )
        let backdrop = Backdrop(color: theme.background)
        window.contentView = backdrop
        panel.frame = backdrop.bounds
        panel.autoresizingMask = [.width, .height]
        backdrop.addSubview(panel)
        backdrop.layoutSubtreeIfNeeded()
        panel.list.frame.size.width = panel.list.enclosingScrollView?.contentSize.width ?? 320
        let bitmap = try #require(backdrop.bitmapImageRepForCachingDisplay(in: backdrop.bounds))
        backdrop.cacheDisplay(in: backdrop.bounds, to: bitmap)
        #expect(bitmap.pixelsWide > 0)
        if let out = ProcessInfo.processInfo.environment["DRIFT_FLOW_GROUPS_PNG"] {
            try bitmap.representation(using: .png, properties: [:])?.write(to: URL(fileURLWithPath: out))
        }
    }
}

/// A view that is one color, under what is drawn for a picture.
private final class Backdrop: NSView {
    let color: NSColor

    init(color: NSColor) {
        self.color = color
        super.init(frame: NSRect(x: 0, y: 0, width: 320, height: 560))
    }

    @available(*, unavailable)
    required init?(coder _: NSCoder) {
        fatalError("init(coder:) is not supported")
    }

    override func draw(_ dirty: NSRect) {
        color.setFill()
        dirty.fill()
    }
}
