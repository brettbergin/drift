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
    /// The login shell's environment, if it is known: the command is
    /// then run in it through a shell that is not a login shell, which
    /// starts at once.
    private let environment: [String: String]?
    private let process = Process()
    private let lock = NSLock()
    private var started = false
    /// Where what is sent to the command is written, until its input
    /// is closed.
    private var input: FileHandle?
    /// Writes to the input in order, off the main thread: a command
    /// that is not reading may keep a write waiting.
    private let writing = DispatchQueue(label: "drift-task-input")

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
    /// through; by default the user's own. So that the command finds
    /// what it would find in their terminal, it is run either in
    /// `environment`, what their login shell has (see
    /// `ShellEnvironment`), or else through a login shell.
    public init(command: String, folder: String, shell: String? = nil, environment: [String: String]? = nil) {
        self.command = command
        self.folder = folder
        self.shell = shell ?? ProcessInfo.processInfo.environment["SHELL"] ?? "/bin/zsh"
        self.environment = environment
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
        // A login shell, for the user's own PATH, unless that is known
        // already; `sh` has no such thing and does not need it.
        let login = environment == nil && !shell.hasSuffix("/sh")
        process.arguments = (login ? ["-l"] : []) + ["-c", command]
        process.currentDirectoryURL = URL(fileURLWithPath: folder)
        process.standardOutput = pipe
        process.standardError = pipe
        let inputPipe = Pipe()
        process.standardInput = inputPipe
        // Every end of both pipes is closed in any other process this
        // one starts. The command is given its own ends whatever this
        // says; but the engine starts language servers and git with a
        // plain spawn, which hands a child every descriptor not marked,
        // and a child holding the input's writing end means the command
        // never sees its input end, and one holding the output's means
        // drift never sees the command finish.
        for handle in [pipe.fileHandleForReading, pipe.fileHandleForWriting,
                       inputPipe.fileHandleForReading, inputPipe.fileHandleForWriting] {
            _ = fcntl(handle.fileDescriptor, F_SETFD, FD_CLOEXEC)
        }
        // A command that has stopped reading is no reason for drift to
        // be sent SIGPIPE: the write fails, and that is all.
        _ = fcntl(inputPipe.fileHandleForWriting.fileDescriptor, F_SETNOSIGPIPE, 1)
        var environment = self.environment ?? ProcessInfo.processInfo.environment
        // There is no terminal here, but colors are shown (see
        // `TerminalText`): tools that ask are told one that has them,
        // and those that would leave them out of a pipe are asked not
        // to. Cursor moves are left out of what is shown.
        environment["TERM"] = "xterm-256color"
        environment["NO_COLOR"] = nil
        environment["CLICOLOR_FORCE"] = "1"
        environment["FORCE_COLOR"] = "1"
        process.environment = environment

        // Read on a thread of its own until the pipe closes, which is
        // when the command and everything it started have let go of it;
        // or until the command and its group are gone, whoever else
        // still holds the pipe. Something outside the group can: a
        // process another part of drift started in the moment before
        // the pipe's ends were marked, which no system call here can
        // close up, has its own copy for as long as it runs.
        let reading = pipe.fileHandleForReading
        let process = process
        let reader = Thread { [weak self] in
            var joiner = Joiner()
            let descriptor = reading.fileDescriptor
            var buffer = [UInt8](repeating: 0, count: 65536)
            /// Hands over what one read brings; false at the end.
            func readPiece() -> Bool {
                let count = buffer.withUnsafeMutableBytes { read(descriptor, $0.baseAddress, $0.count) }
                if count < 0 { return errno == EINTR || errno == EAGAIN }
                if count == 0 { return false }
                let text = joiner.take(Data(buffer[0..<count]))
                if !text.isEmpty {
                    DispatchQueue.main.async { MainActor.assumeIsolated { onOutput(text) } }
                }
                return true
            }
            /// Whether the command and everything in its group have ended.
            func allGone() -> Bool {
                !process.isRunning && kill(-process.processIdentifier, 0) != 0 && errno == ESRCH
            }
            var waiting = pollfd(fd: descriptor, events: Int16(POLLIN), revents: 0)
            reading: while true {
                let ready = poll(&waiting, 1, 100)
                if ready > 0 {
                    if !readPiece() { break }
                } else if ready == 0, allGone() {
                    // Nobody who could write is left: what is in the
                    // pipe is all there will be.
                    while poll(&waiting, 1, 0) > 0 {
                        if !readPiece() { break reading }
                    }
                    break
                } else if ready < 0, errno != EINTR {
                    break
                }
            }
            let rest = joiner.finish()
            process.waitUntilExit()
            // Nothing is reading what would be sent.
            self?.endInput()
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
        // The command has its own copy of the reading end.
        try? inputPipe.fileHandleForReading.close()
        lock.lock()
        started = true
        input = inputPipe.fileHandleForWriting
        lock.unlock()
        reader.start()
    }

    /// Writes `text` to the command's input. Nothing, once the input
    /// is closed.
    public func send(_ text: String) {
        lock.lock()
        let input = input
        lock.unlock()
        guard let input else { return }
        writing.async {
            try? input.write(contentsOf: Data(text.utf8))
        }
    }

    /// Closes the command's input: what it reads next is the end, once
    /// it has read what was sent before.
    public func endInput() {
        lock.lock()
        let input = input
        self.input = nil
        lock.unlock()
        guard let input else { return }
        writing.async {
            try? input.close()
        }
    }

    /// Interrupts the command, as Control-C in a terminal does: SIGINT,
    /// to the whole group if the shell made one and to the shell.
    public func interrupt() {
        signal(SIGINT)
    }

    private func signal(_ number: Int32) {
        lock.lock()
        let running = started && process.isRunning
        lock.unlock()
        guard running else { return }
        // The group, if the shell made one; the shell, if not.
        if kill(-process.processIdentifier, number) != 0 {
            kill(process.processIdentifier, number)
        }
    }

    /// Ends the command, if it is still running.
    public func stop() {
        lock.lock()
        let started = started
        lock.unlock()
        guard started else { return }
        // The shell and what it started: the whole group, and the shell
        // itself in any case. What it started may outlive the shell.
        let group = process.processIdentifier
        guard process.isRunning || kill(-group, 0) == 0 else { return }
        kill(-group, SIGTERM)
        if process.isRunning { process.terminate() }
        // Whatever in the group has not ended a moment later, because
        // it ignores the signal or was started just as it was sent, is
        // ended outright: Stop means stopped. A group that is gone by
        // then has nothing to kill, and the system does not give its
        // number to another so soon.
        DispatchQueue.global().asyncAfter(deadline: .now() + Self.firmly) {
            kill(-group, SIGKILL)
        }
    }

    /// How long a stopped command has to end before it is killed.
    static let firmly: TimeInterval = 2

    /// `text` without what a terminal would have acted on and not
    /// shown: colors, cursor moves, a window title. A line ending is
    /// one line feed, and a line drawn over itself is a line for each
    /// time it was drawn (see `TerminalText`).
    public static func plain(_ text: String) -> String {
        var reader = TerminalText()
        return reader.take(text).text + reader.finish().text
    }
}
