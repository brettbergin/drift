import Foundation
import os

/// What drift reports about itself: to the system log, and to standard
/// error for a drift started from a terminal.
///
/// Read the log with `make logs`, or watch it with
///
///     log stream --predicate 'subsystem == "com.brettbergin.drift"'
///
/// Every line is public. The system log hides text it was not told is
/// public: it shows `<private>` in its place, and a search for the text
/// finds nothing, which is one way a line seems never to arrive (M0's
/// did). So nothing from a document, and no document's path, goes in a
/// line; what might hold either goes in a problem's `detail`, which
/// only standard error sees.
public enum DriftLog {
    /// The subsystem of every line: drift's bundle identifier, whichever
    /// of drift's processes wrote it.
    public static let subsystem = "com.brettbergin.drift"

    /// Something went wrong: a file drift could not read or write, a
    /// setting it did not understand, a command the engine refused.
    ///
    /// `category` is the part of drift that says so, in a word
    /// ("session", "keys"). `detail` is added to the line on standard
    /// error and left out of the log.
    public static func problem(_ message: String, detail: String? = nil, category: String) {
        Logger(subsystem: subsystem, category: category).error("\(message, privacy: .public)")
        echo(detail.map { "\(message): \($0)" } ?? message)
    }

    /// Something happened that is worth finding later. This is also how
    /// to watch what drift does while working on it.
    public static func note(_ message: String, category: String) {
        Logger(subsystem: subsystem, category: category).notice("\(message, privacy: .public)")
        echo(message)
    }

    // MARK: Standard error

    private struct Echo: @unchecked Sendable {
        let write: (String) -> Void
    }

    /// Where lines go in place of standard error, for the task that set it.
    @TaskLocal private static var replaced: Echo?

    private static func echo(_ message: String) {
        let line = "drift: \(message)\n"
        if let replaced {
            replaced.write(line)
        } else {
            FileHandle.standardError.write(Data(line.utf8))
        }
    }

    /// Runs `body` with what it would write to standard error handed to
    /// `echo` instead. For tests.
    static func withEcho(_ echo: (String) -> Void, _ body: () -> Void) {
        withoutActuallyEscaping(echo) { echo in
            $replaced.withValue(Echo(write: echo)) { body() }
        }
    }
}

extension EngineError {
    /// What kind of failure this is, in a word that is safe to log: for
    /// a command the engine refused, the engine's own code. The message
    /// beside it is for a person and may quote what the engine was sent.
    public var code: String {
        switch self {
        case .abiMismatch: "abi_mismatch"
        case .unavailable: "unavailable"
        case .command(let code, _): code
        case .malformed: "malformed"
        }
    }
}
