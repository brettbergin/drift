import CryptoKit
import Foundation

// The parts of self-update that are pure decisions and file moves, so they
// can be tested without a network or a running app. The M0 spike
// (docs/spikes/update.md) wires them into the app and a helper; M2 builds
// the real updater on them.

/// What a release feed says about the newest release.
///
/// ```json
/// { "version": "0.0.2", "archive": "https://.../drift-0.0.2.zip",
///   "signature": "<base64 Ed25519 signature of the archive>", "notes": "..." }
/// ```
public struct UpdateManifest: Equatable, Sendable {
    public let version: SemanticVersion
    /// Where the zipped app is. Always absolute.
    public let archive: URL
    /// Base64 of the Ed25519 signature over the archive's bytes.
    public let signature: String
    public let notes: String

    public enum ParseError: Error, Equatable {
        case malformed
        case badVersion(String)
        case badArchiveURL(String)
    }

    /// Parses a feed. The archive must be an absolute `https` URL; `file`
    /// URLs are accepted only when `allowFileURLs` is set, which is for
    /// tests and never for a shipped feed.
    public static func parse(_ data: Data, allowFileURLs: Bool = false) throws(ParseError) -> UpdateManifest {
        guard let object = (try? JSONSerialization.jsonObject(with: data)) as? [String: Any],
              let versionText = object["version"] as? String,
              let archiveText = object["archive"] as? String,
              let signature = object["signature"] as? String, !signature.isEmpty
        else { throw .malformed }
        guard let version = SemanticVersion(versionText) else { throw .badVersion(versionText) }
        guard let archive = URL(string: archiveText), isAcceptable(archive, allowFileURLs: allowFileURLs) else {
            throw .badArchiveURL(archiveText)
        }
        return UpdateManifest(
            version: version, archive: archive, signature: signature, notes: object["notes"] as? String ?? ""
        )
    }

    private static func isAcceptable(_ archive: URL, allowFileURLs: Bool) -> Bool {
        switch archive.scheme?.lowercased() {
        case "https": !(archive.host ?? "").isEmpty
        case "file": allowFileURLs && archive.path.hasPrefix("/")
        default: false
        }
    }
}

/// What to do about an offered version.
public enum UpdateDecision: Equatable, Sendable {
    case upToDate
    case install(SemanticVersion)
}

public enum UpdatePolicy {
    /// Install only something strictly newer. An equal or older version is
    /// never installed, whoever signed it: a feed must not be able to walk
    /// the app back to a release with known bugs.
    public static func decide(installed: SemanticVersion, offered: SemanticVersion) -> UpdateDecision {
        offered > installed ? .install(offered) : .upToDate
    }
}

public enum UpdateSignature {
    /// Whether `signatureBase64` is a valid Ed25519 signature of `archive`
    /// under `publicKeyBase64` (the raw 32-byte key). False for anything
    /// malformed.
    public static func isValid(archive: Data, signatureBase64: String, publicKeyBase64: String) -> Bool {
        guard let signature = Data(base64Encoded: signatureBase64), signature.count == 64,
              let keyBytes = Data(base64Encoded: publicKeyBase64), keyBytes.count == 32,
              let key = try? Curve25519.Signing.PublicKey(rawRepresentation: keyBytes)
        else { return false }
        return key.isValidSignature(signature, for: archive)
    }
}

/// Replaces an installed app bundle with a staged one, keeping the old one
/// until the new one has proved it starts.
///
/// All three paths must be on one volume, so every step is a rename.
public struct BundleSwap: Equatable, Sendable {
    public let current: URL
    public let staged: URL
    public let backup: URL

    public enum SwapError: Error, Equatable {
        case stagedMissing
        case currentMissing
        case backupInTheWay
        case nothingToRollBackTo
        case moveFailed(String)
    }

    public init(current: URL, staged: URL, backup: URL) {
        self.current = current
        self.staged = staged
        self.backup = backup
    }

    /// Puts `staged` at `current` and the old `current` at `backup`. On
    /// any error `current` is left as it was.
    ///
    /// The two bundles change places in one step, so there is no moment
    /// at which nothing is installed: a crash or a power cut leaves
    /// either the old app there or the new one, whole.
    public func install() throws(SwapError) {
        let files = FileManager.default
        guard files.fileExists(atPath: staged.path) else { throw .stagedMissing }
        guard files.fileExists(atPath: current.path) else { throw .currentMissing }
        guard !files.fileExists(atPath: backup.path) else { throw .backupInTheWay }
        guard renamex_np(staged.path, current.path, UInt32(RENAME_SWAP)) == 0 else {
            let reason = errno
            guard reason == ENOTSUP else { throw .moveFailed(String(cString: strerror(reason))) }
            // A volume that cannot exchange two folders: two renames,
            // with a moment between them.
            try installInTwoSteps()
            return
        }
        // `staged` now holds the old app.
        do {
            try files.moveItem(at: staged, to: backup)
        } catch {
            _ = renamex_np(staged.path, current.path, UInt32(RENAME_SWAP))
            throw .moveFailed(error.localizedDescription)
        }
    }

    private func installInTwoSteps() throws(SwapError) {
        let files = FileManager.default
        do {
            try files.moveItem(at: current, to: backup)
        } catch {
            throw .moveFailed(error.localizedDescription)
        }
        do {
            try files.moveItem(at: staged, to: current)
        } catch {
            // The installed app must never be left missing.
            try? files.moveItem(at: backup, to: current)
            throw .moveFailed(error.localizedDescription)
        }
    }

    /// Undoes `install`: removes the new bundle and puts the backup back.
    public func rollBack() throws(SwapError) {
        let files = FileManager.default
        guard files.fileExists(atPath: backup.path) else { throw .nothingToRollBackTo }
        do {
            if files.fileExists(atPath: current.path) {
                try files.removeItem(at: current)
            }
            try files.moveItem(at: backup, to: current)
        } catch {
            throw .moveFailed(error.localizedDescription)
        }
    }

    /// The new bundle is good: delete the backup.
    public func commit() {
        try? FileManager.default.removeItem(at: backup)
    }
}
