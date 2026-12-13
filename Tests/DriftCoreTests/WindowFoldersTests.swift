import Foundation
import Testing
@testable import DriftCore

/// The folders of one window as paths: what each top row of the tree is
/// called, whether a folder chosen is new to the window, and where each
/// row of a tree of several folders comes from.
@Suite("Window folders")
struct WindowFoldersTests {
    @Test("Shared suffixes show the shortest unique parent")
    func sharedSuffixes() {
        let roots = ["/one/src/api", "/two/src/api", "/two/dev/api"]
        for n in [2, 3] {
            let labels = WindowFolders.labels(for: Array(roots.prefix(n)))
            #expect(labels.map(\.text) == Array(["api - one/src", "api - two/src", "api - dev"].prefix(n)))
        }
    }

    // MARK: Names

    @Test("Each folder is called by its name, and the parent's name is added only where two names are the same")
    func labels() {
        let labels = WindowFolders.labels(for: ["/Users/me/work/api", "/Users/me/lib", "/Users/me/fork/api"])
        #expect(labels == [
            WindowFolders.Label(name: "api", parent: "work"),
            WindowFolders.Label(name: "lib", parent: nil),
            WindowFolders.Label(name: "api", parent: "fork"),
        ])
        #expect(labels[0].text == "api - work")
        #expect(labels[1].text == "lib")
    }

    @Test("A folder at the top of the disk is called by its path")
    func rootLabel() {
        #expect(WindowFolders.labels(for: ["/"]) == [WindowFolders.Label(name: "/", parent: nil)])
    }

    // MARK: Where a folder chosen goes

    @Test("A folder the window does not have, inside none of them and holding none, is new")
    func new() {
        #expect(WindowFolders.placement(of: "/Users/me/lib", among: ["/Users/me/api"]) == .new)
        #expect(WindowFolders.placement(of: "/Users/me/api-old", among: ["/Users/me/api"]) == .new, "a name that only starts the same")
        #expect(WindowFolders.placement(of: "/Users/me/api", among: []) == .new)
    }

    @Test("A folder the window has already is that one, with or without a slash at its end")
    func already() {
        let roots = ["/Users/me/api", "/Users/me/lib"]
        #expect(WindowFolders.placement(of: "/Users/me/lib", among: roots) == .already(1))
        #expect(WindowFolders.placement(of: "/Users/me/lib/", among: roots) == .already(1))
    }

    @Test("A folder inside one the window has is that one's, by its path from it")
    func inside() {
        let roots = ["/Users/me/api", "/Users/me/lib"]
        #expect(WindowFolders.placement(of: "/Users/me/lib/src/ui", among: roots) == .inside(1, "src/ui"))
    }

    @Test("A folder holding ones the window has says which")
    func holds() {
        let roots = ["/Users/me/code/api", "/Users/me/other", "/Users/me/code/lib"]
        #expect(WindowFolders.placement(of: "/Users/me/code", among: roots) == .holds([0, 2]))
    }

    // MARK: Order

    @Test("A folder moved goes to the place it was dropped on, either way")
    func moving() {
        let order = ["a", "b", "c", "d"]
        #expect(WindowFolders.moving(order, from: 0, to: 2) == ["b", "c", "a", "d"])
        #expect(WindowFolders.moving(order, from: 3, to: 1) == ["a", "d", "b", "c"])
        #expect(WindowFolders.moving(order, from: 1, to: 1) == order)
        #expect(WindowFolders.moving(order, from: 1, to: 9) == ["a", "c", "d", "b"], "past the end is the end")
        #expect(WindowFolders.moving(order, from: 7, to: 0) == order, "nothing there, nothing moves")
    }

    // MARK: The tree's paths

    @Test("A row of a tree of several folders says which folder it is of, and its path from that folder")
    func treePaths() {
        #expect(WindowFolders.treePath(folder: 1, "src/main.rs") == "1/src/main.rs")
        #expect(WindowFolders.treePath(folder: 0, "") == "0")
        #expect(WindowFolders.split("1/src/main.rs")! == (1, "src/main.rs"))
        #expect(WindowFolders.split("0")! == (0, ""))
        #expect(WindowFolders.split("") == nil)
        #expect(WindowFolders.split("src/main.rs") == nil)
        #expect(WindowFolders.split("-1/a") == nil)
    }
}
