import Foundation

/// IDs are assigned by the helper, independently of file and line order.
/// A review contains display data only. Approval sends back just the IDs.
public struct ChatReview {
    public enum Decision: String { case pending = "Pending", accepted = "Accepted", rejected = "Rejected" }

    public struct File: Equatable {
        public let path: String
        public let kind: String
        public let destination: String?
        public fileprivate(set) var ids: [Int] = []
        fileprivate var hunks: [Git.Hunk] = []
        public fileprivate(set) var added = 0
        public fileprivate(set) var removed = 0

        public var label: String { destination.map { "\(path) → \($0)" } ?? path }
        public var sheet: DiffSheet {
            let diff = Git.FileDiff(path: path, from: nil, hunks: hunks, binary: false, untracked: false)
            // Use the read-only renderer. A proposal has no Git index actions.
            return DiffSheet(path: path, commit: "\(kind.capitalized)  ·  \(label)", diff: diff)
        }
    }

    public private(set) var files: [File] = []
    public private(set) var decisions: [Int: Decision] = [:]
    public var accepted: [Int] { decisions.keys.filter { decisions[$0] == .accepted }.sorted() }
    public var approval: String { accepted.map(String.init).joined(separator: " ") }

    public mutating func decide(_ decision: Decision, ids: [Int]) {
        for id in ids where decisions[id] != nil { decisions[id] = decision }
    }

    /// The locked preview must show only the changes sent to Check.
    public var acceptedOnly: ChatReview {
        var result = self
        result.decisions = decisions.filter { $0.value == .accepted }
        result.files = files.compactMap { file in
            var kept = File(path: file.path, kind: file.kind, destination: file.destination)
            var delta = 0
            for (id, original) in zip(file.ids, file.hunks) where decisions[id] == .accepted {
                var hunk = original
                hunk.newStart = hunk.oldStart + delta
                delta += hunk.newCount - hunk.oldCount
                kept.ids.append(id)
                kept.hunks.append(hunk)
                kept.added += hunk.lines.count { $0.kind == .added }
                kept.removed += hunk.lines.count { $0.kind == .removed }
            }
            return kept.ids.isEmpty ? nil : kept
        }
        return result
    }

    public init?(_ patches: [[String: Any]]) {
        guard !patches.isEmpty else { return nil }
        func location(_ patch: [String: Any]) -> (String, Int) {
            (patch["path"] as? String ?? "", patch["line"] as? Int ?? 0)
        }
        let sorted = patches.sorted { location($0) < location($1) }
        for (offset, patch) in sorted.enumerated() {
            guard let id = patch["id"] as? Int, (1...patches.count).contains(id), decisions[id] == nil,
                  let path = patch["path"] as? String, !path.isEmpty,
                  let kind = patch["kind"] as? String, ["create", "delete", "edit", "move"].contains(kind),
                  let line = patch["line"] as? Int, (1...65537).contains(line),
                  let old = patch["old"] as? String, let new = patch["new"] as? String else { return nil }
            let destination = patch["to"] as? String
            guard (kind == "move") == (destination != nil) else { return nil }
            if files.last?.path != path {
                files.append(File(path: path, kind: kind, destination: destination))
            }
            let index = files.count - 1
            guard files[index].kind == kind,
                  kind == "edit" || files[index].ids.isEmpty else { return nil }
            let newLine = line + files[index].added - files[index].removed
            guard newLine > 0 else { return nil }
            var minus = Self.lines(old, .removed)
            var plus = Self.lines(new, .added)
            // Context comes from the original file. Never show a nearby
            // changed line as unchanged or repeat rows between hunks.
            let start = files[index].hunks.last.map { $0.oldStart + $0.oldCount } ?? 1
            let before = Self.lines(patch["leading"] as? String ?? "", .context)
            let leading = Array(before.suffix(max(0, min(line - start, newLine - 1))))
            var trailing = Self.lines(patch["trailing"] as? String ?? "", .context)
            if offset + 1 < sorted.count {
                let (nextPath, nextLine) = location(sorted[offset + 1])
                if path == nextPath {
                    trailing = Array(trailing.prefix(max(0, nextLine - line - minus.count)))
                }
            }
            if minus.count == plus.count {
                for i in minus.indices { Self.mark(&minus[i], &plus[i]) }
            }
            let note: String = switch kind {
            case "move": "Move file without changing contents"
            case "create" where new.isEmpty: "Create empty file"
            case "delete" where old.isEmpty: "Delete empty file"
            default: ""
            }
            files[index].ids.append(id)
            files[index].added += plus.count
            files[index].removed += minus.count
            files[index].hunks.append(Git.Hunk(
                oldStart: line - leading.count, oldCount: leading.count + minus.count + trailing.count,
                newStart: newLine - leading.count, newCount: leading.count + plus.count + trailing.count,
                section: note, lines: leading + minus + plus + trailing))
            decisions[id] = .pending
        }
    }

    private static func lines(_ text: String, _ kind: Git.Line.Kind) -> [Git.Line] {
        guard !text.isEmpty else { return [] }
        let normalized = text.replacingOccurrences(of: "\r\n", with: "\n")
        let ended = normalized.hasSuffix("\n")
        var lines = normalized.components(separatedBy: "\n")
        if ended { lines.removeLast() }
        return lines.enumerated().map { i, line in
            let missing = !ended && i == lines.count - 1
            let printable = line.replacingOccurrences(of: "\r", with: "␍")
            return Git.Line(kind: kind, text: printable + (missing ? "   ↵ No newline at end of file" : ""), noNewline: missing)
        }
    }

    private static func mark(_ minus: inout Git.Line, _ plus: inout Git.Line) {
        let a = minus.text.utf8, b = plus.text.utf8
        let left = zip(a, b).prefix(while: ==).count
        let right = zip(a.dropFirst(left).reversed(), b.dropFirst(left).reversed()).prefix(while: ==).count
        if a.count > left + right { minus.within = [left..<(a.count - right)] }
        if b.count > left + right { plus.within = [left..<(b.count - right)] }
    }
}
