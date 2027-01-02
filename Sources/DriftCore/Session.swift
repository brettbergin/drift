import Foundation

/// What was open when drift last ran: which files, where their windows
/// were, how each was split, where you were in each pane and each tab
/// and what was folded there, which panel was down the side, where Back
/// went, and what was pinned (see SessionState.swift).
///
/// A window shows a file, remembered by its path, or a document that was
/// never saved, whose text is kept in a draft file beside the session
/// (see `SessionStore`) and remembered by that file's name. A window
/// with several documents open remembers each as a tab, and a window
/// opened on a folder remembers the folder.
public struct Session: Codable, Equatable, Sendable {
    /// A window's place on screen, in AppKit's screen coordinates.
    public struct Frame: Codable, Equatable, Sendable {
        public var x: Double
        public var y: Double
        public var width: Double
        public var height: Double

        public init(x: Double, y: Double, width: Double, height: Double) {
            self.x = x
            self.y = y
            self.width = width
            self.height = height
        }

        /// Whether a window could sensibly be given this frame. A session
        /// file is outside input: a frame of nonsense must not produce a
        /// window that cannot be seen or grabbed.
        public var isUsable: Bool {
            [x, y, width, height].allSatisfy(\.isFinite)
                && (200...20000).contains(width) && (120...20000).contains(height)
        }
    }

    public struct Point: Codable, Equatable, Sendable {
        public var x: Double
        public var y: Double

        public init(x: Double, y: Double) {
            self.x = x
            self.y = y
        }
    }

    /// One pane of a split window.
    public struct Pane: Codable, Equatable, Sendable {
        /// Where its primary caret was.
        public var caret: TextPosition
        /// How far its text was scrolled, in points.
        public var scroll: Point
        /// Which of the window's tabs it showed, counted from 0. Nil
        /// for the window's own document, which is all a window from
        /// before tabs has.
        public var tab: Int?
        /// The lines that had something folded under them in this
        /// pane; nil for none.
        public var folds: [UInt64]?
        /// Which of the window's tabs its own tab bar held, counted
        /// from 0. Nil from before panes had bars of their own: a pane
        /// then holds what it shows, and the first pane the rest.
        public var tabs: [Int]?

        public init(caret: TextPosition, scroll: Point, tab: Int? = nil, folds: [UInt64]? = nil, tabs: [Int]? = nil) {
            self.caret = caret
            self.scroll = scroll
            self.tab = tab
            self.folds = folds
            self.tabs = tabs
        }

        private enum CodingKeys: String, CodingKey {
            case caret
            case scroll
            case tab
            case folds
            case tabs
        }

        public init(from decoder: any Decoder) throws {
            let container = try decoder.container(keyedBy: CodingKeys.self)
            caret = try container.decode(TextPosition.self, forKey: .caret)
            scroll = try container.decode(Point.self, forKey: .scroll)
            tab = try container.decodeIfPresent(Int.self, forKey: .tab)
            // Folds that cannot be read cost the folds, not the pane.
            folds = (try? container.decodeIfPresent([UInt64].self, forKey: .folds)) ?? nil
            tabs = (try? container.decodeIfPresent([Int].self, forKey: .tabs)) ?? nil
        }
    }

    /// One document open in a window: a file, by its path, or a
    /// document that was never saved, by the name of its draft.
    public struct Tab: Codable, Equatable, Sendable {
        public var path: String?
        public var draft: String?

        public init(path: String) {
            self.path = path
            draft = nil
        }

        public init(draft: String) {
            path = nil
            self.draft = draft
        }

        private enum CodingKeys: String, CodingKey {
            case path
            case draft
        }

        public init(from decoder: any Decoder) throws {
            let container = try decoder.container(keyedBy: CodingKeys.self)
            if let path = try container.decodeIfPresent(String.self, forKey: .path) {
                self.path = path
                draft = nil
            } else {
                // The name is used as a file's: only a plain one will do.
                let name = try container.decode(String.self, forKey: .draft)
                guard SessionStore.isDraftName(name) else {
                    throw DecodingError.dataCorruptedError(
                        forKey: .draft, in: container, debugDescription: "not the name of a draft"
                    )
                }
                path = nil
                draft = name
            }
        }
    }

    /// How a window was split into panes.
    public struct Split: Codable, Equatable, Sendable {
        public var layout: PaneLayout
        /// One for each pane of the layout, in reading order.
        public var panes: [Pane]
        /// Which of `panes` had the keyboard.
        public var focus: Int

        public init(layout: PaneLayout, panes: [Pane], focus: Int) {
            self.layout = layout
            self.panes = panes
            self.focus = focus
        }

        /// Whether this could be put back: more than one pane, a place
        /// for each of them, and the keyboard on one of them.
        public var isUsable: Bool {
            panes.count > 1 && panes.count == layout.panes.count && panes.indices.contains(focus)
        }
    }

    /// One editor window.
    public struct Window: Codable, Equatable, Sendable {
        /// The absolute path of the file it showed, in the pane with
        /// the keyboard. Nil for a document that was never saved.
        public var path: String?
        /// For a document that was never saved: the name of the draft
        /// that holds its text, in the store's drafts folder. Nil for a
        /// file's window. A window on a folder may have neither a path
        /// nor a draft: nothing was open in it.
        public var draft: String?
        public var frame: Frame
        /// Where the primary caret was.
        public var caret: TextPosition
        /// How far the text was scrolled, in points.
        public var scroll: Point
        /// How the window was split; nil for a window of one pane.
        public var split: Split?
        /// Whether its lines were wrapped to the width of their pane.
        public var wrap: Bool
        /// Every document open in the window, in the order of its tabs,
        /// when there was more than one; the document `path` or `draft`
        /// names is among them. Empty for a window of one document.
        public var tabs: [Tab] = []
        /// The folder the window was opened on, if it was.
        public var folder: String?
        /// The folders open in its tree, by their paths from `folder`,
        /// in the order of the tree's rows. Nil when none were.
        public var treeOpen: [String]?
        /// How wide its sidebar was dragged to, in points at the usual
        /// size of the side; nil for the usual width.
        public var sidebarWidth: Double?
        /// How wide each panel that takes the tree's place was dragged
        /// to; nil for all at their usual widths.
        public var panelWidths: PanelWidths?
        public var assistantWidth: Double?
        /// Every folder of a window that had more than one, in the
        /// order of the tree's top rows; nil for a window of one folder
        /// or none. The first is `folder` too, and its open folders are
        /// `treeOpen`, so that a drift from before several folders
        /// opens the window on that one.
        public var folders: [Folder]?

        /// How narrow and how wide a sidebar may be, in points at the
        /// usual size of the side.
        public static let sidebarWidths: ClosedRange<Double> = 120...600

        // Where you were, beyond the panes (see SessionState.swift).

        /// The lines that had something folded under them in the
        /// window's own document, as `caret` and `scroll` are; nil for
        /// none.
        public var folds: [UInt64]?
        /// Where the window was in each tab no pane showed.
        public var places: [Place] = []
        /// Which panel was down the side; nil for the folder's tree.
        public var side: Side?
        /// Where Back and Forward went.
        public var jumps: Jumps?
        /// What its search panel was asking for; nil for nothing.
        public var search: Search?

        public init(
            path: String, frame: Frame, caret: TextPosition, scroll: Point, split: Split? = nil, wrap: Bool = false
        ) {
            self.path = path
            draft = nil
            self.frame = frame
            self.caret = caret
            self.scroll = scroll
            self.split = split
            self.wrap = wrap
        }

        /// A window on a document that was never saved, whose text is
        /// the draft named `draft`.
        public init(
            draft: String, frame: Frame, caret: TextPosition, scroll: Point, split: Split? = nil, wrap: Bool = false
        ) {
            path = nil
            self.draft = draft
            self.frame = frame
            self.caret = caret
            self.scroll = scroll
            self.split = split
            self.wrap = wrap
        }

        /// A window on `folder` with nothing open in it.
        public init(folder: String, frame: Frame, wrap: Bool = false) {
            path = nil
            draft = nil
            self.frame = frame
            caret = TextPosition(line: 0, column: 0)
            scroll = Point(x: 0, y: 0)
            split = nil
            self.wrap = wrap
            self.folder = folder
        }

        private enum CodingKeys: String, CodingKey {
            case path
            case draft
            case frame
            case caret
            case scroll
            case split
            case wrap
            case tabs
            case folder
            // Where you were, beyond the panes.
            case folds
            case places
            case side
            case jumps
            case treeOpen
            case sidebarWidth
            case panelWidths
            case assistantWidth
            case search
            case folders
        }

        public init(from decoder: any Decoder) throws {
            let container = try decoder.container(keyedBy: CodingKeys.self)
            // A folder that cannot be read costs the folder, not the
            // window, unless the folder is all the window had.
            folder = (try? container.decodeIfPresent(String.self, forKey: .folder)) ?? nil
            if let path = try container.decodeIfPresent(String.self, forKey: .path) {
                // A file's window, whatever else it says.
                self.path = path
                draft = nil
            } else if folder != nil, !container.contains(.draft) {
                // A window on a folder with nothing open in it.
                path = nil
                draft = nil
            } else {
                // The name is used as a file's: only a plain one will do.
                let name = try container.decode(String.self, forKey: .draft)
                guard SessionStore.isDraftName(name) else {
                    throw DecodingError.dataCorruptedError(
                        forKey: .draft, in: container, debugDescription: "not the name of a draft"
                    )
                }
                path = nil
                draft = name
            }
            // Tabs that cannot be read cost the tabs, not the window:
            // it comes back with the one document it names itself.
            let known = ((try? container.decodeIfPresent([Tab].self, forKey: .tabs)) ?? nil) ?? []
            tabs = known
            frame = try container.decode(Frame.self, forKey: .frame)
            caret = try container.decode(TextPosition.self, forKey: .caret)
            scroll = try container.decode(Point.self, forKey: .scroll)
            // A split that cannot be read or could not be put back costs
            // the split, not the window.
            let saved = (try? container.decodeIfPresent(Split.self, forKey: .split)) ?? nil
            split = saved.flatMap { $0.isUsable ? $0 : nil }
            // A pane cannot show a tab the window does not have.
            if var split, split.panes.contains(where: { $0.tab.map { !known.indices.contains($0) } ?? false }) {
                for index in split.panes.indices { split.panes[index].tab = nil }
                self.split = split
            }
            // A session from before windows could wrap has no answer, and
            // nonsense for an answer costs the answer, not the window.
            wrap = ((try? container.decodeIfPresent(Bool.self, forKey: .wrap)) ?? nil) ?? false
            decodeWhereYouWere(from: container, tabs: known.count)
        }

        /// Reads what a session from before them does not have, each of
        /// which costs only itself if it cannot be read: the folds, the
        /// places of tabs the window has, the side, and the jump list.
        private mutating func decodeWhereYouWere(from container: KeyedDecodingContainer<CodingKeys>, tabs count: Int) {
            folds = (try? container.decodeIfPresent([UInt64].self, forKey: .folds)) ?? nil
            let read = ((try? container.decodeIfPresent([Place].self, forKey: .places)) ?? nil) ?? []
            places = read.filter { (0..<count).contains($0.tab) }
            side = (try? container.decodeIfPresent(Side.self, forKey: .side)) ?? nil
            jumps = (try? container.decodeIfPresent(Jumps.self, forKey: .jumps)) ?? nil
            // The tree and the sidebar are the same: nonsense costs that
            // one, and a path that could reach outside the folder is
            // not taken.
            treeOpen = ((try? container.decodeIfPresent([String].self, forKey: .treeOpen)) ?? nil)?
                .filter(Self.isInsideFolder)
            sidebarWidth = ((try? container.decodeIfPresent(Double.self, forKey: .sidebarWidth)) ?? nil)
            assistantWidth = (try? container.decodeIfPresent(Double.self, forKey: .assistantWidth))
                .map { min(720, max(330, $0)) }
            panelWidths = ((try? container.decodeIfPresent(PanelWidths.self, forKey: .panelWidths)) ?? nil)
            // Only a window on a folder has a search panel to ask.
            search = folder == nil ? nil : (try? container.decodeIfPresent(Search.self, forKey: .search)) ?? nil
            folders = Self.decodeFolders(from: container, first: folder)
        }

        /// The window's folders, if it had several: each a folder from
        /// the root, with what is open in its tree inside it. Nonsense
        /// costs the folders, and the window is on `folder` alone; so
        /// does a first folder that is not `folder`, which only
        /// something that knew nothing of the others could have
        /// written.
        private static func decodeFolders(from container: KeyedDecodingContainer<CodingKeys>, first: String?) -> [Folder]? {
            guard let read = (try? container.decodeIfPresent([Folder].self, forKey: .folders)) ?? nil else { return nil }
            let kept = read.filter { $0.path.hasPrefix("/") }
            guard kept.count > 1, kept[0].path == first else { return nil }
            return kept
        }

        /// Whether `path` names something inside a folder, by its path
        /// from it: not absolute, not empty, and no name on the way that
        /// is empty or climbs.
        static func isInsideFolder(_ path: String) -> Bool {
            !path.isEmpty && !path.hasPrefix("/")
                && path.split(separator: "/", omittingEmptySubsequences: false)
                .allSatisfy { !$0.isEmpty && $0 != "." && $0 != ".." }
        }
    }

    /// One of the folders of a window that has several.
    public struct Folder: Codable, Equatable, Sendable {
        /// The folder, from the root.
        public var path: String
        /// The folders open under it in the tree, by their paths from
        /// it, in the order of the tree's rows.
        public var treeOpen: [String]

        public init(path: String, treeOpen: [String] = []) {
            self.path = path
            self.treeOpen = treeOpen
        }

        private enum CodingKeys: String, CodingKey {
            case path
            case treeOpen
        }

        public init(from decoder: any Decoder) throws {
            let container = try decoder.container(keyedBy: CodingKeys.self)
            path = try container.decode(String.self, forKey: .path)
            // As a window's own: nonsense costs the open folders, and a
            // path that could reach outside the folder is not taken.
            treeOpen = (((try? container.decodeIfPresent([String].self, forKey: .treeOpen)) ?? nil) ?? [])
                .filter(Window.isInsideFolder)
        }
    }

    /// Back to front.
    public var windows: [Window]
    /// What was pinned, in the order of the pins' slots.
    public var pins: [Pinned] = []
    /// What had been looked for, by the find bars and the search
    /// panels.
    public var history = History()

    public init(windows: [Window], pins: [Pinned] = [], history: History = History()) {
        self.windows = windows
        self.pins = pins
        self.history = history
    }

    /// The part of this session that can be brought back now: windows on
    /// absolute paths to files that still exist, each file once.
    ///
    /// A window on a document that was never saved can be brought back
    /// while its draft is still there, which `draftExists` answers for a
    /// draft's name (`SessionStore.hasDraft`); each draft once.
    ///
    /// A window with tabs keeps the ones that can be brought back; a
    /// pane that showed one that cannot shows the window's own document
    /// instead, and if that one is gone the first tab left takes its
    /// place. A window with nothing left to show comes back only if it
    /// was on a folder that is still there. A folder that is gone is
    /// forgotten.
    ///
    /// A tab's place goes with it, and the tab that takes the place of
    /// one that is gone comes back where it was. The side goes with the
    /// folder, and the places in the jump list whose files are gone
    /// are forgotten. Folds are kept as they are: only the document can
    /// say whether they still fit.
    public func restorable(draftExists: (String) -> Bool = { _ in false }) -> Session {
        var seen = Set<String>()
        /// Whether the document `path` or `draft` names can be brought
        /// back, and has not been already.
        func usable(path: String?, draft: String?) -> Bool {
            guard let path else {
                guard let draft, SessionStore.isDraftName(draft), draftExists(draft) else { return false }
                // A path starts with a slash, so the two cannot collide.
                return seen.insert("draft " + draft).inserted
            }
            var isDirectory: ObjCBool = false
            guard path.hasPrefix("/"),
                  FileManager.default.fileExists(atPath: path, isDirectory: &isDirectory),
                  !isDirectory.boolValue
            else { return false }
            return seen.insert(path).inserted
        }
        func isFile(_ path: String) -> Bool {
            var isDirectory: ObjCBool = false
            return path.hasPrefix("/") && FileManager.default.fileExists(atPath: path, isDirectory: &isDirectory)
                && !isDirectory.boolValue
        }
        func isFolder(_ path: String) -> Bool {
            var isDirectory: ObjCBool = false
            return path.hasPrefix("/") && FileManager.default.fileExists(atPath: path, isDirectory: &isDirectory)
                && isDirectory.boolValue
        }
        return Session(windows: windows.compactMap { saved in
            var window = saved
            // Of several folders, those still there; the first of them
            // is the window's folder, and one alone is written as one.
            if let folders = window.folders {
                let kept = folders.filter { isFolder($0.path) }
                if let first = kept.first, first.path != window.folder {
                    window.folder = first.path
                    window.treeOpen = first.treeOpen.isEmpty ? nil : first.treeOpen
                }
                window.folders = kept.count > 1 ? kept : nil
            }
            if let folder = window.folder, !isFolder(folder) { window.folder = nil }
            // A feature's panel needs no folder, so the panels' widths
            // stay whether or not there is one, if they can be used.
            window.panelWidths = window.panelWidths?.within(Window.sidebarWidths)
            if window.folder == nil {
                window.side = nil
                window.search = nil
            }
            window.jumps = window.jumps?.forgetting { !isFile($0.path) }
            // The folders still there in the tree of one that still is,
            // and a width that can be used.
            if let folder = window.folder {
                window.treeOpen = window.treeOpen.map { paths in
                    paths.filter { Window.isInsideFolder($0) && isFolder(folder + "/" + $0) }
                }
                window.sidebarWidth = window.sidebarWidth.flatMap { width in
                    width.isFinite
                        ? min(max(width, Window.sidebarWidths.lowerBound), Window.sidebarWidths.upperBound) : nil
                }
                window.folders = window.folders.map { folders in
                    folders.map { folder in
                        Folder(path: folder.path, treeOpen: folder.treeOpen.filter { isFolder(folder.path + "/" + $0) })
                    }
                }
            } else {
                window.treeOpen = nil
                window.sidebarWidth = nil
            }
            /// The window with nothing open in it, if it may be that.
            func empty() -> Window? {
                guard window.folder != nil else { return nil }
                window.path = nil
                window.draft = nil
                window.tabs = []
                window.split = nil
                window.caret = TextPosition(line: 0, column: 0)
                window.scroll = Point(x: 0, y: 0)
                window.folds = nil
                window.places = []
                return window
            }
            guard !window.tabs.isEmpty else {
                window.places = []
                if window.path == nil, window.draft == nil { return empty() }
                return usable(path: window.path, draft: window.draft) ? window : empty()
            }
            // The tabs that can come back, and where each has moved to.
            var kept: [Tab] = []
            var moved: [Int: Int] = [:]
            for (index, tab) in window.tabs.enumerated() where usable(path: tab.path, draft: tab.draft) {
                moved[index] = kept.count
                kept.append(tab)
            }
            guard let first = kept.first else { return empty() }
            if !kept.contains(where: { $0.path == window.path && $0.draft == window.draft }) {
                // What was showing is gone: the first tab left shows,
                // where it was, or from its top.
                window.path = first.path
                window.draft = first.draft
                let heir = moved.first { $0.value == 0 }?.key
                let place = window.places.first { $0.tab == heir }
                window.caret = place?.caret ?? TextPosition(line: 0, column: 0)
                window.scroll = place?.scroll ?? Point(x: 0, y: 0)
                window.folds = place?.folds
                window.places.removeAll { $0.tab == heir }
            }
            // Each place to where its tab has moved, if it is still there.
            window.places = window.places.compactMap { place in
                moved[place.tab].map { Place(tab: $0, caret: place.caret, scroll: place.scroll, folds: place.folds) }
            }
            if var split = window.split {
                for index in split.panes.indices {
                    split.panes[index].tab = split.panes[index].tab.flatMap { moved[$0] }
                }
                window.split = split
            }
            window.tabs = kept
            if kept.count == 1 {
                // A window of one document, as it would have been saved.
                window.tabs = []
                window.places = []
                if var split = window.split {
                    for index in split.panes.indices { split.panes[index].tab = nil }
                    window.split = split
                }
            }
            return window
        })
    }
}

/// Where the session is kept between runs.
public struct SessionStore: Sendable {
    public let file: URL

    /// What the file holds. The version lets a later drift change the
    /// shape and ignore, rather than misread, an older file.
    private struct Stored: Codable {
        static let currentVersion = 1
        var version: Int
        var windows: [Session.Window]
        /// Nil in a file from before pins were kept.
        var pins: [Session.Pinned]?
        /// Nil in a file from before what was looked for was kept.
        var history: Session.History?

        init(version: Int, windows: [Session.Window], pins: [Session.Pinned], history: Session.History) {
            self.version = version
            self.windows = windows
            self.pins = pins.isEmpty ? nil : pins
            self.history = history.isEmpty ? nil : history
        }

        private enum CodingKeys: String, CodingKey {
            case version
            case windows
            case pins
            case history
        }

        init(from decoder: any Decoder) throws {
            let container = try decoder.container(keyedBy: CodingKeys.self)
            version = try container.decode(Int.self, forKey: .version)
            windows = try container.decode([Session.Window].self, forKey: .windows)
            // Pins that cannot be read cost the pins, not the session.
            pins = (try? container.decodeIfPresent([Session.Pinned].self, forKey: .pins)) ?? nil
            // And so with what was looked for.
            history = (try? container.decodeIfPresent(Session.History.self, forKey: .history)) ?? nil
        }
    }

    public init(file: URL) {
        self.file = file
    }

    /// `~/Library/Application Support/drift/session.json`, or the file
    /// named by `DRIFT_SESSION_FILE`.
    public static func standard(environment: [String: String] = ProcessInfo.processInfo.environment) -> SessionStore {
        if let override = environment["DRIFT_SESSION_FILE"], !override.isEmpty {
            return SessionStore(file: URL(fileURLWithPath: override))
        }
        let support = FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask).first
            ?? FileManager.default.homeDirectoryForCurrentUser.appendingPathComponent("Library/Application Support")
        return SessionStore(file: support.appendingPathComponent("drift/session.json"))
    }

    /// The saved session, or nil if there is none or the file is not one
    /// this version understands.
    public func load() -> Session? {
        guard let data = try? Data(contentsOf: file),
              let stored = try? JSONDecoder().decode(Stored.self, from: data),
              stored.version == Stored.currentVersion
        else { return nil }
        return Session(windows: stored.windows, pins: stored.pins ?? [], history: stored.history ?? Session.History())
    }

    // MARK: Drafts

    /// Where the text of documents that were never saved is kept: a
    /// folder beside the session file, one file for each document.
    public var draftsDirectory: URL {
        file.deletingLastPathComponent().appendingPathComponent("drafts", isDirectory: true)
    }

    public enum DraftError: Error, Equatable {
        case notADraftName(String)
    }

    /// Whether `name` can name a draft: lower-case letters, digits, and
    /// hyphens, then `.txt`. A session file is outside input and its
    /// draft names become file names, so nothing with a slash or a dot
    /// to climb with gets through.
    public static func isDraftName(_ name: String) -> Bool {
        guard name.hasSuffix(".txt") else { return false }
        let stem = name.dropLast(4).unicodeScalars
        return (1...64).contains(stem.count) && stem.allSatisfy { scalar in
            ("a"..."z").contains(scalar) || ("0"..."9").contains(scalar) || scalar == "-"
        }
    }

    /// A name no other draft has.
    public static func newDraftName() -> String {
        UUID().uuidString.lowercased() + ".txt"
    }

    private func draftFile(named name: String) -> URL? {
        Self.isDraftName(name) ? draftsDirectory.appendingPathComponent(name) : nil
    }

    /// Keeps `text` as the draft `name`, in one step, replacing what the
    /// draft held.
    public func writeDraft(_ text: String, named name: String) throws {
        guard let url = draftFile(named: name) else { throw DraftError.notADraftName(name) }
        try FileManager.default.createDirectory(at: draftsDirectory, withIntermediateDirectories: true)
        try Data(text.utf8).write(to: url, options: .atomic)
    }

    /// The text of the draft `name`, or nil if there is none.
    public func readDraft(named name: String) -> String? {
        guard hasDraft(named: name), let url = draftFile(named: name), let data = try? Data(contentsOf: url) else {
            return nil
        }
        return String(data: data, encoding: .utf8)
    }

    public func hasDraft(named name: String) -> Bool {
        guard let url = draftFile(named: name) else { return false }
        var isDirectory: ObjCBool = false
        return FileManager.default.fileExists(atPath: url.path, isDirectory: &isDirectory) && !isDirectory.boolValue
    }

    /// Removes every draft that is not one of `names`: the drafts of
    /// documents that have since been saved to a file, or closed. Only
    /// drafts go; anything else in the folder is not drift's to remove.
    public func removeDrafts(except names: Set<String>) {
        guard let found = try? FileManager.default.contentsOfDirectory(atPath: draftsDirectory.path) else { return }
        for name in found where !names.contains(name) && hasDraft(named: name) {
            try? FileManager.default.removeItem(at: draftsDirectory.appendingPathComponent(name))
        }
    }

    /// Replaces the saved session, in one step.
    public func save(_ session: Session) throws {
        try FileManager.default.createDirectory(at: file.deletingLastPathComponent(), withIntermediateDirectories: true)
        let encoder = JSONEncoder()
        encoder.outputFormatting = [.prettyPrinted, .sortedKeys]
        let data = try encoder.encode(Stored(
            version: Stored.currentVersion, windows: session.windows, pins: session.pins, history: session.history
        ))
        try data.write(to: file, options: .atomic)
    }
}
