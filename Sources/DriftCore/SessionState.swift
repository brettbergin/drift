import Foundation

// More of where you were, as a saved session keeps it: what was folded,
// where each tab no pane showed was, which panel was down the side,
// where Back goes, and the pins (see Session.swift).

extension Session {
    /// Where a window was in one of its tabs that no pane showed: what
    /// coming back to that tab finds.
    public struct Place: Codable, Equatable, Sendable {
        /// Which of the window's tabs, counted from 0.
        public var tab: Int
        public var caret: TextPosition
        /// How far its text was scrolled, in points.
        public var scroll: Point
        /// The lines that had something folded under them; nil for none.
        public var folds: [UInt64]?

        public init(tab: Int, caret: TextPosition, scroll: Point, folds: [UInt64]? = nil) {
            self.tab = tab
            self.caret = caret
            self.scroll = scroll
            self.folds = folds
        }

        private enum CodingKeys: String, CodingKey {
            case tab
            case caret
            case scroll
            case folds
        }

        public init(from decoder: any Decoder) throws {
            let container = try decoder.container(keyedBy: CodingKeys.self)
            tab = try container.decode(Int.self, forKey: .tab)
            caret = try container.decode(TextPosition.self, forKey: .caret)
            scroll = try container.decode(Point.self, forKey: .scroll)
            // Folds that cannot be read cost the folds, not the place.
            folds = (try? container.decodeIfPresent([UInt64].self, forKey: .folds)) ?? nil
        }
    }

    /// Which panel was down the side of a window on a folder, when it
    /// was not the folder's tree. The panels that show what something
    /// found, flows and a feature's, are not kept: what they found is
    /// not.
    public enum Side: String, Codable, Sendable {
        /// The search of the folder.
        case search
        /// What has changed in the repository the folder is in.
        case changes
    }

    /// How wide each panel that takes the tree's place was dragged to,
    /// in points at the usual size of the side; nil for one at its
    /// usual width. The tree's own is `Window.sidebarWidth`.
    public struct PanelWidths: Codable, Equatable, Sendable {
        public var search: Double?
        public var changes: Double?
        public var flows: Double?
        public var feature: Double?

        public init(search: Double? = nil, changes: Double? = nil, flows: Double? = nil, feature: Double? = nil) {
            self.search = search
            self.changes = changes
            self.flows = flows
            self.feature = feature
        }

        /// Whether no panel was dragged.
        public var isEmpty: Bool {
            search == nil && changes == nil && flows == nil && feature == nil
        }

        private enum CodingKeys: String, CodingKey {
            case search
            case changes
            case flows
            case feature
        }

        public init(from decoder: any Decoder) throws {
            let container = try decoder.container(keyedBy: CodingKeys.self)
            // Nonsense for one panel costs that panel, not the others.
            func width(_ key: CodingKeys) -> Double? {
                (try? container.decodeIfPresent(Double.self, forKey: key)) ?? nil
            }
            search = width(.search)
            changes = width(.changes)
            flows = width(.flows)
            feature = width(.feature)
        }

        /// Each width brought within `bounds`, and one that is not a
        /// number dropped; nil if none is left.
        func within(_ bounds: ClosedRange<Double>) -> PanelWidths? {
            func kept(_ width: Double?) -> Double? {
                width.flatMap { $0.isFinite ? min(max($0, bounds.lowerBound), bounds.upperBound) : nil }
            }
            let widths = PanelWidths(search: kept(search), changes: kept(changes), flows: kept(flows), feature: kept(feature))
            return widths.isEmpty ? nil : widths
        }
    }

    /// A window's jump list: the places jumps were made from, oldest
    /// first, and where among them the window was (see `JumpList`).
    /// Only places in files are kept; a document with no file is not
    /// there to go back to in another run.
    public struct Jumps: Codable, Equatable, Sendable {
        /// A place a jump was made from: a file, by its whole path, and
        /// where in it.
        public struct Place: Codable, Equatable, Sendable {
            public var path: String
            public var caret: TextPosition

            public init(path: String, caret: TextPosition) {
                self.path = path
                self.caret = caret
            }
        }

        public var places: [Place]
        /// Which of `places` the window was at; `places.count` when it
        /// was past them all.
        public var at: Int

        public init(places: [Place], at: Int) {
            self.places = places
            self.at = at
        }

        /// What `list` has of places in files, and where it is among
        /// them.
        public init(_ list: JumpList) {
            var kept = list
            kept.forget { $0.path == nil }
            places = kept.places.compactMap { place in place.path.map { Place(path: $0, caret: place.position) } }
            at = kept.at
        }

        /// The jump list again, to go back and forward through as before.
        public var list: JumpList {
            // A document is not the same one in another run; a place in
            // a file is found by its path.
            JumpList(places: places.map { JumpPlace(path: $0.path, document: 0, position: $0.caret) }, at: at)
        }

        /// These places less the ones `gone` says can no longer be gone
        /// to, still at the same one where that is left.
        public func forgetting(where gone: (Place) -> Bool) -> Jumps {
            var kept = list
            kept.forget { gone(Place(path: $0.path ?? "", caret: $0.position)) }
            return Jumps(kept)
        }

        private enum CodingKeys: String, CodingKey {
            case places
            case at
        }

        public init(from decoder: any Decoder) throws {
            let container = try decoder.container(keyedBy: CodingKeys.self)
            let read = try container.decode([Place].self, forKey: .places)
            // Where it was among them is worth less than the places.
            let at = ((try? container.decodeIfPresent(Int.self, forKey: .at)) ?? nil) ?? read.count
            // A path must be a whole one to be gone to.
            self = Jumps(places: read, at: at).forgetting { !$0.path.hasPrefix("/") }
        }
    }

    /// Something pinned, as the session keeps it: what picks out the
    /// text. Pins are the whole app's, not a window's.
    public struct Pinned: Codable, Equatable, Sendable {
        public var pattern: String
        public var regex: Bool
        public var caseSensitive: Bool
        public var wholeWord: Bool

        public init(_ query: SearchQuery) {
            pattern = query.pattern
            regex = query.regex
            caseSensitive = query.caseSensitive
            wholeWord = query.wholeWord
        }

        private enum CodingKeys: String, CodingKey {
            case pattern
            case regex
            case caseSensitive
            case wholeWord
        }

        public init(from decoder: any Decoder) throws {
            let container = try decoder.container(keyedBy: CodingKeys.self)
            pattern = try container.decode(String.self, forKey: .pattern)
            // What a pin does not say is as a new pin has it.
            func flag(_ key: CodingKeys) -> Bool {
                ((try? container.decodeIfPresent(Bool.self, forKey: key)) ?? nil) ?? false
            }
            regex = flag(.regex)
            caseSensitive = flag(.caseSensitive)
            wholeWord = flag(.wholeWord)
        }

        /// What to pin.
        public var query: SearchQuery {
            SearchQuery(pattern: pattern, regex: regex, caseSensitive: caseSensitive, wholeWord: wholeWord)
        }
    }

    /// What a window's search panel was asking for, as the session
    /// keeps it: the fields as they were typed, and the options.
    public struct Search: Codable, Equatable, Sendable {
        public var pattern: String
        public var regex: Bool
        public var caseSensitive: Bool
        public var wholeWord: Bool
        /// What was in the replace field; nil for nothing.
        public var replacement: String?
        /// What was in the files field, globs and commas as typed; nil
        /// for nothing.
        public var files: String?

        public init(
            pattern: String, regex: Bool = false, caseSensitive: Bool = false, wholeWord: Bool = false,
            replacement: String? = nil, files: String? = nil
        ) {
            self.pattern = pattern
            self.regex = regex
            self.caseSensitive = caseSensitive
            self.wholeWord = wholeWord
            self.replacement = replacement
            self.files = files
        }

        private enum CodingKeys: String, CodingKey {
            case pattern
            case regex
            case caseSensitive
            case wholeWord
            case replacement
            case files
        }

        public init(from decoder: any Decoder) throws {
            let container = try decoder.container(keyedBy: CodingKeys.self)
            pattern = try container.decode(String.self, forKey: .pattern)
            // Nothing to look for is nothing to bring back.
            guard !pattern.isEmpty else {
                throw DecodingError.dataCorruptedError(forKey: .pattern, in: container, debugDescription: "nothing to look for")
            }
            // What it does not say, or says in nonsense, is as a new
            // panel has it.
            func flag(_ key: CodingKeys) -> Bool {
                ((try? container.decodeIfPresent(Bool.self, forKey: key)) ?? nil) ?? false
            }
            func text(_ key: CodingKeys) -> String? {
                ((try? container.decodeIfPresent(String.self, forKey: key)) ?? nil).flatMap { $0.isEmpty ? nil : $0 }
            }
            regex = flag(.regex)
            caseSensitive = flag(.caseSensitive)
            wholeWord = flag(.wholeWord)
            replacement = text(.replacement)
            files = text(.files)
        }
    }

    /// What had been looked for, as the session keeps it: by the find
    /// bars and by the search panels, each oldest first. It is the
    /// whole app's, not a window's.
    public struct History: Codable, Equatable, Sendable {
        public var find: [String]
        public var search: [String]

        public init(find: [String] = [], search: [String] = []) {
            self.find = find
            self.search = search
        }

        public var isEmpty: Bool { find.isEmpty && search.isEmpty }

        private enum CodingKeys: String, CodingKey {
            case find
            case search
        }

        public init(from decoder: any Decoder) throws {
            let container = try decoder.container(keyedBy: CodingKeys.self)
            // Either that cannot be read costs itself. The file is
            // outside input: no more of each than a history keeps.
            func list(_ key: CodingKeys) -> [String] {
                SearchHistory(((try? container.decodeIfPresent([String].self, forKey: key)) ?? nil) ?? []).entries
            }
            find = list(.find)
            search = list(.search)
        }
    }

    /// Pins in `engine` what this session had pinned, in the order of
    /// their slots, so each comes back in the slot it had when the
    /// engine has none. A pattern that is not one is left out.
    public func restorePins(in engine: EngineSession) {
        for pinned in pins {
            // Nothing to pin, a pattern that is not one, or no slot
            // left: that pin is not pinned, and the rest still are.
            _ = try? engine.pin(pinned.query)
        }
    }
}
