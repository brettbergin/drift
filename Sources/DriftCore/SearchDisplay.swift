import Foundation

// What a search panel shows that is not the list itself: a match's line
// cut to fit a row, the pins, and the words around a replace across
// files.

extension SearchHit {
    /// A match's line as a row shows it.
    public struct Excerpt: Equatable, Sendable {
        public var text: String
        /// Where the match is in `text`, in UTF-16 units.
        public var match: Range<Int>
    }

    /// The line to show in a row: without its indent or its ending,
    /// tabs as spaces, and, when the match is more than `lead` units
    /// along, from `lead` units before the match with "..." in front.
    /// A row is narrow, and the match is what it is for.
    public func excerpt(lead: Int = 24) -> Excerpt {
        let units = Array(text.utf16)
        func isBlank(_ unit: UInt16) -> Bool {
            unit == 0x20 || unit == 0x09 || unit == 0x0A || unit == 0x0D
        }
        let matchStart = min(max(0, textColumn), units.count)
        let matchEnd = min(matchStart + max(0, length), units.count)
        // The end of the line, but never into the match.
        var end = units.count
        while end > matchEnd, isBlank(units[end - 1]) { end -= 1 }
        // The indent, but never into the match.
        var start = 0
        while start < matchStart, isBlank(units[start]) { start += 1 }
        var cut = false
        if matchStart - start > lead {
            start = matchStart - lead
            // Not between the two halves of one letter.
            if start > 0, UTF16.isTrailSurrogate(units[start]), UTF16.isLeadSurrogate(units[start - 1]) {
                start -= 1
            }
            cut = true
        }
        let shown = units[start..<end].map { $0 == 0x09 ? 0x20 : $0 }
        let prefix = cut ? "..." : ""
        let offset = prefix.utf16.count - start
        return Excerpt(
            text: prefix + String(decoding: shown, as: UTF16.self),
            match: (matchStart + offset)..<(matchEnd + offset)
        )
    }
}

/// Text pinned so that it stays picked out, in a color of its own.
public struct Pin: Equatable, Sendable {
    /// Which pin: 1 to `EngineSession.pinSlots`.
    public var slot: Int
    public var query: SearchQuery

    public init(slot: Int, query: SearchQuery) {
        self.slot = slot
        self.query = query
    }
}

extension EngineSession {
    /// What is pinned, by slot. What is being looked for (slot 0) is
    /// not a pin.
    public func pins() throws(EngineError) -> [Pin] {
        try highlights()
            .filter { $0.key >= 1 }
            .map { Pin(slot: $0.key, query: $0.value) }
            .sorted { $0.slot < $1.slot }
    }

    /// Pins what `query` matches, in the first free slot, and says
    /// which that is. Something pinned already stays where it is. Nil
    /// with nothing to pin, and when every slot is taken.
    @discardableResult
    public func pin(_ query: SearchQuery) throws(EngineError) -> Int? {
        guard !query.pattern.isEmpty else { return nil }
        let pinned = try pins()
        if let had = pinned.first(where: { $0.query == query }) { return had.slot }
        let taken = Set(pinned.map(\.slot))
        guard let slot = (1...Self.pinSlots).first(where: { !taken.contains($0) }) else { return nil }
        try setHighlight(query, slot: slot)
        return slot
    }

    /// Lets go of one pin.
    public func unpin(_ slot: Int) throws(EngineError) {
        guard slot >= 1 else { return }
        try clearHighlight(slot: slot)
    }

    /// Lets go of every pin. What is being looked for stays.
    public func clearPins() throws(EngineError) {
        for pin in try pins() {
            try clearHighlight(slot: pin.slot)
        }
    }
}

extension SearchResults {
    /// What to ask before a replace across files.
    public struct Question: Equatable, Sendable {
        public var message: String
        public var detail: String
    }

    /// The question to put before replacing every match of `pattern`
    /// with `replacement`: how much would change, into what, and
    /// whether it can be taken back. What is left out is not counted,
    /// and is said.
    public func replaceQuestion(pattern: String, replacement: String) -> Question {
        let becomes = replacement.isEmpty ? "is removed" : "becomes \"\(replacement)\""
        let left = leftOutCount
        let butFor = left == 0 ? "" : ", but for the \(left) left out"
        var detail = "Every \"\(pattern)\" \(becomes)\(butFor). The files are written at once; "
            + "Undo Replace in Files puts them back while they are as the replace left them."
        guard !isTruncated else {
            // The list stopped at its limit; the replace does not.
            let listed = "\(matchCount) result\(matchCount == 1 ? "" : "s")"
            detail += " There are more than the \(listed) listed, and all of them are replaced"
                + (left == 0 ? "." : " but those left out.")
            return Question(message: "Replace every result in the folder?", detail: detail)
        }
        let results = "\(replaceCount) result\(replaceCount == 1 ? "" : "s")"
        let files = "\(replaceFileCount) file\(replaceFileCount == 1 ? "" : "s")"
        return Question(message: "Replace \(results) in \(files)?", detail: detail)
    }
}

extension ReplaceOutcome {
    /// One line on what a replace across files did.
    public var summary: String {
        let left = skipped.count + failed.count
        let leftOver = left == 0 ? "" : "; \(left) file\(left == 1 ? " was" : "s were") left"
        if replacements == 0 { return left == 0 ? "Nothing to replace" : "Nothing replaced\(leftOver)" }
        return "Replaced \(replacements) in \(files.count) file\(files.count == 1 ? "" : "s")\(leftOver)"
    }

    /// The files a replace left as they were, and why. Nil when it
    /// left none.
    public var problems: String? {
        var parts: [String] = []
        if !skipped.isEmpty {
            parts.append("Open with unsaved changes, and left alone:\n" + skipped.joined(separator: "\n"))
        }
        if !failed.isEmpty {
            parts.append("Could not be written:\n" + failed.map { "\($0.path) (\($0.why))" }.joined(separator: "\n"))
        }
        return parts.isEmpty ? nil : parts.joined(separator: "\n\n")
    }
}

extension UndoOutcome {
    /// One line on what undoing a replace across files did.
    public var summary: String {
        let left = skipped.count + changed.count + failed.count
        let leftOver = left == 0 ? "" : "; \(left) file\(left == 1 ? " was" : "s were") left"
        if files.isEmpty { return left == 0 ? "Nothing to put back" : "Nothing put back\(leftOver)" }
        return "Put back \(files.count) file\(files.count == 1 ? "" : "s")\(leftOver)"
    }

    /// The files an undo left as they were, and why. Nil when it left
    /// none.
    public var problems: String? {
        var parts: [String] = []
        if !changed.isEmpty {
            parts.append("Changed since the replace, or gone, and left alone:\n" + changed.joined(separator: "\n"))
        }
        if !skipped.isEmpty {
            parts.append("Open with unsaved changes, and left alone:\n" + skipped.joined(separator: "\n"))
        }
        if !failed.isEmpty {
            parts.append("Could not be written:\n" + failed.map { "\($0.path) (\($0.why))" }.joined(separator: "\n"))
        }
        return parts.isEmpty ? nil : parts.joined(separator: "\n\n")
    }
}

extension ReplaceOutcome {
    /// What replaces in several folders did, together: each folder's
    /// files named from the folder, by its name, and the first undo
    /// (each folder keeps its own; see the replaces themselves).
    public static func across(_ each: [(folder: String, outcome: ReplaceOutcome)]) -> ReplaceOutcome {
        func named(_ folder: String, _ path: String) -> String { "\(folder)/\(path)" }
        return ReplaceOutcome(
            files: each.flatMap { folder, outcome in outcome.files.map { named(folder, $0) } },
            replacements: each.map(\.outcome.replacements).reduce(0, +),
            skipped: each.flatMap { folder, outcome in outcome.skipped.map { named(folder, $0) } },
            failed: each.flatMap { folder, outcome in
                outcome.failed.map { Failure(path: named(folder, $0.path), why: $0.why) }
            },
            reloaded: each.flatMap(\.outcome.reloaded),
            undo: each.lazy.compactMap(\.outcome.undo).first
        )
    }
}

extension UndoOutcome {
    /// What undoing replaces in several folders did, together.
    public static func across(_ each: [UndoOutcome]) -> UndoOutcome {
        UndoOutcome(
            files: each.flatMap(\.files), skipped: each.flatMap(\.skipped), changed: each.flatMap(\.changed),
            failed: each.flatMap(\.failed), reloaded: each.flatMap(\.reloaded)
        )
    }
}
