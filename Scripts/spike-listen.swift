// M0 spike helper: print every probe message drift's processes post, with a
// millisecond timestamp, for a number of seconds.
// Usage: swift Scripts/spike-listen.swift [seconds]   (default 30)
import Foundation

let seconds = CommandLine.arguments.dropFirst().first.flatMap(Double.init) ?? 30
let formatter = DateFormatter()
formatter.dateFormat = "HH:mm:ss.SSS"
setvbuf(stdout, nil, _IOLBF, 0)

DistributedNotificationCenter.default().addObserver(
    forName: Notification.Name("com.brettbergin.drift.spike"),
    object: nil,
    queue: .main
) { note in
    print("\(formatter.string(from: Date())) \(note.object as? String ?? "(no message)")")
}
print("\(formatter.string(from: Date())) listening for \(Int(seconds))s")
RunLoop.main.run(until: Date().addingTimeInterval(seconds))
