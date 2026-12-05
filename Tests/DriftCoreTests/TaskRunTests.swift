import Foundation
import Testing
@testable import DriftCore

/// Running one of a project's tasks: a command line, in the project's
/// folder, through a shell, with what it prints handed over as it
/// comes and its exit status at the end.
@Suite("TaskRun")
struct TaskRunTests {
    /// What a run printed and how it ended.
    @MainActor
    private final class Seen {
        var output = ""
        var status: Int32?
    }

    /// Runs `command` in `folder` with a plain shell and waits for it.
    @MainActor
    private func run(_ command: String, in folder: String = NSTemporaryDirectory()) async throws -> (output: String, status: Int32) {
        let seen = Seen()
        let task = TaskRun(command: command, folder: folder, shell: "/bin/sh")
        try task.start(onOutput: { seen.output += $0 }, onExit: { seen.status = $0 })
        for _ in 0..<500 where seen.status == nil {
            try await Task.sleep(for: .milliseconds(10))
        }
        return (seen.output, try #require(seen.status, "the command did not finish in five seconds"))
    }

    @Test("A command's output and its exit status come back")
    @MainActor
    func output() async throws {
        let done = try await run("echo hello; echo again")
        #expect(done.output == "hello\nagain\n")
        #expect(done.status == 0)
    }

    @Test("What it writes to standard error comes back too, and a failure's status")
    @MainActor
    func failure() async throws {
        let done = try await run("echo out; echo oops >&2; exit 3")
        #expect(done.output.contains("out\n"))
        #expect(done.output.contains("oops\n"))
        #expect(done.status == 3)
    }

    @Test("It runs in the folder it was given")
    @MainActor
    func folder() async throws {
        let folder = try ScratchFolder(["marker.txt": ""])
        let done = try await run("ls", in: folder.path)
        #expect(done.output == "marker.txt\n")
    }

    @Test("A command that does not exist is a failure with something to read, not a crash")
    @MainActor
    func noSuchCommand() async throws {
        let done = try await run("no-such-command-anywhere-xyz")
        #expect(done.status != 0)
        #expect(done.output.contains("no-such-command-anywhere-xyz"))
    }

    @Test("A folder that is not there cannot be run in")
    @MainActor
    func noSuchFolder() {
        let task = TaskRun(command: "echo hi", folder: "/no/such/folder/anywhere", shell: "/bin/sh")
        #expect(throws: (any Error).self) {
            try task.start(onOutput: { _ in }, onExit: { _ in })
        }
    }

    @Test("Stopping ends a command that would have gone on")
    @MainActor
    func stopping() async throws {
        let seen = Seen()
        let task = TaskRun(command: "echo started; sleep 30; echo finished", folder: NSTemporaryDirectory(), shell: "/bin/sh")
        try task.start(onOutput: { seen.output += $0 }, onExit: { seen.status = $0 })
        for _ in 0..<300 where !seen.output.contains("started") {
            try await Task.sleep(for: .milliseconds(10))
        }
        task.stop()
        for _ in 0..<300 where seen.status == nil {
            try await Task.sleep(for: .milliseconds(10))
        }
        #expect(seen.status != nil, "it ended")
        #expect(seen.status != 0)
        #expect(!seen.output.contains("finished"))
    }

    @Test("A command is told that colors are welcome, since they are shown")
    @MainActor
    func colorsWelcome() async throws {
        let done = try await run("printf '%s %s %s %s' \"$TERM\" \"${NO_COLOR-unset}\" \"$CLICOLOR_FORCE\" \"$FORCE_COLOR\"")
        #expect(done.output == "xterm-256color unset 1 1")
    }

    /// Starts `command`, and a way to wait until what it has printed
    /// says something.
    @MainActor
    private func start(_ command: String) throws -> (task: TaskRun, seen: Seen) {
        let seen = Seen()
        let task = TaskRun(command: command, folder: NSTemporaryDirectory(), shell: "/bin/sh")
        try task.start(onOutput: { seen.output += $0 }, onExit: { seen.status = $0 })
        return (task, seen)
    }

    @MainActor
    private func wait(for seen: Seen, until done: () -> Bool) async throws {
        for _ in 0..<500 where !done() {
            try await Task.sleep(for: .milliseconds(10))
        }
    }

    @Test("What is sent goes to the command's input, a line at a time as it asks")
    @MainActor
    func input() async throws {
        let (task, seen) = try start("read line; echo \"got $line\"; read again; echo \"and $again\"")
        task.send("one\n")
        try await wait(for: seen) { seen.output.contains("got one") }
        #expect(seen.output == "got one\n")
        #expect(seen.status == nil, "still waiting for its second line")
        task.send("two\n")
        try await wait(for: seen) { seen.status != nil }
        #expect(seen.output == "got one\nand two\n")
        #expect(seen.status == 0)
    }

    @Test("Closing the input ends a command that reads to its end")
    @MainActor
    func endOfInput() async throws {
        let (task, seen) = try start("cat; echo done")
        task.send("a line\n")
        try await wait(for: seen) { seen.output.contains("a line") }
        #expect(seen.status == nil)
        task.endInput()
        try await wait(for: seen) { seen.status != nil }
        #expect(seen.output == "a line\ndone\n")
        #expect(seen.status == 0)
        // Sending after that, or after it has ended, is nothing.
        task.send("more\n")
        task.endInput()
    }

    /// Starts `/bin/sleep 30` the way the engine starts a process: a
    /// plain spawn, which hands the child every descriptor not marked
    /// to be closed. Its process id, to end it with.
    private func spawnSleeper() -> pid_t {
        var pid: pid_t = 0
        let arguments: [UnsafeMutablePointer<CChar>?] = [strdup("/bin/sleep"), strdup("30"), nil]
        defer { arguments.forEach { free($0) } }
        _ = posix_spawn(&pid, "/bin/sleep", nil, nil, arguments, environ)
        return pid
    }

    @Test("Another process started while a command runs does not keep its input open, or its output")
    @MainActor
    func notHeldByOthers() async throws {
        let (task, seen) = try start("cat; echo done")
        task.send("a line\n")
        try await wait(for: seen) { seen.output.contains("a line") }
        // Something else this process starts, as the engine starts a
        // language server or git, while the command is still running.
        let other = spawnSleeper()
        defer {
            kill(other, SIGKILL)
            var status: Int32 = 0
            waitpid(other, &status, 0)
        }
        #expect(other > 0)
        task.endInput()
        try await wait(for: seen) { seen.status != nil }
        #expect(seen.output == "a line\ndone\n", "the command saw its input end")
        #expect(seen.status == 0, "and it ended, with the other still running")
    }

    @Test("An interrupt is what Control-C sends, which a command may catch")
    @MainActor
    func interrupt() async throws {
        let (task, seen) = try start("trap 'echo interrupted; kill $!; exit 7' INT; echo ready; sleep 30 & wait")
        try await wait(for: seen) { seen.output.contains("ready") }
        task.interrupt()
        try await wait(for: seen) { seen.status != nil }
        #expect(seen.output == "ready\ninterrupted\n")
        #expect(seen.status == 7)
    }

    /// Waits for `done` for as long as thirty seconds, returning as
    /// soon as it is.
    @MainActor
    private func waitLong(until done: () -> Bool) async throws {
        let deadline = Date().addingTimeInterval(30)
        while !done(), Date() < deadline {
            try await Task.sleep(for: .milliseconds(10))
        }
    }

    @Test("A command has ended once it and what it started have, though something outside it still holds its output")
    @MainActor
    func heldOutside() async throws {
        // The other process leaves the command's group, as one that
        // another part of drift started, holding the command's output,
        // would be outside it; and it would hold it for half a minute.
        let (_, seen) = try start(
            "perl -e 'use POSIX; setsid(); sleep 30' & echo \"other $!\"; echo done"
        )
        try await waitLong { seen.output.contains("done") }
        let other = try #require(seen.output.split(separator: "\n").first.flatMap { Int32($0.dropFirst(6)) })
        defer { kill(other, SIGKILL) }
        let started = Date()
        try await waitLong { seen.status != nil }
        #expect(seen.status == 0, "it ended, with the other still holding its output")
        #expect(Date().timeIntervalSince(started) < 10)
        #expect(kill(other, 0) == 0, "the other was still there")
    }

    @Test("Stopping ends a command that does not end when it is asked to")
    @MainActor
    func stoppingFirmly() async throws {
        // What it starts ignores the polite signal too, as something
        // that missed it would go on.
        let (task, seen) = try start("trap '' TERM; echo started; sleep 30; echo finished")
        try await waitLong { seen.output.contains("started") }
        task.stop()
        try await waitLong { seen.status != nil }
        #expect(seen.status != nil, "it ended")
        #expect(seen.status != 0)
        #expect(!seen.output.contains("finished"))
    }

    @Test("Output in pieces is put together without breaking a character in two")
    func pieces() {
        var joiner = TaskRun.Joiner()
        let text = "caf\u{e9} \u{1d11e} ok"
        let bytes = Array(text.utf8)
        var whole = ""
        // A byte at a time: the worst a pipe can do.
        for byte in bytes {
            whole += joiner.take(Data([byte]))
        }
        whole += joiner.finish()
        #expect(whole == text)
        // Bytes that are not text at all still come out as something.
        var other = TaskRun.Joiner()
        let odd = other.take(Data([0x61, 0xFF, 0x62])) + other.finish()
        #expect(odd.hasPrefix("a"))
        #expect(odd.hasSuffix("b"))
    }

    @Test("What a terminal would have acted on is taken out: colors, cursor moves, a window title")
    func plain() {
        #expect(TaskRun.plain("\u{1b}[31mred\u{1b}[0m and \u{1b}[1;32mgreen\u{1b}[m") == "red and green")
        #expect(TaskRun.plain("\u{1b}]0;a title\u{07}text") == "text")
        #expect(TaskRun.plain("\u{1b}[2K\u{1b}[1Gline") == "line")
        #expect(TaskRun.plain("one\r\ntwo\r\n") == "one\ntwo\n")
        // A line drawn over itself, as a progress bar does: each state
        // on a line of its own.
        #expect(TaskRun.plain("10%\r50%\r100%\n") == "10%\n50%\n100%\n")
        #expect(TaskRun.plain("plain text, [not] an escape") == "plain text, [not] an escape")
    }
}
