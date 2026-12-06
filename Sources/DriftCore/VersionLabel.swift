import Foundation

/// The version a window's status line says is running.
public enum VersionLabel {
    /// "v0.1.15" for a bundle whose info says 0.1.15. Nil when it says
    /// no version that can be read.
    public static func text(bundleInfo: [String: Any]?) -> String? {
        guard let written = bundleInfo?["CFBundleShortVersionString"] as? String,
              let version = SemanticVersion(written) else { return nil }
        return "v\(version)"
    }
}
