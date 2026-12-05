import Foundation

/// `drift ctl`: runs one command in a running drift and prints its
/// answer.
///
///     drift ctl <command> [<arguments, as a JSON object>]
///     drift ctl app.commands
///     drift ctl doc.new '{"text": "hello"}'
///     drift ctl app.run '{"command": "git.fetch"}'
///
/// What it prints is the command's result, as JSON. Exit status:
///
///      0  the command was run
///      1  drift refused it: the code and the reason are on standard error
///     64  it was not asked properly
///     69  no drift is listening
public enum ControlCommandLine {
    public static let usage = """
    usage: drift ctl <command> [<arguments, as a JSON object>]
           drift ctl app.commands      what drift's menus can do
           drift ctl --socket <path> <command> ...
    """

    /// What `drift ctl` did: what to print, what to complain of, and
    /// the status to exit with.
    public struct Outcome: Equatable, Sendable {
        public var output: String
        public var complaint: String
        public var status: Int32
    }

    private static func wrong(_ complaint: String) -> Outcome {
        Outcome(output: "", complaint: "drift: \(complaint)\n\(usage)\n", status: 64)
    }

    /// Does what `arguments` (the words after `ctl`) ask.
    public static func run(
        _ arguments: [String], environment: [String: String] = ProcessInfo.processInfo.environment
    ) -> Outcome {
        var words = arguments
        var path = Control.socketPath(environment: environment)
        if words.first == "--socket" {
            guard words.count >= 2 else { return wrong("--socket needs a path") }
            path = words[1]
            words.removeFirst(2)
        }
        guard let command = words.first, !command.hasPrefix("-") else {
            return wrong(words.first.map { "unknown option \($0)" } ?? "which command?")
        }
        guard words.count <= 2 else { return wrong("the arguments are one JSON object: quote it") }
        var args = JSONValue.object([:])
        if words.count == 2 {
            guard let read = try? JSONDecoder().decode(JSONValue.self, from: Data(words[1].utf8)), case .object = read else {
                return wrong("the arguments are a JSON object, like '{\"text\": \"hello\"}'")
            }
            args = read
        }
        let answer: JSONValue
        do {
            let client = try ControlClient(path: path)
            // Who is asking: the feature this was run by, if it was
            // run by one, or else the user, by the token drift keeps
            // beside its socket. What comes of saying so is the
            // command's own answer to make clear.
            if let token = Control.token(socket: path, environment: environment), command != "connection.identify" {
                let identify = JSONValue.object([
                    "id": .number(0), "cmd": .string("connection.identify"), "args": .object(["token": .string(token)]),
                ])
                try client.send(try JSONEncoder().encode(identify))
                _ = try client.receive(timeout: 60)
            }
            let request = JSONValue.object(["id": .number(1), "cmd": .string(command), "args": args])
            try client.send(try JSONEncoder().encode(request))
            // A minute, or as long as the command itself was told to
            // wait and a little over.
            let patience = max(60, (args["timeout"]?.number ?? 0) + 5)
            answer = try JSONDecoder().decode(JSONValue.self, from: try client.receive(timeout: patience))
        } catch let error as ControlSocketError {
            return Outcome(output: "", complaint: "drift: \(error): is drift running?\n", status: 69)
        } catch {
            return Outcome(output: "", complaint: "drift: \(error)\n", status: 69)
        }
        guard answer["ok"] == .bool(true) else {
            let code = answer["error"]?["code"]?.string ?? "refused"
            let message = answer["error"]?["message"]?.string ?? "drift did not say why"
            return Outcome(output: "", complaint: "drift: \(code): \(message)\n", status: 1)
        }
        let encoder = JSONEncoder()
        encoder.outputFormatting = [.prettyPrinted, .sortedKeys, .withoutEscapingSlashes]
        let result = answer["result"] ?? .null
        // An answer with nothing in it is not spread over lines.
        if result == .object([:]) { return Outcome(output: "{}\n", complaint: "", status: 0) }
        if result == .array([]) { return Outcome(output: "[]\n", complaint: "", status: 0) }
        let printed = (try? encoder.encode(result)).map { String(decoding: $0, as: UTF8.self) } ?? "null"
        return Outcome(output: printed + "\n", complaint: "", status: 0)
    }
}
