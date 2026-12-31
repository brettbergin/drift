import Testing
@testable import DriftCore

/// The repositories of a window of several folders, as the changes
/// panel shows them: one section to a repository, however many of the
/// window's folders are in it, and none for a folder in no repository
/// (docs/workspaces.md, phase 3).
@Suite("Repositories of a window's folders")
struct GitRepositoriesTests {
    private static func entry(_ path: String, _ index: Git.Change = .none, _ worktree: Git.Change = .none) -> Git.Entry {
        Git.Entry(path: path, from: nil, index: index, worktree: worktree, conflicted: false)
    }

    private static func status(_ root: String, branch: String = "main", _ entries: [Git.Entry] = []) -> Git.Status {
        Git.Status(repository: true, root: root, head: Git.Head(commit: "abc1234", branch: branch), entries: entries)
    }

    private static let none = Git.Status(repository: false, root: "", head: Git.Head(), entries: [])

    @Test("Folders in one repository share it, a folder in none has none, and the order is the folders'")
    func grouped() {
        let found = GitRepositories.of([
            Self.status("/w/lib"),
            Self.none,
            Self.status("/w/api", branch: "topic"),
            Self.status("/w/lib"),
            nil,
        ])
        #expect(found.map(\.root) == ["/w/lib", "/w/api"])
        #expect(found.map(\.folders) == [[0, 3], [2]])
        #expect(found.map(\.title) == ["lib", "api"])
        #expect(found[1].status.head.branch == "topic")
        #expect(GitRepositories.of([Self.none, nil]).isEmpty)
    }

    @Test("Two repositories of one name are told apart by the folder each is in")
    func sameNames() {
        let found = GitRepositories.of([Self.status("/work/api"), Self.status("/fork/api")])
        #expect(found.map(\.title) == ["api - work", "api - fork"])
    }

    @Test("A list by repository has each repository's files under it, staged then not, and says which each row is of")
    func rows() {
        let list = ChangesList(repositories: GitRepositories.of([
            Self.status("/w/api", [Self.entry("b.txt", .none, .modified), Self.entry("a.txt", .modified, .none)]),
            Self.status("/w/lib", [Self.entry("c.txt", .none, .untracked)]),
            Self.status("/w/docs"),
        ]))
        #expect(list.several)
        #expect(list.repositories.map(\.title) == ["api", "lib", "docs"])
        #expect(list.repositories.map(\.summary) == ["main, 2 changed", "main, 1 changed", "main, nothing changed"])
        #expect(list.rows.map { "\($0.repository) \($0.section.title) \($0.path)" } == [
            "0 Staged a.txt", "0 Changes b.txt", "1 Changes c.txt",
        ])
        #expect(!ChangesList(Self.status("/w/api")).several, "a list of one folder's repository is as it was")
        #expect(ChangesList(Self.status("/w/api")).repositories.isEmpty)
    }

    @Test("A filter narrows group actions and navigation without hiding staged counts")
    func outline() {
        let list = ChangesList(repositories: GitRepositories.of([
            Self.status("/w/api", [Self.entry("a.txt", .modified), Self.entry("src/b.txt", .modified, .modified)]),
            Self.status("/w/other"),
            Self.status("/w/lib", [Self.entry("src/b.txt", .none, .untracked)]),
        ]))
        let outline = ChangesOutline(list, filter: "B.TXT src")
        #expect(outline.staged[0] == 2)
        #expect(outline.files == [1, 2, 3])
        #expect(outline.lines == [.repository(0), .heading("Staged", 1), .file(1), .heading("Changes", 1), .file(2),
                                   .repository(2), .heading("Changes", 1), .file(3)])
        #expect(outline.group(at: 3) == [2])
        #expect(outline.group(at: 6) == [3])
        #expect(outline.moving(from: nil, by: -1) == 3)
        #expect(outline.moving(from: 3, by: -1) == 2)
        #expect(outline.line(for: 2) == 4)
        #expect(ChangesOutline(list, filter: "missing").lines.isEmpty)
    }

    @Test("The repository chosen is that of the selected row, or of its heading, and stays on it as the list changes")
    func chosen() {
        let api = Self.status("/w/api", [Self.entry("a.txt", .none, .modified)])
        let lib = Self.status("/w/lib", [Self.entry("a.txt", .none, .modified)])
        var list = ChangesList(repositories: GitRepositories.of([api, lib]))
        #expect(list.chosen == nil)
        list.move(by: 1)
        #expect(list.chosen == 0)
        list.move(by: 1)
        #expect(list.chosen == 1)
        #expect(list.selected?.repository == 1)
        list.choose(0)
        #expect(list.chosen == 0)
        #expect(list.selection == nil, "a row of another repository is not left selected")
        list.choose(1)
        list.select(1)
        // The repositories come in another order: the choice and the
        // selection stay with theirs.
        list.update(repositories: GitRepositories.of([lib, api]))
        #expect(list.chosen == 0)
        #expect(list.repositories[0].root == "/w/lib")
        #expect(list.selected?.repository == 0)
        #expect(list.selected?.path == "a.txt")
        // Gone, it is no longer chosen.
        list.update(repositories: GitRepositories.of([api]))
        #expect(list.chosen == nil)
        // A repository with nothing changed can be chosen by its heading.
        list.update(repositories: GitRepositories.of([api, Self.status("/w/clean")]))
        list.choose(1)
        #expect(list.chosen == 1)
        list.choose(5)
        #expect(list.chosen == 1, "no such repository")
    }

    @Test("Marks from several folders' trees are put together")
    func marksTogether() {
        let one = TreeMarks(Self.status("/w/api", [Self.entry("a.txt", .none, .modified)]), folder: "/w/api").under("0")
        let two = TreeMarks(Self.status("/w/lib", [Self.entry("a.txt", .none, .untracked)]), folder: "/w/lib").under("1")
        let both = one.merged(with: two)
        #expect(both.mark(of: "0/a.txt", folder: false) == .modified)
        #expect(both.mark(of: "1/a.txt", folder: false) == .added)
        #expect(both.mark(of: "0", folder: true) == .modified)
        #expect(both.mark(of: "1", folder: true) == .added)
        #expect(TreeMarks().merged(with: TreeMarks()).isEmpty)
    }
}
