import Foundation

// What the Assertions console shows of a large folder: lists a part at a
// time, places that wrap where they are joined, and which change asks for
// what to be read, or checked, again. A window lays out every row it is
// given, and on GitLab a census is nearly two thousand ways: drawn whole,
// each draw took the window half a minute and, in the end, the app down.

public extension Assertions {
    // MARK: Text that wraps where it is joined

    /// A place a line may be broken at and nothing is shown: a zero-width
    /// space.
    static let softBreak: Character = "\u{200B}"

    /// `text` with a `softBreak` after each `/`, each `::`, and each `.`
    /// between the parts of a dotted name, so that a long place
    /// (`lib/a/b.rb::Module.Class.method`) wraps where it is joined and is
    /// never cut inside a name. A file's ending stays with its name, a
    /// number with its decimals, a line with its column. Not for text
    /// that can be copied.
    static func soft(_ text: String) -> String {
        let chars = Array(text)
        func name(_ c: Character) -> Bool { c.isLetter || c.isNumber || c == "_" }
        var out = ""
        out.reserveCapacity(text.utf8.count + 16)
        for (at, c) in chars.enumerated() {
            out.append(c)
            guard at + 1 < chars.count else { break }
            let next = chars[at + 1]
            if next == softBreak { continue }
            let before: Character? = at > 0 ? chars[at - 1] : nil
            let breaks: Bool = switch c {
            case "/": name(next) || next == "."
            case ":": before == ":" && name(next)
            case ".":
                name(next) && !(before.map { $0.isASCII && $0.isNumber } == true && next.isASCII && next.isNumber)
                    && !ending(chars, at)
            default: false
            }
            if breaks { out.append(softBreak) }
        }
        return out
    }

    /// Whether the `.` at `at` starts a file's ending: a few letters, then
    /// a line or a function (`a.py:7`, `a.rb::Vault`), or the end of a
    /// word that is a path (`lib/a.rb`).
    private static func ending(_ chars: [Character], _ at: Int) -> Bool {
        let tail = chars[(at + 1)...].prefix { $0.isASCII && ($0.isLetter || $0.isNumber) }.count
        guard tail > 0, tail <= 4 else { return false }
        let after = at + 1 + tail
        if after < chars.count {
            if chars[after] == ":" { return true }
            if !chars[after].isWhitespace { return false }
        }
        return chars[..<at].reversed().prefix { !$0.isWhitespace }.contains("/")
    }

    // MARK: Long lists

    /// How many ways of a family, or entries of a list, are shown at
    /// first: the most called, which are what is chosen from.
    static let waysAtFirst = 10

    /// How many more each asking shows.
    static let waysMore = 50

    /// What ends a list that is not all shown.
    struct More: Equatable, Sendable {
        /// What its button says: "Show 50 More".
        public var label: String
        /// What is left: "416 more, less called".
        public var said: String
    }

    /// How much of a list is shown.
    struct Paged: Equatable, Sendable {
        /// How many, from its start.
        public var shown: Int
        /// What to end it with, if there is more.
        public var more: More?
    }

    /// How much of a list of `all` is shown once more was asked for
    /// `asked` times. `less` is what the rest are: "less called" for ways.
    static func paged(_ all: Int, asked: Int, less: String? = "less called") -> Paged {
        let shown = min(waysAtFirst + max(asked, 0) * waysMore, all)
        let left = all - shown
        guard left > 0 else { return Paged(shown: shown, more: nil) }
        return Paged(shown: shown, more: More(
            label: "Show \(min(left, waysMore)) More",
            said: less.map { "\(left) more, \($0)" } ?? "\(left) more"
        ))
    }

    /// How many of the changes since a seal are listed, the ones that
    /// make the gate hold less first.
    static let changesShown = 12

    /// What ends the list of changes since a seal when there are `all`
    /// and not all are listed.
    static func moreChanges(_ all: Int) -> String? {
        let left = all - changesShown
        guard left > 0 else { return nil }
        return "and \(left) more \(left == 1 ? "change" : "changes"): drift gate seal in a terminal lists every one"
    }

    /// How many breaks are listed under an assertion, or under What Would
    /// This Break?.
    static let breaksShown = 50

    // MARK: What is read again, and checked again, after a change

    /// What a check of the assertions reads of the folder's `.drift`: the
    /// assertions and what is accepted, as they were when it started.
    struct Inputs: Equatable, Sendable {
        var flow: String
        var accepted: String

        public init(flow: String, accepted: String) {
            self.flow = flow
            self.accepted = accepted
        }

        /// The two files of `folder`'s `.drift`, empty where there is none.
        public static func of(folder: String) -> Inputs {
            func read(_ name: String) -> String {
                (try? String(contentsOfFile: "\(folder)/.drift/\(name)", encoding: .utf8)) ?? ""
            }
            return Inputs(flow: read("flow.toml"), accepted: read("accepted.toml"))
        }
    }

    /// Which checks a window has started, so that one change is checked
    /// once: the write that asks for a check is seen again by the folder's
    /// watch, and what the check under way already read asks for no other.
    struct Rechecks: Sendable {
        private var read: Inputs?
        /// How many checks have started: for tests, and for measuring.
        public private(set) var count = 0

        public init() {}

        /// Whether a change that leaves `.drift` reading as `now` needs a
        /// check: not if the last check started read just that.
        public func wants(_ now: Inputs) -> Bool { read != now }

        /// A check has started, having read `read`.
        public mutating func started(_ read: Inputs) {
            self.read = read
            count += 1
        }

        /// The last check came to nothing: whatever changes next is checked.
        public mutating func forget() { read = nil }
    }

    /// Whether a check reads the file of `.drift` called `name`. The seal,
    /// the owners and the reviews change nothing a check finds.
    static func checkedFile(_ name: String) -> Bool {
        name == "flow.toml" || name == "accepted.toml"
    }

    /// What the console reads again when a file of the folder's changes.
    enum Reread: Int, Comparable, Sendable {
        /// Nothing: the file is not one it shows.
        case nothing
        /// How the gate, the seal and what is accepted stand.
        case stands
        /// The configuration (`flow.config`), and how things stand.
        case config

        public static func < (a: Reread, b: Reread) -> Bool { a.rawValue < b.rawValue }

        /// What a change to the file called `name` has read again.
        public static func of(_ name: String) -> Reread {
            switch name {
            case "flow.toml", "flow-reviews.toml", ".drift": .config
            case "accepted.toml", "owners", "seal": .stands
            default: .nothing
            }
        }
    }

    /// What is said on Assertions while a check is under way.
    static func checkingSaid(_ progress: ArchRules.Progress?) -> String {
        if let progress, progress.files > 0, !progress.done {
            return "Checking the assertions: \(progress.read) of \(progress.files) files read..."
        }
        return "Checking the assertions..."
    }

    // MARK: The page: how things stand at its top, and its parts

    /// How something stands, for the mark beside what says it.
    enum Tone: String, Sendable {
        /// As it should be.
        case good
        /// Something wants doing.
        case attention
        /// Nothing is wrong, and something could be done.
        case info
        /// Not known yet.
        case unknown
    }

    /// One line of the summary at the top of the page.
    struct Stand: Equatable, Sendable {
        public var tone: Tone
        public var title: String
        public var detail: String?

        public init(tone: Tone, title: String, detail: String? = nil) {
            self.tone = tone
            self.title = title
            self.detail = detail
        }
    }

    /// How the folder's assertions stand, all together, by the last check.
    static func summary(_ requirements: [FlowConfig.Requirement], checked: ArchRules.Progress?) -> Stand {
        let all = requirements.count
        guard all > 0 else {
            return Stand(
                tone: .info, title: "Nothing is asserted yet",
                detail: "Find the ways this folder does each thing today and choose one, or add an assertion of your own."
            )
        }
        let named = count(all, "assertion", "assertions")
        guard checked != nil else { return Stand(tone: .unknown, title: "\(named), not checked yet") }
        let stands = requirements.map { standing($0, checked: checked) }
        let broken = stands.reduce(0) { $0 + $1.broken }
        let unsure = stands.reduce(0) { $0 + $1.unsure }
        let accepted = stands.reduce(0) { $0 + $1.accepted }
        if broken > 0 {
            let which = stands.count { $0.broken > 0 }
            return Stand(
                tone: .attention, title: "\(which) of \(named) broken, in \(count(broken, "place", "places"))",
                detail: "The gate refuses a commit that adds a break. Fix each, or accept it as debt with a reason."
            )
        }
        var details: [String] = []
        if accepted > 0 { details.append("\(count(accepted, "accepted break", "accepted breaks")) to pay down") }
        if unsure > 0 { details.append("\(unsure) not sure, which never \(unsure == 1 ? "blocks" : "block")") }
        return Stand(
            tone: .good, title: all == 1 ? "The assertion holds" : "All \(all) assertions hold",
            detail: details.isEmpty ? nil : details.joined(separator: dot)
        )
    }

    /// The parts of the Assertions page, one shown at a time.
    enum Pane: String, CaseIterable, Sendable {
        /// The folder's assertions, and the form that writes one.
        case assertions
        /// The breaks the folder accepted as debt.
        case accepted
        /// The census of how the folder does each thing today.
        case ways

        public var title: String {
            switch self {
            case .assertions: "Assertions"
            case .accepted: "Accepted Breaks"
            case .ways: "Find the Ways"
            }
        }

        /// What its tab says, with how many there are of what it lists.
        public func tab(_ count: Int?) -> String {
            guard let count, count > 0 else { return title }
            return "\(title) (\(count))"
        }
    }

    /// Whether an assertion's row shows what is under it before anyone
    /// asks: only when there is something to do about it.
    static func opensAtFirst(_ standing: Standing) -> Bool {
        standing.broken > 0 || standing.unsure > 0 || !standing.unknown.isEmpty
    }

    /// What the button that shows what is under a row says, of a row with
    /// `breaks` listed under it: "2 breaks", or "More" where there is
    /// only what it says where it is broken.
    static func underSaid(_ breaks: Int) -> String {
        breaks == 0 ? "More" : count(breaks, "break", "breaks")
    }

    /// What the form says is still needed before anything was typed in
    /// it: the problems as one quiet line, not warnings of a mistake
    /// nobody made.
    static func stillNeeded(_ problems: [String]) -> String {
        problems.isEmpty ? "" : "Still needed: " + problems.joined(separator: dot)
    }
}
