import Foundation

/// When drift last asked its feed for a newer release, kept in a file
/// so that a drift started ten times a day asks once.
public struct UpdateRecord: Sendable {
    public let file: URL

    public init(file: URL) {
        self.file = file
    }

    /// The record that goes with a saved session: `updates.json` in the
    /// same folder.
    public init(besideSession session: URL) {
        file = session.deletingLastPathComponent().appendingPathComponent("updates.json")
    }

    /// Nil before the first check, and for a file that cannot be read.
    /// Setting it writes the file; a failure to write is ignored, and
    /// costs one more check.
    public var lastChecked: Date? {
        get {
            guard let data = try? Data(contentsOf: file),
                  let object = (try? JSONSerialization.jsonObject(with: data)) as? [String: Any],
                  let seconds = object["last_checked"] as? Double
            else { return nil }
            return Date(timeIntervalSince1970: seconds)
        }
        nonmutating set {
            guard let newValue,
                  let data = try? JSONSerialization.data(withJSONObject: ["last_checked": newValue.timeIntervalSince1970])
            else { return }
            try? FileManager.default.createDirectory(at: file.deletingLastPathComponent(), withIntermediateDirectories: true)
            try? data.write(to: file, options: .atomic)
        }
    }
}
