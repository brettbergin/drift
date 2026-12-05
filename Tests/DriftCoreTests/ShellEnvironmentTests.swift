import Foundation
import Testing
@testable import DriftCore

/// The environment a person's login shell has, asked for once and kept,
/// so that a task can be run with it without a login shell of its own.
@Suite("Shell environment")
struct ShellEnvironmentTests {
    private let mark = ShellEnvironment.mark

    @Test("The variables are read from between the marks, each up to its first equals sign")
    func reading() {
        let output = "Welcome\n\(mark)PATH=/opt/bin:/usr/bin\0EMPTY=\0SUM=a=b\0MULTI=one\ntwo\0\(mark)\nbye"
        #expect(ShellEnvironment.variables(in: output) == [
            "PATH": "/opt/bin:/usr/bin", "EMPTY": "", "SUM": "a=b", "MULTI": "one\ntwo",
        ])
    }

    @Test("What only one shell has is left out: where it is, how deep, what it ran last")
    func perShell() {
        let output = "\(mark)PATH=/bin\0PWD=/somewhere\0OLDPWD=/before\0SHLVL=2\0_=/usr/bin/env\0\(mark)"
        #expect(ShellEnvironment.variables(in: output) == ["PATH": "/bin"])
    }

    @Test("Output with no marks, or nothing between them, is no answer")
    func noAnswer() {
        #expect(ShellEnvironment.variables(in: "PATH=/bin") == nil)
        #expect(ShellEnvironment.variables(in: "\(mark)\(mark)") == nil)
        #expect(ShellEnvironment.variables(in: "\(mark)PATH=/bin") == nil)
    }

    /// A zsh whose login files are in a folder of the test's own: its
    /// .zprofile, read only by a login shell, exports `value`.
    private func zsh(profile: String) throws -> (folder: ScratchFolder, environment: [String: String]) {
        let folder = try ScratchFolder([".zprofile": profile])
        return (folder, ["ZDOTDIR": folder.path, "HOME": folder.path, "PATH": "/usr/bin:/bin"])
    }

    @Test("A login shell is asked, and answers with what its login files set")
    func asking() throws {
        let (folder, environment) = try zsh(profile: "export DRIFT_FROM_PROFILE='set at login'\nexport PATH=/drift/tools:$PATH\n")
        _ = folder
        let variables = try #require(ShellEnvironment.ask(shell: "/bin/zsh", environment: environment, timeout: 5))
        #expect(variables["DRIFT_FROM_PROFILE"] == "set at login")
        #expect(variables["PATH"]?.hasPrefix("/drift/tools:") == true)
        #expect(variables["PWD"] == nil)
    }

    @Test("A shell that cannot be run, or does not answer in time, gives nothing")
    func noShell() throws {
        #expect(ShellEnvironment.ask(shell: "/nonexistent/shell", timeout: 1) == nil)
        let (folder, environment) = try zsh(profile: "sleep 20\n")
        _ = folder
        let began = Date()
        #expect(ShellEnvironment.ask(shell: "/bin/zsh", environment: environment, timeout: 0.3) == nil)
        #expect(Date().timeIntervalSince(began) < 5)
    }

    @Test("Kept: asked for once however often it is wanted, and nothing until it is known")
    func kept() async throws {
        let asked = Counter()
        let kept = ShellEnvironment.Kept { asked.add(); return ["PATH": "/bin"] }
        #expect(kept.variables == nil, "not asked for yet")
        kept.prepare()
        kept.prepare()
        for _ in 0..<500 where kept.variables == nil {
            try await Task.sleep(for: .milliseconds(10))
        }
        #expect(kept.variables == ["PATH": "/bin"])
        kept.prepare()
        #expect(asked.count == 1)
    }

    @Test("A shell that gave nothing is not asked again and again")
    func keptNothing() async throws {
        let asked = Counter()
        let kept = ShellEnvironment.Kept { asked.add(); return nil }
        kept.prepare()
        for _ in 0..<100 where asked.count == 0 {
            try await Task.sleep(for: .milliseconds(10))
        }
        try await Task.sleep(for: .milliseconds(50))
        kept.prepare()
        try await Task.sleep(for: .milliseconds(50))
        #expect(kept.variables == nil)
        #expect(asked.count == 1)
    }

    @Test("A task given the environment runs in it, through a shell that is not a login shell")
    @MainActor
    func taskRun() async throws {
        let (folder, environment) = try zsh(profile: "echo read the profile\n")
        _ = folder
        var given = environment
        given["DRIFT_KEPT"] = "kept"
        let task = TaskRun(command: "echo \"$DRIFT_KEPT\"", folder: NSTemporaryDirectory(), shell: "/bin/zsh", environment: given)
        var output = ""
        var status: Int32?
        try task.start(onOutput: { output += $0 }, onExit: { status = $0 })
        for _ in 0..<500 where status == nil {
            try await Task.sleep(for: .milliseconds(10))
        }
        #expect(status == 0)
        #expect(output == "kept\n", "and no login files read")
    }
}

/// Counts, from any thread.
private final class Counter: @unchecked Sendable {
    private let lock = NSLock()
    private var value = 0

    var count: Int {
        lock.lock()
        defer { lock.unlock() }
        return value
    }

    func add() {
        lock.lock()
        value += 1
        lock.unlock()
    }
}
