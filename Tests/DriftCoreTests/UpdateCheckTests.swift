import CryptoKit
import Foundation
import Testing
@testable import DriftCore

/// Answers requests from a table and remembers what was asked.
private final class FakeTransport: UpdateTransport, @unchecked Sendable {
    var answers: [String: Result<Data, UpdateError>] = [:]
    private(set) var requests: [UpdateRequest] = []

    func fetch(_ request: UpdateRequest) async throws(UpdateError) -> Data {
        requests.append(request)
        guard let answer = answers[request.url.absoluteString] else { throw .status(404) }
        return try answer.get()
    }

    /// How far along each address says it is while it answers. One
    /// with nothing here says nothing, as a server that sends no
    /// length and a transport that cannot count would.
    var reports: [String: [UpdateProgress]] = [:]

    func fetch(_ request: UpdateRequest, progress: @escaping @Sendable (UpdateProgress) -> Void) async throws(UpdateError) -> Data {
        for report in reports[request.url.absoluteString] ?? [] { progress(report) }
        return try await fetch(request)
    }
}

/// A release signed with a key made for the test.
private struct SignedRelease {
    let key = Curve25519.Signing.PrivateKey()
    let archive = Data("not really a zip, but the same bytes every time".utf8)

    var publicKey: String { key.publicKey.rawRepresentation.base64EncodedString() }

    func manifest(version: String, archive url: String, notes: String = "What is new.") -> Data {
        let signature = try! key.signature(for: archive).base64EncodedString()
        let object = ["version": version, "archive": url, "signature": signature, "notes": notes]
        return try! JSONSerialization.data(withJSONObject: object)
    }
}

@Suite("Where updates come from")
struct UpdateFeedTests {
    @Test("A feed is a manifest's address, or a GitHub repository")
    func forms() {
        #expect(UpdateFeed("https://example.com/drift.json") == .manifest(URL(string: "https://example.com/drift.json")!))
        #expect(UpdateFeed("github:brettbergin/drift") == .github(owner: "brettbergin", repository: "drift"))
    }

    @Test("Anything else is no feed", arguments: [
        "", "drift.json", "http://example.com/drift.json", "ftp://example.com/drift.json", "https://",
        "github:", "github:brettbergin", "github:brettbergin/", "github:/drift", "github:a/b/c", "github:a b/c",
        "file:///tmp/drift.json",
    ])
    func notAFeed(text: String) {
        #expect(UpdateFeed(text) == nil)
    }

    @Test("A file is a feed only when a test asks for one")
    func fileFeeds() {
        #expect(UpdateFeed("file:///tmp/drift.json", allowFileURLs: true) == .manifest(URL(fileURLWithPath: "/tmp/drift.json")))
        #expect(UpdateFeed("file:drift.json", allowFileURLs: true) == nil, "not absolute")
    }

    @Test("A build updates only when it carries a feed and the key releases are signed with")
    func source() {
        let key = Curve25519.Signing.PrivateKey().publicKey.rawRepresentation.base64EncodedString()
        let source = UpdateSource(info: ["DriftUpdateFeed": "github:brettbergin/drift", "DriftUpdateKey": key])
        #expect(source?.feed == .github(owner: "brettbergin", repository: "drift"))
        #expect(source?.publicKey == key)

        #expect(UpdateSource(info: nil) == nil)
        #expect(UpdateSource(info: ["DriftUpdateFeed": "github:brettbergin/drift"]) == nil, "no key")
        #expect(UpdateSource(info: ["DriftUpdateKey": key]) == nil, "no feed")
        #expect(UpdateSource(info: ["DriftUpdateFeed": "github:brettbergin/drift", "DriftUpdateKey": "bm90IGEga2V5"]) == nil, "not a key")
        #expect(UpdateSource(info: ["DriftUpdateFeed": "nowhere", "DriftUpdateKey": key]) == nil, "not a feed")
    }

    @Test("A file feed is honored only in a build marked as a test build")
    func testBuilds() {
        let key = Curve25519.Signing.PrivateKey().publicKey.rawRepresentation.base64EncodedString()
        let info: [String: Any] = ["DriftUpdateFeed": "file:///tmp/feed/drift.json", "DriftUpdateKey": key]
        #expect(UpdateSource(info: info) == nil)
        var marked = info
        marked["DriftUpdateTestFeed"] = true
        #expect(UpdateSource(info: marked)?.feed == .manifest(URL(fileURLWithPath: "/tmp/feed/drift.json")))
        #expect(UpdateSource(info: marked)?.allowsFileURLs == true)
    }
}

@Suite("Asking for the newest release")
struct UpdateClientTests {
    private let release = SignedRelease()

    @Test("A manifest feed is one request, and the archive is where the manifest says")
    func manifestFeed() async throws {
        let transport = FakeTransport()
        let feed = URL(string: "https://example.com/drift.json")!
        transport.answers[feed.absoluteString] = .success(release.manifest(version: "0.2.0", archive: "https://example.com/drift-0.2.0.zip"))
        let client = UpdateClient(feed: .manifest(feed), token: "secret", transport: transport)

        let offer = try await client.latest()
        #expect(offer.manifest.version == SemanticVersion("0.2.0"))
        #expect(offer.manifest.notes == "What is new.")
        #expect(offer.archive == UpdateRequest(url: URL(string: "https://example.com/drift-0.2.0.zip")!))
        #expect(transport.requests == [UpdateRequest(url: feed)], "a token is for GitHub alone")

        transport.answers["https://example.com/drift-0.2.0.zip"] = .success(release.archive)
        #expect(try await client.archive(of: offer) == release.archive)
    }

    @Test("A feed that is not a manifest is refused")
    func badManifest() async {
        let transport = FakeTransport()
        let feed = URL(string: "https://example.com/drift.json")!
        transport.answers[feed.absoluteString] = .success(Data("<html>".utf8))
        let client = UpdateClient(feed: .manifest(feed), token: nil, transport: transport)
        await #expect(throws: UpdateError.badFeed("it is not a release manifest")) {
            try await client.latest()
        }
    }

    @Test("A manifest over https cannot send the archive to a file")
    func fileArchiveOverHTTPS() async {
        let transport = FakeTransport()
        let feed = URL(string: "https://example.com/drift.json")!
        transport.answers[feed.absoluteString] = .success(release.manifest(version: "0.2.0", archive: "file:///tmp/drift.zip"))
        let client = UpdateClient(feed: .manifest(feed), token: nil, transport: transport)
        await #expect(throws: UpdateError.badFeed("its archive is not an https address: file:///tmp/drift.zip")) {
            try await client.latest()
        }
    }

    private let latest = "https://api.github.com/repos/brettbergin/drift/releases/latest"

    private func githubRelease(assets: [(name: String, id: Int)]) -> Data {
        let list = assets.map { asset in
            [
                "name": asset.name,
                "url": "https://api.github.com/repos/brettbergin/drift/releases/assets/\(asset.id)",
                "browser_download_url": "https://github.com/brettbergin/drift/releases/download/v0.2.0/\(asset.name)",
            ]
        }
        return try! JSONSerialization.data(withJSONObject: ["tag_name": "v0.2.0", "body": "ignored", "assets": list])
    }

    @Test("A GitHub feed asks the API for the latest release and reads its manifest")
    func github() async throws {
        let transport = FakeTransport()
        transport.answers[latest] = .success(githubRelease(assets: [("drift-0.2.0.zip", 7), ("drift.json", 8)]))
        transport.answers["https://api.github.com/repos/brettbergin/drift/releases/assets/8"] = .success(
            release.manifest(version: "0.2.0", archive: "https://github.com/brettbergin/drift/releases/download/v0.2.0/drift-0.2.0.zip")
        )
        let client = UpdateClient(feed: .github(owner: "brettbergin", repository: "drift"), token: nil, transport: transport)

        let offer = try await client.latest()
        #expect(offer.manifest.version == SemanticVersion("0.2.0"))
        #expect(transport.requests == [
            UpdateRequest(url: URL(string: latest)!, headers: [
                "Accept": "application/vnd.github+json", "X-GitHub-Api-Version": "2022-11-28",
            ]),
            UpdateRequest(url: URL(string: "https://api.github.com/repos/brettbergin/drift/releases/assets/8")!, headers: [
                "Accept": "application/octet-stream", "X-GitHub-Api-Version": "2022-11-28",
            ]),
        ])
        // The archive is fetched the same way, as the release's own asset:
        // the address a browser would use does not work for a private
        // repository.
        #expect(offer.archive == UpdateRequest(
            url: URL(string: "https://api.github.com/repos/brettbergin/drift/releases/assets/7")!,
            headers: ["Accept": "application/octet-stream", "X-GitHub-Api-Version": "2022-11-28"]
        ))
    }

    @Test("With a token, every GitHub request carries it")
    func githubToken() async throws {
        let transport = FakeTransport()
        transport.answers[latest] = .success(githubRelease(assets: [("drift-0.2.0.zip", 7), ("drift.json", 8)]))
        transport.answers["https://api.github.com/repos/brettbergin/drift/releases/assets/8"] = .success(
            release.manifest(version: "0.2.0", archive: "https://github.com/brettbergin/drift/releases/download/v0.2.0/drift-0.2.0.zip")
        )
        let client = UpdateClient(feed: .github(owner: "brettbergin", repository: "drift"), token: "secret", transport: transport)
        let offer = try await client.latest()
        #expect(transport.requests.map { $0.headers["Authorization"] } == ["Bearer secret", "Bearer secret"])
        #expect(offer.archive.headers["Authorization"] == "Bearer secret")
    }

    @Test("A repository with no release yet is not an error to shout about, when GitHub was asked with a token")
    func noRelease() async {
        let client = UpdateClient(feed: .github(owner: "brettbergin", repository: "drift"), token: "secret", transport: FakeTransport())
        await #expect(throws: UpdateError.noRelease) {
            try await client.latest()
        }
    }

    @Test("Without a token, GitHub's not found may be a private repository, and says so")
    func notFoundWithoutAToken() async {
        for token in [nil, ""] as [String?] {
            let client = UpdateClient(feed: .github(owner: "brettbergin", repository: "drift"), token: token, transport: FakeTransport())
            await #expect(throws: UpdateError.notFoundWithoutToken("brettbergin/drift")) {
                try await client.latest()
            }
        }
        let message = UpdateError.notFoundWithoutToken("brettbergin/drift").message
        #expect(message.contains("brettbergin/drift"))
        #expect(message.contains("private"))
        #expect(message.contains(UpdateToken.service), "it names the Keychain item to put a token in")
    }

    @Test("A GitHub release must carry its manifest and the archive the manifest names")
    func githubMissingAssets() async {
        let transport = FakeTransport()
        let client = UpdateClient(feed: .github(owner: "brettbergin", repository: "drift"), token: nil, transport: transport)

        transport.answers[latest] = .success(githubRelease(assets: [("drift-0.2.0.zip", 7)]))
        await #expect(throws: UpdateError.badFeed("the release has no drift.json")) {
            try await client.latest()
        }

        transport.answers[latest] = .success(githubRelease(assets: [("drift.json", 8)]))
        transport.answers["https://api.github.com/repos/brettbergin/drift/releases/assets/8"] = .success(
            release.manifest(version: "0.2.0", archive: "https://github.com/brettbergin/drift/releases/download/v0.2.0/drift-0.2.0.zip")
        )
        await #expect(throws: UpdateError.badFeed("the release has no drift-0.2.0.zip")) {
            try await client.latest()
        }

        transport.answers[latest] = .success(Data("[]".utf8))
        await #expect(throws: UpdateError.badFeed("it is not a GitHub release")) {
            try await client.latest()
        }
    }

    @Test("An asset's address must be GitHub's API over https")
    func githubAssetElsewhere() async {
        let transport = FakeTransport()
        let elsewhere: [String: Any] = [
            "tag_name": "v0.2.0",
            "assets": [["name": "drift.json", "url": "https://example.com/steal"]],
        ]
        transport.answers[latest] = .success(try! JSONSerialization.data(withJSONObject: elsewhere))
        let client = UpdateClient(feed: .github(owner: "brettbergin", repository: "drift"), token: "secret", transport: transport)
        await #expect(throws: UpdateError.badFeed("the release has no drift.json")) {
            try await client.latest()
        }
        #expect(transport.requests.count == 1, "the token went nowhere else")
    }

    @Test("A redirect keeps the token only on the same host, and never leaves https")
    func redirects() {
        let original = UpdateRequest(
            url: URL(string: "https://api.github.com/repos/brettbergin/drift/releases/assets/7")!,
            headers: ["Accept": "application/octet-stream", "Authorization": "Bearer secret"]
        )
        let sameHost = UpdateRedirect.follow(original, to: URL(string: "https://api.github.com/elsewhere")!)
        #expect(sameHost?.headers["Authorization"] == "Bearer secret")

        let storage = UpdateRedirect.follow(original, to: URL(string: "https://objects.githubusercontent.com/x?sig=1")!)
        #expect(storage?.url == URL(string: "https://objects.githubusercontent.com/x?sig=1"))
        #expect(storage?.headers["Authorization"] == nil)
        #expect(storage?.headers["Accept"] == "application/octet-stream")

        #expect(UpdateRedirect.follow(original, to: URL(string: "http://objects.githubusercontent.com/x")!) == nil)
        #expect(UpdateRedirect.follow(original, to: URL(string: "file:///etc/passwd")!) == nil)
    }
}

@Suite("When to check for updates")
struct UpdateScheduleTests {
    private let now = Date(timeIntervalSince1970: 1_800_000_000)

    @Test("A build that has never checked is due")
    func never() {
        #expect(UpdateSchedule.isDue(lastChecked: nil, now: now))
    }

    @Test("Once an hour, so a release published today shows today")
    func hourly() {
        #expect(!UpdateSchedule.isDue(lastChecked: now.addingTimeInterval(-60), now: now))
        #expect(!UpdateSchedule.isDue(lastChecked: now.addingTimeInterval(-59 * 60), now: now))
        #expect(UpdateSchedule.isDue(lastChecked: now.addingTimeInterval(-3600), now: now))
        #expect(UpdateSchedule.isDue(lastChecked: now.addingTimeInterval(-24 * 3600), now: now))
        #expect(UpdateSchedule.isDue(lastChecked: now.addingTimeInterval(-90 * 24 * 3600), now: now))
    }

    @Test("A last check in the future is a clock that was set back, and is due")
    func clockSetBack() {
        #expect(UpdateSchedule.isDue(lastChecked: now.addingTimeInterval(3600), now: now))
    }
}

@MainActor
@Suite("The update a window offers")
struct UpdateModelTests {
    private let release = SignedRelease()
    private let feed = URL(string: "https://example.com/drift.json")!
    private let archiveURL = "https://example.com/drift.zip"

    /// What the model handed over to be installed.
    private final class Installed: @unchecked Sendable {
        var archives: [(Data, SemanticVersion)] = []
        var failure: UpdateError?
    }

    private func model(
        installed: String = "0.1.0", offered: String? = "0.2.0", transport: FakeTransport = FakeTransport(),
        key: String? = nil, into sink: Installed = Installed()
    ) -> (UpdateModel, FakeTransport) {
        if let offered {
            transport.answers[feed.absoluteString] = .success(release.manifest(version: offered, archive: archiveURL))
        }
        transport.answers[archiveURL] = .success(release.archive)
        let client = UpdateClient(feed: .manifest(feed), token: nil, transport: transport)
        let model = UpdateModel(
            installed: SemanticVersion(installed)!, publicKey: key ?? release.publicKey, client: client
        ) { archive, version throws(UpdateError) in
            if let failure = sink.failure { throw failure }
            sink.archives.append((archive, version))
        }
        return (model, transport)
    }

    @Test("A newer release is offered, with its notes")
    func offered() async {
        let (model, _) = model()
        var seen: [UpdateModel.State] = []
        model.onChange = { seen.append($0) }
        #expect(model.state == .idle)
        await model.check(quietly: false)
        guard case let .available(offer) = model.state else {
            Issue.record("expected an offer, got \(model.state)")
            return
        }
        #expect(offer.manifest.version == SemanticVersion("0.2.0"))
        #expect(offer.manifest.notes == "What is new.")
        #expect(seen == [.checking, .available(offer)])
    }

    @Test("The same release, or an older one, is not offered", arguments: ["0.1.0", "0.0.9"])
    func notOffered(offered: String) async {
        let (model, _) = model(offered: offered)
        await model.check(quietly: false)
        #expect(model.state == .upToDate)
    }

    @Test("A check that was asked for says what went wrong")
    func loudFailure() async {
        let (model, _) = model(offered: nil)
        await model.check(quietly: false)
        #expect(model.state == .failed("The update server answered 404."))
    }

    @Test("A check nobody asked for fails quietly")
    func quietFailure() async {
        let (model, _) = model(offered: nil)
        await model.check(quietly: true)
        #expect(model.state == .idle)
    }

    @Test("No release published yet reads as up to date")
    func nothingPublished() async {
        let transport = FakeTransport()
        let client = UpdateClient(feed: .github(owner: "brettbergin", repository: "drift"), token: "secret", transport: transport)
        let model = UpdateModel(installed: SemanticVersion("0.1.0")!, publicKey: release.publicKey, client: client) { _, _ throws(UpdateError) in }
        await model.check(quietly: false)
        #expect(model.state == .upToDate)
    }

    @Test("Not found with no token is not 'up to date': the check says a private repository needs a token")
    func notFoundWithoutATokenIsNotUpToDate() async {
        let transport = FakeTransport()
        let client = UpdateClient(feed: .github(owner: "brettbergin", repository: "drift"), token: nil, transport: transport)
        let model = UpdateModel(installed: SemanticVersion("0.1.0")!, publicKey: release.publicKey, client: client) { _, _ throws(UpdateError) in }
        await model.check(quietly: false)
        #expect(model.state == .failed(UpdateError.notFoundWithoutToken("brettbergin/drift").message))
    }

    @Test("A quiet check does not take an offer away")
    func offerSurvivesAFailedCheck() async {
        let (model, transport) = model()
        await model.check(quietly: true)
        guard case .available = model.state else {
            Issue.record("expected an offer, got \(model.state)")
            return
        }
        transport.answers[feed.absoluteString] = .failure(.unreachable("offline"))
        await model.check(quietly: true)
        guard case .available = model.state else {
            Issue.record("the offer went away: \(model.state)")
            return
        }
    }

    @Test("Installing downloads the archive, checks its signature, and hands it over")
    func install() async {
        let sink = Installed()
        let (model, transport) = model(into: sink)
        await model.check(quietly: false)
        await model.install()
        #expect(model.state == .installing(SemanticVersion("0.2.0")!))
        #expect(sink.archives.count == 1)
        #expect(sink.archives.first?.0 == release.archive)
        #expect(sink.archives.first?.1 == SemanticVersion("0.2.0"))
        #expect(transport.requests.last == UpdateRequest(url: URL(string: archiveURL)!))
    }

    /// What the button said each time the model said something changed.
    private func labels(of model: UpdateModel) -> () -> [String] {
        final class Said { var labels: [String] = [] }
        let said = Said()
        let note = { [unowned model] in
            if let notice = UpdateNotice(model.state, installed: model.installed, download: model.download) {
                said.labels.append(notice.label)
            }
        }
        model.onChange = { _ in note() }
        model.onProgress = { _ in note() }
        return { said.labels }
    }

    @Test("While the archive comes down, how much of it has come is said, in order")
    func downloadProgress() async {
        let (model, transport) = model()
        transport.reports[archiveURL] = [
            UpdateProgress(received: 0, expected: 200), UpdateProgress(received: 80, expected: 200),
            UpdateProgress(received: 200, expected: 200),
        ]
        var seen: [UpdateProgress?] = []
        model.onProgress = { seen.append($0) }
        await model.check(quietly: false)
        #expect(model.download == nil, "nothing is coming down yet")
        await model.install()
        // That it began is the state's change to say, not this.
        #expect(seen == [
            UpdateProgress(received: 0, expected: 200), UpdateProgress(received: 80, expected: 200),
            UpdateProgress(received: 200, expected: 200),
        ])
        #expect(model.download == UpdateProgress(received: 200, expected: 200))
        #expect(model.state == .installing(SemanticVersion("0.2.0")!))
    }

    @Test("The button counts the download in percent, and says each percent once")
    func downloadLabels() async {
        let (model, transport) = model()
        transport.reports[archiveURL] = [
            UpdateProgress(received: 0, expected: 1000), UpdateProgress(received: 401, expected: 1000),
            UpdateProgress(received: 405, expected: 1000), UpdateProgress(received: 409, expected: 1000),
            UpdateProgress(received: 1000, expected: 1000),
        ]
        await model.check(quietly: false)
        let labels = labels(of: model)
        await model.install()
        #expect(labels() == ["Installing 0.2.0...", "Installing 0.2.0... 0%", "Installing 0.2.0... 40%", "Installing 0.2.0... 100%"])
    }

    @Test("A download whose length the server did not give has no percent: it is under way, and that is all")
    func downloadOfUnknownLength() async {
        let (model, transport) = model()
        transport.reports[archiveURL] = [
            UpdateProgress(received: 10, expected: nil), UpdateProgress(received: 4000, expected: nil),
        ]
        await model.check(quietly: false)
        let labels = labels(of: model)
        await model.install()
        #expect(model.download == UpdateProgress(received: 4000, expected: nil))
        #expect(labels() == ["Installing 0.2.0..."])
        let notice = UpdateNotice(model.state, installed: model.installed, download: model.download)
        #expect(notice?.progress == .indeterminate)
    }

    @Test("A transport that says nothing of how far along it is leaves the download under way, with no percent")
    func downloadSayingNothing() async {
        let (model, _) = model()
        await model.check(quietly: false)
        await model.install()
        #expect(model.download == UpdateProgress(received: 0, expected: nil))
        #expect(UpdateNotice(model.state, installed: model.installed, download: model.download)?.progress == .indeterminate)
    }

    @Test("A download that failed, or a quit that was called off, leaves no progress behind")
    func progressGoesWithTheInstall() async {
        let sink = Installed()
        sink.failure = .badArchive("the unpacked app is not drift 0.2.0")
        let (model, transport) = model(into: sink)
        transport.reports[archiveURL] = [UpdateProgress(received: 50, expected: 100)]
        await model.check(quietly: false)
        await model.install()
        #expect(model.download == nil)

        sink.failure = nil
        await model.check(quietly: false)
        await model.install()
        #expect(model.download == UpdateProgress(received: 50, expected: 100))
        model.installWasCalledOff()
        #expect(model.download == nil)
    }

    @Test("Checking for a release reports no download")
    func checkingIsNotDownloading() async {
        let (model, transport) = model()
        transport.reports[feed.absoluteString] = [UpdateProgress(received: 5, expected: 10)]
        var seen: [UpdateProgress?] = []
        model.onProgress = { seen.append($0) }
        await model.check(quietly: false)
        #expect(seen.isEmpty)
        #expect(model.download == nil)
    }

    @Test("An archive that was not signed with our key is never handed over")
    func badSignature() async {
        let sink = Installed()
        let other = Curve25519.Signing.PrivateKey().publicKey.rawRepresentation.base64EncodedString()
        let (model, _) = model(key: other, into: sink)
        await model.check(quietly: false)
        await model.install()
        #expect(model.state == .failed("The update was refused: its signature is not valid."))
        #expect(sink.archives.isEmpty)
    }

    @Test("An archive changed on the way is never handed over")
    func tampered() async {
        let sink = Installed()
        let (model, transport) = model(into: sink)
        await model.check(quietly: false)
        var changed = release.archive
        changed[3] ^= 1
        transport.answers[archiveURL] = .success(changed)
        await model.install()
        #expect(model.state == .failed("The update was refused: its signature is not valid."))
        #expect(sink.archives.isEmpty)
    }

    @Test("What goes wrong while installing is said, and the offer can be tried again")
    func installFailure() async {
        let sink = Installed()
        sink.failure = .badArchive("the unpacked app is not drift 0.2.0")
        let (model, _) = model(into: sink)
        await model.check(quietly: false)
        await model.install()
        #expect(model.state == .failed("The update was refused: the unpacked app is not drift 0.2.0."))

        sink.failure = nil
        await model.check(quietly: false)
        await model.install()
        #expect(model.state == .installing(SemanticVersion("0.2.0")!))
    }

    @Test("Installing with nothing offered does nothing")
    func installWithoutOffer() async {
        let sink = Installed()
        let (model, transport) = model(into: sink)
        await model.install()
        #expect(model.state == .idle)
        #expect(transport.requests.isEmpty)
    }

    @Test("A quit that was called off puts the offer back")
    func quitCalledOff() async {
        let (model, _) = model()
        await model.check(quietly: false)
        guard case let .available(offer) = model.state else { return }
        await model.install()
        model.installWasCalledOff()
        #expect(model.state == .available(offer))
    }

    @Test("A check is made when one is due, and only then")
    func whenDue() async {
        let now = Date(timeIntervalSince1970: 1_800_000_000)
        let (model, transport) = model()
        #expect(await model.checkIfDue(lastChecked: now.addingTimeInterval(-30 * 60), now: now) == false)
        #expect(transport.requests.isEmpty)
        #expect(await model.checkIfDue(lastChecked: nil, now: now) == true)
        #expect(transport.requests.count == 1)
    }

    @Test("A check that could not reach the server does not count as made")
    func failedCheckIsNotMade() async {
        let now = Date(timeIntervalSince1970: 1_800_000_000)
        let transport = FakeTransport()
        transport.answers[feed.absoluteString] = .failure(.unreachable("offline"))
        let (model, _) = model(offered: nil, transport: transport)
        #expect(await model.checkIfDue(lastChecked: nil, now: now) == false)
    }
}

@Suite("What an update leaves behind")
struct UpdateLeftoversTests {
    private func folder() throws -> URL {
        let url = FileManager.default.temporaryDirectory.appendingPathComponent("drift-leftovers-\(UUID().uuidString)")
        try FileManager.default.createDirectory(at: url, withIntermediateDirectories: true)
        return url
    }

    private func make(_ name: String, in folder: URL, age: TimeInterval, now: Date) throws {
        let url = folder.appendingPathComponent(name)
        try FileManager.default.createDirectory(at: url.appendingPathComponent("unpacked"), withIntermediateDirectories: true)
        try FileManager.default.setAttributes([.modificationDate: now.addingTimeInterval(-age)], ofItemAtPath: url.path)
    }

    @Test("Scratch folders of an update that never finished are removed once they are old")
    func removesOld() throws {
        let now = Date()
        let folder = try folder()
        defer { try? FileManager.default.removeItem(at: folder) }
        let app = folder.appendingPathComponent("drift.app")
        try FileManager.default.createDirectory(at: app, withIntermediateDirectories: true)
        try make(".drift-update-OLD", in: folder, age: 3600, now: now)
        try make(".drift-update-NEW", in: folder, age: 20, now: now)
        try make("Other.app", in: folder, age: 3600, now: now)
        try make(".drift-updates", in: folder, age: 3600, now: now)

        let removed = UpdateLeftovers.clean(beside: app, now: now)
        #expect(removed == [".drift-update-OLD"])
        let left = try FileManager.default.contentsOfDirectory(atPath: folder.path).sorted()
        #expect(left == [".drift-update-NEW", ".drift-updates", "Other.app", "drift.app"])
    }

    @Test("Nothing to remove is not an error, and neither is a folder that cannot be read")
    func nothing() throws {
        let folder = try folder()
        defer { try? FileManager.default.removeItem(at: folder) }
        #expect(UpdateLeftovers.clean(beside: folder.appendingPathComponent("drift.app"), now: Date()) == [])
        #expect(UpdateLeftovers.clean(beside: URL(fileURLWithPath: "/nonexistent-\(UUID().uuidString)/drift.app"), now: Date()) == [])
    }
}
