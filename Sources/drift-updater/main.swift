// The helper that replaces the app during an update.
//
// The app cannot replace its own bundle while it runs, so it copies this
// helper out of the bundle, starts it, and quits. The helper waits for the
// app to exit, swaps the bundles, starts the new app, and waits for it to
// confirm that it launched. If it does not, the old bundle goes back.
//
//   drift-updater --pid N --current APP --staged APP --backup PATH
//                 --health FILE --expect VERSION --result FILE
//                 [--staging DIR] [--timeout S]
//
// Exit 0: updated. 2: rolled back. 1: could not install (old app untouched).

import AppKit
import DriftCore

func value(_ flag: String) -> String? {
    let arguments = CommandLine.arguments
    guard let index = arguments.firstIndex(of: flag), index + 1 < arguments.count else { return nil }
    return arguments[index + 1]
}

func require(_ flag: String) -> String {
    guard let found = value(flag) else {
        FileHandle.standardError.write(Data("drift-updater: missing \(flag)\n".utf8))
        exit(64)
    }
    return found
}

let appPID = pid_t(require("--pid")) ?? 0
let swap = BundleSwap(
    current: URL(fileURLWithPath: require("--current")),
    staged: URL(fileURLWithPath: require("--staged")),
    backup: URL(fileURLWithPath: require("--backup"))
)
let healthFile = URL(fileURLWithPath: require("--health"))
let expected = require("--expect")
let resultFile = URL(fileURLWithPath: require("--result"))
let timeout = value("--timeout").flatMap(Double.init) ?? 10

/// The scratch folder the app unpacked into (and copied this helper to).
let staging = value("--staging").map { URL(fileURLWithPath: $0) }

func finish(_ outcome: String, code: Int32) -> Never {
    try? Data((outcome + "\n").utf8).write(to: resultFile, options: .atomic)
    // Nothing in the scratch folder is needed once the outcome is settled.
    if let staging {
        try? FileManager.default.removeItem(at: staging)
    }
    exit(code)
}

/// Starts the app through LaunchServices, as the user would.
func launch(_ app: URL, arguments: [String]) {
    let open = Process()
    open.executableURL = URL(fileURLWithPath: "/usr/bin/open")
    // LaunchServices starts an app with its own environment, not ours.
    // What says where drift keeps its session and reads its config goes
    // along, so that the drift that comes back is the one that left.
    var options = ["-n"]
    if Bundle(url: app)?.infoDictionary?["DriftUpdateTestFeed"] as? Bool == true {
        options.append("-g")
    }
    for name in ["DRIFT_SESSION_FILE", "DRIFT_CONFIG_DIR", "XDG_CONFIG_HOME"] {
        if let value = ProcessInfo.processInfo.environment[name], !value.isEmpty {
            options += ["--env", "\(name)=\(value)"]
        }
    }
    open.arguments = options + [app.path, "--args"] + arguments
    try? open.run()
    open.waitUntilExit()
}

/// Every running copy of the app at `url`.
func running(at url: URL) -> [NSRunningApplication] {
    NSWorkspace.shared.runningApplications.filter {
        $0.bundleURL?.standardizedFileURL == url.standardizedFileURL
    }
}

// Our own session, so nothing that ends the app's process group ends us.
setsid()

// 1. Wait for the app to be gone. It may first ask about unsaved
// changes, so this is patient; a quit that is cancelled ends the wait
// from the app's side (it stops this helper).
let deadline = Date().addingTimeInterval(300)
while kill(appPID, 0) == 0, Date() < deadline {
    usleep(50000)
}
guard kill(appPID, 0) != 0 else {
    finish("failed: the app (pid \(appPID)) did not exit", code: 1)
}

// 2. Swap. On failure the installed app is as it was; start it again.
do {
    try swap.install()
} catch {
    launch(swap.current, arguments: ["--update-failed"])
    finish("failed: \(error)", code: 1)
}

// 3. Start the new app and wait for it to say it is up.
try? FileManager.default.removeItem(at: healthFile)
launch(swap.current, arguments: ["--confirm-update", healthFile.path])
let healthDeadline = Date().addingTimeInterval(timeout)
var confirmed = false
while Date() < healthDeadline {
    if let data = try? Data(contentsOf: healthFile),
       String(decoding: data, as: UTF8.self).trimmingCharacters(in: .whitespacesAndNewlines) == expected {
        confirmed = true
        break
    }
    usleep(50000)
}

if confirmed {
    swap.commit()
    finish("updated \(expected)", code: 0)
}

// 4. The new app never confirmed: put the old one back.
for app in running(at: swap.current) {
    app.forceTerminate()
}
usleep(300_000)
do {
    try swap.rollBack()
} catch {
    finish("failed: the new version did not start and the old one could not be restored: \(error)", code: 1)
}
launch(swap.current, arguments: ["--update-rolled-back"])
finish("rolled-back", code: 2)
