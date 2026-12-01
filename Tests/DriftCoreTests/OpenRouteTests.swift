import Foundation
import Testing
@testable import DriftCore

/// Where a file that was asked for opens, and the request `drift file`
/// sends so that drift can tell it from a file opened in Finder.
@Suite("Opening a file")
struct OpenRouteTests {
    // MARK: Where it opens

    private func route(
        _ asked: OpenRoute.Asked, isOpen: Bool = false, inFolderWindow: Bool = false, hasFront: Bool = true
    ) -> OpenRoute {
        OpenRoute.route(asked: asked, isOpen: isOpen, hasFolderWindow: inFolderWindow, hasFrontWindow: hasFront)
    }

    @Test("A file that is already open is shown where it is, whoever asks")
    func alreadyOpen() {
        for asked in [OpenRoute.Asked.here, .fromFinder, .forWaiter] {
            #expect(route(asked, isOpen: true) == .whereItIs)
            #expect(route(asked, isOpen: true, inFolderWindow: true) == .whereItIs)
        }
    }

    @Test("A file in a folder a window is on opens as a tab of that window")
    func inAFolderWindow() {
        #expect(route(.here, inFolderWindow: true) == .folderWindow)
        #expect(route(.fromFinder, inFolderWindow: true) == .folderWindow)
    }

    @Test("A file asked for from drift or from `drift file` is a tab of the window in front")
    func here() {
        #expect(route(.here) == .frontWindow)
        #expect(route(.here, hasFront: false) == .ownWindow, "with no window, one of its own")
    }

    @Test("A file opened from Finder, with no window on its folder, lands in Quick Edit")
    func fromFinder() {
        #expect(route(.fromFinder) == .quickEdit)
        #expect(route(.fromFinder, hasFront: false) == .quickEdit)
    }

    @Test("A file something is waiting on has a window of its own, wherever it is")
    func forWaiter() {
        #expect(route(.forWaiter) == .ownWindow)
        #expect(route(.forWaiter, inFolderWindow: true) == .ownWindow)
    }

    // MARK: The request `drift file` sends

    @Test("Accepts drift://open with an absolute path", arguments: [
        ("drift://open?path=/Users/me/code/app.py", "/Users/me/code/app.py"),
        ("drift://open?path=/tmp/a%20b.py", "/tmp/a b.py"),
        ("drift://open?path=%2Ftmp%2Fx.rs", "/tmp/x.rs"),
        ("drift://open?path=/tmp/q%3Fa%3D1%26b.txt", "/tmp/q?a=1&b.txt"),
        ("DRIFT://OPEN?path=/tmp/x.rs", "/tmp/x.rs"),
    ])
    func accepts(text: String, path: String) throws {
        let url = try #require(URL(string: text))
        #expect(OpenRequest(url: url)?.path == path)
    }

    @Test("Rejects every other shape", arguments: [
        "drift://open",
        "drift://open?path=",
        "drift://open?path=relative/file.py",
        "drift://open?path=~/file.py",
        "drift://open?file=/tmp/x.rs",
        "drift://open?path=/tmp/a&path=/tmp/b",
        "drift://open?path=/tmp/a%00b",
        "drift://quick-edit?path=/tmp/x.rs",
        "drift://wait?path=/tmp/x.rs&token=abcdefgh",
        "drift://open/extra?path=/tmp/x.rs",
        "drift://user@open?path=/tmp/x.rs",
        "drift://open:80?path=/tmp/x.rs",
        "drift://open?path=/tmp/x.rs#fragment",
        "http://open?path=/tmp/x.rs",
        "file:///tmp/x.rs",
    ])
    func rejects(text: String) throws {
        let url = try #require(URL(string: text))
        #expect(OpenRequest(url: url) == nil)
    }

    @Test("Builds a URL that parses back to the same path", arguments: [
        "/Users/me/code/app.py",
        "/tmp/a b.py",
        "/tmp/q?a=1&b=2#c.txt",
        "/tmp/100%.txt",
        "/tmp/caf\u{00E9}/\u{6587}\u{4EF6}.rs",
    ])
    func roundTrips(path: String) throws {
        let url = try #require(OpenRequest.url(forPath: path))
        #expect(url.scheme == "drift")
        #expect(OpenRequest(url: url)?.path == path)
        #expect(QuickEditRequest(url: url) == nil, "and is nobody else's request")
    }

    @Test("The launcher writes the same URL, a byte at a time", arguments: [
        "/Users/me/code/app.py",
        "/tmp/a b.py",
        "/tmp/q?a=1&b=2#c.txt",
        "/tmp/100%.txt",
        "/tmp/caf\u{00E9}/\u{6587}\u{4EF6}.rs",
        "/tmp/it's \"quoted\" & $HOME.txt",
    ])
    func launcherEncoding(path: String) throws {
        // Scripts/drift has no URL library: it keeps letters, digits,
        // and -._~/ and writes every other byte as %XX.
        let encoded = OpenRequest.launcherEncoded(path)
        #expect(encoded.utf8.allSatisfy { byte in
            (UInt8(ascii: "a")...UInt8(ascii: "z")).contains(byte) || (UInt8(ascii: "A")...UInt8(ascii: "Z")).contains(byte)
                || (UInt8(ascii: "0")...UInt8(ascii: "9")).contains(byte) || "-._~/%".utf8.contains(byte)
        })
        let url = try #require(URL(string: "drift://open?path=" + encoded))
        #expect(OpenRequest(url: url)?.path == path)
    }

    @Test("And the launcher itself, run, writes what is expected of it", arguments: [
        "/Users/me/code/app.py",
        "/tmp/a b.py",
        "/tmp/q?a=1&b=2#c.txt",
        "/tmp/100%.txt",
        "/tmp/caf\u{00E9}/\u{6587}\u{4EF6}.rs",
        "/tmp/it's \"quoted\" & $HOME.txt",
    ])
    func launcherScript(path: String) throws {
        // The function as Scripts/drift has it, cut out and run on the
        // path: the script and `launcherEncoded` are two writings of
        // one rule, and this is what holds them together.
        let script = URL(fileURLWithPath: #filePath)
            .deletingLastPathComponent().deletingLastPathComponent().deletingLastPathComponent()
            .appendingPathComponent("Scripts/drift")
        let source = try String(contentsOf: script, encoding: .utf8)
        let start = try #require(source.range(of: "encoded() {\n"))
        let end = try #require(source.range(of: "\n}\n", range: start.upperBound..<source.endIndex))
        let function = String(source[start.lowerBound..<end.upperBound])
        let process = Process()
        process.executableURL = URL(fileURLWithPath: "/bin/bash")
        // The path goes in as bytes on standard input: as an argument
        // it would be handed over rewritten, an accented letter as the
        // plain letter and its accent, and that is another path.
        process.arguments = ["-c", function + "encoded \"$(cat)\""]
        let (input, output) = (Pipe(), Pipe())
        process.standardInput = input
        process.standardOutput = output
        try process.run()
        input.fileHandleForWriting.write(Data(path.utf8))
        try input.fileHandleForWriting.close()
        process.waitUntilExit()
        let written = String(decoding: output.fileHandleForReading.readDataToEndOfFile(), as: UTF8.self)
        #expect(process.terminationStatus == 0)
        #expect(written == OpenRequest.launcherEncoded(path))
    }

    // MARK: Asking whether drift is there

    @Test("A preview asks whether drift is there under one name and is answered under another")
    func ping() {
        #expect(QuickEditRequest.pingName != QuickEditRequest.pongName)
        #expect(QuickEditRequest.pingName != QuickEditRequest.notificationName)
        #expect(QuickEditRequest.pingName.rawValue.hasPrefix("com.brettbergin.drift."))
        #expect(QuickEditRequest.pongName.rawValue.hasPrefix("com.brettbergin.drift."))
    }
}
