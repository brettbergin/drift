import Foundation
import Testing
@testable import DriftCore

/// A repository for one test, made with git itself and none of this
/// Mac's own git settings, in a folder of its own beside whatever else
/// the test makes. Gone when this is.
final class GitFixture {
    let top: URL

    /// What every git run for a fixture is told: a person's own
    /// settings, hooks, and signing key have no say, and the same steps
    /// make the same commits.
    var environment: [String: String] {
        let home = top.appendingPathComponent("home").path
        return [
            "HOME": home, "XDG_CONFIG_HOME": home,
            "GIT_CONFIG_NOSYSTEM": "1", "GIT_CONFIG_GLOBAL": "/dev/null",
            "GIT_AUTHOR_NAME": "Ada", "GIT_AUTHOR_EMAIL": "ada@example.com",
            "GIT_COMMITTER_NAME": "Ada", "GIT_COMMITTER_EMAIL": "ada@example.com",
            "GIT_AUTHOR_DATE": "2026-01-02T03:04:05+00:00", "GIT_COMMITTER_DATE": "2026-01-02T03:04:05+00:00",
            "GIT_TERMINAL_PROMPT": "0",
        ]
    }

    static let twenty = (1...20).map { "line \($0)\n" }.joined()

    /// `twenty` with its line `number` (from 1) made `to`.
    static func twenty(line number: Int, as to: String) -> String {
        twenty.split(separator: "\n").enumerated()
            .map { ($0.offset + 1 == number ? to : String($0.element)) + "\n" }.joined()
    }

    /// A repository on `main` with one commit: `f.txt` of twenty lines,
    /// and `other.txt`. With `repository` false, a folder that is none.
    init(repository: Bool = true) throws {
        let made = FileManager.default.temporaryDirectory.appendingPathComponent("drift-git-\(UUID().uuidString)")
        for folder in ["repo", "home"] {
            try FileManager.default.createDirectory(at: made.appendingPathComponent(folder), withIntermediateDirectories: true)
        }
        guard let real = realpath(made.path, nil) else { throw CocoaError(.fileNoSuchFile) }
        defer { free(real) }
        top = URL(fileURLWithPath: String(cString: real))
        guard repository else { return }
        try git("init", "-q", "-b", "main")
        try write("f.txt", Self.twenty)
        try write("other.txt", "other\n")
        try commit("first")
    }

    var root: String { top.appendingPathComponent("repo").path }

    func path(_ file: String) -> String { root + "/" + file }

    struct Refused: Error, CustomStringConvertible {
        var description: String
    }

    /// Runs git itself, in the repository or in `folder`, and gives
    /// back what it printed.
    @discardableResult
    func git(_ arguments: String..., in folder: String? = nil) throws -> String {
        let process = Process()
        process.executableURL = URL(fileURLWithPath: "/usr/bin/env")
        process.arguments = ["git"] + arguments
        process.currentDirectoryURL = URL(fileURLWithPath: folder ?? root)
        process.environment = ProcessInfo.processInfo.environment.merging(environment) { _, ours in ours }
        let (printed, complaint) = (Pipe(), Pipe())
        process.standardOutput = printed
        process.standardError = complaint
        try process.run()
        let said = printed.fileHandleForReading.readDataToEndOfFile()
        let complained = complaint.fileHandleForReading.readDataToEndOfFile()
        process.waitUntilExit()
        guard process.terminationStatus == 0 else {
            throw Refused(description: "git \(arguments.joined(separator: " ")): \(String(decoding: complained, as: UTF8.self))")
        }
        return String(decoding: said, as: UTF8.self)
    }

    func write(_ file: String, _ text: String) throws {
        let url = URL(fileURLWithPath: path(file))
        try FileManager.default.createDirectory(at: url.deletingLastPathComponent(), withIntermediateDirectories: true)
        try Data(text.utf8).write(to: url)
    }

    func read(_ file: String) throws -> String {
        try String(contentsOfFile: path(file), encoding: .utf8)
    }

    @discardableResult
    func commit(_ message: String) throws -> String {
        try git("add", "-A")
        try git("commit", "-q", "-m", message)
        return try head()
    }

    func head() throws -> String {
        try git("rev-parse", "HEAD").trimmingCharacters(in: .whitespacesAndNewlines)
    }

    /// What git's own short status says, a file to a line.
    func short() throws -> [String] {
        try git("status", "--porcelain=v1", "--untracked-files=all").split(separator: "\n").map(String.init)
    }

    /// A session told to run git as the fixture does, with the
    /// repository (or `folder`) open.
    func session(on folder: String? = nil) throws -> (EngineSession, Workspace) {
        let session = try EngineSession()
        try session.git.configure(environment: environment)
        return (session, try Workspace.open(path: folder ?? root, in: session))
    }

    deinit {
        try? FileManager.default.removeItem(at: top)
    }
}

/// git as the shell sees it: asked without waiting, answered later, and
/// asked about first when something would be lost.
@Suite("Git")
struct GitTests {
    /// What a test made, kept until it is over.
    private final class Kept {
        var things: [AnyObject] = []
    }

    private let kept = Kept()

    /// A repository with a session on it.
    private func opened(_ fixture: GitFixture? = nil) throws -> (GitFixture, Git, Workspace) {
        let fixture = try fixture ?? GitFixture()
        let (session, workspace) = try fixture.session()
        kept.things += [fixture, session, workspace]
        return (fixture, session.git, workspace)
    }

    /// Asks, waits for the answer, and gives it back.
    private func answered<T>(
        _ git: Git, _ ask: (@escaping (Result<T, Git.Failure>) -> Void) throws -> Git.RequestID
    ) throws -> Result<T, Git.Failure> {
        var got: Result<T, Git.Failure>?
        let request = try ask { got = $0 }
        try git.wait(for: request, timeout: 30)
        return try #require(got, "the request was never answered")
    }

    private func changedInTwoPlaces(_ fixture: GitFixture) throws {
        let text = GitFixture.twenty(line: 2, as: "line two").replacingOccurrences(of: "line 18\n", with: "line eighteen\n")
        try fixture.write("f.txt", text)
    }

    // MARK: What has changed

    @Test("Status says where the checkout is and what has changed")
    func status() throws {
        let (fixture, git, workspace) = try opened()
        try fixture.write("f.txt", GitFixture.twenty(line: 2, as: "line two"))
        try fixture.write("new.txt", "new\n")
        try fixture.write("other.txt", "other, staged\n")
        try fixture.git("add", "other.txt")
        let status = try answered(git) { try git.status(of: workspace, then: $0) }.get()
        #expect(status.repository)
        #expect(status.root == fixture.root)
        #expect(status.head == Git.Head(commit: try fixture.head(), branch: "main", upstream: nil, ahead: 0, behind: 0))
        #expect(status.entries.sorted { $0.path < $1.path } == [
            Git.Entry(path: "f.txt", from: nil, index: .none, worktree: .modified, conflicted: false),
            Git.Entry(path: "new.txt", from: nil, index: .untracked, worktree: .untracked, conflicted: false),
            Git.Entry(path: "other.txt", from: nil, index: .modified, worktree: .none, conflicted: false),
        ])
    }

    @Test("A folder in no repository is said to be, and is not a failure")
    func noRepository() throws {
        let (_, git, workspace) = try opened(try GitFixture(repository: false))
        let status = try answered(git) { try git.status(of: workspace, then: $0) }.get()
        #expect(!status.repository)
        #expect(status.entries.isEmpty)
        let branches = try answered(git) { try git.branches(in: workspace, then: $0) }
        #expect(branches == .failure(Git.Failure(code: "not_a_repository", message: "\(workspace.root) is not in a git repository")))
    }

    @Test("With no git to run, an answer says so; and what git refuses comes back in its own words")
    func failures() throws {
        let (_, git, workspace) = try opened()
        let refused = try answered(git) { try git.switchTo("no-such-branch", in: workspace, then: $0) }
        guard case let .failure(why) = refused else {
            Issue.record("switching to a branch that is not there was not refused")
            return
        }
        #expect(why.code == "git_failed")
        #expect(why.message.contains("no-such-branch"))
        try git.configure(program: "/nonexistent/folder/git")
        let none = try answered(git) { try git.status(of: workspace, then: $0) }
        #expect(none == .failure(Git.Failure(code: "no_git", message: "git is not installed, or was not found")))
    }

    @Test("Asked anything after its engine has gone, git says the engine is not there")
    func afterTheEngine() throws {
        var session: EngineSession? = try EngineSession()
        let git = try #require(session?.git)
        session = nil
        #expect(throws: EngineError.unavailable) { try git.pump() }
        #expect(throws: EngineError.unavailable) { try git.configure(program: "git") }
    }

    // MARK: Staging and committing

    @Test("Files are staged and unstaged, and whoever observes is told the repository changed")
    func staging() throws {
        let (fixture, git, workspace) = try opened()
        try fixture.write("f.txt", GitFixture.twenty(line: 2, as: "line two"))
        try fixture.write("new.txt", "new\n")
        var told: [Git.Event] = []
        let watching = git.observe { told.append(contentsOf: $0) }
        defer { git.stopObserving(watching) }
        try answered(git) { try git.stage(["f.txt", "new.txt"], in: workspace, then: $0) }.get()
        #expect(try fixture.short() == ["M  f.txt", "A  new.txt"])
        #expect(told == [.changed(workspace: workspace.id)])
        try answered(git) { try git.unstage(["new.txt"], in: workspace, then: $0) }.get()
        #expect(try fixture.short() == ["M  f.txt", "?? new.txt"])
        try answered(git) { try git.unstageAll(in: workspace, then: $0) }.get()
        #expect(try fixture.short() == [" M f.txt", "?? new.txt"])
        try answered(git) { try git.stageAll(in: workspace, then: $0) }.get()
        #expect(try fixture.short() == ["M  f.txt", "A  new.txt"])
        // Looking is not told as a change.
        told = []
        _ = try answered(git) { try git.status(of: workspace, then: $0) }.get()
        #expect(told.isEmpty)
        // And an observer that has stopped is told nothing.
        git.stopObserving(watching)
        try answered(git) { try git.unstageAll(in: workspace, then: $0) }.get()
        #expect(told.isEmpty)
    }

    @Test("The changes to a file come as hunks of lines")
    func diff() throws {
        let (fixture, git, workspace) = try opened()
        try changedInTwoPlaces(fixture)
        let diff = try answered(git) { try git.diff(of: "f.txt", staged: false, in: workspace, then: $0) }.get()
        #expect(diff.path == "f.txt")
        #expect(!diff.binary && !diff.untracked)
        #expect(diff.hunks.count == 2)
        let first = try #require(diff.hunks.first)
        let counts: [Int] = [first.oldStart, first.oldCount, first.newStart, first.newCount]
        #expect(counts == [1, 5, 1, 5])
        #expect(Array(first.lines.prefix(3)) == [
            Git.Line(kind: .context, text: "line 1", noNewline: false),
            // What changed inside the line is marked, in bytes of its
            // text.
            Git.Line(kind: .removed, text: "line 2", noNewline: false, within: [5..<6]),
            Git.Line(kind: .added, text: "line two", noNewline: false, within: [5..<8]),
        ])
        let staged = try answered(git) { try git.diff(of: "f.txt", staged: true, in: workspace, then: $0) }.get()
        #expect(staged.hunks.isEmpty)
    }

    @Test("A hunk, and some of its lines, are staged and unstaged by number")
    func hunks() throws {
        let (fixture, git, workspace) = try opened()
        try changedInTwoPlaces(fixture)
        let onlySecond = GitFixture.twenty.replacingOccurrences(of: "line 18\n", with: "line eighteen\n")
        try answered(git) { try git.stageHunk(1, of: "f.txt", in: workspace, then: $0) }.get()
        #expect(try fixture.git("show", ":f.txt") == onlySecond)
        try answered(git) { try git.unstageHunk(0, of: "f.txt", in: workspace, then: $0) }.get()
        #expect(try fixture.git("show", ":f.txt") == GitFixture.twenty)
        // Of the first hunk (` 1`, `-2`, `+two`, ...), the removal alone.
        try answered(git) { try git.stageLines([1], ofHunk: 0, of: "f.txt", in: workspace, then: $0) }.get()
        #expect(try fixture.git("show", ":f.txt") == GitFixture.twenty.replacingOccurrences(of: "line 2\n", with: ""))
        try answered(git) { try git.unstageLines([1], ofHunk: 0, of: "f.txt", in: workspace, then: $0) }.get()
        #expect(try fixture.git("show", ":f.txt") == GitFixture.twenty)
        let refused = try answered(git) { try git.stageHunk(9, of: "f.txt", in: workspace, then: $0) }
        guard case let .failure(why) = refused else {
            Issue.record("a hunk that is not there was staged")
            return
        }
        #expect(why == Git.Failure(code: "refused", message: "there is no such change to stage"))
    }

    @Test("A commit is made of what is staged, and comes back as itself")
    func commit() throws {
        let (fixture, git, workspace) = try opened()
        try changedInTwoPlaces(fixture)
        let before = try fixture.head()
        // Asked one after the other with no waiting between: done in
        // the order asked.
        try git.stage(["f.txt"], in: workspace) { _ in }
        let made = try answered(git) { try git.commit("Say two in words\n", amend: false, in: workspace, then: $0) }.get()
        #expect(made.id == (try fixture.head()))
        #expect(made.subject == "Say two in words")
        #expect(made.parents == [before])
        #expect(made.author == "Ada")
        #expect(made.time == 1_767_323_045)
        #expect(try fixture.short().isEmpty)
        try fixture.write("other.txt", "other, forgotten\n")
        try git.stageAll(in: workspace) { _ in }
        let amended = try answered(git) { try git.commit("Say two, and more", amend: true, in: workspace, then: $0) }.get()
        #expect(amended.id == (try fixture.head()))
        #expect(amended.parents == [before], "in place of the last, not after it")
    }

    // MARK: What cannot be undone

    @Test("Discarding asks first, saying what goes, and is done once it has been agreed to")
    func discarding() throws {
        let (fixture, git, workspace) = try opened()
        try changedInTwoPlaces(fixture)
        try fixture.write("new.txt", "new\n")
        let first = try answered(git) { try git.discard(["f.txt", "new.txt"], in: workspace, confirmed: false, then: $0) }.get()
        guard case let .ask(question) = first else {
            Issue.record("discarding did not ask first")
            return
        }
        #expect(question.message == "Discard the changes to 2 files?")
        #expect(question.detail.contains("new.txt") && question.detail.contains("cannot be undone"))
        #expect(try fixture.short() == [" M f.txt", "?? new.txt"], "asked, nothing has gone")
        let then = try answered(git) { try git.discard(["f.txt", "new.txt"], in: workspace, confirmed: true, then: $0) }.get()
        #expect(then == .done)
        #expect(try fixture.short().isEmpty)
        // One hunk.
        try changedInTwoPlaces(fixture)
        let hunk = try answered(git) { try git.discardHunk(0, of: "f.txt", in: workspace, confirmed: false, then: $0) }.get()
        #expect(hunk == .ask(Git.Question(
            message: "Discard this change to f.txt?", detail: "Its lines go back to what is staged. This cannot be undone."
        )))
        #expect(try answered(git) { try git.discardHunk(0, of: "f.txt", in: workspace, confirmed: true, then: $0) }.get() == .done)
        #expect(try fixture.read("f.txt") == GitFixture.twenty.replacingOccurrences(of: "line 18\n", with: "line eighteen\n"))
    }

    @Test("A branch is deleted at once if nothing would be lost, and asked about if commits would be")
    func deletingABranch() throws {
        let (fixture, git, workspace) = try opened()
        try fixture.git("branch", "merged")
        try fixture.git("switch", "-q", "-c", "side")
        try fixture.write("other.txt", "one more\n")
        try fixture.commit("one")
        try fixture.git("switch", "-q", "main")
        #expect(try answered(git) { try git.deleteBranch("merged", in: workspace, confirmed: false, then: $0) }.get() == .done)
        let asked = try answered(git) { try git.deleteBranch("side", in: workspace, confirmed: false, then: $0) }.get()
        #expect(asked == .ask(Git.Question(
            message: "Delete the branch side?",
            detail: "1 commit is on no other branch and would be lost. This cannot be undone."
        )))
        #expect(try fixture.git("branch", "--list").contains("side"))
        #expect(try answered(git) { try git.deleteBranch("side", in: workspace, confirmed: true, then: $0) }.get() == .done)
        #expect(!(try fixture.git("branch", "--list").contains("side")))
    }

    @Test("Stashes are made, listed, brought back, and dropped only once that has been agreed to")
    func stashes() throws {
        let (fixture, git, workspace) = try opened()
        try changedInTwoPlaces(fixture)
        #expect(try answered(git) { try git.stash(message: "half an idea", untracked: false, in: workspace, then: $0) }.get())
        #expect(try fixture.read("f.txt") == GitFixture.twenty)
        #expect(try answered(git) { try git.stash(message: nil, untracked: false, in: workspace, then: $0) }.get() == false)
        let listed = try answered(git) { try git.stashes(in: workspace, then: $0) }.get()
        #expect(listed.map(\.name) == ["stash@{0}"])
        #expect(listed.first?.index == 0)
        #expect(listed.first?.message.hasSuffix("half an idea") == true)
        try answered(git) { try git.applyStash(0, in: workspace, then: $0) }.get()
        #expect(try fixture.read("f.txt") != GitFixture.twenty)
        let asked = try answered(git) { try git.dropStash(0, in: workspace, confirmed: false, then: $0) }.get()
        guard case let .ask(question) = asked else {
            Issue.record("dropping a stash did not ask first")
            return
        }
        #expect(question.message.hasPrefix("Drop stash@{0}"))
        #expect(try fixture.git("stash", "list") != "")
        #expect(try answered(git) { try git.dropStash(0, in: workspace, confirmed: true, then: $0) }.get() == .done)
        #expect(try fixture.git("stash", "list") == "")
        // Popped: back, and let go.
        _ = try answered(git) { try git.stash(message: nil, untracked: true, in: workspace, then: $0) }.get()
        try answered(git) { try git.popStash(0, in: workspace, then: $0) }.get()
        #expect(try fixture.read("f.txt") != GitFixture.twenty)
        #expect(try fixture.git("stash", "list") == "")
    }

    @Test("A push that overwrites asks first; one that only adds is made")
    func pushing() throws {
        let (fixture, git, workspace) = try opened()
        let origin = fixture.top.appendingPathComponent("origin.git").path
        try fixture.git("init", "-q", "--bare", "-b", "main", origin)
        try fixture.git("remote", "add", "origin", origin)
        // Nothing is followed yet.
        #expect(try answered(git) { try git.push(in: workspace, setUpstream: true, then: $0) }.get() == .done)
        func there() throws -> String {
            try fixture.git("rev-parse", "main", in: origin).trimmingCharacters(in: .whitespacesAndNewlines)
        }
        #expect(try there() == (try fixture.head()))
        try fixture.write("other.txt", "second\n")
        try fixture.commit("second")
        #expect(try answered(git) { try git.push(in: workspace, then: $0) }.get() == .done)
        // The last commit is replaced here: only overwriting gets it there.
        try fixture.write("other.txt", "second, said better\n")
        try fixture.git("add", "-A")
        try fixture.git("commit", "-q", "--amend", "-m", "second, said better")
        let was = try there()
        let asked = try answered(git) { try git.push(in: workspace, force: true, then: $0) }.get()
        guard case let .ask(question) = asked else {
            Issue.record("a push that overwrites did not ask first")
            return
        }
        #expect(question.message == "Overwrite origin/main with what is here?")
        #expect(try there() == was)
        #expect(try answered(git) { try git.push(in: workspace, force: true, confirmed: true, then: $0) }.get() == .done)
        #expect(try there() == (try fixture.head()))
        // Fetching and pulling: someone else pushes.
        let other = fixture.top.appendingPathComponent("other").path
        try fixture.git("clone", "-q", origin, other, in: fixture.top.path)
        try Data("theirs\n".utf8).write(to: URL(fileURLWithPath: other + "/theirs.txt"))
        try fixture.git("add", "-A", in: other)
        try fixture.git("commit", "-q", "-m", "theirs", in: other)
        try fixture.git("push", "-q", in: other)
        try answered(git) { try git.fetch(in: workspace, then: $0) }.get()
        #expect(try answered(git) { try git.status(of: workspace, then: $0) }.get().head.behind == 1)
        try answered(git) { try git.pull(in: workspace, then: $0) }.get()
        #expect(try fixture.read("theirs.txt") == "theirs\n")
    }

    @Test("Worktrees are listed, made, locked, unlocked, pruned, and removed, asking if work would be lost")
    func worktrees() throws {
        let (fixture, git, workspace) = try opened()
        let side = fixture.top.appendingPathComponent("side").path
        try answered(git) { try git.addWorktree(at: side, .branch("side", from: nil), in: workspace, then: $0) }.get()
        #expect(try fixture.git("branch", "--show-current", in: side) == "side\n")
        try fixture.git("branch", "waiting")
        let waiting = fixture.top.appendingPathComponent("waiting").path
        try answered(git) { try git.addWorktree(at: waiting, .existing("waiting"), in: workspace, then: $0) }.get()
        let look = fixture.top.appendingPathComponent("look").path
        try answered(git) { try git.addWorktree(at: look, .detached("HEAD"), in: workspace, then: $0) }.get()
        try answered(git) { try git.lockWorktree(at: side, reason: "in use", in: workspace, then: $0) }.get()
        try Data("new\n".utf8).write(to: URL(fileURLWithPath: side + "/new.txt"))

        let listed = try answered(git) { try git.worktrees(in: workspace, then: $0) }.get()
        #expect(listed.count == 4)
        let main = try #require(listed.first { $0.path == fixture.root })
        #expect(main.current && main.branch == "main" && main.changes == 0)
        let other = try #require(listed.first { $0.path == side })
        #expect(!other.current)
        #expect(other.branch == "side")
        #expect(other.locked == "in use")
        #expect(other.changes == 1)
        #expect(other.subject == "first")
        #expect(listed.first { $0.path == look }?.detached == true)

        try answered(git) { try git.unlockWorktree(at: side, in: workspace, then: $0) }.get()
        let asked = try answered(git) { try git.removeWorktree(at: side, in: workspace, confirmed: false, then: $0) }.get()
        #expect(asked == .ask(Git.Question(
            message: "Remove the worktree at \(side)?",
            detail: "1 file in it has changes that are in no commit, and would be lost. This cannot be undone."
        )))
        #expect(FileManager.default.fileExists(atPath: side + "/new.txt"))
        #expect(try answered(git) { try git.removeWorktree(at: side, in: workspace, confirmed: true, then: $0) }.get() == .done)
        #expect(!FileManager.default.fileExists(atPath: side))
        // One with nothing of its own goes without asking.
        #expect(try answered(git) { try git.removeWorktree(at: waiting, in: workspace, confirmed: false, then: $0) }.get() == .done)
        try FileManager.default.removeItem(atPath: look)
        try answered(git) { try git.pruneWorktrees(in: workspace, then: $0) }.get()
        #expect(try answered(git) { try git.worktrees(in: workspace, then: $0) }.get().map(\.path) == [fixture.root])
    }

    @Test("A conflict is settled by taking one side, once that has been agreed to")
    func conflicts() throws {
        let (fixture, git, workspace) = try opened()
        try fixture.git("switch", "-q", "-c", "side")
        try fixture.write("other.txt", "theirs\n")
        try fixture.commit("theirs")
        try fixture.git("switch", "-q", "main")
        try fixture.write("other.txt", "ours\n")
        try fixture.commit("ours")
        #expect(throws: GitFixture.Refused.self) { try fixture.git("merge", "-q", "side") }
        let status = try answered(git) { try git.status(of: workspace, then: $0) }.get()
        #expect(status.entries.map(\.conflicted) == [true])
        let asked = try answered(git) { try git.resolve("other.txt", taking: .theirs, in: workspace, confirmed: false, then: $0) }.get()
        guard case let .ask(question) = asked else {
            Issue.record("taking a side did not ask first")
            return
        }
        #expect(question.message == "Take their side of other.txt whole?")
        #expect(try fixture.short() == ["UU other.txt"])
        #expect(try answered(git) { try git.resolve("other.txt", taking: .theirs, in: workspace, confirmed: true, then: $0) }.get() == .done)
        #expect(try fixture.read("other.txt") == "theirs\n")
    }

    // MARK: Branches and history

    @Test("Branches are listed, made, switched to, and renamed")
    func branches() throws {
        let (fixture, git, workspace) = try opened()
        try answered(git) { try git.createBranch("topic", from: nil, switching: false, in: workspace, then: $0) }.get()
        try answered(git) { try git.createBranch("now", from: nil, switching: true, in: workspace, then: $0) }.get()
        let listed = try answered(git) { try git.branches(in: workspace, then: $0) }.get()
        #expect(listed.map(\.name) == ["main", "now", "topic"])
        #expect(listed.map(\.current) == [false, true, false])
        #expect(listed.allSatisfy { !$0.remote && $0.commit == (try? fixture.head()) && $0.subject == "first" })
        try answered(git) { try git.switchTo("topic", in: workspace, then: $0) }.get()
        #expect(try fixture.git("branch", "--show-current") == "topic\n")
        try answered(git) { try git.renameBranch("now", to: "later", in: workspace, then: $0) }.get()
        #expect(try fixture.git("branch", "--list").contains("later"))
    }

    @Test("A remote's branch says which remote it is on, and its name there, when the remote's own name has a / in it")
    func branchOfARemoteWithASlashInItsName() throws {
        let (fixture, git, workspace) = try opened()
        let bare = fixture.top.appendingPathComponent("team-origin.git").path
        try fixture.git("init", "-q", "--bare", "-b", "main", bare)
        try fixture.git("remote", "add", "team/origin", bare)
        try fixture.git("push", "-q", "team/origin", "main:their/idea")
        let listed = try answered(git) { try git.branches(in: workspace, then: $0) }.get()
        let theirs = try #require(listed.first { $0.remote })
        #expect(theirs.name == "team/origin/their/idea")
        #expect(theirs.remoteName == "team/origin")
        #expect(theirs.nameOnRemote == "their/idea")
        let here = try #require(listed.first { !$0.remote })
        #expect(here.remoteName == nil)
        #expect(here.nameOnRemote == "main", "a branch here is named as it is")
    }

    @Test("The log comes with the shape of its graph; blame and the reflog come as lines")
    func history() throws {
        let (fixture, git, workspace) = try opened()
        let first = try fixture.head()
        try fixture.git("switch", "-q", "-c", "side")
        try fixture.write("side.txt", "side\n")
        try fixture.commit("on the side")
        try fixture.git("switch", "-q", "main")
        try fixture.write("other.txt", "main\n")
        try fixture.commit("on main")
        try fixture.git("merge", "-q", "--no-ff", "-m", "merge side", "side")
        let log = try answered(git) { try git.log(in: workspace, count: 50, then: $0) }.get()
        #expect(log.commits.count == 4 && log.graph.count == 4)
        #expect(log.commits.first?.subject == "merge side")
        #expect(log.commits.first?.refs == ["HEAD -> main"])
        #expect(log.graph.first == Git.GraphRow(column: 0, joins: [], through: [], forks: [0, 1]))
        #expect(log.commits.last?.id == first)
        let ofFile = try answered(git) { try git.log(in: workspace, count: 50, path: "side.txt", then: $0) }.get()
        #expect(ofFile.commits.map(\.subject) == ["on the side"])

        // Blame, of what is in an editor and not yet saved.
        let document = try EditorDocument.open(path: fixture.path("side.txt"), in: workspace.session)
        try document.insert("typed just now\n")
        let blame = try answered(git) { try git.blame("side.txt", as: document, in: workspace, then: $0) }.get()
        #expect(blame.map(\.committed) == [false, true])
        #expect(blame.last?.summary == "on the side")
        #expect(blame.last?.author == "Ada")
        let saved = try answered(git) { try git.blame("side.txt", as: nil, in: workspace, then: $0) }.get()
        #expect(saved.map(\.line) == [0])

        let reflog = try answered(git) { try git.reflog(in: workspace, count: 2, then: $0) }.get()
        #expect(reflog.map(\.name) == ["HEAD@{0}", "HEAD@{1}"])
        #expect(reflog.first?.what.contains("merge side") == true)
    }

    // MARK: Changed lines

    /// Waits until the engine has compared `document` as it is now.
    private func compared(_ document: EditorDocument, _ git: Git) throws {
        let deadline = Date().addingTimeInterval(30)
        while try !git.lines(of: document).current, Date() < deadline {
            try git.wait(forLinesOf: document, timeout: 0.1)
        }
    }

    @Test("What changed inside a line is marked in bytes, and read as places in the text as Swift counts them")
    func within() throws {
        let (fixture, git, workspace) = try opened()
        try fixture.write("other.txt", "café au lait\n")
        let diff = try answered(git) { try git.diff(of: "other.txt", staged: false, in: workspace, then: $0) }.get()
        let lines = try #require(diff.hunks.first?.lines)
        #expect(lines.map(\.kind) == [.removed, .added])
        #expect(lines[0].within.isEmpty, "other and café au lait have nothing in common")
        try fixture.write("other.txt", "café noir\n")
        try fixture.commit("coffee")
        try fixture.write("other.txt", "café au lait\n")
        let marked = try answered(git) { try git.diff(of: "other.txt", staged: false, in: workspace, then: $0) }.get()
        let pair = try #require(marked.hunks.first?.lines)
        #expect(pair[0].within == [6..<10], "noir, after the two bytes of é")
        #expect(pair[0].marks == [5..<9], "and after its one UTF-16 unit")
        #expect(pair[1].marks == [5..<12])
        #expect(pair[1].marks.map { (pair[1].text as NSString).substring(with: NSRange($0)) } == ["au lait"])
    }

    @Test("A commit is shown with its whole message and its files, and what it did to each is a diff")
    func shown() throws {
        let (fixture, git, workspace) = try opened()
        try fixture.write("f.txt", GitFixture.twenty(line: 3, as: "line three"))
        try fixture.write("new.txt", "new\n")
        try fixture.git("add", "-A")
        try fixture.git("commit", "-q", "-m", "Two things\n\nWhy, at length.")
        let id = try fixture.head()
        let shown = try answered(git) { try git.show(id, in: workspace, then: $0) }.get()
        #expect(shown.commit.id == id)
        #expect(shown.commit.subject == "Two things")
        #expect(shown.message == "Two things\n\nWhy, at length.")
        #expect(shown.files == [
            Git.ChangedFile(path: "f.txt", from: nil, change: .modified),
            Git.ChangedFile(path: "new.txt", from: nil, change: .added),
        ])
        let diff = try answered(git) { try git.diff(of: "f.txt", madeBy: id, from: nil, in: workspace, then: $0) }.get()
        let changed = try #require(diff.hunks.first?.lines.filter { $0.kind != .context })
        #expect(changed.map(\.text) == ["line 3", "line three"])
        #expect(changed[1].marks == [5..<10])
        let refused = try answered(git) { try git.show("--all", in: workspace, then: $0) }
        #expect(throws: Git.Failure.self) { try refused.get() }
    }

    @Test("A document's changed lines are known once the engine keeps what the index holds of its file")
    func changedLines() throws {
        let (fixture, git, workspace) = try opened()
        try fixture.write("f.txt", GitFixture.twenty(line: 2, as: "line two") + "line 21\n")
        let document = try EditorDocument.open(path: fixture.path("f.txt"), in: workspace.session)
        #expect(try git.lines(of: document) == Git.LineChanges(tracked: false, current: true, changes: []), "nobody has asked")
        #expect(try answered(git) { try git.track(document, in: workspace, then: $0) }.get())
        try compared(document, git)
        #expect(try git.lines(of: document) == Git.LineChanges(tracked: true, current: true, changes: [
            Git.LineChange(kind: .modified, line: 1, count: 1, oldLine: 1, oldCount: 1),
            Git.LineChange(kind: .added, line: 20, count: 1, oldLine: 20, oldCount: 0),
        ]))
        // A file git does not know has nothing to compare with.
        try fixture.write("new.txt", "new\n")
        let unknown = try EditorDocument.open(path: fixture.path("new.txt"), in: workspace.session)
        #expect(try answered(git) { try git.track(unknown, in: workspace, then: $0) }.get() == false)
        #expect(try git.lines(of: unknown).tracked == false)
    }

    @Test("What is typed is compared without being saved, and whoever observes is told when it has been")
    func typedLines() throws {
        let (_, git, workspace) = try opened()
        let document = try EditorDocument.open(path: workspace.root + "/f.txt", in: workspace.session)
        #expect(try answered(git) { try git.track(document, in: workspace, then: $0) }.get())
        try compared(document, git)
        var told: [Git.Event] = []
        let watching = git.observe { told.append(contentsOf: $0) }
        defer { git.stopObserving(watching) }
        try document.insert("typed\n")
        #expect(try git.lines(of: document).current == false, "typing does not wait to be compared")
        #expect(!git.hasWork, "and nobody has said there is anything to hear")
        git.textChanged()
        #expect(git.hasWork, "now there is")
        try compared(document, git)
        #expect(try git.lines(of: document).changes == [Git.LineChange(kind: .added, line: 0, count: 1, oldLine: 0, oldCount: 0)])
        #expect(told.contains(.lines(document: document.id)))
        #expect(!git.hasWork)
    }

    @Test("While a comparison is out the timer goes on taking in what the engine says, and then stops")
    func listeningForLines() throws {
        let (_, git, workspace) = try opened()
        let document = try EditorDocument.open(path: workspace.root + "/f.txt", in: workspace.session)
        #expect(try answered(git) { try git.track(document, in: workspace, then: $0) }.get())
        try compared(document, git)
        git.listensWhenAsked = true
        var told = false
        let watching = git.observe { events in told = told || events.contains(.lines(document: document.id)) }
        defer { git.stopObserving(watching) }
        try document.insert("typed\n")
        git.textChanged()
        #expect(git.isListening, "an app's git listens when there is something to hear")
        let deadline = Date().addingTimeInterval(20)
        while git.isListening, Date() < deadline {
            RunLoop.current.run(until: Date().addingTimeInterval(0.02))
        }
        #expect(told)
        #expect(!git.isListening)
        #expect(try git.lines(of: document).current)
    }

    // MARK: Listening

    @Test("While something is asked a timer takes in what git says, and stops when everything is answered")
    func listening() throws {
        let (fixture, git, workspace) = try opened()
        git.listen(every: 0.01)
        #expect(!git.isListening, "nothing is asked, nothing is listened for")
        var got: Git.Status?
        try git.status(of: workspace) { got = try? $0.get() }
        git.listen(every: 0.01)
        #expect(git.isListening)
        // The timer is this thread's: let it run until it stops itself.
        let deadline = Date().addingTimeInterval(20)
        while git.isListening, Date() < deadline {
            RunLoop.current.run(until: Date().addingTimeInterval(0.02))
        }
        #expect(got?.root == fixture.root)
        #expect(!git.isListening)
    }
}

/// How a status reads in a line, and as the list a panel shows.
@Suite("Changes")
struct ChangesTests {
    private func entry(_ path: String, _ index: Git.Change, _ worktree: Git.Change, from: String? = nil, conflicted: Bool = false) -> Git.Entry {
        Git.Entry(path: path, from: from, index: index, worktree: worktree, conflicted: conflicted)
    }

    private func status(
        branch: String? = "main", commit: String? = "0123456789abcdef", upstream: String? = nil, ahead: UInt32 = 0,
        behind: UInt32 = 0, _ entries: [Git.Entry] = []
    ) -> Git.Status {
        Git.Status(
            repository: true, root: "/r",
            head: Git.Head(commit: commit, branch: branch, upstream: upstream, ahead: ahead, behind: behind), entries: entries
        )
    }

    private func worktree(
        _ path: String = "/code/drift", branch: String? = "main", head: String? = "0123456789abcdef", bare: Bool = false,
        locked: String? = nil, prunable: String? = nil, changes: UInt32 = 0, ahead: UInt32 = 0, behind: UInt32 = 0
    ) -> Git.Worktree {
        Git.Worktree(
            path: path, head: head, branch: branch, detached: branch == nil && !bare, bare: bare, locked: locked,
            prunable: prunable, current: false, changes: changes, upstream: nil, ahead: ahead, behind: behind,
            subject: "first", time: 0
        )
    }

    @Test("What a stash holds is said as how many files and which, the first first")
    func stashHolds() {
        func stash(_ files: [String]) -> Git.Stash {
            Git.Stash(index: 0, name: "stash@{0}", message: "On main: x", commit: "c", time: 0, files: files)
        }
        #expect(stash(["a.txt"]).holds == "1 file: a.txt")
        #expect(stash(["a.txt", "src/b.txt", "z.txt"]).holds == "3 files: a.txt, src/b.txt, z.txt")
        #expect(stash([]).holds == "no files")
    }

    @Test("How a worktree stands reads as a person would say it")
    func worktreeSummary() {
        #expect(worktree().summary == "main")
        #expect(worktree(changes: 1).summary == "main, 1 changed")
        #expect(worktree(changes: 4, ahead: 2, behind: 3).summary == "main, 4 changed, 2 ahead, 3 behind")
        #expect(worktree(ahead: 1).summary == "main, 1 ahead")
        #expect(worktree(behind: 1).summary == "main, 1 behind")
        #expect(worktree(branch: nil).summary == "at 0123456", "no branch is checked out in it")
        #expect(worktree(branch: nil, head: nil, bare: true).summary == "bare")
        #expect(worktree(locked: "").summary == "main, locked")
        #expect(worktree(locked: "on a stick").summary == "main, locked: on a stick")
        #expect(worktree(prunable: "gitdir file points to non-existent location").summary == "main, its folder is gone")
        #expect(worktree(locked: "", changes: 2).summary == "main, 2 changed, locked")
        #expect(worktree("/code/drift-side").name == "drift-side", "a worktree is called what its folder is")
    }

    @Test("A new worktree goes beside the repository's own folder, in a folder named for both")
    func worktreePlace() {
        #expect(Git.worktreePlace(for: "side", beside: "/code/drift") == "/code/drift-side")
        #expect(Git.worktreePlace(for: "fix/the-thing", beside: "/code/drift") == "/code/drift-fix-the-thing")
        #expect(Git.worktreePlace(for: "v1.2_x", beside: "/code/drift/") == "/code/drift-v1.2_x")
        #expect(Git.worktreePlace(for: "a b:c", beside: "/code/my repo") == "/code/my repo-a-b-c")
        // Whatever the branch is called, the folder is beside the
        // repository and nowhere else.
        #expect(Git.worktreePlace(for: "../../etc", beside: "/code/drift") == "/code/drift-..-..-etc")
        #expect(Git.worktreePlace(for: "/tmp/x", beside: "/code/drift") == "/code/drift--tmp-x")
    }

    @Test("The folders that hold a repository's own files are found from its checkout, leaving out those inside the window's folder")
    func repositoryFolders() throws {
        let fixture = try GitFixture()
        let root = fixture.root
        let own = root + "/.git"
        // A window on the top has the repository's files in its folder.
        #expect(Git.repositoryFolders(of: root, outside: root) == [])
        // A window on a folder inside it does not.
        try fixture.write("src/x.txt", "x\n")
        #expect(Git.repositoryFolders(of: root, outside: root + "/src") == [own])
        // A worktree's own files are in a folder of the repository's,
        // which holds what is shared too: that one folder is watched.
        let side = fixture.top.appendingPathComponent("side").path
        try fixture.git("worktree", "add", "-q", "-b", "side", side)
        #expect(Git.repositoryFolders(of: side, outside: side) == [own])
        // Kept apart (`git init --separate-git-dir`), as a submodule's
        // are, the folder named by a relative path is found as well.
        let apart = fixture.top.appendingPathComponent("apart").path
        try FileManager.default.createDirectory(atPath: apart + "/checkout", withIntermediateDirectories: true)
        try FileManager.default.createDirectory(atPath: apart + "/store/x.git", withIntermediateDirectories: true)
        try Data("gitdir: ../store/x.git\n".utf8).write(to: URL(fileURLWithPath: apart + "/checkout/.git"))
        #expect(Git.repositoryFolders(of: apart + "/checkout", outside: apart + "/checkout") == [apart + "/store/x.git"])
        // A folder that is in no repository has none.
        #expect(Git.repositoryFolders(of: fixture.top.appendingPathComponent("home").path, outside: root) == [])
    }

    @Test("Worktrees are listed with the repository's own folder first, and the rest by name")
    func worktreesInOrder() {
        // git names the repository's own first, whatever it is called.
        let listed = Git.inOrder([worktree("/code/zebra"), worktree("/code/zebra-b"), worktree("/elsewhere/zebra-a"), worktree("/code/apple")])
        #expect(listed.map(\.path) == ["/code/zebra", "/code/apple", "/elsewhere/zebra-a", "/code/zebra-b"])
        #expect(Git.inOrder([]).isEmpty)
        // Two of one name, in different places, are in order of place.
        #expect(Git.inOrder([worktree("/m"), worktree("/b/x"), worktree("/a/x")]).map(\.path) == ["/m", "/a/x", "/b/x"])
    }

    @Test("When a commit was made is said as a day, where the person is")
    func day() throws {
        // 2026-01-02 03:04:05 at Greenwich.
        let when: Int64 = 1_767_323_045
        #expect(Git.day(when, in: try #require(TimeZone(identifier: "UTC"))) == "2026-01-02")
        #expect(Git.day(when, in: try #require(TimeZone(identifier: "Pacific/Honolulu"))) == "2026-01-01", "still the day before there")
        #expect(Git.day(when, in: try #require(TimeZone(identifier: "Pacific/Kiritimati"))) == "2026-01-02")
        #expect(Git.day(0, in: try #require(TimeZone(identifier: "UTC"))) == "1970-01-01")
        #expect(Git.day(951_782_400, in: try #require(TimeZone(identifier: "UTC"))) == "2000-02-29", "a day only some years have")
    }

    @Test("Where a checkout is reads as a person would say it")
    func summary() {
        #expect(status().summary == "main")
        #expect(status(upstream: "origin/main", ahead: 2).summary == "main, 2 ahead")
        #expect(status(upstream: "origin/main", behind: 1).summary == "main, 1 behind")
        #expect(status(upstream: "origin/main", ahead: 2, behind: 1).summary == "main, 2 ahead, 1 behind")
        #expect(status([entry("a", .none, .modified)]).summary == "main, 1 changed")
        #expect(status(ahead: 1, [entry("a", .none, .modified), entry("b", .added, .none)]).summary == "main, 1 ahead, 2 changed")
        // A commit by itself, and before the first commit.
        #expect(status(branch: nil).summary == "at 0123456")
        #expect(status(commit: nil).summary == "main, no commits yet")
        // A conflict is worth saying before anything else that changed.
        let conflicted = status([entry("a", .unmerged, .unmerged, conflicted: true), entry("b", .none, .modified)])
        #expect(conflicted.summary == "main, 1 conflict, 2 changed")
        #expect(Git.Status(repository: false, root: "", head: Git.Head(), entries: []).summary == nil)
    }

    @Test("The change a line is in is the run of changed lines it belongs to, not the whole of git's hunk")
    func changeAtALine() {
        func line(_ kind: Git.Line.Kind, _ text: String) -> Git.Line {
            Git.Line(kind: kind, text: text, noNewline: false)
        }
        // The second line changed; and, near enough to each other to
        // be one hunk, a line put in after the tenth and the fifteenth
        // taken out.
        let first = Git.Hunk(oldStart: 1, oldCount: 5, newStart: 1, newCount: 5, section: "", lines: [
            line(.context, "line 1"), line(.removed, "line 2"), line(.added, "line two"), line(.context, "line 3"),
            line(.context, "line 4"), line(.context, "line 5"),
        ])
        let second = Git.Hunk(oldStart: 8, oldCount: 11, newStart: 8, newCount: 11, section: "", lines: [
            line(.context, "line 8"), line(.context, "line 9"), line(.context, "line 10"),
            line(.added, "line ten and a half"), line(.context, "line 11"), line(.context, "line 12"),
            line(.context, "line 13"), line(.context, "line 14"), line(.removed, "line 15"), line(.context, "line 16"),
            line(.context, "line 17"), line(.context, "line 18"),
        ])
        let diff = Git.FileDiff(path: "long.txt", from: nil, hunks: [first, second], binary: false, untracked: false)
        #expect(diff.change(at: 1) == Git.ChangeAt(hunk: 0, lines: [1, 2]), "a line and what it replaced")
        #expect(diff.change(at: 10) == Git.ChangeAt(hunk: 1, lines: [3]), "the line put in, and not the one taken out")
        #expect(diff.change(at: 15) == Git.ChangeAt(hunk: 1, lines: [8]), "lines that are gone: at the line they were above")
        for unchanged in [0, 2, 9, 11, 14, 16, 99] {
            #expect(diff.change(at: unchanged) == nil, "line \(unchanged)")
        }
        // Several lines in place of one, at the top of a file.
        let top = Git.Hunk(oldStart: 1, oldCount: 2, newStart: 1, newCount: 4, section: "", lines: [
            line(.removed, "old"), line(.added, "new 1"), line(.added, "new 2"), line(.added, "new 3"), line(.context, "kept"),
        ])
        let grown = Git.FileDiff(path: "a", from: nil, hunks: [top], binary: false, untracked: false)
        for inside in 0...2 {
            #expect(grown.change(at: inside) == Git.ChangeAt(hunk: 0, lines: [0, 1, 2, 3]))
        }
        #expect(grown.change(at: 3) == nil)
        // A change that is the last thing in its hunk: a file's last
        // line.
        let end = Git.Hunk(oldStart: 3, oldCount: 2, newStart: 3, newCount: 3, section: "", lines: [
            line(.context, "kept"), line(.context, "last"), line(.added, "one more"),
        ])
        let longer = Git.FileDiff(path: "a", from: nil, hunks: [end], binary: false, untracked: false)
        #expect(longer.change(at: 4) == Git.ChangeAt(hunk: 0, lines: [2]))
        #expect(longer.change(at: 3) == nil)
    }

    @Test("Of what git said when it refused, the line that says why is the one for a status line")
    func refusalInALine() {
        func said(_ message: String) -> String { Git.Failure(code: "git_failed", message: message).said }
        #expect(said("fatal: invalid reference: no-such-branch") == "invalid reference: no-such-branch")
        // git's reason first, its advice after.
        #expect(said("""
        error: Your local changes to the following files would be overwritten by checkout:
        \ta.txt
        Please commit your changes or stash them before you switch branches.
        Aborting
        """) == "Your local changes to the following files would be overwritten by checkout:")
        // With no such line, the last thing it said.
        #expect(said("""
        On branch main
        Changes not staged for commit:
        \tmodified:   a.txt

        no changes added to commit (use "git add" and/or "git commit -a")

        """) == "no changes added to commit (use \"git add\" and/or \"git commit -a\")")
        // Advice is not the reason; and a line that only announces a
        // list is said with the first of what it lists.
        #expect(said("""
        The following paths are ignored by one of your .gitignore files:
        build.log
        hint: Use -f if you really want to add them.
        hint: Turn this message off by running
        hint: "git config advice.addIgnoredFile false"
        """) == "The following paths are ignored by one of your .gitignore files: build.log")
        #expect(said("hint: only advice\n") == "only advice")
        #expect(said("there is no such change to stage") == "there is no such change to stage")
        #expect(said("") == "git refused, and did not say why")
    }

    @Test("What has changed is listed as conflicts, then what is staged, then what is not, each by path")
    func sections() {
        let list = ChangesList(status([
            entry("src/b.txt", .none, .modified),
            entry("a.txt", .modified, .modified),
            entry("new.txt", .untracked, .untracked),
            entry("gone.txt", .deleted, .none),
            entry("named.txt", .renamed, .none, from: "was.txt"),
            entry("clash.txt", .unmerged, .unmerged, conflicted: true),
        ]))
        typealias Row = ChangesList.Row
        #expect(list.rows == [
            Row(section: .conflicts, path: "clash.txt", from: nil, letter: "U"),
            Row(section: .staged, path: "a.txt", from: nil, letter: "M"),
            Row(section: .staged, path: "gone.txt", from: nil, letter: "D"),
            Row(section: .staged, path: "named.txt", from: "was.txt", letter: "R"),
            Row(section: .changes, path: "a.txt", from: nil, letter: "M"),
            Row(section: .changes, path: "new.txt", from: nil, letter: "?"),
            Row(section: .changes, path: "src/b.txt", from: nil, letter: "M"),
        ])
        #expect(list.rows[6].name == "b.txt" && list.rows[6].folder == "src")
        #expect(list.rows[0].folder == "")
        #expect(list.count(in: .staged) == 3 && list.count(in: .changes) == 3 && list.count(in: .conflicts) == 1)
        #expect(ChangesList.Section.staged.title == "Staged" && ChangesList.Section.changes.title == "Changes")
        #expect(ChangesList(status()).rows.isEmpty)
    }

    @Test("The selection moves through the rows, stops at the ends, and stays on its file when the list changes")
    func selection() {
        var list = ChangesList(status([entry("a.txt", .none, .modified), entry("b.txt", .none, .modified), entry("c.txt", .none, .modified)]))
        #expect(list.selection == nil && list.selected == nil)
        list.move(by: 1)
        #expect(list.selected?.path == "a.txt", "the first, from nothing")
        list.move(by: 5)
        #expect(list.selected?.path == "c.txt")
        list.move(by: -1)
        #expect(list.selected?.path == "b.txt")
        // b is staged: it is the same file, in another section.
        list.update(status([entry("a.txt", .none, .modified), entry("b.txt", .modified, .none), entry("c.txt", .none, .modified)]))
        #expect(list.selected == ChangesList.Row(section: .staged, path: "b.txt", from: nil, letter: "M"))
        // b is committed: the row that took its place.
        list.update(status([entry("a.txt", .none, .modified), entry("c.txt", .none, .modified)]))
        #expect(list.selected?.path == "a.txt")
        list.update(status())
        #expect(list.selection == nil)
        list.move(by: 1)
        #expect(list.selection == nil, "nothing to select")
    }
}
