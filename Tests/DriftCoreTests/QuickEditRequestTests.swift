import Foundation
import Testing
@testable import DriftCore

@Suite("QuickEditRequest")
struct QuickEditRequestTests {
    @Test("Accepts drift://quick-edit with an absolute path", arguments: [
        ("drift://quick-edit?path=/Users/me/code/app.py", "/Users/me/code/app.py"),
        ("drift://quick-edit?path=/tmp/a%20b.py", "/tmp/a b.py"),
        ("drift://quick-edit?path=%2Ftmp%2Fx.rs", "/tmp/x.rs"),
        ("drift://quick-edit?path=/tmp/q%3Fa%3D1%26b.txt", "/tmp/q?a=1&b.txt"),
        ("drift://quick-edit?other=1&path=/tmp/x.rs", "/tmp/x.rs"),
        ("DRIFT://QUICK-EDIT?path=/tmp/x.rs", "/tmp/x.rs"),
    ])
    func accepts(text: String, path: String) throws {
        let url = try #require(URL(string: text))
        #expect(QuickEditRequest(url: url)?.path == path)
    }

    @Test("Rejects every other shape", arguments: [
        "drift://quick-edit",
        "drift://quick-edit?path=",
        "drift://quick-edit?path=relative/file.py",
        "drift://quick-edit?path=./file.py",
        "drift://quick-edit?path=~/file.py",
        "drift://quick-edit?file=/tmp/x.rs",
        "drift://quick-edit?path=/tmp/a&path=/tmp/b",
        "drift://quick-edit?path=/tmp/a%00b",
        "drift://open?path=/tmp/x.rs",
        "drift://?path=/tmp/x.rs",
        "drift:quick-edit?path=/tmp/x.rs",
        "drift://quick-edit/extra?path=/tmp/x.rs",
        "drift://user@quick-edit?path=/tmp/x.rs",
        "drift://quick-edit:80?path=/tmp/x.rs",
        "drift://quick-edit?path=/tmp/x.rs#fragment",
        "http://quick-edit?path=/tmp/x.rs",
        "file:///tmp/x.rs",
    ])
    func rejects(text: String) throws {
        let url = try #require(URL(string: text))
        #expect(QuickEditRequest(url: url) == nil)
    }

    @Test("Builds a URL that parses back to the same path", arguments: [
        "/Users/me/code/app.py",
        "/tmp/a b.py",
        "/tmp/q?a=1&b=2#c.txt",
        "/tmp/100%.txt",
        "/tmp/caf\u{00E9}/\u{6587}\u{4EF6}.rs",
    ])
    func roundTrips(path: String) throws {
        let url = try #require(QuickEditRequest.url(forPath: path))
        #expect(url.scheme == "drift")
        #expect(QuickEditRequest(url: url)?.path == path)
    }

    @Test("Does not build a URL for a path it would reject", arguments: ["", "relative.py", "~/x.py"])
    func refusesToBuild(path: String) {
        #expect(QuickEditRequest.url(forPath: path) == nil)
    }
}
