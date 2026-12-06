import Foundation

// Finding out whether there is a newer release: where to ask, what to
// ask, and what an answer has to look like. Nothing here touches the
// network itself; requests go through an `UpdateTransport`.

/// Where releases are announced.
public enum UpdateFeed: Equatable, Sendable {
    /// A release manifest at an address (see `UpdateManifest`).
    case manifest(URL)
    /// The latest release of a GitHub repository, asked for through
    /// GitHub's API, which is the way that also works for a private
    /// repository (with a token).
    case github(owner: String, repository: String)

    /// `https://.../drift.json`, or `github:owner/repository`. A `file:`
    /// address is a feed only when `allowFileURLs` is set, which is for
    /// tests.
    public init?(_ text: String, allowFileURLs: Bool = false) {
        if text.hasPrefix("github:") {
            let parts = text.dropFirst("github:".count).split(separator: "/", omittingEmptySubsequences: false)
            guard parts.count == 2, parts.allSatisfy(Self.isName) else { return nil }
            self = .github(owner: String(parts[0]), repository: String(parts[1]))
            return
        }
        guard let url = URL(string: text) else { return nil }
        switch url.scheme?.lowercased() {
        case "https" where !(url.host ?? "").isEmpty:
            self = .manifest(url)
        case "file" where allowFileURLs && url.path.hasPrefix("/"):
            self = .manifest(URL(fileURLWithPath: url.path))
        default:
            return nil
        }
    }

    /// What GitHub allows in the name of an owner or a repository.
    private static func isName(_ part: Substring) -> Bool {
        !part.isEmpty && part.unicodeScalars.allSatisfy { scalar in
            scalar.isASCII && (scalar.properties.isAlphabetic || ("0"..."9").contains(scalar) || "._-".unicodeScalars.contains(scalar))
        }
    }
}

/// What a build needs in order to update itself: where to ask, and the
/// public half of the key its releases are signed with.
///
/// `Scripts/bundle.sh` stamps both into a release build's Info.plist
/// (`DriftUpdateFeed`, `DriftUpdateKey`), which the bundle's signature
/// covers. A build without them, which is every debug build, never
/// updates.
public struct UpdateSource: Equatable, Sendable {
    public let feed: UpdateFeed
    /// Base64 of the raw 32-byte Ed25519 public key.
    public let publicKey: String
    /// Whether the feed and the archive may be files. Only a build made
    /// for the update tests says so (`DriftUpdateTestFeed`).
    public let allowsFileURLs: Bool

    public init?(info: [String: Any]?) {
        guard let info, let feedText = info["DriftUpdateFeed"] as? String, let key = info["DriftUpdateKey"] as? String,
              Data(base64Encoded: key)?.count == 32
        else { return nil }
        let allowsFileURLs = info["DriftUpdateTestFeed"] as? Bool ?? false
        guard let feed = UpdateFeed(feedText, allowFileURLs: allowsFileURLs) else { return nil }
        self.feed = feed
        self.publicKey = key
        self.allowsFileURLs = allowsFileURLs
    }
}

/// One GET.
public struct UpdateRequest: Equatable, Sendable {
    public var url: URL
    public var headers: [String: String]

    public init(url: URL, headers: [String: String] = [:]) {
        self.url = url
        self.headers = headers
    }
}

/// Why an update did not happen.
public enum UpdateError: Error, Equatable, Sendable {
    /// This build carries no feed or no key.
    case notSetUp
    case unreachable(String)
    /// The server answered, with this status.
    case status(Int)
    /// The repository has no release yet.
    case noRelease
    /// GitHub found no release of the repository named, and was asked
    /// with no token: it says the same of a private repository.
    case notFoundWithoutToken(String)
    case badFeed(String)
    case badSignature
    case badArchive(String)
    case cannotStage(String)

    /// For a person.
    public var message: String {
        switch self {
        case .notSetUp: "This build was not set up to update itself."
        case .unreachable(let why): "The update server could not be reached: \(why)."
        case .status(let status): "The update server answered \(status)."
        case .noRelease: "No release has been published yet."
        case .notFoundWithoutToken(let repository):
            "GitHub found no release of \(repository). If the repository is private, drift needs a token that can read it, "
                + "in the Keychain item \(UpdateToken.service): security add-generic-password -s \(UpdateToken.service) -a github -w"
        case .badFeed(let why): "The update feed was refused: \(why)."
        case .badSignature: "The update was refused: its signature is not valid."
        case .badArchive(let why): "The update was refused: \(why)."
        case .cannotStage(let why): "The update could not be unpacked: \(why)."
        }
    }
}

/// What carries a request to a server. The app's is `URLSession`; a
/// test's answers from a table.
public protocol UpdateTransport: Sendable {
    func fetch(_ request: UpdateRequest) async throws(UpdateError) -> Data
    /// The same, saying how much has come as it comes. `progress` is
    /// called off the main thread, any number of times, in order.
    func fetch(_ request: UpdateRequest, progress: @escaping @Sendable (UpdateProgress) -> Void) async throws(UpdateError) -> Data
}

/// A release on offer: what its manifest says, and how to get its archive.
public struct UpdateOffer: Equatable, Sendable {
    public let manifest: UpdateManifest
    public let archive: UpdateRequest
}

/// Asks a feed for its newest release.
public struct UpdateClient: Sendable {
    public let feed: UpdateFeed
    /// A GitHub token, for a private repository. It is sent to GitHub's
    /// API and nowhere else.
    public let token: String?
    public let transport: any UpdateTransport
    /// For the update tests: a file feed may name a file archive.
    public var allowsFileURLs = false

    public init(feed: UpdateFeed, token: String?, transport: any UpdateTransport) {
        self.feed = feed
        self.token = token
        self.transport = transport
    }

    /// The name a release's manifest has among its assets.
    public static let manifestName = "drift.json"

    private static let api = "api.github.com"

    public func latest() async throws(UpdateError) -> UpdateOffer {
        switch feed {
        case .manifest(let url):
            let manifest = try parse(try await transport.fetch(UpdateRequest(url: url)), allowFileURLs: allowsFileURLs && url.isFileURL)
            return UpdateOffer(manifest: manifest, archive: UpdateRequest(url: manifest.archive))
        case .github(let owner, let repository):
            return try await latestOnGitHub(owner: owner, repository: repository)
        }
    }

    /// The release's archive. `progress` hears how much of it has come.
    public func archive(
        of offer: UpdateOffer, progress: @escaping @Sendable (UpdateProgress) -> Void = { _ in }
    ) async throws(UpdateError) -> Data {
        try await transport.fetch(offer.archive, progress: progress)
    }

    private func parse(_ data: Data, allowFileURLs: Bool) throws(UpdateError) -> UpdateManifest {
        do {
            return try UpdateManifest.parse(data, allowFileURLs: allowFileURLs)
        } catch {
            switch error {
            case .malformed: throw .badFeed("it is not a release manifest")
            case .badVersion(let version): throw .badFeed("its version is not one drift can order: \(version)")
            case .badArchiveURL(let address): throw .badFeed("its archive is not an https address: \(address)")
            }
        }
    }

    private func githubHeaders(accept: String) -> [String: String] {
        var headers = ["Accept": accept, "X-GitHub-Api-Version": "2022-11-28"]
        if let token, !token.isEmpty {
            headers["Authorization"] = "Bearer \(token)"
        }
        return headers
    }

    /// The release's manifest and archive are both fetched as its assets
    /// through the API: the address a browser would use for an asset does
    /// not work for a private repository.
    private func latestOnGitHub(owner: String, repository: String) async throws(UpdateError) -> UpdateOffer {
        let latest = URL(string: "https://\(Self.api)/repos/\(owner)/\(repository)/releases/latest")!
        let answer: Data
        do {
            answer = try await transport.fetch(UpdateRequest(url: latest, headers: githubHeaders(accept: "application/vnd.github+json")))
        } catch .status(404) {
            // GitHub says the same of a repository it will not show to
            // someone with no token as of one with no release.
            if let token, !token.isEmpty { throw .noRelease }
            throw .notFoundWithoutToken("\(owner)/\(repository)")
        }
        guard let release = (try? JSONSerialization.jsonObject(with: answer)) as? [String: Any],
              let listed = release["assets"] as? [[String: Any]]
        else { throw .badFeed("it is not a GitHub release") }

        // An asset counts only if its address is the API's own, over
        // https: the token goes with the request for it.
        var assets: [String: UpdateRequest] = [:]
        for asset in listed {
            guard let name = asset["name"] as? String, let address = asset["url"] as? String, let url = URL(string: address),
                  url.scheme?.lowercased() == "https", url.host?.lowercased() == Self.api
            else { continue }
            assets[name] = UpdateRequest(url: url, headers: githubHeaders(accept: "application/octet-stream"))
        }
        guard let manifestRequest = assets[Self.manifestName] else {
            throw .badFeed("the release has no \(Self.manifestName)")
        }
        let manifest = try parse(try await transport.fetch(manifestRequest), allowFileURLs: false)
        let archiveName = manifest.archive.lastPathComponent
        guard let archive = assets[archiveName] else { throw .badFeed("the release has no \(archiveName)") }
        return UpdateOffer(manifest: manifest, archive: archive)
    }
}

public enum UpdateRedirect {
    /// The request to make when the server answers `request` with a
    /// redirect to `url`, or nil to refuse it.
    ///
    /// GitHub answers a request for an asset by sending the client to its
    /// storage. The token must not follow it there, and nothing may send
    /// an update off https.
    public static func follow(_ request: UpdateRequest, to url: URL) -> UpdateRequest? {
        guard url.scheme?.lowercased() == "https", let host = url.host, !host.isEmpty else { return nil }
        var next = UpdateRequest(url: url, headers: request.headers)
        if host.lowercased() != request.url.host?.lowercased() {
            next.headers["Authorization"] = nil
        }
        return next
    }
}

public enum UpdateSchedule {
    /// How often drift asks unless the settings say otherwise: once an hour, so that a release published
    /// today is offered today. A drift started many times an hour still
    /// asks once; an hour of one asking stays far inside what GitHub
    /// allows a client with no token.
    public static let interval: TimeInterval = 60 * 60

    /// Whether it is time to ask again, when drift asks every
    /// `interval` seconds (`updates.interval_minutes`).
    public static func isDue(lastChecked: Date?, now: Date, interval: TimeInterval = UpdateSchedule.interval) -> Bool {
        guard let lastChecked else { return true }
        // A last check in the future means the clock was set back.
        return lastChecked > now || now.timeIntervalSince(lastChecked) >= interval
    }
}
