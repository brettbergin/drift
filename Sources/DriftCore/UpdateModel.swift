import Foundation

/// What the Update button shows and does: whether a newer release is on
/// offer, and installing it.
///
/// The model decides; it does not unpack or swap anything itself. A
/// verified archive is handed to `install`, which the app gives it.
@MainActor
public final class UpdateModel {
    public enum State: Equatable, Sendable {
        /// Nothing known yet.
        case idle
        /// A check someone asked for is under way.
        case checking
        case upToDate
        case available(UpdateOffer)
        /// The archive is being downloaded, checked, and handed over.
        /// drift quits when that is done.
        case installing(SemanticVersion)
        /// What went wrong, for a person.
        case failed(String)
    }

    public private(set) var state: State = .idle {
        didSet {
            if state != oldValue { onChange?(state) }
        }
    }

    /// Called whenever `state` changes.
    public var onChange: ((State) -> Void)?

    /// How much of the release being installed has come down. Nil
    /// unless one is being installed; of unknown length until the
    /// transport says otherwise.
    public private(set) var download: UpdateProgress?

    /// Called while a release comes down, each time what a person
    /// would see of `download` changes: once a percent, not once a
    /// packet. That an install began or ended is `onChange`'s to say.
    public var onProgress: ((UpdateProgress?) -> Void)?

    public let installed: SemanticVersion
    private let publicKey: String
    private let client: UpdateClient
    private let installer: @Sendable (Data, SemanticVersion) throws(UpdateError) -> Void
    /// The offer being installed, to go back to if the quit is called off.
    private var installing: UpdateOffer?

    /// `install` is given an archive whose signature has been checked and
    /// the version it claims to be. It stages the update and starts the
    /// helper; it runs off the main thread.
    public init(
        installed: SemanticVersion, publicKey: String, client: UpdateClient,
        install: @escaping @Sendable (Data, SemanticVersion) throws(UpdateError) -> Void
    ) {
        self.installed = installed
        self.publicKey = publicKey
        self.client = client
        installer = install
    }

    /// Asks the feed for its newest release. Returns whether the feed
    /// answered.
    ///
    /// A check nobody asked for is quiet: it shows nothing while it runs,
    /// and when it fails it leaves things as they were, an earlier offer
    /// included.
    @discardableResult
    public func check(quietly: Bool) async -> Bool {
        switch state {
        case .checking, .installing: return false
        default: break
        }
        if !quietly { state = .checking }
        do {
            let offer = try await client.latest()
            switch UpdatePolicy.decide(installed: installed, offered: offer.manifest.version) {
            case .install: state = .available(offer)
            case .upToDate: state = .upToDate
            }
            return true
        } catch .noRelease {
            state = .upToDate
            return true
        } catch {
            if quietly {
                DriftLog.problem("the check for an update failed: \(error.message)", category: "update")
            } else {
                state = .failed(error.message)
            }
            return false
        }
    }

    /// Checks quietly if `interval` seconds have passed since `lastChecked`. Returns
    /// whether a check was made and answered, which is when the caller
    /// should record `now` as the last check.
    public func checkIfDue(lastChecked: Date?, now: Date, interval: TimeInterval = UpdateSchedule.interval) async -> Bool {
        guard UpdateSchedule.isDue(lastChecked: lastChecked, now: now, interval: interval) else { return false }
        return await check(quietly: true)
    }

    /// Downloads the release on offer, checks it against the key, and
    /// hands it over. Does nothing unless a release is on offer.
    public func install() async {
        guard case let .available(offer) = state else { return }
        let version = offer.manifest.version
        download = UpdateProgress(received: 0, expected: nil)
        state = .installing(version)
        installing = offer
        do throws(UpdateError) {
            try await fetchAndHandOver(offer)
        } catch {
            installing = nil
            download = nil
            state = .failed(error.message)
        }
    }

    /// Takes what the transport says of the download, and tells
    /// `onProgress` if it shows.
    private func downloaded(_ progress: UpdateProgress) {
        let was = download
        download = progress
        if was?.percent != progress.percent { onProgress?(progress) }
    }

    private func fetchAndHandOver(_ offer: UpdateOffer) async throws(UpdateError) {
        let version = offer.manifest.version
        // What the transport says, off the main thread, is taken here
        // in the order it was said, and all of it before going on.
        let (reports, said) = AsyncStream<UpdateProgress>.makeStream()
        let taken = Task { [weak self] in
            for await report in reports { self?.downloaded(report) }
        }
        let fetched: Result<Data, UpdateError>
        do throws(UpdateError) {
            fetched = .success(try await client.archive(of: offer) { said.yield($0) })
        } catch {
            fetched = .failure(error)
        }
        said.finish()
        await taken.value
        let archive = try fetched.get()
        // Nothing is unpacked before this passes.
        guard UpdateSignature.isValid(archive: archive, signatureBase64: offer.manifest.signature, publicKeyBase64: publicKey) else {
            throw .badSignature
        }
        let installer = installer
        let outcome = await Task.detached { () -> Result<Void, UpdateError> in
            do throws(UpdateError) {
                try installer(archive, version)
                return .success(())
            } catch {
                return .failure(error)
            }
        }.value
        try outcome.get()
    }

    /// The quit that an install ends with did not happen (a window with
    /// unsaved changes, and Cancel). The release is on offer again.
    public func installWasCalledOff() {
        guard case .installing = state, let offer = installing else { return }
        installing = nil
        download = nil
        state = .available(offer)
    }
}
