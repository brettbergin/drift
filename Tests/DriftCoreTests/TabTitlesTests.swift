import Testing
@testable import DriftCore

/// What each tab of a window is called: its document's name, and for
/// documents whose names are the same, as much of where each is as
/// tells them apart.
@Suite("TabTitles")
struct TabTitlesTests {
    private func titles(_ paths: [String?]) -> [String] {
        TabTitles.unique(paths.map { path in
            (name: path.map { String($0.split(separator: "/").last ?? "") } ?? "untitled", path: path)
        })
    }

    @Test("A name no other tab has is the title")
    func plain() {
        #expect(titles(["/work/app/main.rs", "/work/app/lib.rs", nil]) == ["main.rs", "lib.rs", "untitled"])
        #expect(titles([]) == [])
    }

    @Test("Two files of one name are told apart by their folders")
    func twoOfAName() {
        #expect(titles(["/work/app/src/index.ts", "/work/app/lib/index.ts", "/work/app/README.md"])
            == ["index.ts - src", "index.ts - lib", "README.md"])
    }

    @Test("As many folders are named as it takes")
    func deeper() {
        #expect(titles(["/work/one/src/index.ts", "/work/two/src/index.ts"]) == ["index.ts - one/src", "index.ts - two/src"])
        // Three of a name: all of them say as much as the closest two need.
        #expect(titles(["/a/x/src/mod.rs", "/a/y/src/mod.rs", "/a/y/lib/mod.rs"])
            == ["mod.rs - x/src", "mod.rs - y/src", "mod.rs - y/lib"])
    }

    @Test("A file at the top of the disk has nothing more to say than its name")
    func atTheTop() {
        #expect(titles(["/notes.txt", "/work/notes.txt"]) == ["notes.txt - /", "notes.txt - work"])
    }

    @Test("Documents that were never saved keep the one name they have")
    func untitled() {
        #expect(titles([nil, nil, "/work/untitled"]) == ["untitled", "untitled", "untitled"])
    }

    @Test("The same file twice is not a reason to say where it is")
    func sameFile() {
        #expect(titles(["/work/a.txt", "/work/a.txt"]) == ["a.txt", "a.txt"])
    }
}
