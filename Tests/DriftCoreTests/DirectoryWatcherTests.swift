import Foundation
import Testing
@testable import DriftCore

@Suite("DirectoryWatcher")
struct DirectoryWatcherTests {
    private final class Counter: @unchecked Sendable {
        private let lock = NSLock()
        private var value = 0

        func bump() {
            lock.lock()
            value += 1
            lock.unlock()
        }

        var count: Int {
            lock.lock()
            defer { lock.unlock() }
            return value
        }
    }

    /// Waits up to five seconds for `condition`.
    private func eventually(_ condition: () -> Bool) async throws -> Bool {
        for _ in 0..<100 {
            if condition() { return true }
            try await Task.sleep(for: .milliseconds(50))
        }
        return condition()
    }

    private func scratch() throws -> URL {
        let directory = FileManager.default.temporaryDirectory
            .appendingPathComponent("drift-watch-\(UUID().uuidString)", isDirectory: true)
        try FileManager.default.createDirectory(at: directory.appendingPathComponent("themes"), withIntermediateDirectories: true)
        return directory.resolvingSymlinksInPath()
    }

    @Test("A file saved in a watched folder is noticed, however it is saved")
    func notices() async throws {
        let directory = try scratch()
        defer { try? FileManager.default.removeItem(at: directory) }
        let file = directory.appendingPathComponent("config")
        try Data("one\n".utf8).write(to: file)

        let counter = Counter()
        let watcher = try #require(DirectoryWatcher(directories: [directory], latency: 0.05, queue: DispatchQueue(label: "watch-test")) {
            counter.bump()
        })
        // Let what was written before the watcher started settle.
        try await Task.sleep(for: .milliseconds(400))
        var seen = counter.count

        // Written in place.
        let handle = try FileHandle(forWritingTo: file)
        try handle.seekToEnd()
        try handle.write(contentsOf: Data("two\n".utf8))
        try handle.close()
        #expect(try await eventually { counter.count > seen }, "a write in place")
        try await Task.sleep(for: .milliseconds(200))
        seen = counter.count

        // Replaced by a rename, as most editors save.
        try Data("three\n".utf8).write(to: file, options: .atomic)
        #expect(try await eventually { counter.count > seen }, "an atomic save")
        try await Task.sleep(for: .milliseconds(200))
        seen = counter.count

        // A new file in a folder underneath.
        try Data("background = #000000\n".utf8).write(to: directory.appendingPathComponent("themes/Mine"))
        #expect(try await eventually { counter.count > seen }, "a new file in a subfolder")

        // Stopped, it says nothing more.
        watcher.stop()
        try await Task.sleep(for: .milliseconds(300))
        seen = counter.count
        try Data("four\n".utf8).write(to: file)
        try await Task.sleep(for: .milliseconds(700))
        #expect(counter.count == seen)
    }

    @Test("Letting go of a watcher stops it")
    func deinitStops() async throws {
        let directory = try scratch()
        defer { try? FileManager.default.removeItem(at: directory) }
        let counter = Counter()
        var watcher = DirectoryWatcher(directories: [directory], latency: 0.05, queue: DispatchQueue(label: "watch-test")) {
            counter.bump()
        }
        #expect(watcher != nil)
        try await Task.sleep(for: .milliseconds(300))
        watcher = nil
        try await Task.sleep(for: .milliseconds(200))
        let seen = counter.count
        try Data("x".utf8).write(to: directory.appendingPathComponent("config"))
        try await Task.sleep(for: .milliseconds(700))
        #expect(counter.count == seen)
    }

    @Test("Nothing to watch is no watcher")
    func nothing() {
        #expect(DirectoryWatcher(directories: []) {} == nil)
    }
}
