import Foundation

/// An in-memory timeline for one request. Only the helper can report a check
/// result. A streaming region is provisional even when the provider finishes.
public struct ChatActivity {
    public enum Kind { case project, context, read, search, model, draft, rules, command, apply }
    public enum State { case running, waiting, done, proposed, passed, failed, skipped, stopped }
    public enum Snapshot: Equatable {
        case source(String)
        case region(DiffSheet)
        case proposal(ChatReview.File)
    }

    /// A location is a range in this specific output and a small slice of
    /// the checked text. Neither the path nor the label is a URL to open.
    public struct Location: Equatable {
        public let path: String
        public let line: Int
        public let first: Int
        public let text: String
        public let link: NSRange
        public let highlight: NSRange

        fileprivate init?(_ value: [String: Any], output: NSString) {
            guard let path = ChatActivity.path(value["path"]),
                  let first = value["first"] as? Int, first > 0,
                  let line = value["line"] as? Int, line >= first, line - first < 13,
                  let text = value["text"] as? String, text.utf8.count <= 8220,
                  let label = value["label"] as? String, !label.isEmpty,
                  let offset = value["offset"] as? Int, offset >= 0,
                  offset <= output.length - label.utf16.count else { return nil }
            let link = NSRange(location: offset, length: label.utf16.count)
            let lines = text.components(separatedBy: "\n")
            let row = line - first
            guard lines.indices.contains(row), output.substring(with: link) == label else { return nil }
            self.path = path
            self.first = first
            self.line = line
            self.text = text
            self.link = link
            highlight = NSRange(location: lines.prefix(row).reduce(0) { $0 + $1.utf16.count + 1 },
                                length: lines[row].utf16.count)
        }
    }

    public struct Entry: Equatable {
        // Identity survives a step's status updates. A later repair can read
        // the same path or run the same command without replacing this step.
        public fileprivate(set) var id = UUID()
        public let kind: Kind
        public fileprivate(set) var state: State
        public fileprivate(set) var label: String
        public fileprivate(set) var detail: String
        public fileprivate(set) var files: [String] = []
        fileprivate var selection: String = ""
        public fileprivate(set) var snapshot: Snapshot?
        fileprivate var output: String?
        public fileprivate(set) var locations: [Location] = []

        public var isCheck: Bool { kind == .rules || kind == .command }
        public var canInspect: Bool { isCheck || snapshot != nil }

        /// Only available in the local inspector. Never part of the row label.
        public var checkText: String? {
            guard isCheck else { return nil }
            var parts: [String] = []
            if let output, !output.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
                parts.append(output)
            }
            if state == .skipped {
                parts.append("Make skipped the recipe. Check the target and its .PHONY declaration.")
            } else if parts.isEmpty {
                let status = switch state {
                case .waiting: "Waiting for your approval. The command has not run."
                case .running: "Output will appear when the check finishes."
                case .stopped: "Stopped before the check finished."
                case .failed: "Check failed. No additional output was captured."
                case .passed: "Check passed with no output."
                default: "No output was captured."
                }
                parts.append(status)
            }
            if !files.isEmpty { parts.append(files.joined(separator: "\n")) }
            return parts.joined(separator: "\n\n")
        }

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

    private mutating func update(_ entry: Entry) {
        var updated = entry
        updated.id = entries[entries.count - 1].id
        entries[entries.count - 1] = updated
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

    public mutating func finish(_ outcome: State, _ title: String, error: String? = nil) {
        guard !finished else { return }
        if outcome == .failed, let last = entries.last, last.isCheck,
           last.state == .running || last.state == .waiting {
            entries[entries.count - 1].output = error
        }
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

    /// Keep only the most recent excerpt for a streaming region. Use the
    /// helper's exact line numbers, even when it elided a long replacement.
    public mutating func preview(_ frame: [String: Any]) {
        guard !finished, let path = Self.path(frame["path"]), let op = frame["operation"] as? String,
              let label = ["edit":"Drafting edit", "create":"Drafting file", "move":"Planning move",
                           "delete":"Planning deletion"][op] else { return }
        var detail = path
        if op == "move", let target = Self.path(frame["to"]) { detail += " → \(target)" }
        if op == "edit", let line = frame["line"] as? Int, line > 0 { detail += ":\(line)" }
        var entry = Entry(kind: .draft, state: .running, label: label, detail: detail, files: [path])
        if let raw = frame["rows"] as? [[Any]], raw.count <= 1024 {
            let rows = raw.compactMap { row -> DiffSheet.Row? in
                guard row.count == 3, let number = row[0] as? Int, number > 0,
                      let sign = row[1] as? String, let text = row[2] as? String,
                      let kind = ["+":DiffSheet.Kind.added, "-":.removed, " ":.context][sign] else { return nil }
                return .init(kind: kind, text: text, old: kind == .added ? nil : number,
                             new: kind == .removed ? nil : number)
            }
            if !rows.isEmpty { entry.snapshot = .region(DiffSheet(path: path, excerpt: rows)) }
        }
        if entries.last?.kind == .draft && entries.last?.files == [path] {
            update(entry)
        } else {
            add(entry)
        }
    }

    /// Replace transient regions with the validated file list. In particular,
    /// never leave the last streamed line looking like the accepted change.
    public mutating func proposal(_ review: ChatReview, locked: Bool) {
        guard !finished else { return }
        while entries.last?.kind == .draft { entries.removeLast() }
        let kept = locked ? Dictionary(uniqueKeysWithValues: review.acceptedOnly.files.map { ($0.path, $0) }) : [:]
        for file in review.files {
            let count = file.ids.filter { review.decisions[$0] == .accepted }.count
            let choice: String
            if !locked { choice = "" }
            else if count == 0 { choice = "Excluded" }
            else if count == file.ids.count { choice = "Kept" }
            else { choice = "\(count) of \(file.ids.count) kept" }
            let label = ["edit":"Proposed edit", "create":"New file", "move":"Proposed move",
                         "delete":"Proposed deletion"][file.kind] ?? "Proposed change"
            add(Entry(kind: .draft, state: .proposed, label: label, detail: file.label, files: [file.path], selection: choice,
                      snapshot: .proposal(kept[file.path] ?? file)))
        }
    }

    /// The separate inspector payload cannot set labels, paths or results.
    public mutating func receive(_ event: [String: Any], detail: String? = nil, locations: [[String: Any]] = []) {
        guard !finished, let kind = event["kind"] as? String, let phase = event["state"] as? String else { return }
        func links() -> [Location] {
            guard phase == "failed", let detail else { return [] }
            let output = detail as NSString
            return locations.prefix(32).compactMap { Location($0, output: output) }
        }
        let target = event["target"] as? String ?? ""
        let validTarget = ["test", "build", "lint"].contains(target)
        switch kind {
        case "project":
            add(Entry(kind: .project, state: .running, label: "Scanning project", detail: ""))
        case "selection":
            guard let name = Self.path(event["path"]), let first = event["first"] as? Int,
                  let last = event["last"] as? Int, first > 0, last >= first, let detail else { return }
            add(Entry(kind: .context, state: .done, label: "Selection", detail: "\(name):\(first)-\(last)",
                      files: [name], snapshot: .source(detail)))
        case "context", "read":
            guard let name = Self.path(event["path"]) else { return }
            let read = kind == "read"
            let loading = phase == "running"
            let item = Entry(kind: read ? .read : .context, state: loading ? .running : .done,
                             label: read ? (loading ? "Reading" : "Read") : "Context", detail: name, files: [name],
                             snapshot: loading ? nil : detail.map(Snapshot.source))
            if read && entries.last?.kind == .read && entries.last?.files == [name] && entries.last?.state == .running {
                update(item)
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
                update(item)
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
                entries[entries.count - 1].output = detail
                entries[entries.count - 1].locations = links()
                headline = hasFailure ? "Drift rules failed" : "Drift rules passed"
            }
        case "command" where validTarget:
            let label = "make \(target)"
            guard let outcome: State = ["preparing":.running, "waiting":.waiting, "running":.running,
                                         "passed":.passed, "failed":.failed, "skipped":.skipped][phase] else { return }
            let item = Entry(kind: .command, state: outcome, label: label, detail: phase == "preparing" ? "Preparing" : "2 of 2", output: detail, locations: links())
            if let last = entries.last, last.kind == .command, last.label == label,
               last.state == .running || last.state == .waiting {
                update(item)
            } else { add(item) }
            state = outcome == .waiting ? .waiting : .running
            hasFailure = outcome == .failed || outcome == .skipped
            headline = outcome == .waiting ? "Approve \(label)" : item.description
        default: return
        }
    }
}
