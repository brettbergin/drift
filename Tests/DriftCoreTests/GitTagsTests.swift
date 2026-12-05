import Foundation
import Testing
@testable import DriftCore

/// Tags and submodules as the shell sees them: listed, made, deleted
/// only once that has been agreed to, checked out, and updated.
@Suite("Git tags and submodules")
struct GitTagsTests {
    private final class Kept {
        var things: [AnyObject] = []
    }

    private let kept = Kept()

    /// A repository with a session on it, whose git may clone from a
    /// folder, as a submodule in a test has to.
    private func opened() throws -> (GitFixture, Git, Workspace) {
        let fixture = try GitFixture()
        let session = try EngineSession()
        let allowed = [
            "GIT_CONFIG_COUNT": "1", "GIT_CONFIG_KEY_0": "protocol.file.allow", "GIT_CONFIG_VALUE_0": "always",
        ]
        try session.git.configure(environment: fixture.environment.merging(allowed) { _, new in new })
        let workspace = try Workspace.open(path: fixture.root, in: session)
        kept.things += [fixture, session, workspace]
        return (fixture, session.git, workspace)
    }

    private func answered<T>(
        _ git: Git, _ ask: (@escaping (Result<T, Git.Failure>) -> Void) throws -> Git.RequestID
    ) throws -> Result<T, Git.Failure> {
        var got: Result<T, Git.Failure>?
        let request = try ask { got = $0 }
        try git.wait(for: request, timeout: 30)
        return try #require(got, "the request was never answered")
    }

    private func tagNames(_ fixture: GitFixture, in folder: String? = nil) throws -> [String] {
        try fixture.git("tag", "--list", in: folder).split(separator: "\n").map(String.init)
    }

    /// A repository of two commits at `name` beside the fixture's,
    /// added to it at `path` and committed.
    private func library(_ fixture: GitFixture, _ name: String, at path: String) throws {
        let folder = fixture.top.appendingPathComponent(name).path
        try FileManager.default.createDirectory(atPath: folder, withIntermediateDirectories: true)
        try fixture.git("init", "-q", "-b", "main", in: folder)
        for text in ["one\n", "two\n"] {
            try Data(text.utf8).write(to: URL(fileURLWithPath: folder + "/lib.txt"))
            try fixture.git("add", "-A", in: folder)
            try fixture.git("commit", "-q", "-m", String(text.dropLast()), in: folder)
        }
        try fixture.git("-c", "protocol.file.allow=always", "submodule", "add", "-q", "../\(name)", path)
        try fixture.commit("with \(name)")
    }

    // MARK: Tags

    @Test("Tags are listed with the commit each is on, made with or without a message, and deleted only once that is agreed to")
    func tags() throws {
        let (fixture, git, workspace) = try opened()
        let first = try fixture.head()
        try fixture.git("tag", "v1.0")
        try fixture.write("other.txt", "more\n")
        let second = try fixture.commit("second")
        try fixture.git("tag", "-a", "v2.0", "-m", "The second release\n\nAnd why.")

        let listed = try answered(git) { try git.tags(in: workspace, then: $0) }.get()
        #expect(Set(listed.map(\.name)) == ["v1.0", "v2.0"])
        let plain = try #require(listed.first { $0.name == "v1.0" })
        let annotated = try #require(listed.first { $0.name == "v2.0" })
        #expect(plain.commit == first)
        #expect(!plain.annotated)
        #expect(plain.message == nil)
        #expect(annotated.commit == second, "the commit, not the tag's own object")
        #expect(annotated.annotated)
        #expect(annotated.message == "The second release")
        #expect(annotated.time > 0)

        // Made where the checkout is, a name and nothing more; or with
        // something said, which makes it one with a message.
        try answered(git) { try git.createTag("v3.0", message: nil, in: workspace, then: $0) }.get()
        #expect(try fixture.git("rev-parse", "v3.0").trimmingCharacters(in: .whitespacesAndNewlines) == second)
        #expect(try fixture.git("cat-file", "-t", "v3.0") == "commit\n")
        try answered(git) { try git.createTag("v0.9", at: first, message: "before the first", in: workspace, then: $0) }.get()
        #expect(try fixture.git("cat-file", "-t", "v0.9") == "tag\n")
        #expect(try fixture.git("rev-parse", "v0.9^{commit}").trimmingCharacters(in: .whitespacesAndNewlines) == first)
        // A name that is taken is git's to refuse.
        let taken = try answered(git) { try git.createTag("v1.0", message: nil, in: workspace, then: $0) }
        #expect(throws: Git.Failure.self) { try taken.get() }

        let asked = try answered(git) { try git.deleteTag("v2.0", in: workspace, confirmed: false, then: $0) }.get()
        guard case let .ask(question) = asked else {
            Issue.record("deleting a tag did not ask first")
            return
        }
        #expect(question.message == "Delete the tag v2.0?")
        #expect(question.detail.hasPrefix("It is on commit \(second.prefix(7))."), "\(question.detail)")
        #expect(try tagNames(fixture).contains("v2.0"), "asked about: not yet deleted")
        #expect(try answered(git) { try git.deleteTag("v2.0", in: workspace, confirmed: true, then: $0) }.get() == .done)
        #expect(try tagNames(fixture) == ["v0.9", "v1.0", "v3.0"])
    }

    @Test("A tag is checked out with no branch checked out; and refused, in git's words, if changes would be lost")
    func checkingOut() throws {
        let (fixture, git, workspace) = try opened()
        let first = try fixture.head()
        try fixture.git("tag", "v1.0")
        try fixture.write("other.txt", "more\n")
        let second = try fixture.commit("second")
        try answered(git) { try git.checkOut("v1.0", in: workspace, then: $0) }.get()
        #expect(try fixture.head() == first)
        #expect(try fixture.git("branch", "--show-current").trimmingCharacters(in: .whitespacesAndNewlines) == "")
        #expect(try fixture.read("other.txt") == "other\n")
        try fixture.git("switch", "-q", "main")
        try fixture.write("other.txt", "not committed\n")
        let refused = try answered(git) { try git.checkOut("v1.0", in: workspace, then: $0) }
        #expect(throws: Git.Failure.self) { try refused.get() }
        #expect(try fixture.head() == second)
    }

    @Test("A tag is pushed alone to the remote")
    func pushing() throws {
        let (fixture, git, workspace) = try opened()
        let origin = fixture.top.appendingPathComponent("origin.git").path
        try fixture.git("init", "-q", "--bare", "-b", "main", origin)
        try fixture.git("remote", "add", "origin", origin)
        try fixture.git("push", "-q", "-u", "origin", "main")
        try fixture.git("tag", "v1.0")
        try fixture.git("tag", "not-this-one")
        try answered(git) { try git.pushTag("v1.0", in: workspace, then: $0) }.get()
        #expect(try tagNames(fixture, in: origin) == ["v1.0"])
    }

    @Test("Tags are put newest first; those made at one moment, by name, the higher number first")
    func newestFirst() {
        func tag(_ name: String, _ time: Int64) -> Git.Tag {
            Git.Tag(name: name, commit: "c", annotated: false, message: nil, time: time)
        }
        let tags = [tag("v1.0", 100), tag("v3.0", 300), tag("v2.0", 200)]
        #expect(Git.newestFirst(tags).map(\.name) == ["v3.0", "v2.0", "v1.0"])
        let together = [tag("v1.9", 5), tag("v1.10", 5), tag("old", 1), tag("v1.2", 5)]
        #expect(Git.newestFirst(together).map(\.name) == ["v1.10", "v1.9", "v1.2", "old"])
        #expect(Git.newestFirst([]).isEmpty)
    }

    @Test("A tag in a list says its commit, its day, and what it says if it says anything")
    func tagSummary() throws {
        let zone = try #require(TimeZone(identifier: "UTC"))
        let plain = Git.Tag(name: "v1.0", commit: "0123456789abcdef", annotated: false, message: nil, time: 1_767_323_045)
        #expect(plain.summary(in: zone) == "0123456   2026-01-02")
        let said = Git.Tag(name: "v2.0", commit: "fedcba9876543210", annotated: true, message: "The second release", time: 1_767_323_045)
        #expect(said.summary(in: zone) == "fedcba9   2026-01-02   The second release")
        let silent = Git.Tag(name: "v2.1", commit: "fedcba9876543210", annotated: true, message: "", time: 1_767_323_045)
        #expect(silent.summary(in: zone) == "fedcba9   2026-01-02")
    }

    // MARK: A stash of some files

    @Test("A stash of some files puts away what has changed in those, and leaves the rest as it is")
    func stashingSomeFiles() throws {
        let (fixture, git, workspace) = try opened()
        try fixture.write("f.txt", "changed\n")
        try fixture.write("other.txt", "changed too\n")
        try fixture.write("new.txt", "new\n")
        #expect(
            try answered(git) {
                try git.stash(message: "some", untracked: true, paths: ["other.txt", "new.txt"], in: workspace, then: $0)
            }.get()
        )
        #expect(try fixture.short() == [" M f.txt"], "what was not named is left as it was")
        let listed = try answered(git) { try git.stashes(in: workspace, then: $0) }.get()
        #expect(listed.first?.files.sorted() == ["new.txt", "other.txt"])
        #expect(listed.first?.message == "On main: some")
    }

    // MARK: Submodules

    @Test("How a submodule stands reads as a person would say it")
    func submoduleSummary() {
        func submodule(_ state: Git.Submodule.State, checkedOut: String? = "0123456789abcdef") -> Git.Submodule {
            Git.Submodule(
                name: "deps/a", path: "deps/a", url: "../liba", recorded: "0123456789abcdef", checkedOut: checkedOut, state: state
            )
        }
        #expect(submodule(.upToDate).summary == "up to date, at 0123456")
        #expect(submodule(.notInitialized, checkedOut: nil).summary == "not checked out yet: 0123456 is recorded")
        #expect(submodule(.moved, checkedOut: "fedcba9876543210").summary == "moved: fedcba9 is checked out, 0123456 is recorded")
        #expect(submodule(.changed).summary == "has changes of its own, at 0123456")
        #expect(submodule(.changed, checkedOut: "fedcba9876543210").summary == "has changes of its own, at fedcba9")
    }

    @Test("Submodules are listed with how each stands, and updated: cloned if not yet there, and put back only once that is agreed to")
    func submodules() throws {
        let (fixture, git, workspace) = try opened()
        #expect(try answered(git) { try git.submodules(in: workspace, then: $0) }.get().isEmpty)
        try library(fixture, "liba", at: "deps/a")
        try library(fixture, "libb", at: "deps/b")
        let recorded = try fixture.git("rev-parse", "HEAD", in: fixture.path("deps/a")).trimmingCharacters(in: .whitespacesAndNewlines)

        var listed = try answered(git) { try git.submodules(in: workspace, then: $0) }.get()
        #expect(listed.map(\.path) == ["deps/a", "deps/b"])
        #expect(listed.map(\.state) == [.upToDate, .upToDate])
        #expect(listed.first?.recorded == recorded)
        #expect(listed.first?.checkedOut == recorded)
        #expect(listed.first?.url == "../liba")

        // Not checked out: an update that may clone checks it out.
        try fixture.git("submodule", "deinit", "-q", "-f", "deps/a")
        listed = try answered(git) { try git.submodules(in: workspace, then: $0) }.get()
        #expect(listed.map(\.state) == [.notInitialized, .upToDate])
        #expect(listed.first?.checkedOut == nil)
        #expect(
            try answered(git) { try git.updateSubmodules(initializing: true, in: workspace, confirmed: false, then: $0) }.get() == .done
        )
        #expect(try fixture.read("deps/a/lib.txt") == "two\n")
        listed = try answered(git) { try git.submodules(in: workspace, then: $0) }.get()
        #expect(listed.map(\.state) == [.upToDate, .upToDate])

        // Moved: putting it back is asked about first.
        try fixture.git("checkout", "-q", "HEAD~1", in: fixture.path("deps/b"))
        listed = try answered(git) { try git.submodules(in: workspace, then: $0) }.get()
        #expect(listed.map(\.state) == [.upToDate, .moved])
        let asked = try answered(git) {
            try git.updateSubmodules(initializing: true, in: workspace, confirmed: false, then: $0)
        }.get()
        guard case let .ask(question) = asked else {
            Issue.record("updating a submodule that has moved did not ask first")
            return
        }
        #expect(question.message == "Update the submodule deps/b?")
        #expect(try fixture.read("deps/b/lib.txt") == "one\n", "asked about: not yet put back")
        // Only the one named is updated, when one is named.
        #expect(
            try answered(git) {
                try git.updateSubmodules(["deps/a"], initializing: true, in: workspace, confirmed: false, then: $0)
            }.get() == .done,
            "deps/a has not moved: nothing to ask"
        )
        #expect(try fixture.read("deps/b/lib.txt") == "one\n")
        #expect(
            try answered(git) { try git.updateSubmodules(initializing: true, in: workspace, confirmed: true, then: $0) }.get() == .done
        )
        #expect(try fixture.read("deps/b/lib.txt") == "two\n")
    }
}
