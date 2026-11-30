import Foundation

/// M0 spike instrumentation: lets a test script see what drift's processes
/// are doing (Scripts/spike-listen.swift prints the messages).
///
/// It posts a distributed notification, which a sandboxed extension is
/// allowed to do as long as there is no userInfo. Every local process can
/// hear it, so it stays off unless a spike turns it on, and it is removed
/// when the spikes' code is replaced (M2, M6).
public enum SpikeProbe {
    public static let name = Notification.Name("com.brettbergin.drift.spike")

    /// Off by default. The app turns it on with DRIFT_SPIKE_PROBE=1; the
    /// Quick Look extension only while previewing a spike fixture.
    public nonisolated(unsafe) static var enabled = false

    /// Posts `source message`, for example "ql preview name=a.py".
    public static func emit(_ source: String, _ message: String) {
        guard enabled else { return }
        DistributedNotificationCenter.default().postNotificationName(
            name, object: "\(source) \(message)", userInfo: nil, deliverImmediately: true
        )
    }
}
