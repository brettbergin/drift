import CoreServices
import Foundation

/// Which folders to watch so that a change to the Ghostty configuration
/// is noticed when it is saved.
public enum GhosttyConfigWatch {
    /// The folders of the entry files (whether or not they exist yet, so
    /// that making one is noticed) and of every file that was read,
    /// leaving out any folder inside another one listed, and the themes
    /// Ghostty ships, which only change when Ghostty is updated.
    ///
    /// `files` is `GhosttyAppearance.Resolution.files`. Watching is of a
    /// folder and everything under it, which is why a folder inside
    /// another is left out.
    public static func directories(for location: GhosttyConfigLocation, files: [String]) -> [URL] {
        let candidates = location.entryFiles.map { $0.deletingLastPathComponent() }
            + files.map { URL(fileURLWithPath: $0).deletingLastPathComponent() }
        let bundled = location.bundledThemesDirectory?.standardizedFileURL.path
        var kept: [URL] = []
        for candidate in candidates.map(\.standardizedFileURL) {
            let path = candidate.path
            if let bundled, isInside(path, bundled) { continue }
            if kept.contains(where: { isInside(path, $0.path) }) { continue }
            kept.removeAll { isInside($0.path, path) }
            kept.append(candidate)
        }
        return kept
    }

    /// Whether `path` is `directory` or something under it.
    private static func isInside(_ path: String, _ directory: String) -> Bool {
        path == directory || path.hasPrefix(directory.hasSuffix("/") ? directory : directory + "/")
    }
}

/// Watches folders, and everything under them, and says when anything in
/// them changed: a file written in place, replaced by a rename (how most
/// editors save), made, or removed.
///
/// It says only that something changed, not what; several changes close
/// together are one call. It watches until `stop()` or until it is let
/// go of.
public final class DirectoryWatcher: @unchecked Sendable {
    /// What the event stream holds on to. It outlives the watcher for as
    /// long as the stream has a call in flight, so a call that arrives
    /// late finds this and not a watcher that is gone.
    private final class Handler: @unchecked Sendable {
        private let lock = NSLock()
        private var stopped = false
        private let onChange: @Sendable () -> Void

        init(onChange: @escaping @Sendable () -> Void) {
            self.onChange = onChange
        }

        func stop() {
            lock.lock()
            stopped = true
            lock.unlock()
        }

        func changed() {
            lock.lock()
            let isStopped = stopped
            lock.unlock()
            if !isStopped { onChange() }
        }
    }

    private let handler: Handler
    private let lock = NSLock()
    private var stream: FSEventStreamRef?

    /// Starts watching `directories`. `onChange` is called on `queue`, at
    /// most once every `latency` seconds. Nil if there is nothing to
    /// watch or the system will not watch it.
    public init?(
        directories: [URL], latency: TimeInterval = 0.25, queue: DispatchQueue = .main,
        onChange: @escaping @Sendable () -> Void
    ) {
        handler = Handler(onChange: onChange)
        guard !directories.isEmpty else { return nil }
        var context = FSEventStreamContext(
            version: 0,
            info: Unmanaged.passUnretained(handler).toOpaque(),
            retain: { info in
                guard let info else { return nil }
                _ = Unmanaged<Handler>.fromOpaque(info).retain()
                return info
            },
            release: { info in
                guard let info else { return }
                Unmanaged<Handler>.fromOpaque(info).release()
            },
            copyDescription: nil
        )
        let flags = kFSEventStreamCreateFlagFileEvents | kFSEventStreamCreateFlagNoDefer
        guard let stream = FSEventStreamCreate(
            nil,
            { _, info, _, _, _, _ in
                guard let info else { return }
                Unmanaged<Handler>.fromOpaque(info).takeUnretainedValue().changed()
            },
            &context,
            directories.map(\.path) as CFArray,
            FSEventStreamEventId(kFSEventStreamEventIdSinceNow),
            latency,
            FSEventStreamCreateFlags(flags)
        ) else { return nil }
        FSEventStreamSetDispatchQueue(stream, queue)
        guard FSEventStreamStart(stream) else {
            FSEventStreamInvalidate(stream)
            FSEventStreamRelease(stream)
            return nil
        }
        self.stream = stream
    }

    deinit {
        stop()
    }

    /// Stops watching. `onChange` is not called again.
    public func stop() {
        handler.stop()
        lock.lock()
        defer { lock.unlock() }
        guard let stream else { return }
        FSEventStreamStop(stream)
        FSEventStreamInvalidate(stream)
        FSEventStreamRelease(stream)
        self.stream = nil
    }
}
