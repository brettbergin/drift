import Foundation
import Testing
@testable import DriftCore

/// More of where you were in a saved session: what was folded, where
/// each tab no pane showed was, which panel was down the side, the
/// jump list, and the pins.
@Suite("Session state")
struct SessionStateTests {
    private let frame = Session.Frame(x: 100, y: 200, width: 1100, height: 720)
    private let top = TextPosition(line: 0, column: 0)
    private let origin = Session.Point(x: 0, y: 0)

    private var twoPanes: PaneLayout {
        var layout = PaneLayout()
        layout.split(0, toward: .right)
        return layout
    }

    private func at(_ line: UInt64, _ column: UInt64 = 0) -> TextPosition {
        TextPosition(line: line, column: column)
    }

    /// A folder with these files in it, removed when `body` is done.
    private func withFiles<Result>(_ names: [String], _ body: (String) throws -> Result) throws -> Result {
        let made = FileManager.default.temporaryDirectory.appendingPathComponent("drift-session-state-\(UUID().uuidString)")
        try FileManager.default.createDirectory(at: made, withIntermediateDirectories: true)
        defer { try? FileManager.default.removeItem(at: made) }
        for name in names {
            try Data().write(to: made.appendingPathComponent(name))
        }
        return try body(made.path)
    }

    private func scratchStore() -> SessionStore {
        SessionStore(
            file: FileManager.default.temporaryDirectory
                .appendingPathComponent("drift-session-state-\(UUID().uuidString)").appendingPathComponent("session.json")
        )
    }

    private func roundTrip(_ session: Session) throws -> Session? {
        let store = scratchStore()
        defer { try? FileManager.default.removeItem(at: store.file.deletingLastPathComponent()) }
        try store.save(session)
        return store.load()
    }

    /// Loads a session file that holds `json`, with a version.
    private func load(_ json: String) throws -> Session? {
        let store = scratchStore()
        defer { try? FileManager.default.removeItem(at: store.file.deletingLastPathComponent()) }
        try FileManager.default.createDirectory(at: store.file.deletingLastPathComponent(), withIntermediateDirectories: true)
        try Data("{\"version\": 1, \(json)}".utf8).write(to: store.file)
        return store.load()
    }

    /// Loads a session file whose one window is `window` plus `extra`.
    private func load(window extra: String) throws -> Session.Window? {
        try load("""
        "windows": [{"path": "/work/app/a.py", "frame": {"x": 100, "y": 200, "width": 1100, "height": 720},
         "caret": {"line": 0, "column": 0}, "scroll": {"x": 0, "y": 0}, \(extra)}]
        """)?.windows.first
    }

    private var everything: Session {
        var window = Session.Window(
            path: "/work/app/b.py", frame: frame, caret: at(3), scroll: origin,
            split: Session.Split(
                layout: twoPanes,
                panes: [
                    Session.Pane(caret: at(4), scroll: origin, tab: 0, folds: [1, 9]),
                    Session.Pane(caret: at(9), scroll: origin, tab: 1),
                ],
                focus: 1
            )
        )
        window.tabs = [Session.Tab(path: "/work/app/a.py"), Session.Tab(path: "/work/app/b.py"), Session.Tab(path: "/work/app/c.py")]
        window.folder = "/work/app"
        window.folds = [2]
        window.places = [Session.Place(tab: 2, caret: at(40, 2), scroll: Session.Point(x: 0, y: 600), folds: [12])]
        window.side = .search
        window.jumps = Session.Jumps(
            places: [Session.Jumps.Place(path: "/work/app/a.py", caret: at(10)), Session.Jumps.Place(path: "/work/app/c.py", caret: at(2, 4))],
            at: 1
        )
        window.search = Session.Search(pattern: "need.e", regex: true, wholeWord: true, replacement: "pin", files: "*.py, !tests/**")
        return Session(
            windows: [window],
            pins: [Session.Pinned(SearchQuery(pattern: "alpha", caseSensitive: true)), Session.Pinned(SearchQuery(pattern: "b+", regex: true, wholeWord: true))],
            history: Session.History(find: ["one", "two"], search: ["needle"])
        )
    }

    // MARK: Saved and loaded

    @Test("Folds, the places of tabs, the side, the jump list, and the pins are saved and loaded")
    func savedAndLoaded() throws {
        #expect(try roundTrip(everything) == everything)
    }

    @Test("A session from before any of these loads with none of them")
    func before() throws {
        let window = try #require(try load(window: "\"tabs\": [{\"path\": \"/work/app/a.py\"}, {\"path\": \"/work/app/b.py\"}]"))
        #expect(window.folds == nil)
        #expect(window.places.isEmpty)
        #expect(window.side == nil)
        #expect(window.jumps == nil)
        let session = try #require(try load("""
        "windows": [{"path": "/work/app/a.py", "frame": {"x": 100, "y": 200, "width": 1100, "height": 720},
         "caret": {"line": 0, "column": 0}, "scroll": {"x": 0, "y": 0}}]
        """))
        #expect(session.pins.isEmpty)
        #expect(session.windows.count == 1)
    }

    @Test("Each of them that cannot be read costs itself, not the window", arguments: [
        "\"folds\": \"many\"", "\"places\": 7", "\"side\": \"somewhere\"", "\"side\": 3", "\"jumps\": [1, 2]",
        "\"jumps\": {\"places\": 5, \"at\": 0}",
    ])
    func nonsense(field: String) throws {
        let window = try #require(try load(window: field))
        #expect(window.path == "/work/app/a.py")
        #expect(window.folds == nil)
        #expect(window.places.isEmpty)
        #expect(window.side == nil)
        #expect(window.jumps == nil)
    }

    @Test("A pane's folds that cannot be read cost the folds, not the pane")
    func paneFolds() throws {
        let encoded = try String(decoding: JSONEncoder().encode(twoPanes), as: UTF8.self)
        let window = try #require(try load(window: """
        "split": {"layout": \(encoded), "focus": 0, "panes": [
          {"caret": {"line": 4, "column": 0}, "scroll": {"x": 0, "y": 0}, "folds": "nope"},
          {"caret": {"line": 9, "column": 0}, "scroll": {"x": 0, "y": 0}, "folds": [3]}]}
        """))
        #expect(window.split?.panes.map(\.folds) == [nil, [3]])
        #expect(window.split?.panes.map(\.caret) == [at(4), at(9)])
    }

    @Test("Pins that cannot be read cost the pins, not the session")
    func pinsNonsense() throws {
        let session = try #require(try load("""
        "pins": 12, "windows": [{"path": "/work/app/a.py", "frame": {"x": 100, "y": 200, "width": 1100, "height": 720},
         "caret": {"line": 0, "column": 0}, "scroll": {"x": 0, "y": 0}}]
        """))
        #expect(session.pins.isEmpty)
        #expect(session.windows.count == 1)
        // A pin need only say what it pins; the rest is as a new pin's.
        let plain = try #require(try load("\"pins\": [{\"pattern\": \"x\"}], \"windows\": []"))
        #expect(plain.pins.map(\.query) == [SearchQuery(pattern: "x")])
    }

    @Test("A session from before the search panel's query or the history was kept loads with neither")
    func beforeSearch() throws {
        let window = try #require(try load(window: "\"folder\": \"/work/app\""))
        #expect(window.search == nil)
        let session = try #require(try load("\"windows\": []"))
        #expect(session.history == Session.History())
    }

    @Test("What a search panel asked for that cannot be read costs itself, and need only say what to look for", arguments: [
        "\"search\": 4", "\"search\": {\"regex\": true}", "\"search\": {\"pattern\": \"\"}", "\"search\": {\"pattern\": 7}",
    ])
    func searchNonsense(field: String) throws {
        let window = try #require(try load(window: "\"folder\": \"/work/app\", " + field))
        #expect(window.folder == "/work/app")
        #expect(window.search == nil)
    }

    @Test("A search panel's query says what to look for; the rest is as a new panel has it")
    func searchPlain() throws {
        let window = try #require(try load(
            window: "\"folder\": \"/work/app\", \"search\": {\"pattern\": \"x\", \"regex\": \"yes\", \"files\": \"\", \"replacement\": 3}"
        ))
        #expect(window.search == Session.Search(pattern: "x"))
        // Without a folder there is no panel to ask.
        let alone = try #require(try load(window: "\"search\": {\"pattern\": \"x\"}"))
        #expect(alone.search == nil)
    }

    @Test("A history that cannot be read costs itself, each part by itself, and is no longer than a history is")
    func historyNonsense() throws {
        let none = try #require(try load("\"history\": [1], \"windows\": []"))
        #expect(none.history.isEmpty)
        let half = try #require(try load("\"history\": {\"find\": 7, \"search\": [\"a\", \"b\", \"a\", \"\"]}, \"windows\": []"))
        #expect(half.history == Session.History(find: [], search: ["b", "a"]))
        let many = (0..<200).map { "\"\($0)\"" }.joined(separator: ", ")
        let long = try #require(try load("\"history\": {\"find\": [\(many)]}, \"windows\": []"))
        #expect(long.history.find.count == SearchHistory.most)
        #expect(long.history.find.last == "199")
    }

    @Test("A place for a tab the window does not have is dropped")
    func placeOutOfRange() throws {
        let window = try #require(try load(window: """
        "tabs": [{"path": "/work/app/a.py"}, {"path": "/work/app/b.py"}],
        "places": [{"tab": 1, "caret": {"line": 5, "column": 0}, "scroll": {"x": 0, "y": 80}},
                   {"tab": 4, "caret": {"line": 6, "column": 0}, "scroll": {"x": 0, "y": 0}}]
        """))
        #expect(window.places == [Session.Place(tab: 1, caret: at(5), scroll: Session.Point(x: 0, y: 80))])
    }

    @Test("A jump list keeps only places in files named by their whole paths, and where it was among them")
    func jumpsLoaded() throws {
        let window = try #require(try load(window: """
        "jumps": {"at": 2, "places": [{"path": "/work/a.py", "caret": {"line": 1, "column": 0}},
          {"path": "relative.py", "caret": {"line": 2, "column": 0}},
          {"path": "/work/b.py", "caret": {"line": 3, "column": 0}}]}
        """))
        let jumps = try #require(window.jumps)
        #expect(jumps.places.map(\.path) == ["/work/a.py", "/work/b.py"])
        #expect(jumps.at == 1, "still at b, which has moved up one")
        // Somewhere past them all, or nonsense, is past them all.
        let past = try #require(try load(window: """
        "jumps": {"at": 99, "places": [{"path": "/work/a.py", "caret": {"line": 1, "column": 0}}]}
        """))
        #expect(past.jumps?.at == 1)
    }

    // MARK: The jump list

    @Test("A jump list is kept as its places in files and where it was among them, and comes back to work as it did")
    func jumpList() {
        var list = JumpList()
        let a = JumpPlace(path: "/p/a.py", document: 1, position: at(10))
        let untitled = JumpPlace(path: nil, document: 2, position: at(4))
        let b = JumpPlace(path: "/p/b.py", document: 3, position: at(20))
        let c = JumpPlace(path: "/p/c.py", document: 4, position: at(30))
        list.record(leaving: a)
        list.record(leaving: untitled)
        list.record(leaving: b)
        #expect(list.back(from: c) == b)
        let kept = Session.Jumps(list)
        // A document with no file cannot be found again in another run.
        #expect(kept.places == [Session.Jumps.Place(path: "/p/a.py", caret: at(10)), Session.Jumps.Place(path: "/p/b.py", caret: at(20)), Session.Jumps.Place(path: "/p/c.py", caret: at(30))])
        #expect(kept.at == 1)
        var back = kept.list
        #expect(back.canGoBack && back.canGoForward)
        #expect(back.forward()?.path == "/p/c.py")
        #expect(back.back(from: c)?.path == "/p/b.py")
        #expect(back.back(from: c)?.path == "/p/a.py")
        #expect(!back.canGoBack)
    }

    // MARK: What can be brought back

    @Test("A tab's place moves with its tab, and goes with it")
    func placesFollowTabs() throws {
        try withFiles(["a.py", "c.py", "d.py"]) { root in
            var window = Session.Window(path: root + "/a.py", frame: frame, caret: top, scroll: origin)
            window.tabs = ["a.py", "gone.py", "c.py", "d.py"].map { Session.Tab(path: root + "/" + $0) }
            window.places = [
                Session.Place(tab: 1, caret: at(1), scroll: origin),
                Session.Place(tab: 2, caret: at(2), scroll: origin, folds: [5]),
                Session.Place(tab: 3, caret: at(3), scroll: origin),
            ]
            let back = try #require(Session(windows: [window]).restorable().windows.first)
            #expect(back.places == [
                Session.Place(tab: 1, caret: at(2), scroll: origin, folds: [5]),
                Session.Place(tab: 2, caret: at(3), scroll: origin),
            ])
        }
    }

    @Test("When what was showing is gone, the first tab left comes back where it was, folds and all")
    func heirKeepsItsPlace() throws {
        try withFiles(["a.py", "b.py"]) { root in
            var window = Session.Window(path: root + "/gone.py", frame: frame, caret: at(30, 2), scroll: Session.Point(x: 0, y: 900))
            window.folds = [7]
            window.tabs = ["gone.py", "a.py", "b.py"].map { Session.Tab(path: root + "/" + $0) }
            window.places = [
                Session.Place(tab: 1, caret: at(12, 1), scroll: Session.Point(x: 0, y: 200), folds: [3]),
                Session.Place(tab: 2, caret: at(8), scroll: origin),
            ]
            let back = try #require(Session(windows: [window]).restorable().windows.first)
            #expect(back.path == root + "/a.py")
            #expect(back.caret == at(12, 1))
            #expect(back.scroll == Session.Point(x: 0, y: 200))
            #expect(back.folds == [3])
            #expect(back.places == [Session.Place(tab: 1, caret: at(8), scroll: origin)])
        }
    }

    @Test("When what was showing is gone and the tab that takes its place has no place, it comes from its top, unfolded")
    func heirFromTop() throws {
        try withFiles(["a.py", "b.py"]) { root in
            var window = Session.Window(path: root + "/gone.py", frame: frame, caret: at(30, 2), scroll: Session.Point(x: 0, y: 900))
            window.folds = [7]
            window.tabs = ["gone.py", "a.py", "b.py"].map { Session.Tab(path: root + "/" + $0) }
            let back = try #require(Session(windows: [window]).restorable().windows.first)
            #expect(back.caret == top)
            #expect(back.scroll == origin)
            #expect(back.folds == nil)
        }
    }

    @Test("A window of one document left has no places for tabs")
    func oneLeft() throws {
        try withFiles(["a.py"]) { root in
            var window = Session.Window(path: root + "/a.py", frame: frame, caret: top, scroll: origin)
            window.tabs = ["a.py", "gone.py"].map { Session.Tab(path: root + "/" + $0) }
            window.places = [Session.Place(tab: 1, caret: at(1), scroll: origin)]
            let back = try #require(Session(windows: [window]).restorable().windows.first)
            #expect(back.tabs.isEmpty)
            #expect(back.places.isEmpty)
        }
    }

    @Test("A side panel comes back only for a window on a folder")
    func side() throws {
        try withFiles(["a.py"]) { root in
            var window = Session.Window(path: root + "/a.py", frame: frame, caret: top, scroll: origin)
            window.side = .changes
            window.folder = root
            #expect(Session(windows: [window]).restorable().windows.first?.side == .changes)
            window.folder = root + "/gone"
            #expect(Session(windows: [window]).restorable().windows.first?.side == nil)
        }
    }

    @Test("A window with nothing left to show keeps nothing of where it was in its documents")
    func nothingLeft() throws {
        try withFiles([]) { root in
            var window = Session.Window(path: root + "/gone.py", frame: frame, caret: at(3), scroll: origin)
            window.tabs = ["gone.py", "also.py"].map { Session.Tab(path: root + "/" + $0) }
            window.folds = [2]
            window.places = [Session.Place(tab: 1, caret: at(1), scroll: origin)]
            window.folder = root
            let back = try #require(Session(windows: [window]).restorable().windows.first)
            #expect(back.folds == nil)
            #expect(back.places.isEmpty)
        }
    }

    @Test("Places in the jump list whose files are gone are forgotten, and the window stays where it was among the rest")
    func jumpsToGoneFiles() throws {
        try withFiles(["a.py", "b.py"]) { root in
            var window = Session.Window(path: root + "/a.py", frame: frame, caret: top, scroll: origin)
            window.jumps = Session.Jumps(
                places: ["a.py", "gone.py", "b.py"].map { Session.Jumps.Place(path: root + "/" + $0, caret: at(1)) },
                at: 2
            )
            let back = try #require(Session(windows: [window]).restorable().windows.first)
            #expect(back.jumps?.places.map(\.path) == [root + "/a.py", root + "/b.py"])
            #expect(back.jumps?.at == 1)
        }
    }

    // MARK: Pins

    @Test("Pins come back in the engine, in the slots they had")
    func pinsRestored() throws {
        let engine = try EngineSession()
        let session = Session(windows: [], pins: [
            Session.Pinned(SearchQuery(pattern: "alpha", caseSensitive: true)),
            Session.Pinned(SearchQuery(pattern: "")),
            Session.Pinned(SearchQuery(pattern: "b+", regex: true)),
        ])
        session.restorePins(in: engine)
        #expect(try engine.pins() == [
            Pin(slot: 1, query: SearchQuery(pattern: "alpha", caseSensitive: true)),
            Pin(slot: 2, query: SearchQuery(pattern: "b+", regex: true)),
        ])
    }
}
