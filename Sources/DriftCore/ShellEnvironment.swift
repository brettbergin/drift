import Foundation

/// The environment a person's login shell has: its search path, and
/// whatever else their startup files set.
///
/// A task used to be run through a login shell of its own, so that it
/// found what it would find in a terminal; that is as slow as the
/// person's shell is to log in, every time. Asked for once and kept,
/// the login shell's environment lets a task run through a shell that
/// is not a login shell and still have it.
public enum ShellEnvironment {
    /// What the shell is told to print around its environment, so that
    /// it can be found whatever else its startup files print.
    public static let mark = "__drift_environment__"

    /// Variables a shell sets for itself, which say nothing about the
    /// person: where it is, how deep it is, what it ran last.
    private static let ownVariables: Set<String> = ["PWD", "OLDPWD", "SHLVL", "_"]

    /// The variables in what a shell printed when asked: what is
    /// between the two marks, each `NAME=value` and a NUL after it.
    /// Nil if the marks are not both there, or nothing is between them.
    public static func variables(in output: String) -> [String: String]? {
        let parts = output.components(separatedBy: mark)
        guard parts.count >= 3 else { return nil }
        var variables: [String: String] = [:]
        for entry in parts[1].split(separator: "\0") {
            guard let equals = entry.firstIndex(of: "=") else { continue }
            let name = String(entry[..<equals])
            guard !name.isEmpty, !ownVariables.contains(name) else { continue }
            variables[name] = String(entry[entry.index(after: equals)...])
        }
        return variables.isEmpty ? nil : variables
    }

    /// Asks `shell`, as a login shell started with `environment` (by
    /// default the app's own), for its environment, waiting no longer
    /// than `timeout` seconds. Nil if it cannot be run, does not answer
    /// in time, or prints nothing that is one.
    ///
    /// It waits, so it is for a thread that may: not the main one of
    /// an app that is drawing.
    public static func ask(shell: String? = nil, environment: [String: String]? = nil, timeout: TimeInterval = 5) -> [String: String]? {
        let script = "printf '%s' '\(mark)'; /usr/bin/env -0; printf '%s' '\(mark)'"
        return login(shell: shell, script: script, environment: environment, timeout: timeout).flatMap(variables(in:))
    }

    /// What `shell`, as a login shell, prints running `script`: nil if
    /// it cannot be run or does not finish within `timeout` seconds.
    static func login(shell: String?, script: String, environment: [String: String]?, timeout: TimeInterval) -> String? {
        let shell = shell ?? ProcessInfo.processInfo.environment["SHELL"] ?? "/bin/zsh"
        let process = Process()
        process.executableURL = URL(fileURLWithPath: shell)
        process.arguments = ["-l", "-c", script]
        if let environment { process.environment = environment }
        let output = Pipe()
        process.standardOutput = output
        process.standardError = FileHandle.nullDevice
        process.standardInput = FileHandle.nullDevice
        let finished = DispatchSemaphore(value: 0)
        process.terminationHandler = { _ in finished.signal() }
        // Read as it comes: more than a pipe holds would otherwise keep
        // the shell from finishing.
        let read = DispatchSemaphore(value: 0)
        let printed = Printed()
        let reading = output.fileHandleForReading
        do {
            try process.run()
        } catch {
            return nil
        }
        DispatchQueue.global(qos: .userInitiated).async {
            printed.data = reading.readDataToEndOfFile()
            read.signal()
        }
        guard finished.wait(timeout: .now() + timeout) == .success else {
            process.terminate()
            return nil
        }
        // What the shell started may hold the pipe open after it ends.
        guard read.wait(timeout: .now() + 1) == .success else { return nil }
        return String(decoding: printed.data, as: UTF8.self)
    }

    /// What a shell printed, handed from the thread that read it.
    private final class Printed: @unchecked Sendable {
        var data = Data()
    }

    /// A login shell's environment, asked for once, on a thread of its
    /// own, and kept for the life of the app.
    public final class Kept: @unchecked Sendable {
        private let ask: @Sendable () -> [String: String]?
        private let lock = NSLock()
        private var asked = false
        private var kept: [String: String]?

        /// Kept from what `ask` answers, which may take its time.
        public init(ask: @escaping @Sendable () -> [String: String]?) {
            self.ask = ask
        }

        /// The person's own login shell, asked as it is set up when
        /// first wanted.
        public static let shared = Kept { ShellEnvironment.ask() }

        /// The environment, once it is known. Nil before then, and for
        /// good if the shell gave none.
        public var variables: [String: String]? {
            lock.lock()
            defer { lock.unlock() }
            return kept
        }

        /// Asks for the environment, away from the calling thread, if
        /// it has not been asked for already.
        public func prepare() {
            lock.lock()
            let first = !asked
            asked = true
            lock.unlock()
            guard first else { return }
            DispatchQueue.global(qos: .userInitiated).async { [self] in
                let answer = ask()
                lock.lock()
                kept = answer
                lock.unlock()
            }
        }
    }
}
