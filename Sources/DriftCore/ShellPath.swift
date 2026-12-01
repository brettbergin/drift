import Foundation

/// The search path a person's login shell has.
///
/// An app started from the Dock or Finder is given a search path with
/// the system's folders and nothing a person installed. Their tools,
/// language servers among them, are wherever their shell's startup
/// files say; so the shell is asked.
public enum ShellPath {
    /// What the shell is told to print around its path, so that the
    /// path can be found whatever else its startup files print.
    public static let mark = "__drift_path__"

    /// The folders in what a shell printed when asked: what is between
    /// the two marks, with a colon between folders. Nil if the marks
    /// are not both there, or nothing is between them.
    public static func folders(in output: String) -> [String]? {
        let parts = output.components(separatedBy: mark)
        guard parts.count >= 3 else { return nil }
        let folders = parts[1].split(separator: ":").map(String.init).filter { !$0.isEmpty }
        return folders.isEmpty ? nil : folders
    }

    /// Asks `shell`, as a login shell, for its search path, waiting no
    /// longer than `timeout` seconds. Nil if it cannot be run, does
    /// not answer in time, or prints nothing that is a path.
    ///
    /// It waits, so it is for a thread that may: not the main one of
    /// an app that is drawing.
    public static func ask(shell: String? = nil, timeout: TimeInterval = 5) -> [String]? {
        let shell = shell ?? ProcessInfo.processInfo.environment["SHELL"] ?? "/bin/zsh"
        let process = Process()
        process.executableURL = URL(fileURLWithPath: shell)
        process.arguments = ["-l", "-c", "printf '%s' \"\(mark)${PATH}\(mark)\""]
        let output = Pipe()
        process.standardOutput = output
        process.standardError = FileHandle.nullDevice
        process.standardInput = FileHandle.nullDevice
        let finished = DispatchSemaphore(value: 0)
        process.terminationHandler = { _ in finished.signal() }
        do {
            try process.run()
        } catch {
            return nil
        }
        guard finished.wait(timeout: .now() + timeout) == .success else {
            process.terminate()
            return nil
        }
        let printed = output.fileHandleForReading.readDataToEndOfFile()
        return folders(in: String(decoding: printed, as: UTF8.self))
    }
}
