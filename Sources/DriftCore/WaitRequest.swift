import Foundation

/// A request to open one file and say when its window has closed, as
/// carried by a `drift://wait?path=/absolute/path&token=...` URL. It is
/// what `drift --wait file` sends, so a program such as git can start
/// drift as its editor and know when you are done.
///
/// Any process can open a URL scheme, so this parser is the gate: it
/// accepts exactly one shape and nothing else. All a request can make
/// drift do is open a file and later announce the token it came with.
public struct WaitRequest: Equatable, Sendable {
    public static let scheme = "drift"
    public static let host = "wait"

    /// The absolute path of the file to open.
    public let path: String
    /// What the sender will recognize the answer by.
    public let token: String

    public init?(url: URL) {
        guard let components = URLComponents(url: url, resolvingAgainstBaseURL: false),
              components.scheme?.lowercased() == Self.scheme,
              components.host?.lowercased() == Self.host,
              components.user == nil, components.password == nil, components.port == nil,
              components.path.isEmpty,
              components.fragment == nil
        else { return nil }
        let items = components.queryItems ?? []
        let paths = items.filter { $0.name == "path" }
        let tokens = items.filter { $0.name == "token" }
        guard paths.count == 1, let path = paths[0].value, Self.isAcceptable(path),
              tokens.count == 1, let token = tokens[0].value, Self.isToken(token)
        else { return nil }
        self.path = path
        self.token = token
    }

    /// The URL that carries a request for `path` with `token`.
    public static func url(forPath path: String, token: String) -> URL? {
        guard isAcceptable(path), isToken(token) else { return nil }
        var components = URLComponents()
        components.scheme = scheme
        components.host = host
        components.queryItems = [URLQueryItem(name: "path", value: path), URLQueryItem(name: "token", value: token)]
        return components.url
    }

    /// A token nobody else will be using.
    public static func makeToken() -> String {
        UUID().uuidString
    }

    /// 8 to 64 ASCII letters, digits, and hyphens. drift sends a token
    /// back exactly as it came, so it may not be anything else.
    public static func isToken(_ text: String) -> Bool {
        (8...64).contains(text.utf8.count) && text.utf8.allSatisfy { byte in
            (UInt8(ascii: "a")...UInt8(ascii: "z")).contains(byte) || (UInt8(ascii: "A")...UInt8(ascii: "Z")).contains(byte)
                || (UInt8(ascii: "0")...UInt8(ascii: "9")).contains(byte) || byte == UInt8(ascii: "-")
        }
    }

    /// Absolute, and free of NUL (which would truncate the path in C).
    private static func isAcceptable(_ path: String) -> Bool {
        path.hasPrefix("/") && !path.utf8.contains(0)
    }
}

/// What drift says back about a wait request: a distributed notification
/// named `WaitNotice.name` whose object is the request's token and whose
/// user info is one of these.
public enum WaitNotice: Equatable, Sendable {
    /// The file's window is up, in the drift with this process id.
    case opened(pid: Int32)
    /// The window has closed.
    case closed
    /// drift could not open the file.
    case refused

    public static let name = Notification.Name("com.brettbergin.drift.wait")

    /// As a property list, which is all a distributed notification carries.
    public var userInfo: [String: Any] {
        switch self {
        case let .opened(pid): ["state": "opened", "pid": Int(pid)]
        case .closed: ["state": "closed"]
        case .refused: ["state": "refused"]
        }
    }

    public init?(userInfo: [AnyHashable: Any]?) {
        switch userInfo?["state"] as? String {
        case "opened":
            guard let pid = (userInfo?["pid"] as? NSNumber)?.int32Value ?? (userInfo?["pid"] as? Int).map(Int32.init(clamping:)),
                  pid > 0, !(userInfo?["pid"] is String)
            else { return nil }
            self = .opened(pid: pid)
        case "closed":
            self = .closed
        case "refused":
            self = .refused
        default:
            return nil
        }
    }
}
