import Foundation

// The header across the top of a window: how the gate stands for the
// working tree (a light), the folders and the branch, and a field that
// opens the palette. What it says is worked out here; the window draws
// it. The gate is asked through `drift-check`, as the Flow Console asks
// it (AssertionsGate.swift): `drift check FOLDER --base HEAD --format
// json`, the same check a commit hook makes, of the working tree. Only
// its JSON is read (docs/gate.md, JSON), never its text. drift for
// Linux says the same (`linux/crates/drift-shell/src/header.rs`).

public enum WindowHeader {
    /// One thing a commit would be refused for.
    public struct Reason: Equatable, Sendable {
        /// The gate's own line for it.
        public var said: String
        /// From the folder checked; nil where it is no file's.
        public var file: String?
        /// From 1, as the gate counts.
        public var line: Int?
        public var column: Int?

        public init(said: String, file: String?, line: Int?, column: Int?) {
            self.said = said
            self.file = file
            self.line = line
            self.column = column
        }

        /// "app/x.py:5", the file alone, or nothing.
        public var place: String? {
            guard let file else { return nil }
            return line.map { "\(file):\($0)" } ?? file
        }
    }

    /// How the gate stands for the working tree.
    public enum Gate: Equatable, Sendable {
        /// Not asked: no folder in a repository, or no gate to ask.
        case unknown
        /// Being asked.
        case checking
        /// The folder asserts nothing.
        case nothingAsserted
        /// Nothing new is broken.
        case passes
        /// A commit of it would be refused, for these.
        case refused([Reason])
        /// The check could not be made, and why.
        case cannotCheck(String)
    }

    /// What the light shows.
    public struct Light: Equatable, Sendable {
        public enum Tone: Equatable, Sendable {
            case good, bad, warn, quiet
        }

        public var tone: Tone
        /// The few words beside it.
        public var label: String
        /// What it means, said in full.
        public var tip: String

        public init(tone: Tone, label: String, tip: String) {
            self.tone = tone
            self.label = label
            self.tip = tip
        }
    }

    /// What the gate's program is handed to check `folder`.
    public static func checkArguments(folder: String) -> [String] {
        ["check", folder, "--base", "HEAD", "--format", "json"]
    }

    private struct Report: Decodable {
        struct Requirement: Decodable {
            var name: String
        }

        struct Break: Decodable {
            var said: String
            var status: String
            var file: String?
            var line: Int?
            var column: Int?
        }

        struct Seal: Decodable {
            var state: String
            var why: String?
            var files: [String]?
            var how: String?
        }

        /// What the check did not read. A drift from before it was
        /// said has none, and one from before `blocking` has no list.
        struct LeftOut: Decodable {
            struct Blocking: Decodable {
                var file: String?
                /// Why it was not read: `encoding`, `size`, `language`
                /// or `unknown`.
                var rule: String?
            }

            var blocking: [Blocking]?
        }

        var requirements: [Requirement]
        var breaks: [Break]
        var seal: Seal?
        var leftOut: LeftOut?
        var exit: Int
    }

    /// How the gate stands, from what its check printed and exited with.
    public static func gate(_ ran: Assertions.Ran) -> Gate {
        let decoder = JSONDecoder()
        decoder.keyDecodingStrategy = .convertFromSnakeCase
        // 3: the check stopped at a bound, where the folder's sealed
        // rules say that refuses a commit.
        guard ran.exit == 0 || ran.exit == 1 || ran.exit == 3,
              let report = try? decoder.decode(Report.self, from: Data(ran.out.utf8))
        else {
            return .cannotCheck(ran.why.split(separator: "\n").first.map(String.init) ?? ran.why)
        }
        var reasons = report.breaks.filter { $0.status == "blocking" }.map {
            Reason(said: $0.said, file: $0.file, line: $0.line, column: $0.column)
        }
        // Assertions that are not sealed refuse a commit (docs/gate.md,
        // The seal), though not a check of the working tree.
        if let seal = report.seal, seal.state != "sealed", seal.state != "none" {
            var said = "Not signed off"
            if let why = seal.why, !why.isEmpty { said += ": \(why)" }
            if let how = seal.how, !how.isEmpty { said += " (\(how))" }
            reasons.append(Reason(said: said, file: seal.files?.first ?? ".drift/seal", line: nil, column: nil))
        }
        // A file the change adds or changes that was not checked, where
        // the folder's sealed rules say that blocks (docs/gate.md, What
        // a check does not read).
        for each in report.leftOut?.blocking ?? [] {
            reasons.append(Reason(
                said: "Not checked (\(each.rule ?? "")): [check] in .drift/flow.toml says a file drift did not read blocks",
                file: each.file, line: nil, column: nil
            ))
        }
        if ran.exit == 3 {
            reasons.append(Reason(
                said: "The check stopped at a bound before it could say ([look] in .drift/flow.toml), and [check] truncated there says that blocks",
                file: ".drift/flow.toml", line: nil, column: nil
            ))
        }
        if !reasons.isEmpty { return .refused(reasons) }
        if report.requirements.isEmpty { return .nothingAsserted }
        return .passes
    }

    /// The branch checked out, and how far it is from the one it
    /// follows: "main ↑2 ↓1".
    public static func branch(_ head: Git.Head) -> String {
        guard let branch = head.branch else { return "at \(String((head.commit ?? "").prefix(7)))" }
        if head.commit == nil { return "\(branch), no commits" }
        var said = branch
        if head.ahead > 0 { said += " \u{2191}\(head.ahead)" }
        if head.behind > 0 { said += " \u{2193}\(head.behind)" }
        return said
    }

    /// The folder in front, and how many more the window is on: nil for
    /// a window on none.
    public static func folders(_ names: [String], front: String?) -> String? {
        guard let first = names.first else { return nil }
        let shown = front ?? first
        return names.count > 1 ? "\(shown) +\(names.count - 1)" : shown
    }
}

extension WindowHeader.Gate {
    /// What the light shows for it.
    public var light: WindowHeader.Light {
        switch self {
        case .unknown:
            WindowHeader.Light(tone: .quiet, label: "", tip: "The commit check needs a folder in a git repository")
        case .checking:
            WindowHeader.Light(tone: .quiet, label: "checking", tip: "The commit check is checking the working tree")
        case .nothingAsserted:
            WindowHeader.Light(tone: .quiet, label: "no rules", tip: "This folder has no rules, so the commit check has nothing to check (.drift/flow.toml)")
        case .passes:
            WindowHeader.Light(tone: .good, label: "passes", tip: "Every rule holds: a commit of the working tree would pass the commit check")
        case let .refused(reasons):
            WindowHeader.Light(
                tone: .bad,
                label: "\(reasons.count) refused",
                tip: reasons.count == 1
                    ? "A commit of the working tree would be refused, for 1 thing: click to see it"
                    : "A commit of the working tree would be refused, for \(reasons.count) things: click to see them"
            )
        case let .cannotCheck(why):
            WindowHeader.Light(tone: .warn, label: "can't check", tip: "The commit check could not check this folder: \(why)")
        }
    }

    /// What a commit would be refused for: none unless it would be.
    public var reasons: [WindowHeader.Reason] {
        if case let .refused(reasons) = self { return reasons }
        return []
    }
}
