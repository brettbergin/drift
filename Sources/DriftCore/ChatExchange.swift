import Foundation

/// The exact characters attached from one editor view at attachment time.
public struct ChatExcerpt: Equatable {
    public let path: String
    public let first, last: UInt64
    public let text: String
    public var label: String { first == last ? "\(path):\(first)" : "\(path):\(first)-\(last)" }
    public var fields: [String: Any] { ["path": path, "first": first, "last": last, "text": text] }

    private init(path: String, first: UInt64, text: String) {
        self.path = path
        self.first = first
        self.text = text
        last = first + UInt64(text.utf8.filter { $0 == 10 }.count) - (text.utf8.last == 10 ? 1 : 0)
    }

    /// Capture only the requested open document, without moving the user's selection.
    public static func wholeFile(_ document: EditorDocument, in workspace: Workspace, path: String) throws -> ChatExcerpt? {
        let info = try document.info()
        guard let name = info.path.flatMap({ workspace.file(absolute: $0)?.relative }),
              name.utf8.elementsEqual(path.utf8), !info.binary, info.loading == nil, info.loadFailed == nil,
              info.length > 0, info.length <= 65536 else { return nil }
        let text = try document.text(in: TextRange(start: 0, end: info.length))
        guard !text.isEmpty, text.utf8.count <= 65536, !text.utf8.contains(0) else { return nil }
        return ChatExcerpt(path: name, first: 1, text: text)
    }

    public static func capture(_ document: EditorDocument, path: String) throws -> [ChatExcerpt] {
        let cursors = try document.cursors().cursors
        let texts = try document.selectedText()
        guard cursors.count == texts.count else { throw EngineError.unavailable }
        return zip(cursors, texts).compactMap { cursor, text in
            guard !text.isEmpty else { return nil }
            let first = min(cursor.anchor.line, cursor.head.line) + 1
            return ChatExcerpt(path: path, first: first, text: text)
        }
    }
}

/// Bounded automatic context, separate from the helper's saved session log.
public struct ChatHistory {
    public private(set) var turns = [[String: String]]()
    public init() {}

    public mutating func remember(user: String, assistant: String) {
        guard !user.isEmpty, !assistant.isEmpty else { return }
        turns.append(["user": user, "assistant": assistant])
        while turns.count > 6 || turns.flatMap({ $0.values }).reduce(0, { $0 + $1.utf8.count }) > 24576 {
            turns.removeFirst()
        }
    }
}

/// One in-memory exchange with the signed helper. Settings can send a new
/// API key over stdin. Only the helper reads stored keys and chat history.
public final class ChatExchange: @unchecked Sendable {
    private let input = Pipe()
    private let output = Pipe()
    private let process = Process()
    private let queue = DispatchQueue(label: "drift.chat.input")

    public init() {}

    public func start(
        helper: URL, root: String, draft: [String: Any],
        receive: @escaping @MainActor ([String: Any]) -> Void
    ) throws {
        var body = try JSONSerialization.data(withJSONObject: draft)
        body.append(10)
        process.executableURL = helper
        process.currentDirectoryURL = URL(fileURLWithPath: root, isDirectory: true)
        process.standardInput = input
        process.standardOutput = output
        process.standardError = FileHandle.nullDevice
        try process.run()
        write(body)
        DispatchQueue.global(qos: .userInitiated).async { [self] in
            var buffer = Data()
            var terminal = false
            while true {
                let data = output.fileHandleForReading.availableData
                if data.isEmpty { break }
                buffer.append(data)
                while let end = buffer.firstIndex(of: 10) {
                    let line = Data(buffer[..<end])
                    buffer.removeSubrange(...end)
                    guard let value = try? JSONSerialization.jsonObject(with: line) as? [String: Any] else { continue }
                    if value["action"] as? String == "done" || value["proposal"] != nil || (value["choices"] as? [String])?.isEmpty == true || value["log"] != nil || value["suggestions"] != nil || value["models"] != nil || value["edits"] != nil || value["handoff"] != nil || value["error"] != nil || value["event"] as? String == "done" { terminal = true }
                    DispatchQueue.main.async {
                        if let message = try? JSONSerialization.jsonObject(with: line) as? [String: Any] {
                            receive(message)
                        }
                    }
                }
            }
            process.waitUntilExit()
            if !terminal {
                DispatchQueue.main.async { receive(["error": "Chat stopped before the response finished."]) }
            }
        }
    }

    private func write(_ data: Data) {
        queue.async { [self] in
            if process.isRunning { try? input.fileHandleForWriting.write(contentsOf: data) }
        }
    }

    public func approve(_ text: String) {
        guard var data = try? JSONSerialization.data(withJSONObject: ["approve": text]) else { stop(); return }
        data.append(10)
        write(data)
    }

    public func chooseStandard(_ index: Int) { write(Data("{\"choice\":\(index)}\n".utf8)) }
    public func taskDecision(_ action: String) {
        guard ["send","check","run","apply","restore","retire","repair","rerun"].contains(action) else { stop(); return }
        write(Data((action+"\n").utf8))
    }
    public func apply() { write(Data("apply\n".utf8)) }
    public func send() { write(Data("send\n".utf8)) }
    public func stop() { write(Data("stop\n".utf8)) }
}

/// Only the editor holds the document identities and revision snapshot.
/// The helper can propose text but cannot replace a different document.
public struct ChatBuffers {
    private let session: EngineSession
    private struct Version: Codable {
        let path: String
        let binding: [UInt64]
    }
    private let versions: [Version]
    private let prefix: String
    private let canonical: String

    public init(session: EngineSession, root: String, paths: String) throws {
        self.session = session
        // Foundation may shorten /private/var and /private/tmp. Resolve
        // only the workspace root. Never follow aliases under that root.
        guard let resolved = realpath(root, nil) else { throw EngineError.unavailable }
        defer { free(resolved) }
        let base = String(cString: resolved)
        canonical = base + "/"
        prefix = root + "/"
        let files = paths.components(separatedBy: ",").map {
            base + "/" + $0.trimmingCharacters(in: .whitespacesAndNewlines)
        }
        versions = try session.run(.editSnapshot, ["paths": files])
    }

    public func apply(_ edits: [[String: String]]) throws -> [String] {
        struct Batch: Encodable {
            let snapshot: [Version]
            let edits: [[String: String]]
        }
        var names = [String: String]()
        let resolved = try edits.map { edit in
            guard let path = edit["path"] else { throw EngineError.unavailable }
            var change = edit
            let key = path.hasPrefix(prefix) ? canonical + String(path.dropFirst(prefix.count)) : path
            change["path"] = key
            names[key] = path
            return change
        }
        let changed: [String] = try session.run(.editReviewed, Batch(snapshot: versions, edits: resolved))
        return changed.map { names[$0] ?? $0 }
    }
}

/// A proposal identifies one witnessed way. A fresh working tree census
/// must independently reproduce it before opening native approval.
public struct RulePreview: Decodable, Sendable {
    public let capability, place, written: String
    public let blocking, uncertain: [String]

    public func matches(_ census: CapabilitiesConsole.Census) -> Bool {
        census.done && !census.cancelled && !census.truncated && census.problems.isEmpty &&
        census.capabilities.contains { item in
            item.name == capability && item.sanctioned.isEmpty &&
                item.groups.contains { group in group.ways.contains { $0.place == place && $0.sure } }
        }
    }

    public func matches(_ current: CapabilitiesConsole.Proposal) -> Bool {
        current.already == nil && current.problems.isEmpty && current.capability == capability &&
        current.written == written && current.blocking.map(\.fingerprint).sorted() == blocking.sorted() &&
        current.notSure.map(\.fingerprint).sorted() == uncertain.sorted()
    }
}
