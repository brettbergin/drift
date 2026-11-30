// drift-wait: opens files in drift and returns when their windows have
// closed. `drift --wait file` runs this, which is how git and other
// programs use drift as their editor.
//
// Usage: drift-wait <file>...
// It sits in the app at Contents/Helpers and opens files in that app.
//
// Exit status:
//    0  every window has closed
//   64  no file named
//   66  a file does not exist, or drift could not open it
//   69  drift could not be started, or never answered
//   70  drift went away while a window was still open

import DriftCore
import Foundation

func fail(_ message: String, status: Int32) -> Never {
    FileHandle.standardError.write(Data("drift: \(message)\n".utf8))
    exit(status)
}

let files = CommandLine.arguments.dropFirst()
guard !files.isEmpty else { fail("usage: drift --wait <file>...", status: 64) }

// <app>/Contents/Helpers/drift-wait
guard let helper = Bundle.main.executableURL?.resolvingSymlinksInPath() else {
    fail("cannot tell where drift is installed", status: 69)
}
let app = helper.deletingLastPathComponent().deletingLastPathComponent().deletingLastPathComponent()
guard app.pathExtension == "app" else {
    fail("\(helper.path) is not inside the drift app", status: 69)
}

/// The requests whose windows are still open, by token.
var waiting: [String: String] = [:]
/// The drift processes that said they opened one.
var answered: Set<Int32> = []
var refused: [String] = []

let observer = DistributedNotificationCenter.default().addObserver(
    forName: WaitNotice.name, object: nil, queue: .main
) { note in
    // Only notices about requests this run made; anyone can post one.
    guard let token = note.object as? String, let path = waiting[token],
          let notice = WaitNotice(userInfo: note.userInfo)
    else { return }
    switch notice {
    case let .opened(pid):
        answered.insert(pid)
    case .closed:
        waiting[token] = nil
    case .refused:
        waiting[token] = nil
        refused.append(path)
    }
}

for file in files {
    let path = URL(fileURLWithPath: file).standardizedFileURL.path
    var isDirectory: ObjCBool = false
    guard FileManager.default.fileExists(atPath: path, isDirectory: &isDirectory), !isDirectory.boolValue else {
        fail("\(file) does not exist", status: 66)
    }
    let token = WaitRequest.makeToken()
    guard let url = WaitRequest.url(forPath: path, token: token) else {
        fail("cannot ask drift to open \(file)", status: 66)
    }
    waiting[token] = path
    // Through `open`, so drift is started if it is not running, and so it
    // is this copy of drift that gets the request.
    let open = Process()
    open.executableURL = URL(fileURLWithPath: "/usr/bin/open")
    open.arguments = ["-a", app.path, url.absoluteString]
    do {
        try open.run()
    } catch {
        fail("cannot start drift: \(error.localizedDescription)", status: 69)
    }
    open.waitUntilExit()
    guard open.terminationStatus == 0 else {
        fail("cannot start drift at \(app.path)", status: 69)
    }
}

let started = Date()
while !waiting.isEmpty {
    RunLoop.main.run(mode: .default, before: Date(timeIntervalSinceNow: 0.25))
    if answered.isEmpty {
        // Not a word: drift did not start, or is too old to know how.
        if Date().timeIntervalSince(started) > 30 {
            fail("drift did not answer", status: 69)
        }
    } else if answered.allSatisfy({ kill($0, 0) != 0 && errno == ESRCH }) {
        // drift says when a window closes and when it quits. Gone
        // without saying so, it crashed or was killed.
        fail("drift went away before the window was closed", status: 70)
    }
}
DistributedNotificationCenter.default().removeObserver(observer)

if let path = refused.first {
    fail("drift could not open \(path)", status: 66)
}
exit(0)
