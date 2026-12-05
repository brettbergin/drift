import DriftCore
import Foundation
import Testing

/// A large file opens behind its window: the document is there at once
/// with the file's first lines, and the rest arrives when it has been
/// read and is asked after.
@Suite("Loading a large file")
struct DocumentLoadingTests {
    /// A file of numbered lines, `bytes` long or a little more, in a
    /// folder of its own, and its text.
    private func file(bytes: Int) throws -> (path: String, text: String) {
        let directory = FileManager.default.temporaryDirectory
            .appendingPathComponent("drift-loading-\(UUID().uuidString)")
        try FileManager.default.createDirectory(at: directory, withIntermediateDirectories: true)
        var text = ""
        var number = 0
        while text.utf8.count < bytes {
            text += "line \(number) of a file that is read behind its window\n"
            number += 1
        }
        let file = directory.appendingPathComponent("big.txt")
        try Data(text.utf8).write(to: file)
        return (file.path, text)
    }

    private func text(_ document: EditorDocument) throws -> String {
        try document.text(in: TextRange(start: 0, end: UInt64(Int64.max)))
    }

    /// Asks after the load until it is over, for as long as 30 s.
    private func finish(_ document: EditorDocument) throws -> DocumentLoad {
        let started = Date()
        while true {
            let load = try document.loadProgress()
            if !load.loading { return load }
            try #require(Date().timeIntervalSince(started) < 30, "the load did not end")
            Thread.sleep(forTimeInterval: 0.002)
        }
    }

    @Test("A small file opens whole and is not loading")
    func small() throws {
        let (path, whole) = try file(bytes: 2000)
        defer { try? FileManager.default.removeItem(atPath: (path as NSString).deletingLastPathComponent) }
        let document = try EditorDocument.open(path: path, in: EngineSession())
        let info = try document.info()
        #expect(info.loading == nil)
        #expect(info.loadFailed == nil)
        #expect(try text(document) == whole)
        let load = try document.loadProgress()
        #expect(!load.loading)
        #expect(!load.done)
        #expect(try document.insert("x").changed)
    }

    @Test("A file past the limit opens with its first lines, says how much there is to read, and takes no typing")
    func firstLines() throws {
        let (path, whole) = try file(bytes: 2 << 20)
        defer { try? FileManager.default.removeItem(atPath: (path as NSString).deletingLastPathComponent) }
        let document = try EditorDocument.open(path: path, in: EngineSession(), behindFrom: 1024)
        let info = try document.info()
        let loading = try #require(info.loading)
        #expect(loading.total == UInt64(whole.utf8.count))
        #expect(loading.read <= UInt64(whole.utf8.count))
        let shown = try text(document)
        #expect(!shown.isEmpty)
        #expect(shown.utf8.count < whole.utf8.count)
        #expect(whole.hasPrefix(shown))
        #expect(try !document.insert("x").changed)
        #expect(try text(document) == shown)
        #expect(throws: EngineError.self) { try document.save() }
    }

    @Test("Asked after once it is read, the load says it is done and the whole text is there")
    func whole() throws {
        let (path, whole) = try file(bytes: 2 << 20)
        defer { try? FileManager.default.removeItem(atPath: (path as NSString).deletingLastPathComponent) }
        let document = try EditorDocument.open(path: path, in: EngineSession(), behindFrom: 1024)
        try document.setCursor(TextPosition(line: 30, column: 4))
        let load = try finish(document)
        #expect(load.done)
        #expect(load.failed == nil)
        #expect(load.fraction == 1)
        #expect(load.info.loading == nil)
        #expect(load.info.caret == TextPosition(line: 30, column: 4))
        #expect(try text(document) == whole)
        #expect(try document.insert("x").changed)
    }

    @Test("How far a load has got is a fraction of the file")
    func fraction() {
        #expect(LoadCount(read: 0, total: 200).fraction == 0)
        #expect(LoadCount(read: 50, total: 200).fraction == 0.25)
        #expect(LoadCount(read: 300, total: 200).fraction == 1)
        #expect(LoadCount(read: 10, total: 0).fraction == 0)
        #expect(LoadCount(read: 10, total: nil).fraction == 0)
    }
}
