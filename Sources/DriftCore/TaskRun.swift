import Foundation

/// One run of one of a project's tasks: a command line, in the
/// project's folder, through a shell.
///
/// What the command prints (standard output and standard error
/// together) is handed over as it comes, and its exit status at the
/// end, both on the main actor.
public final class TaskRun: @unchecked Sendable {
    public let command: String
    public let folder: String
    private let shell: String
    private let process = Process()
    private let lock = NSLock()
    private var started = false

    public enum Failure: Error, Equatable {
        /// The folder to run in is not a folder.
        case noSuchFolder(String)
    }

    /// Puts the pieces a pipe delivers back together as text, without
    /// breaking a character that arrived in two pieces.
    public struct Joiner {
        /// The end of the last piece, if it stopped inside a character.
        private var held = Data()

        public init() {}

        /// The text that `piece` completes, as far as it goes.
        public mutating func take(_ piece: Data) -> String {
            held.append(piece)
            // A character is four bytes at most, so the last three are
            // all that can be the start of one that is not all here.
            for trailing in 0...min(3, held.count) {
                let whole = held.count - trailing
                if let text = String(data: held.prefix(whole), encoding: .utf8) {
                    held = Data(held.suffix(trailing))
                    return text
                }
            }
            // Not text at all: said as best it can be, and not held on to.
            defer { held = Data() }
            return String(decoding: held, as: UTF8.self)
        }

        /// Whatever is left when there are no more pieces.
        public mutating func finish() -> String {
            defer { held = Data() }
            return held.isEmpty ? "" : String(decoding: held, as: UTF8.self)
        }
    }

    /// A run of `command` in `folder`. `shell` is the shell to run it
    /// through; by default the user's own, as a login shell, so that
    /// the command finds what it would find in their terminal.
    public init(command: String, folder: String, shell: String? = nil) {
        self.command = command
        self.folder = folder
        self.shell = shell ?? ProcessInfo.processInfo.environment["SHELL"] ?? "/bin/zsh"
    }

    /// Starts the command.
    public func start(
        onOutput: @escaping @MainActor (String) -> Void, onExit: @escaping @MainActor (Int32) -> Void
    ) throws {
        var isDirectory: ObjCBool = false
        guard FileManager.default.fileExists(atPath: folder, isDirectory: &isDirectory), isDirectory.boolValue else {
            throw Failure.noSuchFolder(folder)
        }
        let pipe = Pipe()
        process.executableURL = URL(fileURLWithPath: shell)
        // A login shell, for the user's own PATH; `sh` has no such thing
        // and does not need it.
        process.arguments = (shell.hasSuffix("/sh") ? [] : ["-l"]) + ["-c", command]
        process.currentDirectoryURL = URL(fileURLWithPath: folder)
        process.standardOutput = pipe
        process.standardError = pipe
        process.standardInput = FileHandle.nullDevice
        var environment = ProcessInfo.processInfo.environment
        // There is no terminal here: tools that ask are told so, and
        // most then leave their colors out.
        environment["TERM"] = "dumb"
        environment["NO_COLOR"] = "1"
        process.environment = environment

        // Read on a thread of its own until the pipe closes, which is
        // when the command and everything it started have let go of it.
        let reading = pipe.fileHandleForReading
        let process = process
        let reader = Thread {
            var joiner = Joiner()
            while true {
                let piece = reading.availableData
                if piece.isEmpty { break }
                let text = joiner.take(piece)
                if !text.isEmpty {
                    DispatchQueue.main.async { MainActor.assumeIsolated { onOutput(text) } }
                }
            }
            let rest = joiner.finish()
            process.waitUntilExit()
            let status = process.terminationReason == .uncaughtSignal ? -process.terminationStatus : process.terminationStatus
            DispatchQueue.main.async {
                MainActor.assumeIsolated {
                    if !rest.isEmpty { onOutput(rest) }
                    onExit(status)
                }
            }
        }
        reader.name = "drift-task"
        try process.run()
        lock.lock()
        started = true
        lock.unlock()
        reader.start()
    }

    /// Ends the command, if it is still running.
    public func stop() {
        lock.lock()
        let running = started && process.isRunning
        lock.unlock()
        guard running else { return }
        // The shell and what it started: the whole group, if the shell
        // made one, and the shell itself in any case.
        kill(-process.processIdentifier, SIGTERM)
        process.terminate()
    }

    /// `text` without what a terminal would have acted on and not
    /// shown: colors, cursor moves, a window title. A line ending is
    /// one line feed, and a line drawn over itself is a line for each
    /// time it was drawn.
    public static func plain(_ text: String) -> String {
        var out = String.UnicodeScalarView()
        var scalars = text.unicodeScalars.makeIterator()
        var held: Unicode.Scalar?
        func next() -> Unicode.Scalar? {
            if let waiting = held {
                held = nil
                return waiting
            }
            return scalars.next()
        }
        while let scalar = next() {
            switch scalar {
            case "\u{1b}":
                guard let kind = next() else { break }
                if kind == "[" {
                    // A control sequence: parameters, then one letter.
                    while let part = next(), !(0x40...0x7E).contains(part.value) {}
                } else if kind == "]" {
                    // An operating system command: to a bell, or to
                    // escape and backslash.
                    while let part = next() {
                        if part == "\u{07}" { break }
                        if part == "\u{1b}" {
                            _ = next()
                            break
                        }
                    }
                }
                // Any other escape is two characters, both gone.
            case "\r":
                // With a line feed, a line ending; alone, the line is
                // about to be drawn again.
                if let following = next() {
                    if following != "\n" { held = following }
                }
                out.append("\n")
            default:
                out.append(scalar)
            }
        }
        return String(out)
    }
}
