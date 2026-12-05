import Foundation

/// What a find bar is looking for in a document, and how that went: the
/// pattern and its options, what replaces a match, and the few words
/// that say where the search stands.
///
/// The engine does the looking. This keeps what was asked, asks, and
/// turns the answer into something to show; nothing here throws, since
/// a pattern half typed is not an error to anyone.
public struct DocumentFind: Equatable, Sendable {
    /// The text, or the regular expression.
    public var pattern = ""
    /// Whether `pattern` is a regular expression.
    public var regex = false
    /// Whether a capital is different from its small letter.
    public var caseSensitive = false
    /// Whether a match must not be part of a longer word.
    public var wholeWord = false
    /// What a match becomes when it is replaced.
    public var replacement = ""
    /// Who is looking: the scope its matches are picked out for
    /// (`EngineSession.setHighlight(_:slot:scope:)`). A window gives its
    /// find bar its own, so that what one window finds does not change
    /// what another shows.
    public var scope: UInt64 = 0
    /// Whether finds are kept to what was selected when this was
    /// turned on (`keepToSelection`).
    public private(set) var inSelection = false
    /// What the last find found. Nil before there has been one, and
    /// with nothing to look for.
    public private(set) var result: FindResult?
    /// Why the pattern cannot be looked for, when it cannot.
    public private(set) var problem: String?
    /// The engine's word for why, when the engine had one.
    private var problemCode: String?
    /// How many matches the last Replace All replaced, until the next
    /// find.
    private var replacedAll: Int?

    public init() {}

    /// What is being looked for, as the engine takes it.
    public var query: SearchQuery {
        SearchQuery(pattern: pattern, regex: regex, caseSensitive: caseSensitive, wholeWord: wholeWord)
    }

    /// Where the search stands, in a few words: "3 of 17", "No
    /// matches", "5 replaced", "Bad pattern". Empty with nothing to
    /// look for.
    public var label: String {
        if pattern.isEmpty { return "" }
        if problem != nil {
            switch problemCode {
            case "bad_pattern": return "Bad pattern"
            case "too_large": return "Too large to search"
            default: return "Could not search"
            }
        }
        guard let result else { return "" }
        if let replacedAll, replacedAll > 0 { return "\(replacedAll) replaced" }
        if result.count == 0 { return "No matches" }
        if result.index > 0 { return "\(result.index) of \(result.count)" }
        return "\(result.count) match\(result.count == 1 ? "" : "es")"
    }

    /// Takes in that the engine refused a find.
    mutating func failed(_ error: EngineError) {
        result = nil
        if case let .command(code, message) = error {
            problem = message
            problemCode = code
        } else {
            problem = "\(error)"
            problemCode = nil
        }
    }

    /// Runs one of the engine's finds and keeps what it said.
    private mutating func ask(_ find: () throws(EngineError) -> FindResult) {
        replacedAll = nil
        do {
            result = try find()
            problem = nil
            problemCode = nil
        } catch {
            failed(error)
        }
    }

    /// The pattern or an option has changed: picks its matches out in
    /// every document, for this find's scope, and selects the first from where the selection
    /// starts, so that a match stays put while its pattern grows.
    public mutating func update(in document: EditorDocument) {
        guard !pattern.isEmpty else {
            result = nil
            problem = nil
            problemCode = nil
            replacedAll = nil
            end(in: document.session)
            return
        }
        let query = query
        // A pattern that cannot be looked for picks nothing out.
        if !highlight(in: document) {
            end(in: document.session)
        }
        let inSelection = inSelection
        ask { () throws(EngineError) in try document.find(query, incremental: true, within: inSelection) }
    }

    /// Selects the next match after the selection, or with `backward`
    /// the one before it, going round at the ends.
    public mutating func next(in document: EditorDocument, backward: Bool = false) {
        guard !pattern.isEmpty else { return }
        let (query, inSelection) = (query, inSelection)
        ask { () throws(EngineError) in try document.find(query, backward: backward, within: inSelection) }
    }

    /// Replaces the selected match and selects the next. With no match
    /// selected, it only selects the next.
    public mutating func replace(in document: EditorDocument) {
        guard !pattern.isEmpty else { return }
        let (query, replacement, inSelection) = (query, replacement, inSelection)
        ask { () throws(EngineError) in try document.replace(query, with: replacement, within: inSelection) }
    }

    /// Replaces every match in the document, in one step to undo.
    public mutating func replaceAll(in document: EditorDocument) {
        guard !pattern.isEmpty else { return }
        let (query, replacement, inSelection) = (query, replacement, inSelection)
        ask { () throws(EngineError) in try document.replace(query, with: replacement, all: true, within: inSelection) }
        replacedAll = result?.replaced
    }

    /// Takes what is selected as what to look for: one selection, on
    /// one line, with something in it. False, with nothing changed, for
    /// anything else. As a regular expression it is still that text and
    /// no more.
    @discardableResult
    public mutating func seed(from selected: [String]) -> Bool {
        guard selected.count == 1, let text = selected.first, !text.isEmpty,
              !text.contains(where: \.isNewline)
        else { return false }
        pattern = regex ? NSRegularExpression.escapedPattern(for: text) : text
        return true
    }

    /// Keeps finds to what is selected in `document` now, as it moves
    /// with the edits to come: Find in Selection. False, with finds
    /// left as they were, with nothing selected. What was being looked
    /// for is looked for again in what is kept.
    @discardableResult
    public mutating func keepToSelection(in document: EditorDocument) -> Bool {
        let kept = (try? document.keepFind(toSelection: true)) ?? 0
        guard kept > 0 else { return false }
        inSelection = true
        return true
    }

    /// Lets go of what finds were kept to: they look through all of
    /// the document again.
    public mutating func letGoOfSelection(in document: EditorDocument) {
        _ = try? document.keepFind(toSelection: false)
        inSelection = false
    }

    /// Picks the matches out in every document, for this find's scope;
    /// kept to the selection, in `document`'s kept selection only.
    /// False if the pattern cannot be looked for.
    @discardableResult
    public func highlight(in document: EditorDocument) -> Bool {
        let within = inSelection ? document.id : nil
        return (try? document.session.setHighlight(query, slot: 0, scope: scope, within: within)) != nil
    }

    /// Stops picking the matches out, for this find's scope. What was
    /// typed is kept, so Find Next still knows what to look for.
    public func end(in session: EngineSession) {
        try? session.clearHighlight(slot: 0, scope: scope)
    }
}
