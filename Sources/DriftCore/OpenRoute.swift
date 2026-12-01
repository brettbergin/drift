import Foundation

/// Where a file that was asked for opens.
///
/// drift is an IDE with a small window for one file beside it. Which
/// of the two a file gets depends on who asked: a file opened from
/// inside drift, or with `drift file` in a terminal, joins the work in
/// front; a file opened from Finder, or handed over by the space-bar
/// preview, is a quick look that became an edit, and gets Quick Edit,
/// unless it belongs to a folder that a window is already on.
public enum OpenRoute: Equatable, Sendable {
    /// Who asked for the file.
    public enum Asked: Sendable {
        /// drift itself (File > Open, a recent file, the command line),
        /// or `drift file`.
        case here
        /// Finder, Open With, or the Quick Look preview.
        case fromFinder
        /// `drift --wait file`: something is waiting for its window to
        /// close.
        case forWaiter
    }

    /// It is open already: the window that has it shows it.
    case whereItIs
    /// A tab of the window whose folder it is in.
    case folderWindow
    /// A tab of the window in front.
    case frontWindow
    /// A Quick Edit window of its own.
    case quickEdit
    /// An ordinary window of its own.
    case ownWindow

    /// Where a file opens, given who asked for it, whether a window
    /// has it open already, whether a window is on a folder it is in,
    /// and whether there is a window in front to add a tab to.
    public static func route(asked: Asked, isOpen: Bool, hasFolderWindow: Bool, hasFrontWindow: Bool) -> OpenRoute {
        if isOpen { return .whereItIs }
        // Closing its window is how a waiter is told: nothing else may
        // be in that window.
        if asked == .forWaiter { return .ownWindow }
        if hasFolderWindow { return .folderWindow }
        if asked == .fromFinder { return .quickEdit }
        return hasFrontWindow ? .frontWindow : .ownWindow
    }
}

/// A request to open one file in the IDE, as carried by a
/// `drift://open?path=/absolute/path` URL. It is what `drift file`
/// sends: a file handed to the app as a plain file is taken to have
/// come from Finder, which gets Quick Edit (`OpenRoute`), and this is
/// how the launcher says otherwise.
///
/// Any process can open a URL scheme, so this parser is the gate: it
/// accepts exactly one shape and nothing else. It only names a file;
/// whether the file exists is the caller's check.
public struct OpenRequest: Equatable, Sendable {
    public static let scheme = "drift"
    public static let host = "open"

    /// The absolute path of the file to open.
    public let path: String

    public init?(url: URL) {
        guard let components = URLComponents(url: url, resolvingAgainstBaseURL: false),
              components.scheme?.lowercased() == Self.scheme,
              components.host?.lowercased() == Self.host,
              components.user == nil, components.password == nil, components.port == nil,
              components.path.isEmpty,
              components.fragment == nil
        else { return nil }
        let paths = (components.queryItems ?? []).filter { $0.name == "path" }
        guard paths.count == 1, let path = paths[0].value, Self.isAcceptable(path) else { return nil }
        self.path = path
    }

    /// The URL that carries a request for `path`.
    public static func url(forPath path: String) -> URL? {
        guard isAcceptable(path) else { return nil }
        var components = URLComponents()
        components.scheme = scheme
        components.host = host
        components.queryItems = [URLQueryItem(name: "path", value: path)]
        return components.url
    }

    /// `path` as `Scripts/drift` writes it into the URL, which is a
    /// shell script with no URL library: letters, digits, and `-._~/`
    /// as they are, and every other byte as `%XX`. Here so that a test
    /// can hold the two to the same answer.
    public static func launcherEncoded(_ path: String) -> String {
        var encoded = ""
        for byte in path.utf8 {
            switch byte {
            case UInt8(ascii: "a")...UInt8(ascii: "z"), UInt8(ascii: "A")...UInt8(ascii: "Z"),
                 UInt8(ascii: "0")...UInt8(ascii: "9"), UInt8(ascii: "-"), UInt8(ascii: "."), UInt8(ascii: "_"),
                 UInt8(ascii: "~"), UInt8(ascii: "/"):
                encoded.unicodeScalars.append(Unicode.Scalar(byte))
            default:
                let digits = Array("0123456789ABCDEF")
                encoded.append("%")
                encoded.append(digits[Int(byte >> 4)])
                encoded.append(digits[Int(byte & 0x0F)])
            }
        }
        return encoded
    }

    /// Absolute, and free of NUL (which would truncate the path in C).
    private static func isAcceptable(_ path: String) -> Bool {
        path.hasPrefix("/") && !path.utf8.contains(0)
    }
}

extension QuickEditRequest {
    /// The distributed notification a preview posts to ask whether
    /// drift is running, and so whether an Edit button would do
    /// anything: a preview cannot start the app. Its object is a word
    /// the preview made up.
    public static let pingName = Notification.Name("com.brettbergin.drift.quick-edit.ask")
    /// The notification a running drift answers with. Its object is
    /// the word the question came with.
    public static let pongName = Notification.Name("com.brettbergin.drift.quick-edit.here")
}
