import Foundation

/// A filtered view of the ordered change rows. Commands still address the
/// original rows. Filtering never changes which files are already staged.
public struct ChangesOutline {
    public enum Line: Equatable {
        case heading(String, Int)
        case file(Int)
        case repository(Int)
    }

    public private(set) var lines: [Line] = []
    public private(set) var files: [Int] = []
    public private(set) var filtered = false
    public private(set) var staged: [Int: Int] = [:]
    public private(set) var conflicts: [Int: Int] = [:]
    private var positions: [Int: Int] = [:]
    private var offsets: [Int: Int] = [:]

    public init(_ changes: ChangesList, filter: String = "") {
        let words = filter.lowercased().split(whereSeparator: \.isWhitespace).map(String.init)
        filtered = !words.isEmpty
        // ChangesList is already ordered by repository, section and path.
        var index = 0
        for repo in 0..<(changes.several ? changes.repositories.count : 1) {
            let start = lines.count
            if changes.several { lines.append(.repository(repo)) }
            var section: ChangesList.Section?
            var header = 0
            while index < changes.rows.count, changes.rows[index].repository == repo {
                let row = changes.rows[index]
                defer { index += 1 }
                switch row.section {
                case .staged: staged[repo, default: 0] += 1
                case .conflicts: conflicts[repo, default: 0] += 1
                case .changes: break
                }
                if filtered {
                    let path = (row.path + "\n" + (row.from ?? "")).lowercased()
                    guard words.allSatisfy({ path.contains($0) }) else { continue }
                }
                if section != row.section {
                    section = row.section
                    header = lines.count
                    lines.append(.heading(row.section.title, 0))
                }
                lines[header] = .heading(row.section.title, lines.count - header)
                positions[index] = lines.count
                offsets[index] = files.count
                files.append(index)
                lines.append(.file(index))
            }
            if filtered && changes.several && lines.count == start + 1 { lines.removeLast() }
        }
    }

    public func line(for row: Int) -> Int? { positions[row] }

    public func moving(from row: Int?, by delta: Int) -> Int? {
        guard !files.isEmpty else { return nil }
        guard let row, let offset = offsets[row] else { return delta < 0 ? files.last : files.first }
        return files[min(max(0, offset + delta), files.count - 1)]
    }

    /// File indices in exactly one visible heading, never across repositories.
    public func group(at line: Int) -> [Int] {
        guard lines.indices.contains(line), case let .heading(_, count) = lines[line] else { return [] }
        return lines[(line + 1)...(line + count)].compactMap {
            if case let .file(index) = $0 { return index }
            return nil
        }
    }
}
