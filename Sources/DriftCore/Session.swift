import Foundation

/// What was open when drift last ran: which files, where their windows
/// were, how each was split, and where you were in each pane.
///
/// Only files are remembered. A document that was never saved has nowhere
/// to come back from.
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
        /// The absolute path of the file it showed.
        public var path: String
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
            self.frame = frame
            self.caret = caret
            self.scroll = scroll
            self.split = split
            self.wrap = wrap
        }

        private enum CodingKeys: String, CodingKey {
            case path
            case frame
            case caret
            case scroll
            case split
            case wrap
        }

        public init(from decoder: any Decoder) throws {
            let container = try decoder.container(keyedBy: CodingKeys.self)
            path = try container.decode(String.self, forKey: .path)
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
    public func restorable() -> Session {
        var seen = Set<String>()
        return Session(windows: windows.filter { window in
            var isDirectory: ObjCBool = false
            guard window.path.hasPrefix("/"),
                  FileManager.default.fileExists(atPath: window.path, isDirectory: &isDirectory),
                  !isDirectory.boolValue
            else { return false }
            return seen.insert(window.path).inserted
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

    /// Replaces the saved session, in one step.
    public func save(_ session: Session) throws {
        try FileManager.default.createDirectory(at: file.deletingLastPathComponent(), withIntermediateDirectories: true)
        let encoder = JSONEncoder()
        encoder.outputFormatting = [.prettyPrinted, .sortedKeys]
        let data = try encoder.encode(Stored(version: Stored.currentVersion, windows: session.windows))
        try data.write(to: file, options: .atomic)
    }
}
