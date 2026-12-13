import Foundation

/// One in-memory exchange with the signed helper. An exchange has no
/// access to editor commands, documents, credentials or persistent history.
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
                    if value["handoff"] != nil || value["error"] != nil || value["event"] as? String == "done" { terminal = true }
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

    public func send() { write(Data("send\n".utf8)) }
    public func stop() { write(Data("stop\n".utf8)) }
}
