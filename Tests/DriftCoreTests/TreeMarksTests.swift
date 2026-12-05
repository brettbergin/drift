import Testing
@testable import DriftCore

/// Which rows of a folder's tree are marked as changed, and how, from
/// how git says the repository stands.
@Suite("TreeMarks")
struct TreeMarksTests {
    private static let root = "/work/repo"

    private static func entry(
        _ path: String, _ index: Git.Change = .none, _ worktree: Git.Change = .none,
        from: String? = nil, conflicted: Bool = false
    ) -> Git.Entry {
        Git.Entry(path: path, from: from, index: index, worktree: worktree, conflicted: conflicted)
    }

    private static func status(_ entries: [Git.Entry]) -> Git.Status {
        Git.Status(repository: true, root: root, head: Git.Head(branch: "main"), entries: entries)
    }

    @Test("A file is marked new, changed, or gone, staged or not")
    func files() {
        let marks = TreeMarks(Self.status([
            Self.entry("new.txt", .none, .untracked),
            Self.entry("staged-new.txt", .added, .none),
            Self.entry("added-then-changed.txt", .added, .modified),
            Self.entry("changed.txt", .none, .modified),
            Self.entry("staged.txt", .modified, .none),
            Self.entry("renamed.txt", .renamed, .none, from: "old.txt"),
            Self.entry("typed.txt", .typeChanged, .none),
            Self.entry("deleted.txt", .none, .deleted),
            Self.entry("kept-out.txt", .deleted, .none),
            Self.entry("both.txt", .modified, .modified, conflicted: true),
        ]), folder: Self.root)
        #expect(marks.mark(of: "new.txt", folder: false) == .added)
        #expect(marks.mark(of: "staged-new.txt", folder: false) == .added)
        #expect(marks.mark(of: "added-then-changed.txt", folder: false) == .added, "still new to the repository")
        #expect(marks.mark(of: "changed.txt", folder: false) == .modified)
        #expect(marks.mark(of: "staged.txt", folder: false) == .modified)
        #expect(marks.mark(of: "renamed.txt", folder: false) == .modified)
        #expect(marks.mark(of: "typed.txt", folder: false) == .modified)
        #expect(marks.mark(of: "deleted.txt", folder: false) == .deleted)
        #expect(marks.mark(of: "kept-out.txt", folder: false) == .deleted, "git rm --cached: gone from the next commit")
        #expect(marks.mark(of: "both.txt", folder: false) == .modified)
        #expect(marks.mark(of: "same.txt", folder: false) == nil, "what has not changed is not marked")
        #expect(marks.mark(of: "old.txt", folder: false) == nil, "a renamed file's old name is not a row")
    }

    @Test("What git ignores is not marked")
    func ignored() {
        let marks = TreeMarks(Self.status([Self.entry("build.log", .none, .ignored)]), folder: Self.root)
        #expect(marks.mark(of: "build.log", folder: false) == nil)
        #expect(marks.isEmpty)
    }

    @Test("A folder is marked if anything in it, however deep, has changed: as that is, or as changed if it is mixed")
    func folders() {
        let marks = TreeMarks(Self.status([
            Self.entry("src/core/lib.rs", .none, .modified),
            Self.entry("src/core/new.rs", .none, .untracked),
            Self.entry("fresh/one.txt", .none, .untracked),
            Self.entry("fresh/deeper/two.txt", .added, .none),
            Self.entry("old/gone.txt", .none, .deleted),
            Self.entry("moved/to.txt", .renamed, .none, from: "was/from.txt"),
        ]), folder: Self.root)
        #expect(marks.mark(of: "src", folder: true) == .modified)
        #expect(marks.mark(of: "src/core", folder: true) == .modified)
        #expect(marks.mark(of: "fresh", folder: true) == .added, "everything in it is new")
        #expect(marks.mark(of: "fresh/deeper", folder: true) == .added)
        #expect(marks.mark(of: "old", folder: true) == .deleted, "it holds only what is gone")
        #expect(marks.mark(of: "was", folder: true) == .deleted, "what was renamed is gone from where it was")
        #expect(marks.mark(of: "moved", folder: true) == .modified)
        #expect(marks.mark(of: "docs", folder: true) == nil)
        #expect(marks.mark(of: "sr", folder: true) == nil, "a name's start is not a folder")
        #expect(marks.mark(of: "src", folder: false) == nil, "a file named as a folder of changes is not one")
    }

    @Test("In a folder inside the repository, paths are the tree's own, and what is outside it is not marked")
    func inside() {
        let marks = TreeMarks(Self.status([
            Self.entry("app/src/main.rs", .none, .modified),
            Self.entry("app/README.md", .none, .untracked),
            Self.entry("other/x.txt", .none, .modified),
        ]), folder: Self.root + "/app")
        #expect(marks.mark(of: "src/main.rs", folder: false) == .modified)
        #expect(marks.mark(of: "src", folder: true) == .modified)
        #expect(marks.mark(of: "README.md", folder: false) == .added)
        #expect(marks.mark(of: "other/x.txt", folder: false) == nil)
        #expect(marks.mark(of: "other", folder: true) == nil)
        #expect(marks.mark(of: "app", folder: true) == nil, "the folder itself is not a row of its tree")
    }

    @Test("A folder beside the repository's, whose name starts the same, is not in it")
    func beside() {
        let marks = TreeMarks(Self.status([Self.entry("a.txt", .none, .modified)]), folder: Self.root + "-other")
        #expect(marks.isEmpty)
        #expect(marks.mark(of: "a.txt", folder: false) == nil)
    }

    @Test("No repository, no marks")
    func none() {
        let marks = TreeMarks(nil, folder: Self.root)
        #expect(marks.isEmpty)
        #expect(TreeMarks().isEmpty)
    }

    @Test("Each mark has the place of its colour in the look's change marks: new, changed, gone")
    func colours() {
        #expect([TreeMark.added, .modified, .deleted].map(\.changeMark) == [0, 1, 2])
    }

    @Test("In a tree of several folders, the marks are under the folder's own top row, which is marked too")
    func underATopRow() {
        let marks = TreeMarks(Self.status([Self.entry("src/changed.txt", .none, .modified)]), folder: Self.root).under("1")
        #expect(marks.mark(of: "1/src/changed.txt", folder: false) == .modified)
        #expect(marks.mark(of: "1/src", folder: true) == .modified)
        #expect(marks.mark(of: "1", folder: true) == .modified)
        #expect(marks.mark(of: "src/changed.txt", folder: false) == nil)
        #expect(TreeMarks().under("0").isEmpty)
    }
}
