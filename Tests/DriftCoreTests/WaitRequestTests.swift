import Foundation
import Testing
@testable import DriftCore

/// `drift --wait file`: a request to open a file and say when its window
/// has closed, and what drift says back.
@Suite("WaitRequest")
struct WaitRequestTests {
    @Test("Accepts drift://wait with an absolute path and a token", arguments: [
        ("drift://wait?path=/tmp/COMMIT_EDITMSG&token=0F6B2D3A-1C1E-4B7B-9D56-2A0B8E6F4C11", "/tmp/COMMIT_EDITMSG", "0F6B2D3A-1C1E-4B7B-9D56-2A0B8E6F4C11"),
        ("drift://wait?token=abcdefgh&path=/tmp/a%20b.txt", "/tmp/a b.txt", "abcdefgh"),
        ("DRIFT://WAIT?path=%2Ftmp%2Fx&token=abc-123-XYZ", "/tmp/x", "abc-123-XYZ"),
        ("drift://wait?path=/tmp/x&token=abcdefgh&other=1", "/tmp/x", "abcdefgh"),
    ])
    func accepts(text: String, path: String, token: String) throws {
        let url = try #require(URL(string: text))
        let request = try #require(WaitRequest(url: url))
        #expect(request.path == path)
        #expect(request.token == token)
    }

    @Test("Rejects every other shape", arguments: [
        "drift://wait",
        "drift://wait?path=/tmp/x",
        "drift://wait?token=abcdefgh",
        "drift://wait?path=&token=abcdefgh",
        "drift://wait?path=relative.txt&token=abcdefgh",
        "drift://wait?path=~/x&token=abcdefgh",
        "drift://wait?path=/tmp/a%00b&token=abcdefgh",
        "drift://wait?path=/tmp/x&path=/tmp/y&token=abcdefgh",
        "drift://wait?path=/tmp/x&token=abcdefgh&token=ijklmnop",
        // A token is 8 to 64 letters, digits, and hyphens: it is sent
        // back as it came, so it may not be anything else.
        "drift://wait?path=/tmp/x&token=short",
        "drift://wait?path=/tmp/x&token=",
        "drift://wait?path=/tmp/x&token=has%20space1",
        "drift://wait?path=/tmp/x&token=semi;colon1",
        "drift://wait?path=/tmp/x&token=abcdefgh%0A",
        "drift://wait?path=/tmp/x&token=\(String(repeating: "a", count: 65))",
        "drift://quick-edit?path=/tmp/x&token=abcdefgh",
        "drift://wait/extra?path=/tmp/x&token=abcdefgh",
        "drift://user@wait?path=/tmp/x&token=abcdefgh",
        "drift://wait:80?path=/tmp/x&token=abcdefgh",
        "drift://wait?path=/tmp/x&token=abcdefgh#fragment",
        "http://wait?path=/tmp/x&token=abcdefgh",
    ])
    func rejects(text: String) throws {
        let url = try #require(URL(string: text))
        #expect(WaitRequest(url: url) == nil)
    }

    @Test("Builds a URL that parses back to the same request", arguments: [
        "/Users/me/code/.git/COMMIT_EDITMSG", "/tmp/a b.txt", "/tmp/q?a=1&b=2#c.txt", "/tmp/caf\u{00E9}.txt",
    ])
    func roundTrips(path: String) throws {
        let token = WaitRequest.makeToken()
        let url = try #require(WaitRequest.url(forPath: path, token: token))
        let request = try #require(WaitRequest(url: url))
        #expect(request.path == path)
        #expect(request.token == token)
    }

    @Test("Does not build a URL it would reject")
    func refusesToBuild() {
        #expect(WaitRequest.url(forPath: "relative.txt", token: "abcdefgh") == nil)
        #expect(WaitRequest.url(forPath: "/tmp/x", token: "short") == nil)
        #expect(WaitRequest.url(forPath: "/tmp/x", token: "not a token") == nil)
    }

    @Test("A made token is a token, and no two are the same")
    func tokens() {
        let (first, second) = (WaitRequest.makeToken(), WaitRequest.makeToken())
        #expect(WaitRequest.isToken(first))
        #expect(WaitRequest.isToken(second))
        #expect(first != second)
        #expect(!WaitRequest.isToken("short"))
        #expect(!WaitRequest.isToken("under_score"))
    }

    @Test("A quick-edit URL is not a wait request, and the other way round")
    func separateFromQuickEdit() throws {
        let wait = try #require(WaitRequest.url(forPath: "/tmp/x", token: "abcdefgh"))
        #expect(QuickEditRequest(url: wait) == nil)
        let quick = try #require(QuickEditRequest.url(forPath: "/tmp/x"))
        #expect(WaitRequest(url: quick) == nil)
    }
}

@Suite("WaitNotice")
struct WaitNoticeTests {
    @Test("Each notice survives the trip through a notification's user info", arguments: [
        WaitNotice.opened(pid: 4242), .closed, .refused,
    ])
    func roundTrips(notice: WaitNotice) {
        #expect(WaitNotice(userInfo: notice.userInfo) == notice)
        // Distributed notifications carry property lists: the values
        // arrive as NSString and NSNumber.
        let bridged = NSDictionary(dictionary: notice.userInfo) as? [AnyHashable: Any]
        #expect(WaitNotice(userInfo: bridged) == notice)
    }

    @Test("Anything else is not a notice", arguments: [
        [:], ["state": "opened"], ["state": "opened", "pid": "many"], ["state": "opened", "pid": -4],
        ["state": "finished"], ["pid": 12], ["state": 3],
    ] as [[String: any Sendable]])
    func rejects(userInfo: [String: any Sendable]) {
        #expect(WaitNotice(userInfo: userInfo) == nil)
        #expect(WaitNotice(userInfo: nil) == nil)
    }
}
