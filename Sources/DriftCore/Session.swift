import Foundation

/// What was open when drift last ran: which files, where their windows
/// were, how each was split, and where you were in each pane.
///
/// A window shows a file, remembered by its path, or a document that was
/// never saved, whose text is kept in a draft file beside the session
/// (see `SessionStore`) and remembered by that file's name.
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

        public init(caret: TextPosition, scroll: Point) {
            self.caret = caret
            self.scroll = scroll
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
        /// The absolute path of the file it showed. Nil for a document
        /// that was never saved.
        public var path: String?
        /// For a document that was never saved: the name of the draft
        /// that holds its text, in the store's drafts folder. Nil for a
        /// file's window.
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

        private enum CodingKeys: String, CodingKey {
            case path
            case draft
            case frame
            case caret
            case scroll
            case split
            case wrap
        }

        public init(from decoder: any Decoder) throws {
            let container = try decoder.container(keyedBy: CodingKeys.self)
            if let path = try container.decodeIfPresent(String.self, forKey: .path) {
                // A file's window, whatever else it says.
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
            frame = try container.decode(Frame.self, forKey: .frame)
            caret = try container.decode(TextPosition.self, forKey: .caret)
            scroll = try container.decode(Point.self, forKey: .scroll)
            // A split that cannot be read or could not be put back costs
            // the split, not the window.
            let saved = (try? container.decodeIfPresent(Split.self, forKey: .split)) ?? nil
            split = saved.flatMap { $0.isUsable ? $0 : nil }
            // A session from before windows could wrap has no answer, and
            // nonsense for an answer costs the answer, not the window.
            wrap = ((try? container.decodeIfPresent(Bool.self, forKey: .wrap)) ?? nil) ?? false
        }
    }

    /// Back to front.
    public var windows: [Window]

    public init(windows: [Window]) {
        self.windows = windows
    }

    /// The part of this session that can be brought back now: windows on
    /// absolute paths to files that still exist, each file once.
    ///
    /// A window on a document that was never saved can be brought back
    /// while its draft is still there, which `draftExists` answers for a
    /// draft's name (`SessionStore.hasDraft`); each draft once.
    public func restorable(draftExists: (String) -> Bool = { _ in false }) -> Session {
        var seen = Set<String>()
        return Session(windows: windows.filter { window in
            guard let path = window.path else {
                guard let draft = window.draft, SessionStore.isDraftName(draft), draftExists(draft) else { return false }
                // A path starts with a slash, so the two cannot collide.
                return seen.insert("draft " + draft).inserted
            }
            var isDirectory: ObjCBool = false
            guard path.hasPrefix("/"),
                  FileManager.default.fileExists(atPath: path, isDirectory: &isDirectory),
                  !isDirectory.boolValue
            else { return false }
            return seen.insert(path).inserted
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
        return Session(windows: stored.windows)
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
        let data = try encoder.encode(Stored(version: Stored.currentVersion, windows: session.windows))
        try data.write(to: file, options: .atomic)
    }
}
