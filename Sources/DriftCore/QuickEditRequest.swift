import Foundation

/// A request to open one file in the Quick Edit window, as carried by a
/// `drift://quick-edit?path=/absolute/path` URL.
///
/// Any process can open a URL scheme, so this parser is the gate: it accepts
/// exactly one shape and nothing else. It only names a file; whether the
/// file exists and may be edited is the caller's check.
public struct QuickEditRequest: Equatable, Sendable {
    public static let scheme = "drift"
    public static let host = "quick-edit"

    /// The distributed notification that carries a request from the Quick
    /// Look extension, whose sandbox may not open URLs. Its object is the
    /// request URL as a string, so both routes pass through this parser.
    public static let notificationName = Notification.Name("com.brettbergin.drift.quick-edit")

    /// The absolute path of the file to edit.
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

    /// Absolute, and free of NUL (which would truncate the path in C).
    private static func isAcceptable(_ path: String) -> Bool {
        path.hasPrefix("/") && !path.utf8.contains(0)
    }
}
