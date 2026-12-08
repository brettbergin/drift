import Foundation

// What a right click on a row of the flow list offers: everything that
// can be done to a path, or at a step of one. The window does what an
// item says; what is offered, and what each item does, is here.
//
// Asking about a function, from here as from the caret, is reachability
// by calls like any other look, and nothing here words it as more.

/// The items of a flow list row's menu.
public enum FlowMenu {
    /// What choosing an item does.
    public enum Action: Equatable, Sendable {
        /// Opens the path, or closes it.
        case toggle(path: Int)
        case openAll
        case closeAll
        /// Goes to a step: the editor shows it and has the keyboard.
        case goTo(path: Int, step: Int)
        case showGraph
        /// Says a verdict of a path, asking for a note; nil takes back
        /// what was said.
        case review(path: Int, Flow.Verdict?)
        /// Looks through the folder about one function.
        case ask(Flow.Ask)
        /// Goes to a step, and marks the name there.
        case mark(path: Int, step: Int, Flow.Mark)
        /// Puts text on the clipboard.
        case copy(String)
        case exportReport
        case exportSARIF
    }

    /// One item: what it says, what it does, and whether it can be
    /// chosen now.
    public struct Item: Equatable, Sendable {
        public var title: String
        public var action: Action
        public var enabled: Bool

        public init(_ title: String, _ action: Action, enabled: Bool = true) {
            self.title = title
            self.action = action
            self.enabled = enabled
        }
    }

    /// The menu for row `row` of `list`: nil between groups. Empty for
    /// a heading, or a row that is not there.
    public static func items(for list: FlowList, row: Int) -> [Item?] {
        let rows = list.rows
        guard rows.indices.contains(row) else { return [] }
        let number: Int
        let stepNumber: Int?
        switch rows[row] {
        case .heading, .group: return []
        case let .path(path): (number, stepNumber) = (path, nil)
        case let .step(path, step): (number, stepNumber) = (path, step)
        }
        let path = list.paths[number]
        let isOpen = list.opened.contains(number)
        var items: [Item?] = []
        // Opening and closing.
        if let stepNumber { items.append(Item("Go to Step", .goTo(path: number, step: stepNumber))) }
        let toggle = stepNumber == nil ? (isOpen ? "Collapse" : "Expand") : "Collapse Path"
        items += [
            Item(toggle, .toggle(path: number)),
            Item("Expand All", .openAll, enabled: list.opened.count < list.paths.count),
            Item("Collapse All", .closeAll, enabled: !list.opened.isEmpty),
        ]
        // Its ends, and the graph.
        items += [
            nil,
            Item("Go to Source", .goTo(path: number, step: 0)),
            Item("Go to Sink", .goTo(path: number, step: path.steps.count - 1)),
            Item("Show Flow Graph", .showGraph),
        ]
        // What is said of it.
        items += [
            nil,
            Item("Mark Reviewed, Fine...", .review(path: number, .fine)),
            Item("Mark Needs Fixing...", .review(path: number, .fix)),
            Item("Clear Review", .review(path: number, nil), enabled: path.review != nil),
        ]
        // Asking about one function, and the rules.
        items.append(nil)
        if let stepNumber {
            let step = path.steps[stepNumber]
            items += [
                Item("What Reaches Here", .ask(ask(.reaches, at: step))),
                Item("Where Does This Go", .ask(ask(.goes, at: step))),
                Item("Mark the Name Here as a Source", .mark(path: number, step: stepNumber, .source)),
                Item("Mark the Name Here as a Sink", .mark(path: number, step: stepNumber, .sink)),
            ]
        } else {
            items += [
                Item("What Reaches \(Flow.named(path.sink.function))", .ask(ask(.reaches, about: path.sink)), enabled: path.sink.function != nil),
                Item("Where \(Flow.named(path.source.function)) Goes", .ask(ask(.goes, about: path.source)), enabled: path.source.function != nil),
            ]
        }
        // Taking it elsewhere.
        items += [nil, Item("Copy Path", .copy(path.text))]
        if let stepNumber { items.append(Item("Copy Location", .copy(path.steps[stepNumber].place))) }
        items += [
            nil,
            Item("Write Out All as a Report", .exportReport),
            Item("Write Out All as SARIF", .exportSARIF),
        ]
        return items
    }

    /// Asks about the function `end` is in, by its name if it has one.
    private static func ask(_ what: Flow.Ask.What, about end: Flow.End) -> Flow.Ask {
        let at = end.functionAt?.start ?? end.at.start
        let name = end.function.flatMap { $0.isEmpty ? nil : $0 }
        return Flow.Ask(what: what, file: end.file, line: at.line, column: at.column, name: name)
    }

    /// Asks about the function `step` is in.
    private static func ask(_ what: Flow.Ask.What, at step: Flow.Step) -> Flow.Ask {
        Flow.Ask(what: what, file: step.file, line: step.at.line, column: step.at.column)
    }
}

extension Flow.Path {
    /// The path written out to be pasted: what it is called, how far
    /// to trust it and what was said of it, each step with where it is
    /// and its line, and what a path is not.
    public var text: String {
        var lines = [title, listedSummary]
        for (index, step) in steps.enumerated() {
            lines.append("\(index + 1). \(step.title), \(step.detail), \(step.place)")
            lines.append("   \(step.text.trimmingCharacters(in: .whitespaces))")
        }
        lines.append("A path is reachability by calls, not proof that data arrives.")
        return lines.joined(separator: "\n") + "\n"
    }
}
