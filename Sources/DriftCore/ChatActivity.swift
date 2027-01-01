import Foundation

/// An in-memory timeline for one request. Only the helper can report a check
/// result. A streaming region is provisional even when the provider finishes.
public struct ChatActivity {
    public enum Kind { case project, context, read, search, model, draft, rules, command, apply }
    public enum State { case running, waiting, done, proposed, passed, failed, skipped, stopped }
    public struct Entry: Equatable {
        public let kind: Kind
        public fileprivate(set) var state: State
        public fileprivate(set) var label: String
        public fileprivate(set) var detail: String
        public fileprivate(set) var files: [String] = []
        fileprivate var selection: String = ""
        public var description: String {
            ([label, detail, badge] + (files.count > 0 && kind == .rules ? files : []))
                .filter { !$0.isEmpty }.joined(separator: " · ")
        }
        public var badge: String {
            if !selection.isEmpty { return selection }
            switch state {
            case .running: return kind == .rules || kind == .command ? "Running" : ""
            case .waiting: return "Approval"
            case .passed: return "Passed"
            case .failed: return "Failed"
            case .skipped: return "Skipped"
            case .stopped: return "Stopped"
            default: return ""
            }
        }
    }

    public private(set) var entries: [Entry] = []
    public private(set) var state: State = .running
    public private(set) var headline = "Preparing request"
    public private(set) var finished = false
    public private(set) var hasFailure = false
    public init() {}

    public var summary: String {
        if state == .running, let item = entries.last, item.state == .running {
            return [item.label, item.detail].filter { !$0.isEmpty }.joined(separator: "  ")
        }
        return headline
    }

    /// The open list already identifies the active line. Count distinct
    /// files in the current proposal, including repeated edits to one path.
    public var expandedSummary: String {
        guard state == .running, entries.last?.kind == .draft, entries.last?.state == .running else {
            return summary
        }
        let reads = Set(entries.filter { $0.kind == .read && $0.state == .done }.flatMap(\.files)).count
        let drafts = Set(entries.reversed().prefix { $0.kind == .draft }.flatMap(\.files)).count
        let count = "\(drafts) \(drafts == 1 ? "draft" : "drafts")"
        return reads == 0 ? count : "\(reads) \(reads == 1 ? "file" : "files") read · \(count)"
    }

    private mutating func settle(_ outcome: State = .done) {
        guard var last = entries.last, last.state == .running || last.state == .waiting else { return }
        last.state = outcome
        if outcome == .done {
            switch last.kind {
            case .project: last.label = "Project scanned"
            case .model: last.label = "Model response"
            case .draft:
                last.state = .proposed
                last.label = ["Drafting edit":"Proposed edit", "Drafting file":"Proposed file",
                              "Planning move":"Proposed move", "Planning deletion":"Proposed deletion"][last.label] ?? last.label
            default: break
            }
        }
        entries[entries.count - 1] = last
    }

    private mutating func add(_ entry: Entry) {
        settle()
        if entries.count >= 128 { entries.removeFirst() }
        entries.append(entry)
        state = entry.state == .waiting ? .waiting : .running
        headline = entry.label
    }

    public mutating func wait(_ title: String) {
        guard !finished else { return }
        // An approval event can carry a more specific action (make target)
        // than the generic workspace confirmation that follows it.
        if entries.last?.state == .waiting { return }
        settle()
        headline = title
        state = .waiting
    }

    public mutating func resume(_ title: String, applying: Bool = false) {
        guard !finished else { return }
        if applying { add(Entry(kind: .apply, state: .running, label: title, detail: "")) }
        headline = title
        state = .running
    }

    public mutating func finish(_ outcome: State, _ title: String) {
        guard !finished else { return }
        settle(outcome)
        if entries.last?.kind == .apply && outcome == .done { entries[entries.count - 1].label = title }
        headline = title
        state = outcome
        finished = true
    }

    private static func path(_ value: Any?) -> String? {
        guard let path = value as? String, !path.isEmpty, path.utf8.count <= 4096,
              !path.hasPrefix("/"), !path.split(separator: "/").contains(".."),
              !path.unicodeScalars.contains(where: { CharacterSet.controlCharacters.contains($0) }) else { return nil }
        return path
    }

    /// Coalesce partial replacements. Never retain the frame's source rows.
    public mutating func preview(_ frame: [String: Any]) {
        guard !finished, let path = Self.path(frame["path"]), let op = frame["operation"] as? String,
              let label = ["edit":"Drafting edit", "create":"Drafting file", "move":"Planning move",
                           "delete":"Planning deletion"][op] else { return }
        var detail = path
        if op == "move", let target = Self.path(frame["to"]) { detail += " → \(target)" }
        if op == "edit", let line = frame["line"] as? Int, line > 0 { detail += ":\(line)" }
        let entry = Entry(kind: .draft, state: .running, label: label, detail: detail, files: [path])
        if entries.last == entry { return }
        if entries.last?.kind == .draft && entries.last?.files == [path] {
            entries[entries.count - 1] = entry
        } else {
            add(entry)
        }
    }

    /// Replace transient regions with the validated file list. In particular,
    /// never leave the last streamed line looking like the accepted change.
    public mutating func proposal(_ review: ChatReview, locked: Bool) {
        guard !finished else { return }
        while entries.last?.kind == .draft { entries.removeLast() }
        for file in review.files {
            let count = file.ids.filter { review.decisions[$0] == .accepted }.count
            let choice: String
            if !locked { choice = "" }
            else if count == 0 { choice = "Excluded" }
            else if count == file.ids.count { choice = "Kept" }
            else { choice = "\(count) of \(file.ids.count) kept" }
            let label = ["edit":"Proposed edit", "create":"New file", "move":"Proposed move",
                         "delete":"Proposed deletion"][file.kind] ?? "Proposed change"
            add(Entry(kind: .draft, state: .proposed, label: label, detail: file.label, files: [file.path], selection: choice))
        }
    }

    /// No display strings are taken from provider replies or shell output.
    public mutating func receive(_ event: [String: Any]) {
        guard !finished, let kind = event["kind"] as? String, let phase = event["state"] as? String else { return }
        let target = event["target"] as? String ?? ""
        let validTarget = ["test", "build", "lint"].contains(target)
        switch kind {
        case "project":
            add(Entry(kind: .project, state: .running, label: "Scanning project", detail: ""))
        case "context", "read":
            guard let name = Self.path(event["path"]) else { return }
            let read = kind == "read"
            let loading = phase == "running"
            let item = Entry(kind: read ? .read : .context, state: loading ? .running : .done,
                             label: read ? (loading ? "Reading" : "Read") : "Context", detail: name, files: [name])
            if read && entries.last?.kind == .read && entries.last?.files == [name] {
                entries[entries.count - 1] = item
            } else { add(item) }
            headline = "Preparing request"
        case "search":
            let detail: String
            if phase == "done", let count = event["scanned"] as? Int, let hits = event["matches"] as? Int {
                detail = "\(count) scanned · \(hits) matched"
            } else if let index = event["index"] as? Int, let total = event["total"] as? Int {
                detail = "\(index) of \(total) files"
            } else { return }
            let item = Entry(kind: .search, state: phase == "done" ? .done : .running, label: "Search", detail: detail)
            if entries.last?.kind == .search && entries.last?.state == .running {
                entries[entries.count - 1] = item
            } else { add(item) }
        case "model":
            guard let turn = event["turn"] as? Int, (1...6).contains(turn) else { return }
            if phase == "streaming", entries.last?.kind == .model {
                entries[entries.count - 1].label = "Receiving reply"
            } else if phase == "running" {
                hasFailure = false
                add(Entry(kind: .model, state: .running, label: "Waiting for model", detail: "Step \(turn)"))
            }
        case "rules":
            if phase == "running" {
                let paths = (event["files"] as? [String] ?? []).compactMap(Self.path)
                let step = validTarget ? "1 of 2" : (paths.count == 1 ? "1 file" : "\(paths.count) files")
                add(Entry(kind: .rules, state: .running, label: "Drift rules", detail: step, files: paths))
            } else if entries.last?.kind == .rules && ["failed", "passed"].contains(phase) {
                hasFailure = phase == "failed"
                settle(hasFailure ? .failed : .passed)
                headline = hasFailure ? "Drift rules failed" : "Drift rules passed"
            }
        case "command" where validTarget:
            let label = "make \(target)"
            guard let outcome: State = ["preparing":.running, "waiting":.waiting, "running":.running,
                                         "passed":.passed, "failed":.failed, "skipped":.skipped][phase] else { return }
            let item = Entry(kind: .command, state: outcome, label: label, detail: phase == "preparing" ? "Preparing" : "2 of 2")
            if entries.last?.kind == .command {
                entries[entries.count - 1] = item
            } else { add(item) }
            state = outcome == .waiting ? .waiting : .running
            hasFailure = outcome == .failed || outcome == .skipped
            headline = outcome == .waiting ? "Approve \(label)" : item.description
        default: return
        }
    }
}
