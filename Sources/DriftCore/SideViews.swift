/// The row of buttons at the foot of a window's side: one for each
/// thing that can be down the side, drawn as a symbol alone, with its
/// name for the pointer.
public struct SideView: Equatable, Sendable {
    public enum Kind: Hashable, Sendable {
        case files
        case search
        case changes
        case flows
        /// The panel a feature added, by its id.
        case feature(String)
    }

    /// A panel a feature added, as the row needs it.
    public struct Panel: Equatable, Sendable {
        public var id: String
        public var title: String

        public init(id: String, title: String) {
            self.id = id
            self.title = title
        }
    }

    public var kind: Kind
    /// The name of the system symbol it is drawn with.
    public var symbol: String
    /// What the pointer resting on it is told.
    public var help: String

    public init(kind: Kind, symbol: String, help: String) {
        self.kind = kind
        self.symbol = symbol
        self.help = help
    }
}

public enum SideViews {
    /// Every view the row offers, in order: the folder's own when the
    /// window is on one, then each panel features added.
    public static func all(hasFolder: Bool, panels: [SideView.Panel]) -> [SideView] {
        let folder: [SideView] = hasFolder ? [
            SideView(kind: .files, symbol: "folder", help: "Files"),
            SideView(kind: .search, symbol: "magnifyingglass", help: "Search"),
            SideView(kind: .changes, symbol: "arrow.triangle.branch", help: "Changes"),
            SideView(kind: .flows, symbol: "point.3.connected.trianglepath.dotted", help: "Flows"),
        ] : []
        return folder + panels.map { SideView(kind: .feature($0.id), symbol: "puzzlepiece.extension", help: $0.title) }
    }
}
